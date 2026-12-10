//! Shared, read-only AI policy. Advisor legality and emergency rules still apply.
use super::ai_traits;
use crate::rules::native::StrategyCatalog;
use crate::sim::CityId;
use crate::sim::{Building, Government, Pact, Simulation, Tech};
use serde::Serialize;

fn policy() -> &'static StrategyCatalog {
    crate::rules::native::strategy()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Posture {
    Develop,
    Recover,
    Defend,
    Prepare,
    SpaceRace,
}

/// Relative weights, not budget percentages. Inputs use only this nation's
/// finances, commitments and spaceship; no opponent's private research queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct StrategicPriorities {
    pub economy: i32,
    pub science: i32,
    pub military: i32,
    pub posture: Posture,
    pub economic_crisis: bool,
    pub wars: usize,
    pub preparing: bool,
    pub space_program: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_research_goal: Option<Tech>,
    // Full diagnostics retain the amounts; lean changes omit these noisy inputs.
    pub projected_income: i32,
    pub gold_reserve: i32,
}

impl StrategicPriorities {
    /// This gates optional expansion, never defense, revenge or ally obligations.
    pub fn can_start_optional_war(&self, extra_wars: usize) -> bool {
        !self.economic_crisis && self.wars <= extra_wars && !self.space_program
    }
}

impl Simulation {
    pub(in crate::sim) fn ai_space_commitment(&self, owner: usize) -> bool {
        let ship = self.space_race.ship(owner);
        if !self.victory_enabled(crate::rules::engine_rules::VictoryCondition::SpaceRace) {
            return false;
        }
        if ship.started() {
            return true;
        }
        if self.research_era(owner) != crate::rules::TechEra::Modern {
            return false;
        }
        let mut missing = std::collections::BTreeSet::new();
        for goal in SPACE_RESEARCH_GOALS {
            missing.extend(
                self.shared_research_path(owner, goal)
                    .iter()
                    .map(|tech| tech.0),
            );
        }
        missing.len() <= policy().space_max_missing_techs
            && self
                .cities_owned_by(owner)
                .any(|city| city.has_building(Building::PALACE))
            && self
                .cities_owned_by(owner)
                .filter(|city| {
                    self.city_forecast(city).shield_surplus() >= space_min_city_shields()
                })
                .take(2)
                .count()
                == 2
    }

    pub fn strategic_upkeep_buffer(&self, owner: usize) -> i32 {
        self.strategic_upkeep_buffer_with(owner, None)
    }

    fn strategic_upkeep_buffer_with(
        &self,
        owner: usize,
        forecasts: Option<&std::collections::HashMap<CityId, crate::sim::economy::CityForecast>>,
    ) -> i32 {
        let (buildings, city_support): (i32, i32) = self
            .cities_owned_by(owner)
            .map(|city| {
                let computed;
                let forecast = match forecasts.and_then(|forecasts| forecasts.get(&city.id)) {
                    Some(forecast) => forecast,
                    None => {
                        computed = self.city_forecast(city);
                        &computed
                    }
                };
                (forecast.building_upkeep, forecast.support.gold)
            })
            .fold((0, 0), |(buildings, units), (building, unit)| {
                (buildings + building, units + unit)
            });
        let national_support: i32 = self
            .national_unit_gold_upkeep(owner)
            .paid
            .iter()
            .map(|(_, cost)| cost)
            .sum();
        // A government with generous free support must still retain cash for
        // the transition and a newly available government's higher upkeep.
        let transition_support = std::iter::once(Government::during_revolution())
            .chain(
                Government::targets()
                    .iter()
                    .copied()
                    .filter(|&government| self.government_available(owner, government)),
            )
            .map(|government| {
                self.national_unit_gold_upkeep_for_government(owner, government)
                    .paid
                    .iter()
                    .map(|(_, cost)| cost)
                    .sum::<i32>()
            })
            .max()
            .unwrap_or(0);
        buildings
            .saturating_add(city_support.max(national_support).max(transition_support))
            .saturating_mul(policy().upkeep_buffer_turns)
    }

    pub fn strategic_priorities(&self, owner: usize) -> StrategicPriorities {
        match self.ai.advisor_cache.memos().strategic_priorities(owner) {
            Some(Some(priorities)) => priorities,
            Some(None) => {
                let priorities = self.strategic_priorities_uncached(owner);
                self.ai
                    .advisor_cache
                    .memos()
                    .remember_strategic_priorities(owner, priorities);
                priorities
            }
            None => self.strategic_priorities_uncached(owner),
        }
    }

