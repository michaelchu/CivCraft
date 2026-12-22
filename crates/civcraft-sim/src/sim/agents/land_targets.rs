//! The enemy city a computer nation's attackers march on, one for each
//! landmass (`0x44a3b0`, `0x445d70`).

use crate::rules::Genus;
use crate::rules::engine_rules::RIVER_DEFENSE;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::unit_rules::experience_rank;
use crate::sim::{BARBARIANS, City, CityId, Simulation, UnitKind};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A nation looks again in one turn of this many, and at once when a war
/// starts or ends and when any city changes hands.
const LOOK_AGAIN: i32 = 6;
/// The nearest tiles of a city, its own included, whose resources count.
const CITY_TILES: usize = 21;
/// The rank whose hit points measure a garrison: Elite.
const ELITE: usize = 3;

/// Where a unit stands and its attack times its hit points.
type Force = ((i32, i32), i32);

impl Simulation {
    /// The city the nation's attackers on a landmass march on.
    pub(in crate::sim) fn land_target(&self, owner: usize, land: usize) -> Option<&City> {
        self.ai
            .memory
            .land_targets
            .range((owner, CityId::new(0))..)
            .take_while(|&&(nation, _)| nation == owner)
            .filter_map(|&(_, city)| self.city_by_id(city))
            .find(|city| {
                self.treats_as_enemy(owner, city.owner)
                    && self.landmass(city.x, city.y) == Some(land)
            })
    }

    /// The cities the nation marches on, one a landmass.
    pub(super) fn marched_on(&self, owner: usize) -> Vec<&City> {
        self.ai
            .memory
            .land_targets
            .range((owner, CityId::new(0))..)
            .take_while(|&&(nation, _)| nation == owner)
            .filter_map(|&(_, city)| self.city_by_id(city))
            .filter(|city| self.treats_as_enemy(owner, city.owner))
            .collect()
    }

    pub(super) fn refresh_land_targets(&mut self, owner: usize) {
        if owner != BARBARIANS && self.rand_below(LOOK_AGAIN) == 0 {
            self.choose_land_targets(owner);
        }
    }

    /// Every nation looks again: a city has changed hands or is gone.
    pub(in crate::sim) fn choose_all_land_targets(&mut self) {
        for owner in 0..self.players.len() {
            self.choose_land_targets(owner);
        }
    }

    pub(in crate::sim) fn choose_land_targets(&mut self, owner: usize) {
        self.ai
            .memory
            .land_targets
            .retain(|&(nation, _)| nation != owner);
        if owner == BARBARIANS || !self.is_classic(owner) {
            return;
        }
        // Enemy status is constant for the selection pass. Check each
        // represented nation once, including its survival and war plans.
        let mut hostile = vec![None; self.players.len()];
        let mut enemies: Vec<&City> = self
            .cities
            .iter()
            .filter(|city| {
                *hostile[city.owner].get_or_insert_with(|| self.treats_as_enemy(owner, city.owner))
            })
            .collect();
        if enemies.is_empty() {
            return;
        }
        enemies.sort_unstable_by_key(|city| city.id);
        // Where the nation has a city or an attacker, and its land forces
        // there: attack times hit points.
        let mut lands: BTreeSet<usize> = self
            .cities_owned_by(owner)
            .filter_map(|city| self.landmass(city.x, city.y))
            .collect();
        let mut forces: HashMap<usize, Vec<Force>> = HashMap::new();
        for unit in self.units_owned_by(owner) {
            let Some(land) = self.landmass(unit.x, unit.y) else {
                continue;
            };
            if unit.kind.has_ai_strategy(Role::Offense) {
                lands.insert(land);
            }
            if unit.transport.is_none() && !unit.kind.is_naval() && !unit.kind.is_aircraft() {
                let force = self.unit_attack_strength(unit) * unit.hp;
                if force > 0 {
                    forces
                        .entry(land)
                        .or_default()
                        .push(((unit.x, unit.y), force));
                }
            }
        }
        let mut best: BTreeMap<usize, (i32, CityId)> = BTreeMap::new();
        for city in enemies {
            let Some(land) = self
                .landmass(city.x, city.y)
                .filter(|land| lands.contains(land))
            else {
                continue;
            };
            let score = self.land_target_score(city, forces.get(&land).map_or(&[], Vec::as_slice));
            if score > best.get(&land).map_or(0, |&(score, _)| score) {
                best.insert(land, (score, city.id));
            }
        }
        self.ai
            .memory
            .land_targets
            .extend(best.into_values().map(|(_, city)| (owner, city)));
    }

