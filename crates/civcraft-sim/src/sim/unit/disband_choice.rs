//! Which unit a nation loses when it cannot pay unit upkeep.
//!
//! Conquests scores every unit by how little the nation would miss it and
//! disbands the highest score (function 0x447530 of the original program).
//! Divisions truncate and follow the original's order. The roles are the BIQ
//! PRTO AI strategies the unit catalog carries.

use crate::rules::Genus;
use crate::sim::state::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{BARBARIANS, Building, City, Production, Simulation, Unit, UnitId, UnitKind};
use std::collections::BTreeSet;

/// What the score asks about the nation and its landmasses.
pub(in crate::sim) struct Situation {
    cities: i32,
    workers: i32,
    settlers: i32,
    naval_transports: i32,
    /// Landmasses where an enemy at war stands on the nation's own land.
    pub(in crate::sim) invaded: BTreeSet<usize>,
    /// Landmasses with a city the nation could attack: of an enemy, or of one
    /// it plans a war on.
    pub(in crate::sim) targets: BTreeSet<usize>,
    /// Landmasses with a city of the nation.
    settled: BTreeSet<usize>,
}

impl Simulation {
    /// The unit to disband: the highest score, the first in list order on a tie.
    pub(in crate::sim) fn most_expendable_unit(&self, owner: usize) -> Option<UnitId> {
        let situation = self.disband_situation(owner);
        let mut best = None;
        for unit in self.units.iter().filter(|unit| unit.owner == owner) {
            if self.spared_from_disbanding(unit) {
                continue;
            }
            let score = self.expendability(unit, &situation);
            if best.is_none_or(|(_, highest)| score > highest) {
                best = Some((unit.id, score));
            }
        }
        best.map(|(id, _)| id)
    }

    fn spared_from_disbanding(&self, unit: &Unit) -> bool {
        unit.nationality != unit.owner
            || unit
                .transport
                .and_then(|id| self.unit_by_id(id))
                .is_some_and(|carrier| carrier.kind == UnitKind::Army)
            || self
                .units
                .iter()
                .any(|cargo| cargo.transport == Some(unit.id))
            || (self.escorts_a_unit(unit.id) && self.city_at(unit.x, unit.y).is_none())
            || unit.kind.has_ai_strategy(Role::King)
            || unit.kind.has_ai_strategy(Role::Flag)
    }

    /// The landmass of a tile; `None` on water.
    pub(in crate::sim) fn landmass(&self, x: i32, y: i32) -> Option<usize> {
        self.landmasses().at(x, y)
    }

    /// The landmass labels, for a caller that asks about many tiles: each
    /// call of [`Self::landmass`] checks the whole map before answering.
    pub(in crate::sim) fn landmasses(&self) -> Landmasses {
        Landmasses {
            labels: self.continent_labels(),
            map: self.map_wrap,
        }
    }

    pub(in crate::sim) fn disband_situation(&self, owner: usize) -> Situation {
        let with_role = |role| {
            self.units
                .iter()
                .filter(move |unit| unit.owner == owner && self.unit_has_role(unit, role))
        };
        let settled: BTreeSet<_> = self
            .cities_owned_by(owner)
            .filter_map(|city| self.landmass(city.x, city.y))
            .collect();
        // The original looks for a target where the nation has a city or an
        // attacker. The relation flag it counts beside war (0x20) is the war
        // planner's.
        let mut reached = settled.clone();
        reached.extend(with_role(Role::Offense).filter_map(|unit| self.landmass(unit.x, unit.y)));
        Situation {
            cities: self.cities_owned_by(owner).count() as i32,
            workers: with_role(Role::Terraform).count() as i32,
            settlers: with_role(Role::Settle).count() as i32,
            naval_transports: with_role(Role::NavalTransport).count() as i32,
            invaded: self
                .units
                .iter()
                .filter(|unit| {
                    is_combat_unit(unit.kind)
                        && self.at_war(owner, unit.owner)
                        && self.tile(unit.x, unit.y).owner == Some(owner)
                })
                .filter_map(|unit| self.landmass(unit.x, unit.y))
                .collect(),
            targets: self
                .cities
                .iter()
                .filter(|city| {
                    self.at_war(owner, city.owner) || self.plans_war_on(owner, city.owner)
                })
                .filter_map(|city| self.landmass(city.x, city.y))
                .filter(|landmass| reached.contains(landmass))
                .collect(),
            settled,
        }
    }

