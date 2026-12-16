//! Escorts for computer nations' Settlers, and what a Settler does in danger,
//! as Conquests has them (`0x450d10`, `0x450980`, `0x461ce3`, `0x468120`).

use super::guards::{GuardState, GuardTarget};
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{BARBARIANS, Simulation, Unit, UnitId, UnitState};

/// A unit takes a Settler it can reach in this many turns (`0x6a1a3c`).
const ESCORT_TURNS: i32 = 4;

/// When a unit asks whether a Settler needs it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EscortCall {
    /// Before its other work.
    First,
    /// After reinforcing and counterattacks.
    Peace,
    /// With nothing left to do.
    Last,
}

impl Simulation {
    pub(super) fn escorted_settler(&self, guard: UnitId) -> Option<&Unit> {
        match self.ai.memory.guard_targets.get(&guard) {
            Some(&GuardTarget::Unit(charge)) => self
                .unit_by_id(charge)
                .filter(|unit| unit.kind.stats().can_found),
            _ => None,
        }
    }

    pub(super) fn escorts_a_settler(&self, guard: UnitId) -> bool {
        self.escorted_settler(guard).is_some()
    }

    fn escort_of(&self, settler: UnitId) -> Option<&Unit> {
        match self.ai_guard_state(settler) {
            GuardState::Assigned(guard) => self.unit_by_id(guard),
            _ => None,
        }
    }

    /// Units of a role on the tile with no charge, leaving out `but`.
    fn free_units_at(&self, unit: &Unit, role: Role, but: Option<UnitId>) -> i32 {
        self.units
            .iter()
            .filter(|other| {
                other.owner == unit.owner
                    && (other.x, other.y) == (unit.x, unit.y)
                    && Some(other.id) != but
                    && other.transport.is_none()
                    && other.kind.has_ai_strategy(role)
                    && !self.escorts_a_unit(other.id)
            })
            .count() as i32
    }

    /// What an attacker counts before it leaves a city (`0x4529c9`).
    fn garrison_weight(&self, unit: &Unit, but: Option<UnitId>) -> i32 {
        2 * self.free_units_at(unit, Role::Defense, but)
            + self.free_units_at(unit, Role::Army, but)
            + self.free_units_at(unit, Role::Offense, but)
    }

    /// Whether the unit goes to a Settler at this point of its turn. A
    /// defender in a city answers when the garrison is chosen instead.
    pub(super) fn answers_settlers(&self, unit: &Unit, call: EscortCall) -> bool {
        let in_city = self.city_at(unit.x, unit.y).is_some();
        if unit.kind.has_ai_strategy(Role::Defense) {
            return call == EscortCall::First && !in_city;
        }
        if !unit.kind.has_ai_strategy(Role::Offense)
            || in_city && self.garrison_weight(unit, None) <= 2
        {
            return false;
        }
        match call {
            EscortCall::First => {
                let land = self.landmass(unit.x, unit.y);
                self.cities_owned_by(unit.owner)
                    .all(|city| self.landmass(city.x, city.y) != land)
            }
            EscortCall::Peace => (0..self.players.len()).all(|other| {
                other == BARBARIANS
                    || other == unit.owner
                    || !self.player_alive(other)
                    || !self.diplomatic_at_war(unit.owner, other)
            }),
            EscortCall::Last => true,
        }
    }