    /// What our forces near the city are worth against its garrison, more for
    /// each resource beside it and each wonder in it.
    fn land_target_score(&self, city: &City, forces: &[Force]) -> i32 {
        let mut worth: i32 = forces
            .iter()
            .filter(|&&(at, _)| at != (city.x, city.y))
            .map(|&((x, y), force)| {
                let near = force * 100 / self.civ3_distance(x, y, city.x, city.y).max(1);
                if self.map_distance(x, y, city.x, city.y) <= 1 {
                    2 * near
                } else {
                    near
                }
            })
            .sum();
        let resources = self
            .tiles_round((city.x, city.y), CITY_TILES)
            .filter_map(|(_, index)| self.tiles[index].resource)
            .filter(|resource| resource.is_luxury() || resource.is_strategic())
            .count();
        for _ in 0..resources {
            worth = worth * 9 / 8;
        }
        let wonders = city
            .buildings
            .iter()
            .filter(|&&building| {
                building.data().genus == Genus::GreatWonder
                    && !self.building_is_obsolete(city, building, None)
            })
            .count();
        for _ in 0..wonders {
            worth = worth * 5 / 4;
        }
        worth / (self.garrison_units(city) + 3)
    }

    /// The defense of everything in the city, in Elite units of strength one.
    fn garrison_units(&self, city: &City) -> i32 {
        let strength = self.garrison_strength(city);
        let elite = experience_rank(ELITE).base_hit_points;
        if strength <= 0 {
            return 0;
        }
        ((strength + elite / 2) / elite).max(1)
    }

    /// The defense of everything in the city times its hit points.
    pub(super) fn garrison_strength(&self, city: &City) -> i32 {
        let units: i32 = self
            .tile_units_ordered(city.x, city.y)
            .filter(|unit| {
                unit.transport.is_none() && !unit.kind.is_naval() && !unit.kind.is_aircraft()
            })
            .map(|unit| self.standing_defense(unit))
            .sum();
        let tile = self.tile(city.x, city.y);
        let river = if tile.river { RIVER_DEFENSE / 2 } else { 0 };
        let place = self.defend_bonus_against_city(
            city.owner,
            UnitKind::Swordsman,
            city.x,
            city.y,
            None,
            None,
        );
        units * (100 + tile.terrain.defense_bonus() + river + place) / 100
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, Terrain, offset_native_by_map};

    #[test]
    fn global_target_selection_preserves_ties_and_refreshes_garrisons() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.sign_pact(1, HUMAN, crate::sim::Pact::War);
        let home = (20, 24);
        let left = offset_native_by_map(home.0, home.1, -4, 0);
        let right = offset_native_by_map(home.0, home.1, 4, 0);
        game.create_city(1, home.0, home.1);
        game.create_city(HUMAN, left.0, left.1);
        game.create_city(HUMAN, right.0, right.1);
        let first = game.cities[1].id;
        let second = game.cities[2].id;
        for _ in 0..3 {
            game.spawn_unit(1, UnitKind::Swordsman, home.0, home.1);
        }
        game.choose_all_land_targets();
        assert!(game.ai.memory.land_targets.contains(&(1, first)));
        game.spawn_unit(HUMAN, UnitKind::Spearman, left.0, left.1);
        game.choose_all_land_targets();
        assert!(game.ai.memory.land_targets.contains(&(1, second)));
        assert!(!game.ai.memory.land_targets.contains(&(1, first)));
    }

    #[test]
    fn only_adjacent_reinforcements_get_double_weight() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let at = (20, 24);
        game.create_city(HUMAN, at.0, at.1);
        let adjacent = offset_native_by_map(at.0, at.1, 1, 0);
        let distant = offset_native_by_map(at.0, at.1, 4, 0);
        let city = &game.cities[0];
        // An empty garrison adds three to the divisor. Each force
        // contributes attack times remaining hit points exactly once.
        assert_eq!(game.land_target_score(city, &[(adjacent, 9)]), 600);
        assert_eq!(game.land_target_score(city, &[(distant, 9)]), 75);
        assert_eq!(
            game.land_target_score(city, &[(adjacent, 9), (distant, 9)]),
            675
        );
    }
}
