//! Local reserve and campaign history. A command covers a group of adjoining
//! cities. It remembers incursions briefly even if the enemy leaves sight.
//! Only our cities, visible hostile units and our own expeditions contribute.

use super::{Target, can_assault, capability::travel};
use crate::sonata::{
    Actor,
    constants::{HOLD_DISTANCE, PRESSURE_RADIUS},
    defense,
    geometry::Grid,
    memory::{Goal, Memory, Role, Status},
};
use civcraft_sim::agent_api::{OwnUnit, Pact, SeatView, UnitId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

type Tile = (i32, i32);
const REGIONS: usize = 4;
const RADIUS: i32 = PRESSURE_RADIUS + 1;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Incursion {
    home: Tile,
    heat: u8,
    coastal: bool,
    active: bool,
    strength: u8,
    reserve: Option<UnitId>,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Reversal {
    target: Tile,
    left: u8,
    overseas: bool,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Fronts {
    areas: [Incursion; REGIONS],
    reversals: [Reversal; 3],
    naval_loss: u8,
}

impl Fronts {
    fn tick(&mut self, lost_ship: bool) {
        self.naval_loss = if lost_ship {
            16
        } else {
            self.naval_loss.saturating_sub(1)
        };
        for a in &mut self.areas {
            a.heat = a.heat.saturating_sub(1);
            a.active = false;
            a.reserve = None;
            a.strength = 0;
            if a.heat == 0 {
                *a = Incursion::default();
            }
        }
        for r in &mut self.reversals {
            r.left = r.left.saturating_sub(1);
            if r.left == 0 {
                *r = Reversal::default();
            }
        }
    }

    fn alert(&mut self, map: Grid, home: Tile, coastal: bool, strength: u8) {
        let close = self
            .areas
            .iter()
            .position(|a| a.heat > 0 && map.distance(home, a.home) <= RADIUS);
        let index = close.or_else(|| {
            self.areas
                .iter()
                .enumerate()
                .min_by_key(|(_, a)| (a.active, a.strength, a.heat))
                .and_then(|(i, a)| (!a.active || a.strength < strength).then_some(i))
        });
        let Some(index) = index else {
            return;
        };
        let a = &mut self.areas[index];
        if close.is_none() {
            *a = Incursion {
                home,
                ..Incursion::default()
            };
        }
        if !a.active {
            a.home = home;
            a.heat = a.heat.saturating_add(3).min(9);
            a.active = true;
            a.coastal = coastal;
        }
        a.strength = a.strength.saturating_add(strength);
        a.coastal |= coastal;
    }

    pub(super) fn failed(&mut self, target: Tile, overseas: bool) {
        self.reversals.rotate_right(1);
        self.reversals[0] = Reversal {
            target,
            overseas,
            left: 30,
        };
    }

    fn penalty(&self, map: Grid, tile: Tile, overseas: bool) -> f64 {
        let losses = self
            .reversals
            .iter()
            .filter(|r| {
                r.left > 0 && r.overseas == overseas && map.distance(tile, r.target) <= RADIUS
            })
            .count();
        1. / (1. + 0.5 * losses as f64)
    }

    /// Prioritize relief on our own frontier, especially with several wars,
    /// and favor a different approach after a failed expedition.
    pub(super) fn priority(&self, map: Grid, target: &Target, recovering: bool) -> f64 {
        let at = (target.city.x, target.city.y);
        let sea = target.sea.is_some();
        let local = self
            .areas
            .iter()
            .any(|a| a.active && map.distance(a.home, at) <= HOLD_DISTANCE);
        let proximity = if local {
            1.35
        } else if recovering || self.threatened_fronts() >= 2 {
            0.65
        } else {
            1.
        };
        proximity * self.penalty(map, at, sea)
    }

    pub(in crate::sonata) fn alerted(&self, home: Tile) -> bool {
        self.areas.iter().any(|a| a.home == home && a.heat >= 4)
    }

    pub(in crate::sonata) fn post(&self, unit: UnitId) -> Option<Tile> {
        self.areas
            .iter()
            .find(|a| a.reserve == Some(unit))
            .map(|a| a.home)
    }

    fn assign(&mut self, mut choose: impl FnMut(Tile, &[UnitId]) -> Option<UnitId>) {
        self.areas
            .sort_by_key(|a| std::cmp::Reverse((a.active, a.strength, a.heat)));
        let mut used = Vec::with_capacity(REGIONS);
        for a in &mut self.areas {
            if a.active && (a.strength >= 3 || a.heat >= 4) {
                a.reserve = choose(a.home, &used);
                if let Some(id) = a.reserve {
                    used.push(id);
                }
            }
        }
    }

    pub(crate) fn coastal_pressure(&self) -> bool {
        self.areas.iter().any(|a| a.coastal && a.heat >= 4)
    }

    pub(crate) fn setbacks(&self) -> u8 {
        self.reversals.iter().filter(|r| r.left > 0).count() as u8
    }

    pub(crate) fn lost_at_sea(&self) -> bool {
        self.naval_loss > 0
    }

    pub(crate) fn threatened_fronts(&self) -> u8 {
        self.areas
            .iter()
            .filter(|a| a.active && (a.strength >= 2 || a.heat >= 4))
            .count() as u8
    }
}

/// Observe before strategy review. Fleet lists still include any ships
/// missing this turn. A missing ship is evidence of loss, not its cause.
pub(crate) fn observe_fronts(view: &SeatView<'_>, memory: &mut Memory) {
    if !memory.director.enabled {
        return;
    }
    let lost_ship = !memory.naval.voyages.is_empty() && {
        let units = view.units();
        memory
            .naval
            .voyages
            .iter()
            .flat_map(|v| &v.ships)
            .any(|id| !units.iter().any(|u| *id == u.id))
    };
    let fronts = &mut memory.director.fronts;
    fronts.tick(lost_ship);
    let relations = view.relations();
    if !relations.iter().any(|r| r.pact == Pact::War) {
        fronts.areas.fill(Incursion::default());
        return;
    }
    let cities = view.cities();
    for a in &mut fronts.areas {
        if a.heat > 0 && !cities.iter().any(|c| (c.x, c.y) == a.home) {
            *a = Incursion::default();
        }
    }
    let map = Grid::new(view);
    for u in view.seen_units() {
        if !relations
            .iter()
            .any(|r| r.rival == u.owner && r.pact == Pact::War)
            || u.kind.is_fixed_wing_aircraft()
            || !(u.kind.is_military() || u.kind.can_bombard() || u.kind.transport_capacity() > 0)
        {
            continue;
        }
        let at = (u.x, u.y);
        let Some(home) = cities
            .iter()
            .map(|c| (c.x, c.y))
            .filter(|&p| map.distance(at, p) <= RADIUS)
            .min_by_key(|&p| map.distance(at, p))
        else {
            continue;
        };
        let coastal = u.kind.is_naval()
            || map
                .ring(home, 1)
                .into_iter()
                .any(|(x, y)| view.tile(x, y).is_some_and(|t| t.terrain.is_water()));
        let weight = if map.distance(at, home) <= 2 { 2 } else { 1 };
        fronts.alert(map, home, coastal, weight);
    }
}

/// Staff at most one mobile reserve per region after ordinary garrisons,
/// urgent relief and home guards have first claim. Never redirect a garrison
/// or a soldier another campaign, convoy or recovering unit needs.
pub(super) fn post_reserves(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    if !memory.director.enabled || memory.director.fronts.threatened_fronts() == 0 {
        return;
    }
    let view = actor.view();
    if !crate::sonata::strategy::at_war(&view) {
        return;
    }
    let map = Grid::new(&view);
    let units = view.units();
    let cities = view.cities();
    let free = super::targeting::free_force(map, memory, &units, false);
    // A replacement en route is not yet a body on the donor's tile.
    let mut protected = BTreeSet::new();
    for c in &cities {
        let here = (c.x, c.y);
        if memory.director.fronts.alerted(here)
            || !units.iter().any(|u| {
                (u.x, u.y) == here
                    && defense::city_defender(u.kind)
                    && memory.assignment(u.id).is_some_and(|a| {
                        a.role == Role::Garrison
                            && a.status != Status::Healing
                            && a.plan
                                .and_then(|id| memory.plan(id))
                                .is_some_and(|p| p.goal == Goal::City(c.id))
                    })
                    && view.transport_of(u.id).is_none()
            })
        {
            protected.insert(here);
        }
    }
    memory.director.fronts.assign(|home, used| {
        let mut candidates: Vec<&OwnUnit> = free
            .iter()
            .copied()
            .filter(|u| {
                !used.contains(&u.id)
                    && ((u.x, u.y) == home || !protected.contains(&(u.x, u.y)))
                    && defense::city_defender(u.kind)
                    && (u.kind.stats().moves > 1 || can_assault(u.kind, true))
                    && u.hp >= u.kind.stats().hp
                    && map.distance((u.x, u.y), home) <= HOLD_DISTANCE
                    && view.transport_of(u.id).is_none()
            })
            .collect();
        candidates.sort_by_key(|u| {
            (
                travel(map.distance((u.x, u.y), home), u.kind),
                std::cmp::Reverse(u.kind.stats().defense),
                std::cmp::Reverse(u.kind.stats().attack),
                u.id,
            )
        });
        candidates.into_iter().take(3).find_map(|u| {
            let on_time = (u.x, u.y) == home
                || view
                    .travel_turns(u.id, home.0, home.1)
                    .is_some_and(|t| t <= 3);
            on_time.then_some(u.id)
        })
    });
    let fronts = &memory.director.fronts;
    let held = fronts.areas.iter().filter(|a| a.reserve.is_some()).count();
    actor.turn.trace(
        "regional_command",
        &format!(
            "fronts={} reserves={held} coast={} setbacks={} ship_loss={}",
            fronts.threatened_fronts(),
            fronts.coastal_pressure(),
            fronts.setbacks(),
            fronts.lost_at_sea()
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_distant_contact_neither_signals_a_crisis_nor_ties_up_a_reserve() {
        let mut fronts = Fronts::default();
        fronts.alert(Grid::default(), (4, 6), false, 1);
        assert_eq!(fronts.threatened_fronts(), 0);
        fronts.assign(|_, _| panic!("unconfirmed threat"));
        fronts.tick(false);
        fronts.alert(Grid::default(), (4, 6), false, 1);
        assert_eq!(fronts.threatened_fronts(), 1);
        fronts.assign(|_, _| Some(UnitId::new(9)));
        assert_eq!(fronts.post(UnitId::new(9)), Some((4, 6)));
        fronts.tick(false);
        assert!(fronts.post(UnitId::new(9)).is_none());
        assert!(fronts.alerted((4, 6)));
    }

    #[test]
    fn two_separate_fronts_get_independent_reserves_and_quiet_fronts_decay() {
        let mut fronts = Fronts::default();
        let map = Grid::wrapping(80, 60);
        fronts.alert(map, (0, 6), true, 2);
        fronts.alert(map, (78, 6), true, 3);
        // Multiple ships on one turn are one incident, including at the seam.
        assert_eq!(fronts.threatened_fronts(), 1);
        assert!(!fronts.coastal_pressure());
        fronts.tick(false);
        fronts.alert(map, (0, 6), true, 2);
        fronts.alert(map, (40, 6), false, 4);
        assert!(fronts.coastal_pressure());
        assert_eq!(fronts.threatened_fronts(), 2);
        let mut assigned = Vec::new();
        fronts.assign(|tile, used| {
            let next = UnitId::new(used.len() as u32 + 1);
            assigned.push((next, tile));
            Some(next)
        });
        assert_eq!(assigned.len(), 2);
        assert_ne!(assigned[0].0, assigned[1].0);
        assert_ne!(assigned[0].1, assigned[1].1);
        for _ in 0..10 {
            fronts.tick(false);
        }
        assert_eq!(fronts, Fronts::default());
    }

    #[test]
    fn fleet_losses_and_a_failed_beachhead_do_not_bar_inland_recovery_forever() {
        let mut fronts = Fronts::default();
        let map = Grid::wrapping(80, 60);
        fronts.tick(true);
        fronts.failed((0, 4), true);
        assert!(fronts.lost_at_sea());
        assert!(fronts.penalty(map, (78, 4), true) < 1.0);
        assert_eq!(fronts.penalty(map, (78, 4), false), 1.);
        assert_eq!(fronts.penalty(map, (50, 4), true), 1.);
        for _ in 0..36 {
            fronts.tick(false);
        }
        assert_eq!(fronts.setbacks(), 0);
        assert!(!fronts.lost_at_sea());
        assert_eq!(fronts.penalty(map, (78, 4), true), 1.);
    }
}
