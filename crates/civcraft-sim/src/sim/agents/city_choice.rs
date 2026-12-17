//! What a computer city builds, as Conquests chooses it (LAT-19).
//!
//! `0x42e0a0` scores every building and every unit the city can order and
//! takes the highest; the later entry wins a tie, and units come after all
//! buildings. `facts.rs` counts what the scores ask about, `wants.rs` says
//! how many units of each role are wanted, `units.rs` and `buildings.rs` hold
//! the scores, and `orders.rs` what happens between choices: an enemy in
//! sight, hurrying, a declared war and a wonder lost to another city.
//!
//! The evidence is in docs/civ3-rules-audit/later-readings.md.

mod buildings;
mod facts;
mod orders;
mod units;
mod upgrades;
mod wants;

use crate::rules::{Building, city_build::build_record, civilizations::build_often};
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{City, CityId, Production, Simulation};
use facts::Facts;

impl Simulation {
    /// The city's next order.
    pub(in crate::sim) fn choose_city_order(&mut self, city_id: CityId) -> Option<Production> {
        let city = self.city_by_id(city_id)?.clone();
        let facts = self.city_facts(&city);
        let wants = self.unit_wants(&city, &facts);
        let mut best: Option<(i32, Production, Option<Role>)> = None;
        let mut consider = |score: i32, order: Production, role: Option<Role>| {
            if best.is_none_or(|(highest, _, _)| score >= highest) {
                best = Some((score, order, role));
            }
        };
        for record in &crate::rules::city_build::RECORDS {
            let building = record.building;
            if self.city_may_consider(&city, building) {
                let score = self.building_score(&city, &facts, record);
                consider(score, Production::Building(building), None);
            }
        }
        for (score, kind, role) in self.unit_scores(&city, &facts, &wants) {
            consider(score, Production::Unit(kind), Some(role));
        }
        let (_, order, role) = best?;
        self.order_for_role(city_id, order, role);
        if order != city.production {
            self.trace_city_order(&city, &facts, order);
        }
        Some(order)
    }

    fn trace_city_order(&mut self, city: &City, facts: &Facts, order: Production) {
        use crate::sim::{military_observation, trace};
        self.trace.emit(
            self.turn,
            || {
                vec![
                    trace::Entity::Civilization(city.owner),
                    trace::Entity::City(city.id),
                ]
            },
            || military_observation::MilitaryProductionDecisionEvent {
                owner: city.owner,
                city_id: city.id,
                at_war: facts.enemies > 0,
                selected: order.name().to_owned(),
                selected_role: military_observation::production_role(order),
            },
        );
    }

    /// Whether the scores look at `building`: never at a Palace, nor at a
    /// Great Wonder the nation could now study into obsolescence.
    fn city_may_consider(&self, city: &City, building: Building) -> bool {
        use crate::rules::{Genus, Requirement, city_build::Effect};
        if building == Building::COINAGE {
            return true;
        }
        if build_record(building).has(Effect::Palace)
            || self.building_blocker(city, building).is_some()
        {
            return false;
        }
        let data = building.data();
        // Strict AI candidates only (0x57684a). Continuing an existing
        // wonder and the player's production menu use different paths.
        if matches!(data.genus, Genus::GreatWonder | Genus::SmallWonder) {
            let order = Production::Building(building);
            if self
                .cities_owned_by(city.owner)
                .any(|other| other.production == order || other.worklist.contains(&order))
            {
                return false;
            }
        }
        data.genus != Genus::GreatWonder
            || !data.obsolete.iter().any(|&(requirement, present)| {
                matches!(requirement, Requirement::Tech(tech)
                    if present && self.tech_available(city.owner, crate::rules::Tech(tech)))
            })
    }

    /// What stands between the city and `order`: the time charge on a score.
    fn order_delay(&self, city: &City, shields: i32, order: Production) -> i32 {
        if order == Production::Building(Building::COINAGE) {
            return 0;
        }
        let missing = self.production_cost(city.owner, order) - city.shields;
        missing.max(0) / (2 * shields.max(1))
    }

    /// Doubles (five quarters for one or two cities) a score on the nation's
    /// "build often" list.
    fn preferred(&self, facts: &Facts, categories: u32, score: i32) -> i32 {
        let often = self.players[facts.owner]
            .civilization_id
            .as_deref()
            .map_or(0, build_often);
        if often & categories == 0 {
            score
        } else if facts.cities > 2 {
            score * 2
        } else {
            score * 5 / 4
        }
    }

    /// The two rolls of 0 to 8 and the 1 added to every score above 0.
    fn score_luck(&mut self) -> i32 {
        1 + self.rand_below(9) + self.rand_below(9)
    }
}

#[cfg(test)]
mod tests;
