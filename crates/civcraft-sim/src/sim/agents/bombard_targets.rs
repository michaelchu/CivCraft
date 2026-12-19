//! What a computer nation's ships, artillery and aircraft bombard, and what
//! that is worth to it (`0x44e330`, `0x44e110`).

use super::warships::tiles_within;
use crate::rules::{Building, Genus};
use crate::sim::{BARBARIANS, Base, City, MoveResult, Simulation, Unit};

/// An enemy city is worth this much at least.
const CITY_WORTH: f64 = 10.0;
/// Worth more than anything else: what guards the city against the attacker.
const FORTRESS_WORTH: f64 = 1_000_000.0;
/// The largest town: only a town's Walls guard it.
const TOWN: i32 = 6;

// What stands on a tile is worth to wreck.
const RAILROAD: i32 = 64;
const ROAD: i32 = 32;
const IRRIGATION: i32 = 32;
const MINE: i32 = 256;
const BASE: i32 = 128;
const COLONY: i32 = 256;
/// How many times more with a road to a resource its owner can use.
const STRATEGIC: i32 = 16;
const LUXURY: i32 = 8;

impl Simulation {
    /// The tile in range worth most to bombard, the first of equals. `None`
    /// if the unit cannot fire, or nothing is worth it.
    pub(super) fn best_bombardment(&self, unit: &Unit) -> Option<(i32, i32)> {
        if !self.can_begin_bombard(unit) {
            return None;
        }
        let marched_on = self.marched_on(unit.owner);
        let mut best: Option<(f64, (i32, i32))> = None;
        let range = tiles_within(Self::fixed_wing_bombard_range(unit.kind));
        for (_, index) in self.tiles_round((unit.x, unit.y), range).skip(1) {
            let (x, y) = self.map_wrap.position(index);
            let mut worth = self.bombard_worth(unit, (x, y), &marched_on);
            let most = best.map_or(0.0, |(most, _)| most);
            if worth <= most {
                continue;
            }
            // Aircraft go where less is waiting for them.
            if unit.kind.is_air_domain() {
                let guns = self.air_defense_over(unit.owner, (x, y));
                worth = (worth / f64::from(guns + 1)).trunc();
            }
            if worth > most && self.can_bombard_tile(unit, x, y) {
                best = Some((worth, (x, y)));
            }
        }
        best.map(|(_, at)| at)
    }

    pub(super) fn bombards(&mut self, unit: &Unit, (x, y): (i32, i32)) -> bool {
        self.try_ranged_bombard(unit.id, x, y) == MoveResult::Fought
    }

