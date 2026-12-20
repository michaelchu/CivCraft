//! Escorts for computer nations' Leaders, Armies, Settlers, artillery, attackers and ships, as
//! Conquests has them (`0x450d10`, `0x5c15f0`, `0x450980`, `0x469570`).

use super::guards::GuardTarget;
use crate::sim::settler_danger::{Barbarians, DANGER};
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{
    BARBARIANS, PillageTarget, Simulation, Unit, UnitId, UnitKind, UnitState, WorkKind,
};

/// A unit takes a charge it can reach in this many turns (`0x6a1a3c`).
const ESCORT_TURNS: i32 = 4;

/// Units that others escort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum Charge {
    Leader,
    Army,
    Settler,
    Artillery,
    Attacker,
    Transport,
    Carrier,
}

impl Charge {
    /// What a defender in a city asks for before it counts as garrison.
    pub(super) const BEFORE_GARRISON: &'static [Charge] =
        &[Charge::Leader, Charge::Army, Charge::Settler];
}

/// Which ships a warship looks for, in order: only loaded ones, only those
/// not at rest in a city, only those no faster than itself.
const SHIP_ROUNDS: [(bool, bool, bool); 4] = [
    (true, true, true),
    (false, true, true),
    (false, false, true),
    (false, false, false),
];

/// BIQ PRTO `requiresEscort`: a computer's never sails alone.
fn requires_escort(kind: UnitKind) -> bool {
    matches!(kind, UnitKind::Transport | UnitKind::Carrier)
}

/// When in its turn a unit asks whether a charge needs it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EscortCall {
    /// Before its other work.
    First,
    /// Before it looks for anything to attack.
    Second,
    /// With nothing left to do.
    Last,
}

impl Simulation {
    pub(in crate::sim) fn charge_of(&self, unit: &Unit) -> Option<Charge> {
        if unit.kind.stats().can_found {
            return Some(Charge::Settler);
        }
        if unit.kind.is_naval() {
            return match self.ship_role(unit) {
                Some(Role::NavalTransport) => Some(Charge::Transport),
                Some(Role::NavalCarrier) => Some(Charge::Carrier),
                _ => None,
            };
        }
        [
            (Role::Leader, Charge::Leader),
            (Role::Army, Charge::Army),
            (Role::Artillery, Charge::Artillery),
            (Role::Offense, Charge::Attacker),
        ]
        .into_iter()
        .find_map(|(role, charge)| unit.kind.has_ai_strategy(role).then_some(charge))
    }

    /// The unit this one escorts, if that is one of [`Charge`].
    pub(super) fn escorted_charge(&self, guard: UnitId) -> Option<&Unit> {
        match self.ai.memory.guard_targets.get(&guard) {
            Some(&GuardTarget::Unit(charge)) => self
                .unit_by_id(charge)
                .filter(|unit| self.charge_of(unit).is_some()),
            _ => None,
        }
    }

    pub(super) fn escorts_a_charge(&self, guard: UnitId) -> bool {
        self.escorted_charge(guard).is_some()
    }

    /// The production check at 0x5c1800 needs only an assigned ID.
    /// The escort need not have reached the ship.
    pub(super) fn has_assigned_escort(&self, charge: UnitId) -> bool {
        self.ai
            .memory
            .guard_targets
            .values()
            .any(|target| *target == GuardTarget::Unit(charge))
    }

    fn escorts_of(&self, charge: UnitId) -> impl Iterator<Item = &Unit> {
        self.ai
            .memory
            .guard_targets
            .iter()
            .filter(move |(_, target)| **target == GuardTarget::Unit(charge))
            .filter_map(|(&guard, _)| self.unit_by_id(guard))
    }

    pub(in crate::sim) fn escorts_beside(&self, charge: &Unit) -> impl Iterator<Item = &Unit> {
        let at = (charge.x, charge.y);
        self.escorts_of(charge.id)
            .filter(move |unit| (unit.x, unit.y) == at)
    }