    /// Makes the unit the escort of a Settler that needs one: one on its own
    /// tile, or the nearest in turns. One Settler has one escort, and only a
    /// nearer unit takes its place.
    pub(super) fn take_settler(&mut self, guard: &Unit) -> bool {
        let rule = guard.kind.conquests_rule();
        if guard.owner == BARBARIANS
            || guard.hp < guard.max_hit_points()
            || rule.defense <= 0
            || guard.kind.hides_nationality()
            || guard.kind.stats().can_found
            || guard.transport.is_some()
            || self.landmass(guard.x, guard.y).is_none()
        {
            return false;
        }
        let here = (guard.x, guard.y);
        let settlers: Vec<(UnitId, (i32, i32))> = self
            .units
            .iter()
            .filter(|unit| {
                unit.owner == guard.owner
                    && unit.kind.stats().can_found
                    && self.escort_of(unit.id).is_none_or(|escort| {
                        escort.id != guard.id && (escort.x, escort.y) != (unit.x, unit.y)
                    })
            })
            .map(|unit| (unit.id, (unit.x, unit.y)))
            .collect();
        if settlers.is_empty() {
            return false;
        }
        let beside = settlers
            .iter()
            .filter(|(_, at)| *at == here)
            .map(|&(id, _)| id)
            .min();
        let chosen = beside.or_else(|| {
            let full = self.unit_move_rate(guard).max(1);
            let left = guard.moves_left.clamp(0, full);
            let sites = self.guard_reachable_sites(guard, left + (ESCORT_TURNS - 1) * full);
            settlers
                .iter()
                .filter_map(|&(id, at)| {
                    let &(cost, _, _) = sites.iter().find(|&&(_, x, y)| (x, y) == at)?;
                    Some(((cost + full - left - 1) / full + 1, id))
                })
                .min()
                .map(|(_, id)| id)
        });
        let Some(settler) = chosen else {
            return false;
        };
        let nearer = match (self.escort_of(settler), self.unit_by_id(settler)) {
            (Some(escort), Some(unit)) => {
                self.civ3_distance(here.0, here.1, unit.x, unit.y)
                    < self.civ3_distance(escort.x, escort.y, unit.x, unit.y)
            }
            _ => true,
        };
        if !nearer || !self.assign_ai_guard(guard.id, GuardTarget::Unit(settler)) {
            return false;
        }
        self.ai.memory.ground_targets.remove(&guard.id);
        self.cancel_goto_order(guard.id);
        true
    }

    /// Moves an escort to its Settler, or leaves it where a city has no other
    /// defender. False if it is free for other work.
    pub(in crate::sim) fn follow_settler(&mut self, guard: UnitId) -> bool {
        let (Some(unit), Some(settler)) = (
            self.unit_by_id(guard).cloned(),
            self.escorted_settler(guard).cloned(),
        ) else {
            return false;
        };
        let ship = settler.transport;
        if unit.transport.is_some() && unit.transport == ship {
            return true;
        }
        if self.city_at(unit.x, unit.y).is_some() {
            let needed = if unit.kind.has_ai_strategy(Role::Offense) {
                self.garrison_weight(&unit, Some(guard)) <= 1
            } else {
                unit.kind.has_ai_strategy(Role::Defense)
                    && self.free_units_at(&unit, Role::Defense, Some(guard)) == 0
            };
            if needed {
                self.clear_ai_charge(guard);
                self.fortify_unit(guard);
                return true;
            }
        }
        let at = (settler.x, settler.y);
        if let Some(ship) = ship
            && (self.board_specific_ship(guard, ship) || self.embark_adjacent_ship(guard, ship))
        {
            return true;
        }
        if (unit.x, unit.y) != at {
            let path = self.path_for_unit(&unit, at.0, at.1);
            if path.is_empty() {
                self.clear_ai_charge(guard);
                return false;
            }
            self.set_unit_state(guard, UnitState::Idle);
            self.follow_grid_path(guard, path);
        }
        if self
            .unit_by_id(guard)
            .is_some_and(|unit| (unit.x, unit.y) == at && unit.transport.is_none())
        {
            self.fortify_unit(guard);
        }
        true
    }

    /// Brings a Settler's escort along, before the Settler moves and after.
    pub(in crate::sim) fn call_escort(&mut self, settler: UnitId) {
        if let Some(escort) = self
            .escort_of(settler)
            .filter(|unit| unit.moves_left > 0)
            .map(|unit| unit.id)
        {
            self.follow_settler(escort);
        }
    }

    pub(in crate::sim) fn escort_beside(&self, settler: &Unit) -> Option<&Unit> {
        self.escort_of(settler.id)
            .filter(|unit| (unit.x, unit.y) == (settler.x, settler.y))
    }

    /// A damaged escort that would recover where it stands.
    pub(in crate::sim) fn escort_is_recovering(&self, escort: &Unit) -> bool {
        escort.hp < escort.max_hit_points()
            && self.stationary_unit_hp_recovery_at(escort, escort.x, escort.y) > 0
    }
}

#[cfg(test)]
mod tests;
