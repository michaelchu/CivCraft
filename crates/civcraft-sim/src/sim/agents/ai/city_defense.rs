//! The defenders computer cities keep, and what the rest do.

use super::{BARBARIANS, City, GotoTask, Simulation, Unit};
use crate::sim::Building;
use crate::sim::UnitId;
use crate::sim::attackers::{AttackersTurn, GOOD_ODDS};
use crate::sim::escorts::{Charge, EscortCall};
use crate::sim::normal_paths::NormalPaths;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use std::collections::HashSet;

impl Simulation {
    /// Takes a unit off whatever the planner had it doing.
    fn drop_ai_jobs(&mut self, id: UnitId) {
        self.clear_ai_charge(id);
        self.clear_ai_guard(id);
        self.ai.memory.ground_targets.remove(&id);
        self.ai.memory.settlement_targets.remove(&id);
        self.ai.hunter_targets.remove(&id);
        self.ai.memory.worker_tasks.remove(&id);
        self.cancel_goto_order(id);
    }

    /// The defenders each city keeps, as Conquests' own move for a Defense unit
    /// decides (`0x454600`, the city's answer `0x436b70`). Only they are held:
    /// the rest of a garrison may go.
    pub(super) fn held_garrisons(&mut self, owner: usize) -> HashSet<UnitId> {
        let mut held = HashSet::new();
        if owner == BARBARIANS {
            return held;
        }
        let cities: Vec<City> = self.player_cities_ordered(owner).cloned().collect();
        for city in &cities {
            let guards: Vec<Unit> = {
                let here: HashSet<UnitId> = self.city_defenders(city).map(|unit| unit.id).collect();
                self.player_units_ordered(owner)
                    .filter(|unit| here.contains(&unit.id))
                    .cloned()
                    .collect()
            };
            let wanted = self.wanted_garrison(city, cities.len() as i32);
            let best = self
                .best_city_defender(city)
                .map(|kind| kind.conquests_rule().defense);
            let asked_first = cities.len() > 2 && city.has_building(Building::PALACE)
                || self.invaded_by_land(owner, city);
            let is_strong =
                |unit: &Unit| best.is_none_or(|best| unit.kind.conquests_rule().defense >= best);
            let mut here = guards
                .iter()
                .filter(|unit| !self.escorts_a_unit(unit.id))
                .count() as i32;
            let mut strong = guards
                .iter()
                .filter(|unit| is_strong(unit) && !self.escorts_a_unit(unit.id))
                .count() as i32;
            for unit in &guards {
                if self.escorts_a_unit(unit.id) {
                    continue;
                }
                let kept = here <= wanted || is_strong(unit) && strong <= wanted;
                let may_go = if asked_first { !kept } else { here > 1 };
                let escorts = may_go && self.take_charge(unit, Charge::BEFORE_GARRISON);
                if !escorts && kept {
                    held.insert(unit.id);
                    continue;
                }
                here -= 1;
                strong -= i32::from(is_strong(unit));
            }
        }
        for &id in &held {
            self.drop_ai_jobs(id);
        }
        held
    }

    /// Whether a unit of a nation at war with `owner` stands in its territory
    /// on the city's landmass (`0x44a3b0`).
    fn invaded_by_land(&self, owner: usize, city: &City) -> bool {
        let land = self.landmass(city.x, city.y);
        self.units.iter().any(|unit| {
            unit.owner != BARBARIANS
                && self.at_war(owner, unit.owner)
                && self.tile(unit.x, unit.y).owner == Some(owner)
                && self.landmass(unit.x, unit.y) == land
        })
    }