    /// How many escorts a unit is worth: one for every 40 shields it and its
    /// cargo are, up to three (`0x44c930`).
    pub(super) fn escorts_needed(&self, charge: &Unit) -> i32 {
        let cost = charge.kind.conquests_rule().cost
            + 25 * self.cargo_count(charge.id) as i32
            + 8 * self.unit_transport_capacity(charge) as i32;
        (cost / 40).clamp(1, 3)
    }

    /// How hard a unit is to kill where it stands (`0x4a7e80`).
    pub(super) fn standing_defense(&self, unit: &Unit) -> i32 {
        let bonus = match unit.state {
            UnitState::Fortified => 25,
            _ => 0,
        };
        self.unit_defense_strength(unit) * (100 + bonus) / 100 * unit.hp
    }

    /// Units of a role on the tile with no charge, leaving out `but`.
    pub(super) fn free_units_at(
        &self,
        at: (i32, i32),
        owner: usize,
        role: Role,
        but: Option<UnitId>,
    ) -> i32 {
        self.units
            .iter()
            .filter(|other| {
                other.owner == owner
                    && (other.x, other.y) == at
                    && Some(other.id) != but
                    && other.transport.is_none()
                    && other.kind.has_ai_strategy(role)
                    && !self.escorts_a_unit(other.id)
            })
            .count() as i32
    }

    /// What an attacker counts before it leaves a city (`0x4529c9`).
    pub(super) fn garrison_weight(&self, unit: &Unit, but: Option<UnitId>) -> i32 {
        let free = |role| self.free_units_at((unit.x, unit.y), unit.owner, role, but);
        2 * free(Role::Defense) + free(Role::Army) + free(Role::Offense)
    }

    /// The charges a unit looks for at this point of its turn, in order. A
    /// defender in a city answers when the garrison is chosen instead, and
    /// only defenders go to Armies, artillery and attackers.
    pub(super) fn charges_sought(&self, unit: &Unit, call: EscortCall) -> Vec<Charge> {
        let in_city = self.city_at(unit.x, unit.y).is_some();
        if unit.kind.has_ai_strategy(Role::Defense) {
            return match call {
                EscortCall::First if !in_city => Charge::BEFORE_GARRISON.to_vec(),
                EscortCall::Second => vec![Charge::Artillery],
                EscortCall::Last => vec![Charge::Attacker],
                _ => Vec::new(),
            };
        }
        if !unit.kind.has_ai_strategy(Role::Offense)
            || in_city && self.garrison_weight(unit, None) <= 2
        {
            return Vec::new();
        }
        let settlers = match call {
            EscortCall::First => {
                let land = self.landmass(unit.x, unit.y);
                self.cities_owned_by(unit.owner)
                    .all(|city| self.landmass(city.x, city.y) != land)
            }
            // With no nation met (`0x50ab40`).
            EscortCall::Second => (0..self.players.len()).all(|other| {
                other == BARBARIANS
                    || other == unit.owner
                    || !self.player_alive(other)
                    || self.contacted_pact(unit.owner, other).is_none()
            }),
            EscortCall::Last => true,
        };
        let mut sought = Vec::new();
        if call == EscortCall::First {
            sought.push(Charge::Leader);
        }
        if settlers {
            sought.push(Charge::Settler);
        }
        sought
    }

    /// Makes the unit an escort of the first of these charges that has one in
    /// need of it.
    pub(super) fn take_charge(&mut self, guard: &Unit, sought: &[Charge]) -> bool {
        if !Self::can_escort(guard)
            || guard.transport.is_some()
            || self.landmass(guard.x, guard.y).is_none()
        {
            return false;
        }
        let own = self.charge_of(guard);
        let strength = self.standing_defense(guard);
        let rate = self.unit_move_rate(guard);
        let mut sites = None;
        sought
            .iter()
            .filter(|&&charge| own != Some(charge))
            .any(|&charge| {
                self.charge_in_need(guard, &mut sites, |unit| {
                    self.charge_of(unit) == Some(charge)
                        && (!matches!(charge, Charge::Army | Charge::Attacker)
                            || self.unit_move_rate(unit) <= rate)
                        && (charge != Charge::Artillery || !self.rests_in_city(unit))
                        && (charge != Charge::Attacker || !unit.kind.is_invisible())
                        && self.standing_defense(unit) <= strength
                })
                .is_some_and(|charge| self.join_charge(guard, charge))
            })
    }

