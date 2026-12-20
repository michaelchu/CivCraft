//! Conquests 471F60 and 472360. The caller supplies elapsed real time.
//! Simulation steps and save files never depend on the host clock.
use crate::sim::{CityId, Simulation, Unit, UnitId, UnitState};
mod sync;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub use sync::{TurnlessDelivery, TurnlessMessage, TurnlessStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnlessSpeed {
    Slow,
    Normal,
    Fast,
}

impl TurnlessSpeed {
    // GAME defaults at 5F1F1D. 4796D0 divides *before* multiplying.
    fn interval(self, cities: u64, idle: u64) -> u64 {
        let base = 24 + 3 * cities + idle;
        match self {
            Self::Slow => 2 * base,
            Self::Normal => base,
            Self::Fast => 3 * (base / 4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Event {
    Unit(UnitId),
    Activity(UnitId),
    City(CityId),
    World,
    Interval(u64),
}

impl Event {
    // 488A74. Equal deadlines use numeric keys, then message type.
    fn key(self) -> (u64, u8) {
        match self {
            Self::Unit(id) => (u64::from(id.get()), 14),
            Self::Activity(id) => (10_000 + u64::from(id.get()), 17),
            Self::City(id) => (50_000 + u64::from(id.get()), 46),
            Self::Interval(_) => (0, 0x5a),
            Self::World => (999_999, 12),
        }
    }
}

fn idle(unit: &Unit) -> bool {
    unit.state == UnitState::Idle
        && unit.work_kind.is_none()
        && unit.order.is_none()
        && !unit.automated
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::sim) struct Clock {
    tick: u64,
    elapsed_ms: u32,
    tick_ms: u32,
    paused: bool,
    speed: TurnlessSpeed,
    interval: u64,
    queue: BTreeMap<u64, Vec<Event>>,
    #[serde(skip)]
    sync: Option<Box<sync::Session>>,
}

impl Clock {
    pub(in crate::sim) fn valid(&self) -> bool {
        (50..=500).contains(&self.tick_ms)
            && self.elapsed_ms < 500
            && (18..=u64::from(u32::MAX)).contains(&self.interval)
            && self.tick <= u64::MAX - u64::from(u32::MAX)
            && self.queue.values().flatten().all(|event| match event {
                Event::Interval(value) => (18..=u64::from(u32::MAX)).contains(value),
                _ => true,
            })
            && self.queue.keys().all(|&t| t > self.tick)
            && self
                .queue
                .values()
                .flatten()
                .filter(|&&e| e == Event::World)
                .count()
                == 1
    }

    fn schedule(&mut self, event: Event) {
        self.queue
            .entry(self.tick + self.interval)
            .or_default()
            .push(event);
    }

    pub(in crate::sim) fn add_city(&mut self, id: CityId) {
        self.schedule(Event::City(id));
    }

    pub(in crate::sim) fn add_unit(&mut self, unit: &Unit) {
        self.schedule(if idle(unit) {
            Event::Unit(unit.id)
        } else {
            Event::Activity(unit.id)
        });
    }
}

impl Simulation {
    fn turnless_interval(&self, speed: TurnlessSpeed) -> u64 {
        // 4720F0 counts state zero even when out of moves. The two
        // maxima may belong to completely different civilizations.
        let mut counts = vec![(0u64, 0u64); self.players.len()];
        for city in &self.cities {
            counts[city.owner].0 += 1;
        }
        for unit in &self.units {
            if idle(unit) && !self.goto_orders.has(unit.id) {
                counts[unit.owner].1 += 1;
            }
        }
        speed.interval(
            counts.iter().map(|c| c.0).max().unwrap_or(0),
            counts.iter().map(|c| c.1).max().unwrap_or(0),
        )
    }

    /// Start the independent Turnless deadlines. Only human seats get
    /// individual orders. Use poll_turnless instead of ending rounds.
    pub fn start_turnless(&mut self, speed: TurnlessSpeed) -> bool {
        if self.game_over.is_some() || self.turnless.is_some() {
            return false;
        }
        let mut clock = Clock {
            tick: 0,
            elapsed_ms: 0,
            tick_ms: 50,
            paused: false,
            speed,
            interval: self.turnless_interval(speed),
            queue: BTreeMap::new(),
            sync: None,
        };
        clock.schedule(Event::World);
        for unit in &self.units {
            if self.is_human_controlled(unit.owner) {
                if self.goto_orders.has(unit.id) {
                    clock.schedule(Event::Activity(unit.id));
                } else {
                    clock.add_unit(unit);
                }
            }
        }
        for city in &self.cities {
            if self.is_human_controlled(city.owner) {
                clock.add_city(city.id);
            }
        }
        self.turnless = Some(clock);
        true
    }

    pub fn stop_turnless(&mut self) {
        self.turnless = None;
    }

    pub fn pause_turnless(&mut self, paused: bool) {
        if let Some(clock) = &mut self.turnless {
            if clock.paused != paused
                && let Some(s) = &mut clock.sync
            {
                s.send(None, TurnlessMessage::Pause(paused));
            }
            clock.paused = paused;
        }
    }

    /// Apply the peer synchronization adjustment at 46B7AE.
    pub fn adjust_turnless_tick(&mut self, delta_ms: i32) {
        if let Some(clock) = &mut self.turnless {
            if let Some(s) = &mut clock.sync {
                s.adjusted = s.tick;
            }
            clock.tick_ms = clock.tick_ms.saturating_add_signed(delta_ms).clamp(50, 500);
        }
    }

    // 47988B only starts a movement timer on exhaustion. The queue
    // permits a previous event for this same ID to remain pending.
    pub(in crate::sim) fn schedule_after_order(&mut self, before: &Unit) {
        let Some(index) = self.unit_index_by_id(before.id) else {
            return;
        };
        let unit = &self.units[index];
        if self.is_human_controlled(unit.owner)
            && (unit.moves_left <= 0 && before.moves_left > 0
                || unit.state != before.state
                || unit.work_kind != before.work_kind
                || unit.order != before.order
                || unit.automated != before.automated
                || self.goto_orders.has(unit.id))
            && let Some(clock) = &mut self.turnless
        {
            if self.goto_orders.has(unit.id) {
                clock.schedule(Event::Activity(unit.id));
            } else {
                clock.add_unit(unit);
            }
        }
    }

    /// Pass milliseconds since the previous poll. As at 46BBC4 a late
    /// poll advances at most one tick. Returns whether a tick elapsed.
    pub fn poll_turnless(&mut self, elapsed_ms: u32) -> bool {
        let Some(clock) = &mut self.turnless else {
            return false;
        };
        if self.game_over.is_some() || !clock.can_step(elapsed_ms) {
            return false;
        }
        clock.elapsed_ms = 0;
        clock.tick += 1;
        let mut due = clock.queue.remove(&clock.tick).unwrap_or_default();
        due.sort_by_key(|event| event.key());
        for event in due {
            match event {
                Event::Unit(id) | Event::Activity(id) => self.timed_unit(id, event),
                Event::City(id) => {
                    if let Some(i) = self.city_index_by_id(id) {
                        self.process_timed_city(self.cities[i].owner, id);
                        if self.city_index_by_id(id).is_some() {
                            self.turnless.as_mut().unwrap().add_city(id);
                        }
                    }
                }
                Event::Interval(interval) => self.turnless.as_mut().unwrap().interval = interval,
                Event::World => {
                    let interval = self.turnless_interval(self.turnless.as_ref().unwrap().speed);
                    let clock = self.turnless.as_mut().unwrap();
                    // 479202 sends the new duration, then 47922F schedules
                    // the world event using the still-current duration.
                    clock.schedule(Event::World);
                    if clock.sync.is_some() {
                        // Replicas derive the same 5A from synchronized state.
                        clock
                            .queue
                            .entry(clock.tick + 2)
                            .or_default()
                            .push(Event::Interval(interval));
                    } else {
                        clock.interval = interval;
                    }
                    self.simulate_world_step(super::turn::InterturnMode::Turnless);
                }
            }
        }
        self.send_turnless_sample();
        true
    }

    fn timed_unit(&mut self, id: UnitId, event: Event) {
        let Some(unit) = self.unit_by_id(id) else {
            return;
        };
        if !self.is_human_controlled(unit.owner) || self.is_army_member(unit) {
            return;
        }
        self.refresh_timed_unit(id);
        if self
            .unit_by_id(id)
            .is_some_and(|u| u.automated && u.moves_left > 0)
        {
            super::agents::turn::run_automated_unit(self, id);
        } else if matches!(event, Event::Activity(_)) {
            self.continue_timed_order(id);
        }
        let Some(i) = self.unit_index_by_id(id) else {
            return;
        };
        let unit = &self.units[i];
        let clock = self.turnless.as_mut().unwrap();
        match event {
            Event::Activity(_) if !idle(unit) || self.goto_orders.has(id) => {
                clock.schedule(Event::Activity(id))
            }
            Event::Activity(_) => clock.schedule(Event::Unit(id)),
            Event::Unit(_) if unit.hp < unit.max_hit_points() => clock.schedule(Event::Unit(id)),
            _ => (),
        }
    }

    // 56C230 posts income independently of city growth and production.
    pub(super) fn turnless_income(&mut self, owner: usize) -> i32 {
        let mut science = 0;
        for city in &self.cities {
            if city.owner == owner {
                let income = self.city_forecast(city);
                science += income.science;
                self.players[owner].gold = (self.players[owner].gold + income.gold).max(0);
            }
        }
        self.conversions.cities_had_their_turn(owner);
        science
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Command, HUMAN, UnitKind};

    fn game() -> Simulation {
        Simulation::new(crate::test_support::seeded_map())
    }

    #[test]
    fn interval_takes_separate_maxima_and_truncates_before_tripling() {
        let mut g = game();
        g.cities.clear();
        g.units.clear();
        g.create_city(HUMAN, 10, 20);
        g.create_city(HUMAN, 16, 24);
        g.units.clear();
        for _ in 0..5 {
            g.spawn_unit(1, UnitKind::Warrior, 10, 20);
        }
        g.units[0].moves_left = 0;
        let id = g.spawn_unit(1, UnitKind::Warrior, 10, 20);
        g.units.iter_mut().find(|u| u.id == id).unwrap().state = UnitState::Fortified;
        assert_eq!(g.turnless_interval(TurnlessSpeed::Normal), 35);
        assert_eq!(g.turnless_interval(TurnlessSpeed::Slow), 70);
        assert_eq!(g.turnless_interval(TurnlessSpeed::Fast), 24);
    }

    #[test]
    fn pause_and_late_polls_never_burst_through_deadlines() {
        let mut g = game();
        assert!(g.start_turnless(TurnlessSpeed::Normal));
        assert!(!g.start_turnless(TurnlessSpeed::Slow));
        assert!(!g.apply(Command::EndTurn));
        let turn = g.turn;
        g.simulate_turn();
        assert_eq!(turn, g.turn);
        g.adjust_turnless_tick(600);
        assert!(!g.poll_turnless(499));
        g.pause_turnless(true);
        assert!(!g.poll_turnless(3000));
        g.pause_turnless(false);
        assert!(g.poll_turnless(1));
        g.adjust_turnless_tick(-800);
        assert!(!g.poll_turnless(49));
        assert!(g.poll_turnless(5000));
        assert_eq!(g.turnless.as_ref().unwrap().tick, 2);
        assert!(!g.poll_turnless(0));
        g.stop_turnless();
        assert!(!g.poll_turnless(500));
    }

    #[test]
    fn a_new_patrol_gets_its_own_deadline_after_the_world_tick() {
        let mut g = game();
        g.create_city(HUMAN, 10, 20);
        let turn = g.turn;
        g.start_turnless(TurnlessSpeed::Normal);
        let interval = g.turnless.as_ref().unwrap().interval;
        g.poll_turnless(50);
        let fighter = g.spawn_unit(HUMAN, UnitKind::Fighter, 10, 20);
        assert!(g.apply(Command::AirSuperiority(fighter)));
        for _ in 1..interval {
            g.poll_turnless(50);
        }
        assert_eq!(g.turn, turn + 1);
        assert_eq!(g.unit_by_id(fighter).unwrap().moves_left, 0);
        g.poll_turnless(50);
        assert!(g.can_set_air_superiority(g.unit_by_id(fighter).unwrap()));
        assert_eq!(g.turn, turn + 1);
    }

    #[test]
    fn active_order_refresh_is_scoped_to_the_due_unit() {
        let mut g = Simulation::flat_world(crate::sim::Terrain::Grassland);
        let a = g.spawn_unit(HUMAN, UnitKind::Warrior, 20, 20);
        let b = g.spawn_unit(HUMAN, UnitKind::Warrior, 20, 21);
        g.refresh_visibility();
        for id in [a, b] {
            let unit = g.unit_by_id(id).unwrap();
            let goal = g.east_by((unit.x, unit.y), 6);
            g.goto_orders.set(id, goal);
        }
        g.start_turnless(TurnlessSpeed::Normal);
        g.timed_unit(a, Event::Activity(a));
        let moved = g.unit_by_id(a).unwrap();
        assert_ne!((moved.x, moved.y), (20, 20));
        let waiting = g.unit_by_id(b).unwrap();
        assert_eq!((waiting.x, waiting.y), (20, 21));
    }

    #[test]
    fn exhaustion_adds_a_deadline_but_a_partial_move_does_not() {
        let mut g = game();
        let id = g.spawn_unit(HUMAN, UnitKind::Horseman, 10, 20);
        g.start_turnless(TurnlessSpeed::Normal);
        let count = |game: &Simulation| {
            game.turnless
                .as_ref()
                .unwrap()
                .queue
                .values()
                .flatten()
                .filter(|&&e| e == Event::Unit(id))
                .count()
        };
        let i = g.unit_index_by_id(id).unwrap();
        let before = g.units[i].clone();
        g.units[i].moves_left = 1;
        g.schedule_after_order(&before);
        assert_eq!(count(&g), 1);
        let before = g.units[i].clone();
        g.units[i].moves_left = 0;
        g.schedule_after_order(&before);
        assert_eq!(count(&g), 2);
    }

    #[test]
    fn city_timers_run_once_and_national_accounting_does_not_repeat_them() {
        let mut g = game();
        let city = g.create_city(HUMAN, 10, 20);
        let i = g.city_index_by_id(city).unwrap();
        g.cities[i].draft_turns = 8;
        g.start_turnless(TurnlessSpeed::Normal);
        let interval = g.turnless.as_ref().unwrap().interval;
        for _ in 0..interval {
            g.poll_turnless(50);
        }
        assert_eq!(g.city_by_id(city).unwrap().draft_turns, 7);
        let gold = g.players[HUMAN].gold;
        g.process_timed_city(HUMAN, city);
        assert_eq!(g.players[HUMAN].gold, gold);
        assert_eq!(g.city_by_id(city).unwrap().draft_turns, 6);
    }
}
