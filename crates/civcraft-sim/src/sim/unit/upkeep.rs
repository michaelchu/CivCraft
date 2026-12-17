//! Unit support and upkeep calculations.

use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{Government, Simulation, Unit, lifecycle, trace};

pub struct UnitGoldUpkeep {
    pub paid: Vec<(UnitId, i32)>,
}

impl UnitGoldUpkeep {
    pub(in crate::sim) fn total(&self) -> i32 {
        self.paid.iter().map(|&(_, cost)| cost).sum()
    }
}

impl Unit {
    /// Whether this unit counts towards its owner's unit upkeep: not if it was
    /// taken from another nation, nor if its type needs no support.
    pub(in crate::sim) fn uses_support(&self) -> bool {
        self.nationality == self.owner && self.kind.requires_support()
    }
}

impl Simulation {
    /// Allocate national support slots once in stable unit-ID order. Home-city
    /// assignments are retained for save/UI compatibility, not for eligibility.
    pub fn national_unit_gold_upkeep(&self, owner: usize) -> UnitGoldUpkeep {
        self.national_unit_gold_upkeep_for_government(owner, self.players[owner].government)
    }

    /// What the nation's units cost per turn.
    pub(in crate::sim) fn national_unit_gold(&self, owner: usize) -> i32 {
        self.national_unit_gold_upkeep(owner).total()
    }

    /// Units the civilization supports for nothing; `None` means all of them,
    /// as in Anarchy (flat `freeUnits` -1) and for a nation without cities.
    pub(in crate::sim) fn free_unit_support(
        &self,
        owner: usize,
        government: Government,
    ) -> Option<i64> {
        let government = government
            .rule_name()
            .and_then(|name| crate::rules::native::governments().get(name))
            .expect("every campaign government has a native rule");
        if government.free_units < 0 || self.cities_owned_by(owner).next().is_none() {
            return None;
        }
        let mut free = i64::from(government.free_units);
        for city in self.cities.iter().filter(|city| city.owner == owner) {
            let allowance = match city.size {
                ..=6 => government.town_free_units,
                7..=12 => government.city_free_units,
                _ => government.metropolis_free_units,
            };
            free += i64::from(allowance);
        }
        if let Some(handicaps) = self.ai_handicaps(owner) {
            let cities = self
                .cities
                .iter()
                .filter(|city| city.owner == owner)
                .count();
            free += i64::from(handicaps.ai_free_support)
                + i64::from(handicaps.ai_free_support_per_city) * cities as i64;
        }
        Some(free)
    }

    /// Gold for each unit beyond the free ones; 0 where every unit is free.
    pub(in crate::sim) fn excess_unit_cost(government: Government) -> i32 {
        let rule = government
            .native_record()
            .expect("every campaign government has a native rule");
        if rule.free_units < 0 {
            0
        } else {
            rule.cost_per_excess_unit_gold.max(0)
        }
    }

    pub(in crate::sim) fn national_unit_gold_upkeep_for_government(
        &self,
        owner: usize,
        government: Government,
    ) -> UnitGoldUpkeep {
        let Some(free) = self.free_unit_support(owner, government) else {
            return UnitGoldUpkeep { paid: Vec::new() };
        };
        let price = Self::excess_unit_cost(government);
        let mut supported: Vec<_> = self
            .units
            .iter()
            .filter(|unit| unit.owner == owner && unit.uses_support())
            .collect();
        supported.sort_by_key(|unit| unit.id);
        let paid = supported
            .into_iter()
            .skip(usize::try_from(free).unwrap_or(usize::MAX))
            .filter_map(|unit| (price > 0).then_some((unit.id, price)))
            .collect();
        UnitGoldUpkeep { paid }
    }

    pub(in crate::sim) fn pay_unit_upkeep(&mut self, owner: usize) {
        let bill = self.national_unit_gold(owner);
        if !self.upkeep_costs_a_loss(owner, bill) {
            return;
        }
        let Some(id) = self.most_expendable_unit(owner) else {
            return;
        };
        let Some(kind) = self.unit_by_id(id).map(|unit| unit.kind.name()) else {
            return;
        };
        self.remove_units_with_cargo_because(vec![id], lifecycle::UnitRemoval::UpkeepDisbanded);
        if self.is_viewer(owner) {
            self.add_event(format!(
                "{kind} was lost because it could not be supported (gold upkeep)."
            ));
        }
        self.trace_upkeep_shortfall(
            owner,
            "unit_upkeep_action",
            Some(trace::Entity::Unit(id)),
            Some(kind),
            self.players[owner].gold,
        );
    }