    pub(super) fn can_escort(guard: &Unit) -> bool {
        guard.owner != BARBARIANS
            && guard.hp >= guard.max_hit_points()
            && guard.kind.conquests_rule().defense > 0
            && !guard.kind.hides_nationality()
    }

    /// Makes a warship an escort of a ship in need of one and sends it there
    /// (`0x45a60a`).
    pub(super) fn escorts_a_ship(&mut self, guard: &Unit) -> bool {
        if !Self::can_escort(guard) || guard.kind.is_invisible() {
            return false;
        }
        let own = self.charge_of(guard);
        let rate = self.unit_move_rate(guard);
        let mut sites = None;
        for (loaded, awake, no_faster) in SHIP_ROUNDS {
            for charge in [Charge::Transport, Charge::Carrier] {
                let found = self.charge_in_need(guard, &mut sites, |unit| {
                    own != Some(charge)
                        && self.charge_of(unit) == Some(charge)
                        && (!loaded || self.cargo_count(unit.id) > 0)
                        && (!awake || !self.rests_in_city(unit))
                        && (!no_faster || self.unit_move_rate(unit) <= rate)
                });
                if found.is_some_and(|charge| self.join_charge(guard, charge)) {
                    return self.follow_charge(guard.id);
                }
            }
        }
        false
    }

    /// Whether a ship stays for its escorts: while one is elsewhere or has no
    /// moves left, or while it has none and needs one (`0x4505c0`).
    pub(super) fn waits_for_ship_escorts(&self, ship: &Unit) -> bool {
        let mut escorts = self.escorts_of(ship.id).peekable();
        if escorts.peek().is_none() {
            return requires_escort(ship.kind);
        }
        escorts.any(|escort| (escort.x, escort.y) != (ship.x, ship.y) || escort.moves_left <= 0)
    }

    /// One on the unit's own tile, or else the one needing most escorts among
    /// the nearest in turns.
    fn charge_in_need(
        &self,
        guard: &Unit,
        sites: &mut Option<Vec<(i32, i32, i32)>>,
        wanted: impl Fn(&Unit) -> bool,
    ) -> Option<UnitId> {
        let rate = self.unit_move_rate(guard);
        let mut candidates: Vec<(UnitId, (i32, i32), i32)> = self
            .units
            .iter()
            .filter(|unit| unit.owner == guard.owner && unit.id != guard.id && wanted(unit))
            .map(|unit| {
                let there = self.escorts_beside(unit).count() as i32;
                let need = self.escorts_needed(unit) - there;
                (unit.id, (unit.x, unit.y), need)
            })
            .filter(|&(_, _, need)| need > 0)
            .collect();
        candidates.sort_unstable_by_key(|&(id, _, _)| id);
        if let Some(&(id, _, _)) = candidates
            .iter()
            .find(|&&(_, at, _)| at == (guard.x, guard.y))
        {
            return Some(id);
        }
        if candidates.is_empty() {
            return None;
        }
        let full = rate.max(1);
        let left = guard.moves_left.clamp(0, full);
        let sites = sites.get_or_insert_with(|| {
            self.guard_reachable_sites(guard, left + (ESCORT_TURNS - 1) * full)
        });
        let mut best: Option<(i32, i32, UnitId)> = None;
        for (id, at, need) in candidates {
            let Some(&(cost, _, _)) = sites.iter().find(|&&(_, x, y)| (x, y) == at) else {
                continue;
            };
            let turns = (cost + full - left - 1) / full + 1;
            if best.is_none_or(|(best_turns, best_need, _)| {
                turns < best_turns && need >= best_need
                    || turns - 1 <= best_turns && need > best_need
            }) {
                best = Some((turns, need, id));
            }
        }
        best.map(|(_, _, id)| id)
    }

    fn rests_in_city(&self, unit: &Unit) -> bool {
        matches!(unit.state, UnitState::Fortified | UnitState::Fortifying)
            && self.city_at(unit.x, unit.y).is_some()
    }

