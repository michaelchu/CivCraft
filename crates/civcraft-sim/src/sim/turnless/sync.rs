//! Transport-independent Turnless session. The caller supplies an established
//! roster and reliable, ordered delivery, including a barrier on snapshot reload.
use super::{Clock, Simulation};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnlessMessage {
    Ready { tick: u64, sample: u16 },
    Adjust(i32),
    Pause(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnlessDelivery {
    /// None means all other participants. Local delivery is automatic.
    pub recipient: Option<u8>,
    pub message: TurnlessMessage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnlessStatus {
    pub tick: u64,
    pub tick_ms: u32,
    pub paused: bool,
    pub missing: Vec<u8>,
    pub lagging: Vec<u8>,
    pub mismatch: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Session {
    local: u8,
    host: u8,
    peers: Vec<u8>,
    pub(super) tick: u64,
    now: u64,
    last_step: u64,
    pub(super) adjusted: u64,
    mismatch: Option<u64>,
    // Absolute tags keep late duplicates from aliasing a reused row.
    rows: BTreeMap<u64, BTreeMap<u8, (u16, u64)>>,
    outbox: Vec<TurnlessDelivery>,
}

impl Session {
    pub(super) fn send(&mut self, recipient: Option<u8>, message: TurnlessMessage) {
        self.outbox.push(TurnlessDelivery { recipient, message });
    }

    fn arrival(&self, tick: u64, peer: u8) -> Option<u64> {
        Some(self.rows.get(&tick)?.get(&peer)?.1)
    }

    fn missing(&self, peer: u8) -> bool {
        self.tick >= 2 && self.arrival(self.tick - 2, peer).is_none()
    }

    // 471630 scans backwards from (T+5)%100. Preserve its surprising
    // quotient plus row comparison even across the hundredth pulse.
    fn adapt(&mut self, sender: u8, tick: u64, period: &mut u32) {
        let latest = self
            .rows
            .iter()
            .rev()
            .find(|(_, row)| row.contains_key(&self.local));
        let comparison = latest.map(|(t, _)| self.tick / 100 + t % 100);
        let remote = sender != self.local;
        let ahead = remote && comparison.is_some_and(|t| tick > t);
        let behind = remote && comparison.is_some_and(|t| tick < t);
        let decay = *period > 50 && self.tick.saturating_sub(self.adjusted) > 8;
        if behind || (ahead && *period > 50) || (!ahead && decay) {
            self.send(None, TurnlessMessage::Adjust(-10));
            *period = (*period - 10).max(50);
            if behind {
                // Recipient -2 denotes local delivery.
                *period = (*period + 10).min(500);
            } else if ahead {
                self.send(Some(sender), TurnlessMessage::Adjust(20));
            }
        } else if ahead {
            self.send(Some(sender), TurnlessMessage::Adjust(10));
        } else {
            return;
        }
        self.adjusted = self.tick;
    }

    fn record(&mut self, sender: u8, tick: u64, sample: u16, period: &mut u32) -> bool {
        if sample >= 1024 || tick > self.tick + 5 || self.tick.saturating_sub(tick) > 10 {
            return false;
        }
        let row = self.rows.entry(tick).or_default();
        if let Some((previous, _)) = row.get(&sender) {
            return *previous == sample;
        }
        if row.values().any(|&(other, _)| other != sample) {
            self.mismatch.get_or_insert(tick);
        }
        row.insert(sender, (sample, self.now));
        if self.local == self.host && self.mismatch.is_none() {
            self.adapt(sender, tick, period);
        }
        true
    }
}

impl Clock {
    pub(super) fn can_step(&mut self, elapsed_ms: u32) -> bool {
        let Some(s) = &mut self.sync else {
            if self.paused {
                return false;
            }
            self.elapsed_ms = self.elapsed_ms.saturating_add(elapsed_ms);
            return self.elapsed_ms >= self.tick_ms;
        };
        s.now = s.now.saturating_add(u64::from(elapsed_ms));
        if self.paused || s.mismatch.is_some() || s.now - s.last_step < u64::from(self.tick_ms) {
            return false;
        }
        // 46B91C allows two warmup advances, never an ungated dispatch.
        if (s.tick > 2 || self.queue.contains_key(&(self.tick + 1)))
            && s.peers.iter().any(|&p| s.missing(p))
        {
            return false;
        }
        s.last_step = s.now;
        true
    }

    pub(in crate::sim) fn blocks_orders(&self) -> bool {
        self.sync
            .as_ref()
            .is_some_and(|s| self.paused || s.mismatch.is_some())
    }
}

impl Simulation {
    /// Call on every replica with the same initial game after all seats join.
    /// After divergence, reload one authoritative save on all seats, discard
    /// the old session's traffic and reconnect using this method.
    pub fn connect_turnless_peers(&mut self, local: u8, host: u8, peers: &[u8]) -> bool {
        let Some(clock) = &mut self.turnless else {
            return false;
        };
        if clock.sync.is_some()
            || !peers.contains(&local)
            || !peers.contains(&host)
            || peers
                .iter()
                .enumerate()
                .any(|(i, p)| !(1..=8).contains(p) || peers[..i].contains(p))
        {
            return false;
        }
        clock.tick_ms = 50;
        clock.elapsed_ms = 0;
        clock.sync = Some(Box::new(Session {
            local,
            host,
            peers: peers.to_vec(),
            tick: 0,
            now: 0,
            last_step: 0,
            adjusted: 0,
            mismatch: None,
            rows: BTreeMap::new(),
            outbox: vec![],
        }));
        self.send_turnless_sample();
        true
    }

    pub(super) fn send_turnless_sample(&mut self) {
        if self.turnless.as_ref().is_none_or(|c| c.sync.is_none()) {
            return;
        }
        let sample = self.rand_below(1024) as u16;
        let clock = self.turnless.as_mut().unwrap();
        let s = clock.sync.as_mut().unwrap();
        let tick = s.tick;
        if tick >= 10 {
            s.rows.remove(&(tick - 10));
        }
        s.send(None, TurnlessMessage::Ready { tick, sample });
        s.record(s.local, tick, sample, &mut clock.tick_ms);
        s.tick += 1;
    }

    /// Apply an agreed host change without restarting deadlines (4A1895).
    pub fn change_turnless_host(&mut self, host: u8) -> bool {
        let Some(s) = self.turnless.as_mut().and_then(|c| c.sync.as_mut()) else {
            return false;
        };
        if !s.peers.contains(&host) {
            return false;
        }
        s.host = host;
        true
    }

    pub fn receive_turnless(&mut self, sender: u8, message: TurnlessMessage) -> bool {
        let Some(clock) = &mut self.turnless else {
            return false;
        };
        let Some(s) = &mut clock.sync else {
            return false;
        };
        if sender == s.local || !s.peers.contains(&sender) {
            return false;
        }
        match message {
            TurnlessMessage::Ready { tick, sample } => {
                s.record(sender, tick, sample, &mut clock.tick_ms)
            }
            TurnlessMessage::Adjust(delta) if sender == s.host => {
                self.adjust_turnless_tick(delta);
                true
            }
            TurnlessMessage::Pause(value) => {
                clock.paused = value;
                true
            }
            _ => false,
        }
    }

    pub fn take_turnless_outbox(&mut self) -> Vec<TurnlessDelivery> {
        self.turnless
            .as_mut()
            .and_then(|c| c.sync.as_mut())
            .map(|s| std::mem::take(&mut s.outbox))
            .unwrap_or_default()
    }

    pub fn turnless_sync_status(&self) -> Option<TurnlessStatus> {
        let c = self.turnless.as_ref()?;
        let s = c.sync.as_ref()?;
        let missing: Vec<_> = s.peers.iter().copied().filter(|&p| s.missing(p)).collect();
        let lagging = missing
            .iter()
            .copied()
            .filter(|&p| s.tick > 5 && s.now - s.arrival(s.tick - 3, p).unwrap_or(0) > 5000)
            .collect();
        Some(TurnlessStatus {
            tick: s.tick,
            tick_ms: c.tick_ms,
            paused: c.paused,
            missing,
            lagging,
            mismatch: s.mismatch,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::TurnlessSpeed;
    use super::*;

    fn pair() -> (Simulation, Simulation) {
        let mut a = Simulation::new(crate::test_support::seeded_map());
        assert!(a.start_turnless(TurnlessSpeed::Fast));
        let mut b = a.clone();
        assert!(!a.connect_turnless_peers(1, 1, &[1, 1]));
        assert!(a.connect_turnless_peers(1, 1, &[1, 2]));
        assert!(b.connect_turnless_peers(2, 1, &[1, 2]));
        (a, b)
    }

    fn deliver(from: &mut Simulation, sender: u8, to: &mut Simulation) {
        for packet in from.take_turnless_outbox() {
            assert!(to.receive_turnless(sender, packet.message));
        }
    }

    #[test]
    fn warmup_lag_and_late_arrival_do_not_skip_ticks() {
        let (mut host, mut peer) = pair();
        assert!(peer.poll_turnless(50));
        assert!(peer.poll_turnless(50));
        assert!(!peer.poll_turnless(50));
        assert_eq!(peer.turnless_sync_status().unwrap().missing, [1]);
        assert!(host.poll_turnless(500));
        assert!(host.poll_turnless(500));
        assert!(!host.poll_turnless(500));
        deliver(&mut host, 1, &mut peer);
        deliver(&mut peer, 2, &mut host);
        assert!(peer.poll_turnless(0));
        assert!(host.poll_turnless(500));
        deliver(&mut host, 1, &mut peer);
        assert!(peer.poll_turnless(500));
        assert!(peer.poll_turnless(500));
        assert!(!peer.poll_turnless(4000));
        assert!(peer.turnless_sync_status().unwrap().lagging.is_empty());
        assert!(!peer.poll_turnless(1));
        assert_eq!(peer.turnless_sync_status().unwrap().lagging, [1]);
        assert_eq!(peer.turnless_sync_status().unwrap().tick, 6);
    }

    #[test]
    fn synced_games_cross_ring_boundary_and_ignore_expired_rows() {
        let (mut host, mut peer) = pair();
        for _ in 0..105 {
            deliver(&mut host, 1, &mut peer);
            deliver(&mut peer, 2, &mut host);
            assert!(peer.poll_turnless(500));
            assert!(host.poll_turnless(500));
        }
        deliver(&mut host, 1, &mut peer);
        assert_eq!(peer.turnless_sync_status().unwrap().mismatch, None);
        assert!(peer.turnless_sync_status().unwrap().tick_ms > 50);
        assert_eq!(host.turn, peer.turn);
        assert_eq!(host.rand_below(1024), peer.rand_below(1024));
        assert!(!host.receive_turnless(2, TurnlessMessage::Ready { tick: 0, sample: 0 }));
    }

    #[test]
    fn due_event_waits_for_ready_and_new_interval_arrives_two_ticks_later() {
        use super::super::Event;
        let (mut host, mut peer) = pair();
        let clock = peer.turnless.as_mut().unwrap();
        let old = clock.interval + 1;
        clock.interval = old;
        clock.queue.clear();
        clock.queue.insert(2, vec![Event::World]);
        assert!(peer.poll_turnless(50));
        assert!(!peer.poll_turnless(50));
        assert!(peer.turnless.as_ref().unwrap().queue.contains_key(&2));
        deliver(&mut host, 1, &mut peer);
        assert!(peer.poll_turnless(0));
        let c = peer.turnless.as_ref().unwrap();
        assert_eq!(c.interval, old);
        assert_eq!(c.queue[&(old + 2)], [Event::World]);
        assert_eq!(c.queue[&4], [Event::Interval(old - 1)]);
    }

    #[test]
    fn host_corrections_preserve_target_order_and_strict_decay_threshold() {
        let (mut host, _) = pair();
        let clock = host.turnless.as_mut().unwrap();
        let session = clock.sync.as_mut().unwrap();
        session.outbox.clear();
        let adjust = |recipient, delta| TurnlessDelivery {
            recipient,
            message: TurnlessMessage::Adjust(delta),
        };
        let mut period = 50;
        session.adapt(2, 1, &mut period);
        assert_eq!(session.outbox, [adjust(Some(2), 10)]);
        session.outbox.clear();
        period = 70;
        session.adapt(2, 1, &mut period);
        assert_eq!(session.outbox, [adjust(None, -10), adjust(Some(2), 20)]);
        assert_eq!(period, 60);
        session.outbox.clear();
        session.tick += 8;
        session.adapt(1, 9, &mut period);
        assert!(session.outbox.is_empty());
        session.tick += 1;
        session.adapt(1, 10, &mut period);
        assert_eq!(session.outbox, [adjust(None, -10)]);
        assert_eq!(period, 50);
        session.outbox.clear();
        session.rows.entry(10).or_default().insert(1, (5, 0));
        session.adapt(2, 9, &mut period);
        assert_eq!(session.outbox, [adjust(None, -10)]);
        assert_eq!(period, 60);
    }

    #[test]
    fn immediate_controls_and_mismatch_freeze() {
        let (mut host, mut peer) = pair();
        let TurnlessMessage::Ready { tick, sample } = host.take_turnless_outbox()[0].message else {
            panic!()
        };
        assert_eq!(tick, 0);
        assert!(!host.receive_turnless(2, TurnlessMessage::Adjust(10)));
        assert!(!host.receive_turnless(3, TurnlessMessage::Pause(true)));
        host.pause_turnless(true);
        deliver(&mut host, 1, &mut peer);
        assert!(!peer.poll_turnless(500));
        assert!(peer.receive_turnless(1, TurnlessMessage::Adjust(800)));
        assert_eq!(peer.turnless_sync_status().unwrap().tick_ms, 500);
        host.pause_turnless(false);
        deliver(&mut host, 1, &mut peer);
        assert!(peer.poll_turnless(0));
        assert!(peer.change_turnless_host(2));
        assert!(!peer.receive_turnless(1, TurnlessMessage::Adjust(-10)));
        assert!(peer.receive_turnless(
            1,
            TurnlessMessage::Ready {
                tick,
                sample: sample ^ 1
            }
        ));
        assert_eq!(peer.turnless_sync_status().unwrap().mismatch, Some(0));
        assert!(!peer.poll_turnless(5000));
    }
}
