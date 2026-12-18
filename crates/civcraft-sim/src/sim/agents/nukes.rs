//! Which city a computer nation's nuclear weapons go for (`0x44e8e0`).

use crate::rules::Building;
use crate::sim::military::nuclear::NuclearTarget;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{BARBARIANS, City, Simulation, Unit, UnitId};

/// What a resource on a road beside the city is worth, as a share of its
/// price in a deal.
const STRATEGIC: i64 = 40;
const LUXURY: i64 = 80;

impl Simulation {
    /// How good a target the city is, 0 for one that is spared: of a nation
    /// it is not at war with, with a tile beside it that such a nation owns
    /// or stands on, or, for `provoked`, of one it would not use them on.
    pub(super) fn nuke_value(&self, owner: usize, city: &City, provoked: bool) -> i32 {
        let spared = |other: usize| other != BARBARIANS && !self.treats_as_enemy(owner, other);
        if !self.treats_as_enemy(owner, city.owner)
            || provoked && !self.would_nuke(owner, city.owner)
            || self
                .map_wrap
                .eight_way_neighbors(city.x, city.y)
                .any(|(x, y)| {
                    self.tile(x, y).owner.is_some_and(spared)
                        || self.occupier(x, y).is_some_and(spared)
                })
        {
            return 0;
        }
        let forecast = self.city_forecast(city);
        let mut value = 2 * city.domestic_citizens()
            + 1
            + forecast.trade
            + 2 * self.city_culture_per_turn(city) as i32
            + forecast.shields;
        for (x, y) in std::iter::once((city.x, city.y))
            .chain(self.map_wrap.eight_way_neighbors(city.x, city.y))
        {
            value += self
                .tile_units_ordered(x, y)
                .filter(|unit| {
                    unit.owner == owner
                        || !unit.kind.is_invisible()
                        || self.seat_detects_stealth_at(owner, x, y)
                })
                .count() as i32;
            let tile = self.tile(x, y);
            if let Some(resource) = tile
                .resource
                .filter(|&resource| tile.road && self.resource_visible_to(city.owner, resource))
            {
                let share = if resource.is_luxury() {
                    LUXURY
                } else {
                    STRATEGIC
                };
                value += (self.resource_worth(city.owner, resource) / share) as i32;
            }
        }
        if self
            .cities_owned_by(city.owner)
            .any(|city| city.has_building(Building::SDI_DEFENSE))
        {
            value /= 2;
        }
        let own: i32 = city
            .foreign_citizens
            .iter()
            .filter(|&&(nation, _)| nation == owner)
            .map(|&(_, count)| count)
            .sum();
        value / (1 + own)
    }

    /// A Tactical Nuke looks within its range, the nearest tiles first
    /// (`0x4626b0`), and an ICBM at every city (`0x462940`). Nothing but a
    /// city is worth one, explored or not.
    pub(in crate::sim) fn run_ai_nuclear_strike(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return;
        };
        if !self.can_begin_nuclear_strike(&unit) || !self.is_classic(unit.owner) {
            return;
        }
        let Some((x, y)) = self.nuke_target(&unit) else {
            return;
        };
        // A strike begins the wars planned on those it hits.
        for victim in self.nuclear_victims(&unit, x, y) {
            if self.plans_war_on(unit.owner, victim) {
                self.declare_ai_war_now(unit.owner, victim);
            }
        }
        self.nuclear_strike(&unit, NuclearTarget::City, x, y);
    }

    fn nuke_target(&self, unit: &Unit) -> Option<(i32, i32)> {
        let cities: Vec<&City> = if unit.kind.has_ai_strategy(Role::TacticalNuke) {
            let across = 2 * unit.kind.bombard_range() as usize + 1;
            self.tiles_round((unit.x, unit.y), across * across)
                .skip(1)
                .map(|(_, index)| self.map_wrap.position(index))
                .filter_map(|(x, y)| self.city_at(x, y))
                .collect()
        } else {
            self.cities.iter().collect()
        };
        let mut best = (0, None);
        for city in cities {
            let value = self.nuke_value(unit.owner, city, true);
            if value > best.0 {
                best = (value, Some((city.x, city.y)));
            }
        }
        best.1
    }
}

#[cfg(test)]
mod tests;