    /// A charge with all its escorts takes another only for the farthest of
    /// them, and only if the new one is nearer (`0x5c15f0`).
    fn join_charge(&mut self, guard: &Unit, charge: UnitId) -> bool {
        let Some(unit) = self.unit_by_id(charge) else {
            return false;
        };
        let away = |other: &Unit| self.civ3_distance(other.x, other.y, unit.x, unit.y);
        let escorts: Vec<(i32, UnitId)> = self
            .escorts_of(charge)
            .filter(|escort| escort.id != guard.id)
            .map(|escort| (away(escort), escort.id))
            .collect();
        if escorts.len() as i32 >= self.escorts_needed(unit) {
            let Some(&(farthest, id)) = escorts.iter().max_by_key(|&&(distance, _)| distance)
            else {
                return false;
            };
            if away(guard) >= farthest {
                return false;
            }
            self.clear_ai_charge(id);
            self.fortify_unit(id);
        }
        if !self.assign_ai_guard(guard.id, GuardTarget::Unit(charge)) {
            return false;
        }
        self.ai.memory.ground_targets.remove(&guard.id);
        self.cancel_goto_order(guard.id);
        true
    }

    /// Moves an escort to its charge, or leaves it where a city has no other
    /// defender. False if it is free for other work.
    pub(in crate::sim) fn follow_charge(&mut self, guard: UnitId) -> bool {
        let (Some(unit), Some(charge)) = (
            self.unit_by_id(guard).cloned(),
            self.escorted_charge(guard).cloned(),
        ) else {
            return false;
        };
        let ship = charge.transport;
        if unit.transport.is_some() && unit.transport == ship {
            return true;
        }
        if self.city_at(unit.x, unit.y).is_some() {
            let needed = if unit.kind.has_ai_strategy(Role::Offense) {
                self.garrison_weight(&unit, Some(guard)) <= 1
            } else {
                unit.kind.has_ai_strategy(Role::Defense)
                    && self.free_units_at((unit.x, unit.y), unit.owner, Role::Defense, Some(guard))
                        == 0
            };
            if needed {
                self.clear_ai_charge(guard);
                self.fortify_unit(guard);
                return true;
            }
        }
        if self.walks_into_empty_city(&unit) {
            return true;
        }
        let at = (charge.x, charge.y);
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
        let there = self
            .unit_by_id(guard)
            .filter(|unit| (unit.x, unit.y) == at && unit.transport.is_none())
            .cloned();
        if let Some(unit) = there
            && !(charge.moves_left <= 0 && self.pillages_here(&unit))
        {
            self.fortify_unit(guard);
        }
        true
    }

    /// Takes an enemy city within the turn's reach that nobody defends
    /// (`0x44f660`).
    pub(super) fn walks_into_empty_city(&mut self, unit: &Unit) -> bool {
        if unit.moves_left <= 0
            || unit.transport.is_some()
            || !self.class_can_occupy_city(unit.kind)
        {
            return false;
        }
        let land = self.landmass(unit.x, unit.y);
        let empty: Vec<(i32, i32)> = self
            .cities
            .iter()
            .filter(|city| {
                self.treats_as_enemy(unit.owner, city.owner)
                    && self.landmass(city.x, city.y) == land
                    && !self.units.iter().any(|other| {
                        (other.x, other.y) == (city.x, city.y)
                            && other.kind.conquests_rule().defense > 0
                    })
            })
            .map(|city| (city.x, city.y))
            .collect();
        if empty.is_empty() {
            return false;
        }
        let mut routes = crate::sim::normal_paths::NormalPaths::attack_map(self, unit);
        let nearest = empty
            .into_iter()
            .filter_map(|(x, y)| {
                let cost = routes.movement_cost_within(self, x, y, unit.moves_left)?;
                Some((cost, (x, y)))
            })
            .min();
        let Some((_, (x, y))) = nearest else {
            return false;
        };
        let Some((path, _)) = routes.path(self, x, y) else {
            return false;
        };
        self.set_unit_state(unit.id, UnitState::Idle);
        self.follow_grid_path(unit.id, path)
    }