    pub(crate) fn home_city_target(&self, unit: &Unit) -> Option<CityId> {
        if unit.kind.has_no_home() || unit.home_city.is_none() {
            return None;
        }
        self.cities
            .iter()
            .find(|city| {
                city.owner == unit.owner
                    && city.x == unit.x
                    && city.y == unit.y
                    && unit.home_city != Some(city.id)
            })
            .map(|city| city.id)
    }

    pub(in crate::sim) fn change_home_city(&mut self, unit_index: usize) -> bool {
        let Some(city_id) = self.home_city_target(&self.units[unit_index]) else {
            return false;
        };
        let unit = &mut self.units[unit_index];
        unit.home_city = Some(city_id);
        unit.home_order = self.ids.next_home_order();
        true
    }

    /// Makes `city` the unit's home, if it is not already.
    pub(in crate::sim) fn set_unit_home(&mut self, id: UnitId, city: CityId) {
        let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) else {
            return;
        };
        if unit.home_city != Some(city) {
            unit.home_city = Some(city);
            unit.home_order = self.ids.next_home_order();
        }
    }

    pub(in crate::sim) fn release_city_support(&mut self, city_id: CityId) {
        self.release_city_support_except(city_id, None);
    }

    pub(in crate::sim) fn release_city_support_except(
        &mut self,
        city_id: CityId,
        keep_owner: Option<usize>,
    ) {
        let mut lost = Vec::new();
        for unit in self
            .units
            .iter_mut()
            .filter(|unit| unit.home_city == Some(city_id) && Some(unit.owner) != keep_owner)
        {
            if let Some(city) = self.cities.iter().find(|city| {
                city.id != city_id
                    && city.owner == unit.owner
                    && (city.x, city.y) == (unit.x, unit.y)
            }) {
                unit.home_city = Some(city.id);
                unit.home_order = self.ids.next_home_order();
            } else {
                lost.push(unit.id);
            }
        }
        // Army members can be nested inside a naval transport. Remove the
        // complete unsupported cargo tree, not just its first generation.
        let mut index = 0;
        while let Some(&carrier) = lost.get(index) {
            let cargo: Vec<_> = self
                .units
                .iter()
                .filter(|u| u.transport == Some(carrier) && !lost.contains(&u.id))
                .map(|u| u.id)
                .collect();
            lost.extend(cargo);
            index += 1;
        }
        for unit in self.units.iter().filter(|unit| lost.contains(&unit.id)) {
            self.trace
                .unit_removed(self.turn, unit, lifecycle::UnitRemoval::CityLost);
        }
        self.units.retain(|unit| {
            !lost.contains(&unit.id) && unit.transport.is_none_or(|id| !lost.contains(&id))
        });
        self.rebuild_armies();
        self.prune_unit_ai_state();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::UnitKind;

    #[test]
    fn native_support_is_national_gold_and_independent_of_home_city() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(HUMAN, 10, 10);
        game.players[HUMAN].government = Government::DESPOTISM;
        let city_id = game.cities[0].id;
        let ids: Vec<_> = (0..6)
            .map(|_| game.spawn_unit(HUMAN, UnitKind::Worker, 10, 10))
            .collect();
        assert_eq!(
            game.national_unit_gold_upkeep(HUMAN).paid,
            vec![(ids[4], 1), (ids[5], 1)]
        );
        for unit in &mut game.units {
            unit.home_city = Some(city_id);
        }
        assert_eq!(game.national_unit_gold(HUMAN), 2);
        for unit in &mut game.units {
            unit.home_city = None;
        }
        assert_eq!(
            game.national_unit_gold_upkeep(HUMAN).paid,
            vec![(ids[4], 1), (ids[5], 1)]
        );
        game.cities[0].size = 13;
        game.players[HUMAN].government = Government::MONARCHY;
        assert!(game.national_unit_gold_upkeep(HUMAN).paid.is_empty());
        game.players[HUMAN].government = Government::DEMOCRACY;
        assert_eq!(game.national_unit_gold_upkeep(HUMAN).paid.len(), 6);
    }

    #[test]
    fn support_exemption_comes_from_native_require_support() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(HUMAN, 10, 10);
        game.players[HUMAN].government = Government::DEMOCRACY;
        for kind in UnitKind::all() {
            game.spawn_unit(HUMAN, kind, 10, 10);
        }
        let paid = game.national_unit_gold_upkeep(HUMAN).paid;
        for unit in &game.units {
            assert_eq!(
                paid.iter().any(|(id, _)| *id == unit.id),
                unit.kind.conquests_rule().require_support != 0
            );
        }
    }
}