    fn expendability(&self, unit: &Unit, situation: &Situation) -> i32 {
        let role = |role| self.unit_has_role(unit, role);
        let landmass = self.landmass(unit.x, unit.y);
        let is_in = |set: &BTreeSet<usize>| landmass.is_some_and(|label| set.contains(&label));
        let invaded = is_in(&situation.invaded);

        // A type the BIQ lists once per strategy is one entry with both roles
        // in our catalog (Rifleman), so both steps apply to it.
        let mut score = 10_000;
        if role(Role::Offense) {
            score = if invaded { 312 } else { 625 };
        }
        if role(Role::Defense) {
            score /= match self.city_at(unit.x, unit.y) {
                Some(city) => self.garrison_worth(unit, city, situation.cities),
                None => 16,
            };
            if invaded {
                score /= 2;
            }
        }
        for (strategy, divisor) in [
            (Role::Artillery, 2),
            (Role::Army, 128),
            (Role::CruiseMissile, 2),
            (Role::AirBombard, 4),
            (Role::AirDefense, 8),
            (Role::NavalPower, 16),
            (Role::AirTransport, 2),
            (
                Role::NavalTransport,
                match situation.naval_transports {
                    ..=1 => 32,
                    2 => 16,
                    _ => 8,
                },
            ),
            (Role::NavalCarrier, 32),
            (
                Role::Terraform,
                worker_worth(situation.workers, situation.cities),
            ),
            (
                Role::Settle,
                match situation.settlers {
                    ..=1 => 64,
                    2..=3 => 32,
                    4..=7 => 16,
                    _ => 8,
                },
            ),
            (Role::Leader, 256),
            (Role::TacticalNuke, 64),
            (Role::Icbm, 64),
            (Role::NavalMissileTransport, 16),
        ] {
            if role(strategy) {
                score /= divisor;
            }
        }

        let combat = is_combat_unit(unit.kind);
        if combat {
            score = match unit.veteran {
                0 => score * 2,
                1 => score,
                2 => score / 2,
                _ => score / 4,
            };
        }
        score /= unit.kind.stats().pop_cost + 1;
        // The original then divides a unit the player has named by 16; our
        // units have no names.

        let mut distance = self
            .cities_owned_by(unit.owner)
            .map(|city| {
                self.map_wrap
                    .culture_rank_distance(unit.x, unit.y, city.x, city.y)
                    / 2
            })
            .min()
            .unwrap_or(0);
        if combat && (landmass.is_none() || is_in(&situation.targets)) {
            distance /= 4;
        }
        score += distance + 1;
        if unit.kind != UnitKind::Leader {
            let cost = self.production_cost(unit.owner, Production::Unit(unit.kind));
            score += 500 / cost.max(1);
        }
        if landmass.is_some() && !role(Role::Settle) && !is_in(&situation.settled) {
            score *= 2;
        }
        score
    }

    /// The defenders standing in the city.
    pub(in crate::sim) fn city_defenders(&self, city: &City) -> impl Iterator<Item = &Unit> {
        let (owner, at) = (city.owner, (city.x, city.y));
        self.units.iter().filter(move |unit| {
            unit.owner == owner
                && (unit.x, unit.y) == at
                && unit.kind.has_ai_strategy(Role::Defense)
                && unit.transport.is_none()
        })
    }

    /// Whether the city holds fewer defenders than the original wants there.
    pub(in crate::sim) fn short_of_defenders(&self, city: &City) -> bool {
        let cities = self.cities_owned_by(city.owner).count() as i32;
        (self.city_defenders(city).count() as i32) < self.wanted_garrison(city, cities)
    }