    fn strategic_priorities_uncached(&self, owner: usize) -> StrategicPriorities {
        let rules = policy();
        let mut economy = 100;
        let mut science = 100;
        let mut military = 100;
        if let Some(civ) = self.ai_civilization(owner) {
            for (name, weights) in &rules.traits {
                if ai_traits::trait_enabled(civ, name) {
                    economy += weights.economy;
                    science += weights.science;
                    military += weights.military;
                }
            }
        }
        let base_reserve = self.ai_gold_reserve(owner);
        // Income and the upkeep buffer read the same per-city forecast at the
        // player's current rates; build it once for both.
        let forecasts: std::collections::HashMap<CityId, crate::sim::economy::CityForecast> = self
            .cities_owned_by(owner)
            .map(|city| (city.id, self.city_forecast(city)))
            .collect();
        let projected_income = self
            .ai_projected_budget_with(owner, self.players[owner].rates, Some(&forecasts))
            .0;
        let gold_reserve = base_reserve
            .saturating_add(self.strategic_upkeep_buffer_with(owner, Some(&forecasts)))
            .saturating_add(
                projected_income
                    .saturating_neg()
                    .max(0)
                    .saturating_mul(rules.deficit_reserve_turns),
            );
        let economic_crisis = projected_income < 0 && self.players[owner].gold < gold_reserve;
        // An uncontacted player, a defeated rival or a barbarian's permanent
        // hostility does not turn a nation into a wartime economy.
        let wars = (0..self.players.len())
            .filter(|&target| {
                self.player_alive(target)
                    && !self.player_has_no_diplomacy(target)
                    && self.contacted_pact(owner, target) == Some(Pact::War)
            })
            .count();
        let preparing = self
            .ai
            .memory
            .war_plans
            .iter()
            .any(|(&(planner, target), plan)| {
                planner == owner
                    && self.player_alive(target)
                    && self.contacted_pact(owner, target).is_some()
                    && !self.at_war(owner, target)
                    && plan.countdown >= 0
            });
        let space_program = self.ai_space_commitment(owner);
        let space_research_goal = space_program
            .then(|| {
                SPACE_RESEARCH_GOALS
                    .into_iter()
                    .find(|&tech| !self.has_tech(owner, tech))
            })
            .flatten();
        if economic_crisis {
            economy += rules.crisis_economy_bonus;
        }
        if wars > 0 {
            military += rules.war_military_bonus;
        } else if preparing {
            military += rules.preparation_military_bonus;
        }
        if space_program {
            science += rules.space_science_bonus;
        }
        let posture = if economic_crisis {
            Posture::Recover
        } else if wars > 0 {
            Posture::Defend
        } else if preparing {
            Posture::Prepare
        } else if space_program {
            Posture::SpaceRace
        } else {
            Posture::Develop
        };
        StrategicPriorities {
            economy,
            science,
            military,
            posture,
            economic_crisis,
            wars,
            preparing,
            space_program,
            space_research_goal,
            projected_income,
            gold_reserve,
        }
    }

    pub(in crate::sim) fn strategic_research_want(
        &self,
        owner: usize,
        tech: Tech,
        want: f32,
        priorities: &StrategicPriorities,
        cities: usize,
    ) -> f32 {
        let percent = self.strategic_technology_percent(owner, tech, Some(priorities));
        // Existing negative advice stays negative. A small trait/need interest
        // lets a useful long-term goal enter the prerequisite propagation pass.
        let religious_interest = if want >= 0.0 {
            self.religion_research_interest(owner, tech, priorities)
        } else {
            0.0
        };
        religious_interest
            + want * percent as f32 / 100.0
            + if want >= 0.0 {
                cities as f32
                    * policy().research_interest_want as f32
                    * (percent - 100).max(0) as f32
                    / 100.0
            } else {
                0.0
            }
    }
}

// Unlock the production sites, then Apollo and the three part types.
const SPACE_RESEARCH_GOALS: [Tech; 4] = [
    Tech::COMPUTERS,
    Tech::SPACE_FLIGHT,
    Tech::ECOLOGY,
    Tech::SUPERCONDUCTOR,
];

pub(in crate::sim) fn space_min_city_shields() -> i32 {
    policy().space_min_city_shields
}

pub(in crate::sim) fn space_research_want() -> i32 {
    policy().space_research_want
}

pub(in crate::sim) fn reserve_refill_turns() -> i32 {
    policy().reserve_refill_turns
}

#[cfg(test)]
mod tests;
