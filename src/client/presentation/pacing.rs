//! How long each thing that happens takes on screen. Lengths are for the
//! player to follow, so they replace the source clips' own.

use super::{HUMAN, PresentationEventView};
use std::collections::VecDeque;

/// A step of one of our units, per tile.
const OWN_MOVE: f64 = 0.15;
/// A step of anybody else's unit, per tile.
const FOREIGN_MOVE: f64 = 0.25;
/// All the steps of one turn speed up together to fit in about this long.
const MOVES_MAX: f64 = 6.0;
/// Bringing the view to where something happens.
pub(in crate::client) const PAN: f64 = 0.4;
const BATTLE_ROUND: f64 = 0.5;
const BATTLE_RESULT: f64 = 0.6;
/// A whole battle, with the pan to it, its result and any explosion.
const BATTLE_MAX: f64 = 4.0;
/// Reading one notice said over the map.
const CAPTION: f64 = 1.5;
/// The quiet before each popup.
pub(in crate::client) const POPUP_GAP: f64 = 0.3;
/// A longer frame than this (a stall) does not run the clock on.
const LONGEST_FRAME: f64 = 0.1;

/// The clock events play by. It stands still while a screen covers the map,
/// and a stalled frame cannot skip over what it should have shown.
#[derive(Default)]
pub(in crate::client) struct StageClock {
    last: Option<f64>,
    time: f64,
}

impl StageClock {
    pub(in crate::client) fn tick(&mut self, now: f64, paused: bool) -> f64 {
        let gap = self.last.replace(now).map_or(0.0, |last| now - last);
        if !paused {
            self.time += gap.clamp(0.0, LONGEST_FRAME);
        }
        self.time
    }

    pub(in crate::client) fn time(&self) -> f64 {
        self.time
    }
}

/// Where the view should be for `event`, if it has a place to look at.
pub(in crate::client) fn place(event: &PresentationEventView) -> Option<(i32, i32)> {
    match event {
        PresentationEventView::Move { to, .. } => Some(*to),
        PresentationEventView::Combat(combat) => Some((combat.defender.x, combat.defender.y)),
        PresentationEventView::Shot(shot) => Some(shot.target),
        PresentationEventView::AirMission(mission) => Some(mission.to),
        PresentationEventView::Eruption { x, y, .. }
        | PresentationEventView::Caption { x, y, .. } => Some((*x, *y)),
        PresentationEventView::Capture { unit, .. }
        | PresentationEventView::FoundCity { unit, .. } => Some((unit.x, unit.y)),
        PresentationEventView::Celebration { .. }
        | PresentationEventView::WorkStarted { .. }
        | PresentationEventView::Fortify { .. }
        | PresentationEventView::EnterHut { .. } => None,
    }
}

/// How long the view takes to reach `event`: less for a hurried step.
pub(in crate::client) fn pan_seconds(event: &PresentationEventView) -> f64 {
    match event {
        PresentationEventView::Move { duration, .. } => PAN.min(duration * 1.6),
        _ => PAN,
    }
}

/// Gives each event its time on screen. `said` tells whether a caption's
/// notice is said over the map; the others take no time.
pub(in crate::client) fn pace(
    events: &mut VecDeque<PresentationEventView>,
    said: impl Fn(u64) -> bool,
) {
    for event in events.iter_mut() {
        match event {
            PresentationEventView::Move { unit, duration, .. } => {
                *duration = if unit.owner == HUMAN {
                    OWN_MOVE
                } else {
                    FOREIGN_MOVE
                };
            }
            PresentationEventView::Caption {
                notice, duration, ..
            } => *duration = if said(*notice) { CAPTION } else { 0.0 },
            PresentationEventView::Shot(shot) => {
                shot.attack_duration = BATTLE_ROUND;
                shot.duration = shot.attack_duration + shot.impact_duration;
            }
            _ => {}
        }
    }
    hurry_moves(events);
    pace_battles(events);
}