    /// What a defender's score is divided by inside a city.
    fn garrison_worth(&self, unit: &Unit, city: &City, cities: i32) -> i32 {
        let here = || {
            self.units
                .iter()
                .filter(|other| (other.x, other.y) == (unit.x, unit.y))
        };
        let mut worth = if city.has_building(Building::PALACE) {
            2
        } else {
            1
        };
        let same_kind = here().filter(|other| other.kind == unit.kind).count() as i32;
        if self.best_city_defender(city) == Some(unit.kind)
            && same_kind <= self.wanted_garrison(city, cities)
        {
            worth *= 8;
        }
        let defenders = here()
            .filter(|other| {
                other.kind.has_ai_strategy(Role::Defense)
                    && other.transport.is_none()
                    && !self.escorts_a_unit(other.id)
            })
            .count();
        worth
            * match defenders {
                ..=1 => 256,
                2 => 64,
                _ if self.enemy_near(unit) => 64,
                3 => 16,
                4 => 8,
                5 => 4,
                6 => 2,
                _ => 1,
            }
    }

    /// The defender the city would build: the strongest, then the cheapest.
    pub(in crate::sim) fn best_city_defender(&self, city: &City) -> Option<UnitKind> {
        // One flood of the city's trade network answers for every unit type.
        self.ai.advisor_cache.with_memos(|| {
            UnitKind::all()
                .filter(|&kind| {
                    kind.has_ai_strategy(Role::Defense) && self.unit_buildable(city, kind)
                })
                .min_by_key(|&kind| {
                    (
                        std::cmp::Reverse(kind.conquests_rule().defense),
                        self.production_cost(city.owner, Production::Unit(kind)),
                    )
                })
        })
    }

    /// The garrison the original wants in a city (function 0x438d60). It also
    /// doubles this under some victory modes our game does not have.
    pub(in crate::sim) fn wanted_garrison(&self, city: &City, cities: i32) -> i32 {
        let mut wanted = match city.size {
            ..=6 => 2,
            7..=12 => 3,
            _ => 4,
        };
        wanted += city
            .buildings
            .iter()
            .filter(|building| {
                building.data().genus == Genus::GreatWonder
                    && !self.building_is_obsolete(city, **building, None)
            })
            .count() as i32;
        if city.has_building(Building::PALACE) && cities >= 3 {
            wanted = wanted * 3 / 2;
        }
        // Once its borders have grown, at least one for each foreign tile in
        // the city radius.
        if self.city_border_radius(city) > 1 {
            let foreign = self
                .map_city_radius(city)
                .filter(|&(_, _, x, y)| {
                    self.tile(x, y)
                        .owner
                        .is_some_and(|owner| owner != city.owner)
                })
                .count() as i32;
            wanted = wanted.max(foreign);
        }
        wanted
    }

    /// Whether an enemy at war stands within three tiles on the same landmass.
    /// A human only counts the enemies the nation can see.
    fn enemy_near(&self, unit: &Unit) -> bool {
        let landmass = self.landmass(unit.x, unit.y);
        self.units.iter().any(|enemy| {
            enemy.owner != BARBARIANS
                && self.at_war(unit.owner, enemy.owner)
                && self.map_distance(unit.x, unit.y, enemy.x, enemy.y) <= 3
                && self.landmass(enemy.x, enemy.y) == landmass
                && (!self.is_human_controlled(unit.owner)
                    || self.unit_visible_to(unit.owner, enemy))
        })
    }
}

pub(in crate::sim) fn is_combat_unit(kind: UnitKind) -> bool {
    let rule = kind.conquests_rule();
    rule.attack > 0 || rule.defense > 0
}

/// What a Worker's score is divided by: more, the fewer workers per city.
fn worker_worth(workers: i32, cities: i32) -> i32 {
    if workers > cities + 1 {
        1
    } else if workers > 5 * cities / 6 + 1 {
        2
    } else if workers > 4 * cities / 6 + 1 {
        4
    } else if workers > 3 * cities / 6 + 1 {
        8
    } else if workers > 2 * cities / 6 + 1 {
        16
    } else if workers > cities / 6 + 1 {
        32
    } else {
        64
    }
}