    /// An escort whose charge can go no farther wrecks what an enemy built
    /// on the tile.
    pub(super) fn pillages_here(&mut self, unit: &Unit) -> bool {
        let tile = self.tile(unit.x, unit.y);
        if !tile
            .owner
            .is_some_and(|owner| self.diplomatic_at_war(unit.owner, owner))
        {
            return false;
        }
        let base = tile.base.map(PillageTarget::Base);
        PillageTarget::ALL
            .into_iter()
            .chain(base)
            .any(|target| self.begin_work(unit.id, WorkKind::Pillage(target)))
    }

    /// Brings a charge's escorts along, before it moves and after.
    pub(in crate::sim) fn call_escorts(&mut self, charge: UnitId) {
        let escorts: Vec<UnitId> = self
            .escorts_of(charge)
            .filter(|unit| unit.moves_left > 0)
            .map(|unit| unit.id)
            .collect();
        for escort in escorts {
            self.follow_charge(escort);
        }
    }

    /// Whether a charge waits for escorts that would recover where they stand:
    /// at least as many as the sound ones beside it (`0x4506b0`).
    pub(in crate::sim) fn waits_for_hurt_escorts(&self, charge: &Unit) -> bool {
        let (mut hurt, mut sound) = (0, 0);
        for escort in self.escorts_beside(charge) {
            if escort.hp >= escort.max_hit_points() {
                sound += 1;
            } else if self.recovers_here(escort) {
                hurt += 1;
            }
        }
        hurt > 0 && hurt >= sound
    }

    /// An escort beside the charge that can go on this turn and does not
    /// stay to recover (`0x44cee0`).
    pub(in crate::sim) fn has_ready_escort(&self, charge: &Unit) -> bool {
        self.escorts_beside(charge)
            .any(|escort| escort.moves_left > 0 && !self.recovers_here(escort))
    }

    pub(super) fn recovers_here(&self, unit: &Unit) -> bool {
        unit.hp < unit.max_hit_points()
            && self.stationary_unit_hp_recovery_at(unit, unit.x, unit.y) > 0
    }

    /// The first escort beside a charge that can move and fights better than
    /// the charge steps ahead of it. False if it did not get there, and the
    /// charge then stays (`0x469570`).
    pub(in crate::sim) fn escort_leads_to(&mut self, charge: &Unit, next: (i32, i32)) -> bool {
        if !self.is_classic(charge.owner)
            || self.tile(next.0, next.1).terrain.is_water()
            || self.charge_of(charge).is_none()
        {
            return true;
        }
        let attack = |unit: &Unit| self.unit_attack_strength(unit) * unit.hp;
        let leader = self
            .escorts_beside(charge)
            .find(|escort| escort.moves_left > 0 && attack(escort) > attack(charge))
            .map(|escort| escort.id);
        let Some(leader) = leader else {
            return true;
        };
        let Some(step) = (0..8).find(|&direction| {
            self.map_wrap
                .eight_way_neighbor(charge.x, charge.y, direction)
                == Some(next)
        }) else {
            return true;
        };
        self.set_unit_state(leader, UnitState::Idle);
        self.try_move_unit(leader, step);
        self.unit_by_id(leader)
            .is_some_and(|leader| (leader.x, leader.y) == next)
    }

    /// Whether a Leader or artillery goes on this turn: only with an escort
    /// beside it that can move. Alone and in danger it runs for a city
    /// (`0x4622a0`, `0x457310`).
    pub(super) fn travels_with_escort(&mut self, unit: &Unit) -> bool {
        if unit.owner == BARBARIANS || unit.transport.is_some() {
            return true;
        }
        self.call_escorts(unit.id);
        if self.has_ready_escort(unit) {
            return !self.waits_for_hurt_escorts(unit);
        }
        if self.escorts_beside(unit).next().is_some() {
            return false;
        }
        let fleeing = self
            .goto_orders
            .get(unit.id)
            .and_then(|(x, y)| self.city_at(x, y))
            .is_some_and(|city| city.owner == unit.owner);
        if self.enemies_close_by(unit)
            || fleeing && self.settler_in_danger(unit, DANGER, Barbarians::All)
        {
            self.flee_to_city(unit);
        } else {
            self.cancel_goto_order(unit.id);
        }
        false
    }
}

#[cfg(test)]
mod tests;