/// Puts what is said over the map ahead of what happens on it.
pub(in crate::client) fn messages_first(events: &mut VecDeque<PresentationEventView>) {
    let (said, rest): (VecDeque<_>, VecDeque<_>) = std::mem::take(events)
        .into_iter()
        .partition(|event| matches!(event, PresentationEventView::Caption { .. }));
    *events = said;
    events.extend(rest);
}

/// Shortens every step alike when a turn's moves, with the view's way to
/// them, would take too long.
fn hurry_moves(events: &mut VecDeque<PresentationEventView>) {
    let mut total = 0.0;
    let mut last: Option<(i32, i32)> = None;
    for event in events.iter() {
        let at = place(event);
        if let (PresentationEventView::Move { duration, .. }, Some((x, y))) = (event, at) {
            total += duration;
            let far = last.is_none_or(|(lx, ly)| (x - lx).abs() > 5 || (y - ly).abs() > 10);
            if far {
                total += pan_seconds(event);
            }
        }
        last = at.or(last);
    }
    if total <= MOVES_MAX {
        return;
    }
    for event in events.iter_mut() {
        if let PresentationEventView::Move { duration, .. } = event {
            *duration *= MOVES_MAX / total;
        }
    }
}

/// An Army fights one battle as several events, one for each member; together
/// they keep to one battle's time.
fn pace_battles(events: &mut VecDeque<PresentationEventView>) {
    let mut start = 0;
    while start < events.len() {
        let mut end = start;
        let mut rounds = 0;
        let mut rest = PAN;
        while let Some(PresentationEventView::Combat(combat)) = events.get(end) {
            rounds += combat.round_durations.len();
            rest += combat.impact_duration + result_seconds(combat);
            end += 1;
            if combat.battle_ended {
                break;
            }
        }
        let room = (BATTLE_MAX - rest).max(BATTLE_ROUND);
        let round = BATTLE_ROUND.min(room / rounds.max(1) as f64);
        for event in events.range_mut(start..end) {
            if let PresentationEventView::Combat(combat) = event {
                combat.round_durations.fill(round);
                combat.result_duration = result_seconds(combat);
                combat.duration = combat.round_durations.iter().sum::<f64>()
                    + combat.result_duration
                    + super::combat_impact_duration(combat);
            }
        }
        start = end.max(start + 1);
    }
}