    /// A defender no city holds, on its turn (`0x454600`). The steps before
    /// these, of following a charge and boarding in port, are the pass's own.
    pub(super) fn run_spare_defender(
        &mut self,
        unit: &Unit,
        turn: &mut AttackersTurn,
    ) -> &'static str {
        let id = unit.id;
        self.clear_ai_guard(id);
        self.ai.memory.ground_targets.remove(&id);
        if self.escort_a_charge(unit, EscortCall::First) {
            return "guard";
        }
        let Some(land) = self.landmass(unit.x, unit.y) else {
            return "city_defender";
        };
        if self.holds_outwork(unit) {
            self.fortify_unit(id);
            return "city_defender";
        }
        if self.joins_army_here(unit) {
            return "joins_army";
        }
        let damaged = unit.hp < unit.max_hit_points();
        if damaged && self.city_at(unit.x, unit.y).is_some() {
            self.fortify_unit(id);
            return "heals";
        }
        if self.defender_to_empty_city(unit, land) || self.takes_outwork(unit, false) {
            return "ground_invasion";
        }
        if self.escort_a_charge(unit, EscortCall::Second) {
            return "guard";
        }
        // It sallies at the odds an Army wants, about even.
        if self.attacks_nearby(unit, land, false, GOOD_ODDS) {
            return "attack";
        }
        if damaged && self.goes_to_heal(unit) {
            return "heals";
        }
        if self.goes_raiding(unit) {
            return "raids";
        }
        if self.pillages_here(unit) {
            return "pillages";
        }
        if self.fills_short_city(unit, land) {
            return "reinforce";
        }
        if self.walks_to_army(unit, land) {
            return "joins_army";
        }
        if self.escort_a_charge(unit, EscortCall::Last) {
            return "guard";
        }
        if self.explores(unit, land, turn) {
            return "fallback_explore";
        }
        self.retreats(unit);
        "city_defender"
    }

    /// Defense calls 0x44f660(1, 3). A free defense role fills an own
    /// city, while any detectable ground defender protects a hostile one.
    /// Each side keeps its cheapest path, with own cities taking precedence.
    fn defender_to_empty_city(&mut self, unit: &Unit, land: usize) -> bool {
        if unit.moves_left <= 0 {
            return false;
        }
        let reach = (unit.moves_left + 2 * self.unit_move_rate(unit)).min(9998);
        let mut own = Vec::new();
        let mut hostile = Vec::new();
        for city in &self.cities {
            let at = (city.x, city.y);
            if at == (unit.x, unit.y) || self.landmass(city.x, city.y) != Some(land) {
                continue;
            }
            if city.owner == unit.owner {
                if !self.any_unit_at(city.x, city.y, |other| {
                    other.transport.is_none()
                        && other.kind.has_ai_strategy(Role::Defense)
                        && !self.escorts_a_unit(other.id)
                }) {
                    own.push(at);
                }
            } else if self.treats_as_enemy(unit.owner, city.owner)
                && self.class_can_occupy_city(unit.kind)
                && !self.any_unit_at(city.x, city.y, |other| {
                    other.kind.unit_class().is_ground()
                        && other.kind.conquests_rule().defense > 0
                        && (!self.unit_vision_layer_for(other.kind).requires_detection()
                            || self.unit_is_visible_from_sources(unit.owner, other))
                })
            {
                hostile.push(at);
            }
        }
        if !own.is_empty() {
            let routes = NormalPaths::goto_map(self, unit, GotoTask::None);
            if self.goes_to_nearest(unit, routes, &own, reach) {
                return true;
            }
        }
        if hostile.is_empty() {
            return false;
        }
        let routes = NormalPaths::attack_map(self, unit);
        self.goes_to_nearest(unit, routes, &hostile, reach)
    }

    /// Goes to the own city on the landmass with fewer defenders than it
    /// wants, at war or not (`0x455564`), and stays in one it stands in.
    fn fills_short_city(&mut self, unit: &Unit, land: usize) -> bool {
        let cities = self.cities_owned_by(unit.owner).count() as i32;
        let short: Vec<(i32, i32)> = self
            .own_cities_on(unit.owner, land)
            .filter(|city| {
                let here =
                    self.free_units_at((city.x, city.y), unit.owner, Role::Defense, Some(unit.id));
                here < self.wanted_garrison(city, cities)
            })
            .map(|city| (city.x, city.y))
            .collect();
        if short.contains(&(unit.x, unit.y)) {
            return self.fortify_unit(unit.id);
        }
        if short.is_empty() {
            return false;
        }
        let routes = NormalPaths::goto_map(self, unit, GotoTask::None);
        self.goes_to_nearest(unit, routes, &short, i32::MAX / 4)
    }
}

#[cfg(test)]
mod tests;
