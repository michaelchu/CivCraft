//! Raiders: units of a computer nation that go behind the lines for the
//! enemy's resources (state `0x1e`, `0x4688a0`).

use crate::sim::military::fight::ODDS_SCALE;
use crate::sim::normal_paths::NormalPaths;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{Simulation, Unit, UnitId};
use std::collections::HashMap;

/// The tiles within four steps, the unit's own included, where a raider
/// fights if it cannot lose.
const NEAR: usize = 81;
/// A luxury counts as this many times as far.
const LUXURY: i32 = 4;

impl Simulation {
    /// Makes the unit a raider if its landmass has a city to march on and the
    /// nation has room for one more there: one for an attacker, two for a
    /// defender, counted together (`0x453afb`, `0x455143`).
    pub(super) fn goes_raiding(&mut self, unit: &Unit) -> bool {
        let Some(land) = self.landmass(unit.x, unit.y) else {
            return false;
        };
        let room = if unit.kind.has_ai_strategy(Role::Defense) {
            2
        } else {
            1
        };
        if self.land_target(unit.owner, land).is_none() || self.raiders_on(unit, land) >= room {
            return false;
        }
        self.clear_ai_charge(unit.id);
        self.ai.memory.raiders.insert(unit.id);
        self.raids(unit.id)
    }

    fn raiders_on(&self, unit: &Unit, land: usize) -> usize {
        self.ai
            .memory
            .raiders
            .iter()
            .filter_map(|&id| self.unit_by_id(id))
            .filter(|raider| {
                raider.owner == unit.owner && self.landmass(raider.x, raider.y) == Some(land)
            })
            .count()
    }

    /// A raider's turn. It stays one from turn to turn until it finds nothing
    /// to do; false if the unit is free for other work.
    pub(super) fn raids(&mut self, id: UnitId) -> bool {
        let mut raided = false;
        while self.ai.memory.raiders.contains(&id) {
            let Some(unit) = self.unit_by_id(id).cloned() else {
                return true;
            };
            if unit.moves_left <= 0 {
                return true;
            }
            if !self.raider_step(&unit) {
                self.ai.memory.raiders.remove(&id);
                return raided && self.unit_by_id(id).is_none_or(|unit| unit.moves_left <= 0);
            }
            raided = true;
        }
        raided
    }

    /// One thing a raider does; false if there is none, and then it stops.
    fn raider_step(&mut self, unit: &Unit) -> bool {
        let Some(land) = self
            .landmass(unit.x, unit.y)
            .filter(|_| unit.transport.is_none())
        else {
            return false;
        };
        if self.city_at(unit.x, unit.y).is_some() {
            let kept = if unit.kind.has_ai_strategy(Role::Defense) {
                self.free_units_at((unit.x, unit.y), unit.owner, Role::Defense, None) <= 1
            } else {
                self.garrison_weight(unit, None) <= 2
            };
            if kept {
                return false;
            }
        }
        if self.walks_into_empty_city(unit)
            || self.takes_outwork(unit, true)
            || self.wins_for_sure(unit, land)
        {
            return true;
        }
        let Some((at, path)) = self.raided_tile(unit, land) else {
            return false;
        };
        if at == (unit.x, unit.y) {
            return Self::may_attack_again(unit) && self.pillages_here(unit);
        }
        unit.hp > 1 && self.goes_along(unit, path)
    }

    /// Fights the nearest enemy within the turn that it is certain to beat.
    fn wins_for_sure(&mut self, unit: &Unit, land: usize) -> bool {
        if unit.kind.attack_strength() <= 0 || !Self::may_attack_again(unit) {
            return false;
        }
        let near: Vec<(i32, i32)> = self
            .tiles_round((unit.x, unit.y), NEAR)
            .skip(1)
            .map(|(_, index)| self.map_wrap.position(index))
            .filter(|&(x, y)| {
                self.landmass(x, y) == Some(land)
                    && self
                        .occupier(x, y)
                        .is_some_and(|owner| owner != unit.owner && self.at_war(unit.owner, owner))
                    && self.chance_at(unit, x, y) == ODDS_SCALE
            })
            .collect();
        if near.is_empty() {
            return false;
        }
        let mut routes = NormalPaths::attack_map(self, unit);
        for at in near {
            if self
                .turns_to_attack(unit, &mut routes, at, Some(unit.moves_left))
                .is_some_and(|turns| turns <= 1)
                && let Some((path, _)) = routes.path(self, at.0, at.1)
            {
                return self.goes_along(unit, path);
            }
        }
        false
    }

    /// The enemy luxury or strategic resource in use that is cheapest to
    /// reach and that no foreign unit guards, and the way there.
    #[allow(clippy::type_complexity)]
    fn raided_tile(&self, unit: &Unit, land: usize) -> Option<((i32, i32), Vec<(i32, i32)>)> {
        let mut routes = None;
        let mut best: Option<(i32, (i32, i32))> = None;
        let mut networks: HashMap<usize, Vec<bool>> = HashMap::new();
        let labels = self.continent_labels();
        for (index, tile) in self.tiles.iter().enumerate() {
            let Some(resource) = tile.resource.filter(|resource| {
                labels[index] == land && (resource.is_luxury() || resource.is_strategic())
            }) else {
                continue;
            };
            let (x, y) = self.map_wrap.position(index);
            let Some(owner) = tile.owner.or_else(|| self.occupier(x, y)) else {
                continue;
            };
            if !tile.road
                || !self.treats_as_enemy(unit.owner, owner)
                || !self.resource_visible_to(owner, resource)
                || !self.resource_visible_to(unit.owner, resource)
                || !networks
                    .entry(owner)
                    .or_insert_with(|| self.trade_tiles(owner))[index]
                || self.any_unit_at(x, y, |other| {
                    other.owner != unit.owner && Self::bears_arms(other)
                })
            {
                continue;
            }
            if (x, y) == (unit.x, unit.y) {
                return Some(((x, y), Vec::new()));
            }
            let routes = routes.get_or_insert_with(|| NormalPaths::attack_map(self, unit));
            let Some(mut cost) = routes.movement_cost(self, x, y) else {
                continue;
            };
            if resource.is_luxury() {
                cost *= LUXURY;
            }
            if best.is_none_or(|(least, _)| cost < least) {
                best = Some((cost, (x, y)));
            }
        }
        let (_, (x, y)) = best?;
        let (path, _) = routes?.path(self, x, y)?;
        Some(((x, y), path))
    }

    /// The tiles that trade with any of the nation's cities.
    fn trade_tiles(&self, owner: usize) -> Vec<bool> {
        let mut joined = vec![false; self.tiles.len()];
        for city in self.cities_owned_by(owner) {
            if !joined[self.map_wrap.index(city.x, city.y)] {
                let (_, reached) = self.city_resource_flood(city);
                for (joined, &reached) in joined.iter_mut().zip(reached.iter()) {
                    *joined |= reached;
                }
            }
        }
        joined
    }
}

#[cfg(test)]
mod tests;