/// The time for a death and the winner's cheer; a battle nobody lost has none.
fn result_seconds(combat: &crate::sim::CombatPresentationView) -> f64 {
    match combat.hp.last() {
        Some(&(attacker, defender)) if attacker <= 0 || defender <= 0 => BATTLE_RESULT,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Simulation, UnitId, VisualEvent};

    fn moves(owner: usize, count: i32, apart: i32) -> VecDeque<PresentationEventView> {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(false);
        let mut unit = sim.rendered_unit_override_view(sim.unit(id).unwrap());
        unit.owner = owner;
        (0..count)
            .map(|step| PresentationEventView::Move {
                unit: unit.clone(),
                from: (step * apart, 24),
                to: (step * apart + 1, 24),
                duration: 0.03,
            })
            .collect()
    }

    fn battle(hp: Vec<(i32, i32)>, battle_ended: bool) -> PresentationEventView {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(true);
        let attacker = sim.unit(id).unwrap().clone();
        let defender = sim
            .units()
            .iter()
            .find(|unit| unit.id != UnitId::VIRTUAL && unit.owner != HUMAN)
            .unwrap()
            .clone();
        sim.presentation_event_view_for_test(VisualEvent::Combat(Box::new(
            civcraft_sim::review::CombatVisual {
                attacker,
                defender,
                hp,
                city: None,
                trajectory: None,
                battle_ended,
            },
        )))
    }

    fn total(events: &VecDeque<PresentationEventView>) -> f64 {
        events.iter().map(PresentationEventView::duration).sum()
    }

    #[test]
    fn our_steps_are_quicker_than_everyone_elses() {
        let mut ours = moves(HUMAN, 1, 1);
        let mut theirs = moves(1, 1, 1);
        pace(&mut ours, |_| true);
        pace(&mut theirs, |_| true);
        assert_eq!((total(&ours), total(&theirs)), (OWN_MOVE, FOREIGN_MOVE));
    }

    #[test]
    fn a_busy_turns_steps_speed_up_to_fit_their_time() {
        for apart in [1, 20] {
            let mut events = moves(1, 200, apart);
            pace(&mut events, |_| true);
            let pans: f64 = if apart == 1 {
                pan_seconds(&events[0])
            } else {
                events.iter().map(pan_seconds).sum()
            };
            let seconds = total(&events) + pans;
            assert!((seconds - MOVES_MAX).abs() < 0.01, "{seconds}");
        }
    }

    #[test]
    fn a_short_battle_keeps_its_rounds_and_a_long_one_fits_the_limit() {
        let mut short = VecDeque::from([battle(vec![(2, 1), (1, 1), (1, 0)], true)]);
        pace(&mut short, |_| true);
        assert!((total(&short) - (2.0 * BATTLE_ROUND + BATTLE_RESULT)).abs() < 1e-9);

        let hp = (0..=12).map(|lost| (12, 12 - lost)).collect();
        let mut long = VecDeque::from([battle(hp, true)]);
        pace(&mut long, |_| true);
        assert!((total(&long) + PAN - BATTLE_MAX).abs() < 1e-9);
    }

    #[test]
    fn an_armys_members_share_one_battles_time_and_the_next_battle_has_its_own() {
        let member = |ended| battle((0..=5).map(|lost| (5 - lost, 9)).collect(), ended);
        let mut events = VecDeque::from([
            member(false),
            member(false),
            member(true),
            battle(vec![(1, 1), (1, 0)], true),
        ]);
        pace(&mut events, |_| true);
        let army: f64 = events.range(..3).map(PresentationEventView::duration).sum();
        assert!((army + PAN - BATTLE_MAX).abs() < 1e-9, "{army}");
        assert!((events[3].duration() - BATTLE_ROUND - BATTLE_RESULT).abs() < 1e-9);
    }

    #[test]
    fn only_a_notice_said_over_the_map_takes_time() {
        let caption = |notice| PresentationEventView::Caption {
            x: 1,
            y: 1,
            notice,
            duration: 0.0,
        };
        let mut events = VecDeque::from([caption(1), caption(2)]);
        pace(&mut events, |notice| notice == 1);
        assert_eq!(events[0].duration(), CAPTION);
        assert_eq!(events[1].duration(), 0.0);
    }

    #[test]
    fn messages_come_before_the_moves_in_their_own_order() {
        let caption = |notice| PresentationEventView::Caption {
            x: 1,
            y: 1,
            notice,
            duration: 0.0,
        };
        let mut events = moves(1, 2, 1);
        events.insert(1, caption(7));
        events.push_back(caption(8));
        messages_first(&mut events);
        let order: Vec<_> = events
            .iter()
            .map(|event| match event {
                PresentationEventView::Caption { notice, .. } => format!("said {notice}"),
                event => format!("step to {}", place(event).unwrap().0),
            })
            .collect();
        assert_eq!(order, ["said 7", "said 8", "step to 1", "step to 2"]);
    }

    #[test]
    fn the_clock_stands_still_when_paused_and_a_stall_counts_as_one_frame() {
        let mut clock = StageClock::default();
        assert_eq!(clock.tick(50.0, false), 0.0);
        assert!((clock.tick(50.05, false) - 0.05).abs() < 1e-9);
        assert!((clock.tick(60.0, true) - 0.05).abs() < 1e-9);
        assert!((clock.tick(70.0, false) - 0.15).abs() < 1e-9);
    }
}