/// The landmass of every tile, as [`Simulation::landmass`] gives it.
pub(in crate::sim) struct Landmasses {
    labels: std::sync::Arc<[usize]>,
    map: crate::world::topology::MapWrap,
}

impl Landmasses {
    pub(in crate::sim) fn at(&self, x: i32, y: i32) -> Option<usize> {
        let label = self.labels[self.map.index(x, y)];
        (label != 0).then_some(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, Terrain};

    /// Cities in a row on open land, with no units.
    fn nation(cities: i32) -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        for index in 0..cities {
            game.create_city(HUMAN, 10 + 4 * index, 24);
            game.cities.last_mut().unwrap().buildings.clear();
        }
        game.units.clear();
        game
    }

    fn score(game: &Simulation, id: UnitId) -> i32 {
        game.expendability(game.unit_by_id(id).unwrap(), &game.disband_situation(HUMAN))
    }

    /// A tile at this distance from the nation's nearest city.
    fn tile_out(game: &Simulation, distance: i32) -> (i32, i32) {
        (26..60)
            .map(|y| (10, y))
            .find(|&(x, y)| {
                game.cities
                    .iter()
                    .map(|city| game.map_wrap.culture_rank_distance(x, y, city.x, city.y) / 2)
                    .min()
                    == Some(distance)
            })
            .unwrap()
    }

    /// Scores worked out from the original program's function.
    #[test]
    fn scores_match_the_original_examples() {
        let mut game = nation(5);
        let (x, y) = tile_out(&game, 6);
        let scout = game.spawn_unit(HUMAN, UnitKind::Scout, x, y);
        assert_eq!(score(&game, scout), 10_057);
        let catapult = game.spawn_unit(HUMAN, UnitKind::Catapult, 10, 24);
        assert_eq!(score(&game, catapult), 5_026);
        let (x, y) = tile_out(&game, 4);
        let swordsman = game.spawn_unit(HUMAN, UnitKind::Swordsman, x, y);
        assert_eq!(score(&game, swordsman), 646);
        let spearman = game.spawn_unit(HUMAN, UnitKind::Spearman, 10, 24);
        assert_eq!(score(&game, spearman), 65);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 24);
        for _ in 0..5 {
            game.spawn_unit(HUMAN, UnitKind::Worker, 10, 24);
        }
        assert_eq!(score(&game, worker), 2_551);
    }

    #[test]
    fn a_lone_spearman_in_a_city_outlasts_a_distant_scout() {
        let mut game = nation(1);
        let spearman = game.spawn_unit(HUMAN, UnitKind::Spearman, 10, 24);
        let (x, y) = tile_out(&game, 6);
        let scout = game.spawn_unit(HUMAN, UnitKind::Scout, x, y);
        assert_eq!(game.most_expendable_unit(HUMAN), Some(scout));
        game.units.retain(|unit| unit.id != scout);
        assert_eq!(game.most_expendable_unit(HUMAN), Some(spearman));
    }

    #[test]
    fn captured_units_carriers_and_army_members_are_spared() {
        let mut game = nation(1);
        let captured = game.spawn_unit(HUMAN, UnitKind::Scout, 10, 24);
        game.units.last_mut().unwrap().nationality = 1;
        let army = game.spawn_unit(HUMAN, UnitKind::Army, 10, 24);
        let member = game.spawn_unit(HUMAN, UnitKind::Swordsman, 10, 24);
        game.units.last_mut().unwrap().transport = Some(army);
        assert_eq!(game.most_expendable_unit(HUMAN), None);
        game.units.retain(|unit| unit.id != member);
        assert_eq!(game.most_expendable_unit(HUMAN), Some(army));
        assert!(game.unit_by_id(captured).is_some());
    }

    #[test]
    fn the_first_unit_in_the_list_goes_on_a_tie() {
        let mut game = nation(1);
        let first = game.spawn_unit(HUMAN, UnitKind::Scout, 10, 24);
        game.spawn_unit(HUMAN, UnitKind::Scout, 10, 24);
        assert_eq!(game.most_expendable_unit(HUMAN), Some(first));
    }
}