    /// What bombarding a tile is worth: the shields it can hurt there, against
    /// how well they are defended, and the city. A tile with nobody on it is
    /// worth nothing, whatever else is there.
    pub(super) fn bombard_worth(
        &self,
        from: &Unit,
        (x, y): (i32, i32),
        marched_on: &[&City],
    ) -> f64 {
        let city = self.city_at_cached(x, y);
        let there: Vec<&Unit> = self
            .tile_units_ordered(x, y)
            .filter(|unit| unit.transport.is_none() && self.spots(from.owner, unit))
            .collect();
        let at_war = city.map_or_else(
            || {
                there.first().is_some_and(|unit| {
                    unit.owner != from.owner && self.may_fight((from.owner, from.kind), unit)
                })
            },
            |city| self.at_war(from.owner, city.owner),
        );
        if there.is_empty() || !at_war {
            return 0.0;
        }
        let can_hurt = there.iter().any(|unit| {
            unit.kind.is_air_domain()
                || unit.kind.conquests_rule().defense > 0
                    && (unit.hp > 1 || from.kind.has_lethal_bombard_against(unit.kind))
        });
        if city.is_none() && !can_hurt {
            return f64::from(self.works_worth(from.owner, (x, y)));
        }
        // A nation only wrecks land it has a fight on.
        let land = self.landmass(x, y);
        let fought_over = || {
            land.is_none_or(|land| {
                marched_on
                    .iter()
                    .any(|city| self.landmass(city.x, city.y) == Some(land))
                    || self.is_invaded(from.owner, land)
            })
        };
        if city.is_none() && !fought_over() {
            return 0.0;
        }
        let rule = from.kind.conquests_rule();
        let (mut surface, mut air, mut carries) = (0, 0, false);
        for unit in &there {
            let cost = unit.kind.conquests_rule().cost;
            carries |= unit.kind.conquests_rule().capacity > 0;
            if unit.kind.is_air_domain() {
                air += cost;
            } else if if unit.kind.is_naval() {
                rule.has_lethal_sea_bombard()
            } else {
                rule.has_lethal_land_bombard()
            } {
                surface += 10 * cost;
            } else {
                surface += cost;
            }
        }
        let odds = self
            .bombard_unit_target(from, x, y, None)
            .map_or(1.0, |unit| {
                f64::from(rule.bombard_strength)
                    / f64::from(unit.kind.conquests_rule().defense.max(1))
            });
        let units = f64::from(if carries { 2 * surface } else { surface } + air) * odds;
        let Some(city) = city else {
            return units.trunc();
        };
        let mut worth = units;
        if city.size > 1 {
            worth += 1.0;
        }
        if Self::has_ordinary_building(city) {
            worth += 1.0;
        }
        if marched_on.iter().any(|target| target.id == city.id)
            && self.is_besieged(from.owner, city)
        {
            worth += 2.0;
        }
        let guard = if from.kind.is_naval() {
            Some(Building::COASTAL_DEFENSE)
        } else if !from.kind.is_air_domain() && city.size <= TOWN {
            Some(Building::CITY_WALLS)
        } else {
            None
        };
        if guard.is_some_and(|guard| {
            city.has_building(guard) && !self.building_is_obsolete(city, guard, None)
        }) {
            worth += FORTRESS_WORTH;
        }
        worth.trunc().max(CITY_WORTH)
    }

    /// Whether an enemy stands on the nation's land on a landmass where it has
    /// a city.
    pub(super) fn is_invaded(&self, owner: usize, land: usize) -> bool {
        self.own_cities_on(owner, land).next().is_some()
            && self.units.iter().any(|unit| {
                unit.owner != BARBARIANS
                    && self.at_war(owner, unit.owner)
                    && self.landmass(unit.x, unit.y) == Some(land)
                    && self.tile(unit.x, unit.y).owner == Some(owner)
            })
    }

    pub(super) fn has_ordinary_building(city: &City) -> bool {
        city.buildings
            .iter()
            .any(|building| building.data().genus == Genus::Improvement)
    }

    /// What is on an enemy's tile is worth to wreck (`0x44e110`).
    fn works_worth(&self, owner: usize, (x, y): (i32, i32)) -> i32 {
        let tile = self.tile(x, y);
        let Some(enemy) = tile
            .owner
            .filter(|&other| other != owner && self.at_war(owner, other))
        else {
            return 0;
        };
        if self.city_at_cached(x, y).is_some() {
            return 0;
        }
        let mut worth: i32 = [
            (tile.railroad, RAILROAD),
            (tile.road, ROAD),
            (tile.irrigation, IRRIGATION),
            (tile.mine, MINE),
            (
                matches!(tile.base, Some(Base::Airfield | Base::RadarTower)),
                BASE,
            ),
            // 0x44e25c: colony adds 256 before bit-17 city-radius doubling.
            (self.has_colony_at(x, y), COLONY),
        ]
        .into_iter()
        .filter_map(|(there, worth)| there.then_some(worth))
        .sum();
        // 0x44e271 doubles once for any city radius, even without a road.
        if self.in_city_work_area((x, y)) {
            worth *= 2;
        }
        if !tile.road {
            return worth;
        }
        let index = self.map_wrap.index(x, y);
        if self
            .cities_owned_by(enemy)
            .any(|city| self.city_resource_flood(city).1[index])
        {
            worth *= 2;
        }
        let resource = tile.resource.filter(|&resource| {
            self.resource_visible_to(enemy, resource) && self.resource_visible_to(owner, resource)
        });
        match resource {
            Some(resource) if resource.is_strategic() => STRATEGIC * worth,
            Some(resource) if resource.is_luxury() => LUXURY * worth,
            _ => worth,
        }
    }
}

#[cfg(test)]
mod tests;
