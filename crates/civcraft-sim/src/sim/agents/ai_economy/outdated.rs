//! The outdated attackers and warships a computer nation at peace gives up
//! (`0x448051` to `0x448489`).

use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{City, Simulation, Unit, UnitId, UnitKind};

#[cfg(test)]
mod tests;

/// A warship's city lies on a sea of more tiles than this.
const LAKE_TILES: i32 = 20;

impl Simulation {
    /// At peace, with no war planned, a nation with more attackers than a
    /// quarter of its cities and one gives up those far behind what it can
    /// build, oldest first, until no more than that are left. Then warships.
    pub(in crate::sim) fn disband_outdated_units(&mut self, owner: usize) {
        if self.enemies_and_targets(owner) > 0 {
            return;
        }
        for attacker in self.units_of_role(owner, Role::Offense) {
            if !self.has_more_than_enough(owner, Role::Offense) {
                break;
            }
            if self.is_outdated_attacker(attacker) {
                self.give_up(attacker);
            }
        }
        if !self.has_more_than_enough(owner, Role::NavalPower) {
            return;
        }
        let Some(best) = self.best_new_warship(owner) else {
            return;
        };
        for ship in self.units_of_role(owner, Role::NavalPower) {
            if !self.has_more_than_enough(owner, Role::NavalPower) {
                break;
            }
            if self.is_outdated_warship(ship, best) {
                self.give_up(ship);
            }
        }
    }

    fn units_of_role(&self, owner: usize, role: Role) -> Vec<UnitId> {
        self.units_owned_by(owner)
            .filter(|unit| self.unit_has_role(unit, role))
            .map(|unit| unit.id)
            .collect()
    }

    fn has_more_than_enough(&self, owner: usize, role: Role) -> bool {
        self.units_of_role(owner, role).len() > self.cities_owned_by(owner).count() / 4 + 1
    }

    /// Less than half the attack of the best its city can build, or half of it
    /// and slower. It stands in a city with the defenders it wants, where
    /// nothing better can be made of it.
    fn is_outdated_attacker(&self, id: UnitId) -> bool {
        let Some(unit) = self
            .unit_by_id(id)
            .filter(|unit| self.may_be_given_up(unit))
        else {
            return false;
        };
        let Some(city) = self
            .city_at(unit.x, unit.y)
            .filter(|city| city.owner == unit.owner)
        else {
            return false;
        };
        if self.buildable_unit_successor(city, unit.kind).is_some()
            || self.lacks_free_defenders(city)
        {
            return false;
        }
        let Some(best) = self.best_city_attacker(city) else {
            return false;
        };
        let worth = |kind: UnitKind| (kind.conquests_rule().attack, kind.conquests_rule().moves);
        let ((attack, moves), (best_attack, best_moves)) = (worth(unit.kind), worth(best));
        2 * attack < best_attack || (2 * attack == best_attack && moves < best_moves)
    }

    /// A defender that escorts another unit does not count.
    fn lacks_free_defenders(&self, city: &City) -> bool {
        let cities = self.cities_owned_by(city.owner).count() as i32;
        let free = self
            .city_defenders(city)
            .filter(|unit| !self.escorts_a_unit(unit.id))
            .count() as i32;
        free < self.wanted_garrison(city, cities)
    }

    fn is_outdated_warship(&self, id: UnitId, best: i32) -> bool {
        self.unit_by_id(id).is_some_and(|ship| {
            self.may_be_given_up(ship)
                && (!self.escorts_a_unit(id) || self.city_at(ship.x, ship.y).is_some())
                && 4 * strength(ship.kind) < best
        })
    }

    /// The strength of the best warship the nation's first city on a large sea
    /// can build. The capital's trade network reaches that city.
    fn best_new_warship(&self, owner: usize) -> Option<i32> {
        let capital = self.capital_of(owner)?;
        let port = self.cities_owned_by(owner).find(|city| {
            self.city_sea(city)
                .is_some_and(|(_, tiles)| tiles > LAKE_TILES)
                && self.trade_network_joins(capital, city)
        })?;
        let warships = UnitKind::all().filter(|kind| kind.has_ai_strategy(Role::NavalPower));
        self.buildable_units(port, warships)
            .into_iter()
            .map(strength)
            .max()
    }

    /// Not those in an Army, nor any that hides or finds hidden ones.
    fn may_be_given_up(&self, unit: &Unit) -> bool {
        !self.is_army_member(unit)
            && !unit.kind.is_invisible()
            && !unit.kind.hides_nationality()
            && !unit.kind.conquests_rule().detects_submarine()
    }

    fn give_up(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id) else {
            return;
        };
        let city = self
            .city_at(unit.x, unit.y)
            .filter(|city| city.owner == unit.owner)
            .map(|city| city.id);
        self.disband_unit(id, city);
    }
}

fn strength(kind: UnitKind) -> i32 {
    let rule = kind.conquests_rule();
    rule.attack + rule.defense
}
