//! AI forced-labor (population) hurrying.
//!
//! Despotism, Feudalism and Communism (`conquests.biq` GOVT `hurrying` = 1)
//! cannot hurry with gold, so without this pass the AI never hurried before
//! Monarchy. The costs are the Civ III rules in `Simulation::pop_rush_cost`
//! (one citizen per RULE `citizenValueInShields` missing shields) and the
//! whip resentment counted by `temporarily_unhappy` (RULE
//! `turnPenaltyForWhip` turns per citizen). Which cities and builds the AI
//! hurries is custom policy, recorded as such in AGENTS.md ("AI
//! pop-rushing"): no Civ III source defines it. The pass is shaped like
//! Freeciv's `dai_spend_gold` (ai/default/daicity.c): emergency defenders
//! first, then the rest by priority, skipping anything that completes
//! next turn anyway.

use super::{AiBuildChoice, City, Production, Simulation};
use crate::rules::native::LABOR_RULES;
use crate::sim::CityId;

/// Only cities at least this large are hurried with population.
const MIN_SIZE: i32 = 3;
/// Size a city keeps after the sacrifice (and, for a unit with a population
/// cost, after the unit is completed) on a routine hurry.
const ROUTINE_FLOOR: i32 = 2;
/// A routine hurry must save at least this many turns of production.
const MIN_TURNS_SAVED: i32 = 3;
/// Improvements are hurried only in cities at least this large.
const IMPROVEMENT_MIN_SIZE: i32 = 5;

/// What a hurried build is for, in descending priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::sim) enum PopRushClass {
    /// A city improvement.
    Improvement,
    /// A Settler-type founder or a Worker.
    Expansion,
    /// A combat unit (strength above 1) while at war or preparing for one,
    /// or a defender for a threatened city.
    War,
    /// A defender for an undefended city with an attacker a turn away.
    Defense,
}

/// Inputs of one pop-rush decision, gathered from the city as it would be
/// after the sacrifice.
#[derive(Clone, Copy, Debug)]
pub(in crate::sim) struct PopRushCandidate {
    pub(in crate::sim) class: PopRushClass,
    pub(in crate::sim) size: i32,
    /// Citizens the hurry costs (`pop_rush_cost`).
    pub(in crate::sim) citizens: i32,
    /// Population the finished unit takes (Settlers); zero for buildings.
    pub(in crate::sim) unit_pop_cost: i32,
    pub(in crate::sim) missing_shields: i32,
    pub(in crate::sim) shield_surplus: i32,
    /// Citizens already sacrificed inside the resentment window.
    pub(in crate::sim) recent_sacrifices: i32,
    /// The city after the sacrifice and a worker rearrangement.
    pub(in crate::sim) disorder_after: bool,
    pub(in crate::sim) food_surplus_after: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum PopRushRefusal {
    TooSmall,
    BelowFloor,
    Resentment,
    Disorder,
    Starvation,
    Wasteful,
    NotWorthIt,
}

/// Whether the AI hurries this build with population.
pub(in crate::sim) fn pop_rush_verdict(candidate: &PopRushCandidate) -> Result<(), PopRushRefusal> {
    let c = candidate;
    let emergency = c.class == PopRushClass::Defense;
    if c.size < MIN_SIZE {
        return Err(PopRushRefusal::TooSmall);
    }
    if c.class == PopRushClass::Improvement && c.size < IMPROVEMENT_MIN_SIZE {
        return Err(PopRushRefusal::TooSmall);
    }
    let after = c.size - c.citizens;
    let after_completion = after - c.unit_pop_cost;
    // A founder leaves its city at size one, as a natural completion would;
    // a defender in danger may also cut a city to one. Nothing kills a city.
    let floor = if emergency || c.unit_pop_cost > 0 {
        1
    } else {
        ROUTINE_FLOOR
    };
    if after < 1 || after_completion < floor || (!emergency && after < ROUTINE_FLOOR) {
        return Err(PopRushRefusal::BelowFloor);
    }
    // Each sacrificed citizen stays resentful for `turnPenaltyForWhip`
    // turns. Keep the resentful citizens to at most half the city.
    if !emergency && c.recent_sacrifices + c.citizens > (after / 2).max(1) {
        return Err(PopRushRefusal::Resentment);
    }
    if c.disorder_after {
        return Err(PopRushRefusal::Disorder);
    }
    if c.food_surplus_after < 0 {
        return Err(PopRushRefusal::Starvation);
    }
    if emergency {
        return Ok(());
    }
    // Use at least half of the last citizen's shields.
    let per_citizen = LABOR_RULES.citizen_value_in_shields;
    if c.citizens * per_citizen - c.missing_shields >= per_citizen / 2 {
        return Err(PopRushRefusal::Wasteful);
    }
    let turns_left = if c.shield_surplus > 0 {
        (c.missing_shields + c.shield_surplus - 1) / c.shield_surplus
    } else {
        i32::MAX
    };
    if turns_left < MIN_TURNS_SAVED {
        return Err(PopRushRefusal::NotWorthIt);
    }
    Ok(())
}

impl Simulation {
    /// Hurries AI production with population under a forced-labor
    /// government. Runs after gold spending, on the same cached choices.
    pub(in crate::sim) fn spend_ai_population(
        &mut self,
        owner: usize,
        choices: &std::collections::BTreeMap<CityId, AiBuildChoice>,
    ) {
        let strategy = self.strategic_priorities(owner);
        let at_war = strategy.wars > 0 || strategy.preparing;
        let city_count = self.player_cities_ordered(owner).count();
        let war_footing = self.ai_on_war_footing(owner);
        let mut candidates: Vec<(PopRushClass, f64, CityId)> = Vec::new();
        for city in self.player_cities_ordered(owner) {
            if self.pop_rush_cost(city).is_none() {
                continue;
            }
            let Some(class) = self.pop_rush_class(city, at_war, city_count, war_footing) else {
                continue;
            };
            let Some(candidate) = self.pop_rush_candidate(city, class) else {
                continue;
            };
            if pop_rush_verdict(&candidate).is_err() {
                continue;
            }
            let want = choices
                .get(&city.id)
                .filter(|choice| choice.production == city.production)
                .map_or(0.0, |choice| choice.want);
            candidates.push((class, want, city.id));
        }
        // Defenders first, then by class and want; ties keep city order.
        candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.total_cmp(&a.1)));
        for (_, _, id) in candidates {
            self.rush_production(owner, id);
        }
    }

    fn pop_rush_class(
        &self,
        city: &City,
        at_war: bool,
        city_count: usize,
        war_footing: bool,
    ) -> Option<PopRushClass> {
        match city.production {
            Production::Unit(kind) => {
                let stats = kind.stats();
                let defender = crate::sim::action_rules::unit_has_role(kind, "DefendGood")
                    || crate::sim::action_rules::unit_has_role(kind, "DefendOk");
                if defender {
                    let assessment = self.advisor_guard_city_assessment(city);
                    let grave = self.city_has_grave_danger(city);
                    // The gold spender's emergency override: an undefended
                    // city with an attacker a turn away.
                    if grave && assessment.defense == 0 {
                        return Some(PopRushClass::Defense);
                    }
                    // Otherwise a threatened city's defender is hurried under
                    // the routine limits, at war or not.
                    if grave || assessment.urgency > 1 {
                        return Some(PopRushClass::War);
                    }
                }
                if stats.can_found {
                    // The gold spender's founder limits.
                    return (city_count <= 6 && !war_footing).then_some(PopRushClass::Expansion);
                }
                if stats.can_work && !kind.is_military() {
                    return Some(PopRushClass::Expansion);
                }
                // Scouts and Warriors (strength 1) are not worth a citizen.
                let combatant = kind.is_military() && stats.attack.max(stats.defense) > 1;
                (combatant && at_war).then_some(PopRushClass::War)
            }
            Production::Building(_) => Some(PopRushClass::Improvement),
        }
    }

    /// The decision inputs for hurrying `city`'s current build, or `None`
    /// when the rules forbid it or it completes next turn anyway.
    pub(in crate::sim) fn pop_rush_candidate(
        &self,
        city: &City,
        class: PopRushClass,
    ) -> Option<PopRushCandidate> {
        let citizens = self.pop_rush_cost(city)?;
        let forecast = self.city_forecast(city);
        let missing = self.production_cost(city.owner, city.production) - city.build_progress();
        let surplus = forecast.build_rate(city, city.production);
        if missing <= surplus {
            return None;
        }
        let window = LABOR_RULES.turn_penalty_for_whip;
        let recent = city
            .pop_rushes
            .iter()
            .filter(|&&turn| self.turn - turn < window)
            .count() as i32;
        // The city as reduce_city_population leaves it: smaller, rearranged
        // by the city manager, and resentful for the sacrifice.
        let mut after = city.clone();
        after.size -= citizens;
        after.food = after.food.min(self.city_growth_box(&after));
        after.remove_citizen_assignments(citizens, self.map_wrap);
        after
            .pop_rushes
            .extend(std::iter::repeat_n(self.turn, citizens as usize));
        let occupied: std::collections::HashSet<_> = self
            .cities
            .iter()
            .filter(|other| other.id != city.id)
            .flat_map(|other| other.worked_tiles.iter().copied())
            .collect();
        let after = self.city_manager_result(&after, &occupied);
        let forecast_after = self.city_forecast(&after);
        let unit_pop_cost = match city.production {
            Production::Unit(kind) => kind.stats().pop_cost,
            Production::Building(_) => 0,
        };
        Some(PopRushCandidate {
            class,
            size: city.size,
            citizens,
            unit_pop_cost,
            missing_shields: missing,
            shield_surplus: surplus,
            recent_sacrifices: recent,
            disorder_after: forecast_after.disorder,
            food_surplus_after: forecast_after
                .food_surplus(after.size, forecast_after.support.food),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routine(class: PopRushClass) -> PopRushCandidate {
        PopRushCandidate {
            class,
            size: 6,
            citizens: 1,
            unit_pop_cost: 0,
            missing_shields: 18,
            shield_surplus: 4,
            recent_sacrifices: 0,
            disorder_after: false,
            food_surplus_after: 2,
        }
    }

    #[test]
    fn small_cities_are_never_hurried_with_population() {
        for class in [
            PopRushClass::Defense,
            PopRushClass::War,
            PopRushClass::Expansion,
            PopRushClass::Improvement,
        ] {
            let candidate = PopRushCandidate {
                size: 2,
                ..routine(class)
            };
            assert_eq!(pop_rush_verdict(&candidate), Err(PopRushRefusal::TooSmall));
        }
        let improvement = PopRushCandidate {
            size: 4,
            ..routine(PopRushClass::Improvement)
        };
        assert_eq!(
            pop_rush_verdict(&improvement),
            Err(PopRushRefusal::TooSmall)
        );
        assert_eq!(
            pop_rush_verdict(&routine(PopRushClass::Improvement)),
            Ok(())
        );
    }

    #[test]
    fn routine_hurries_keep_a_size_floor_and_founders_leave_one() {
        let war = PopRushCandidate {
            size: 3,
            citizens: 2,
            missing_shields: 38,
            ..routine(PopRushClass::War)
        };
        assert_eq!(pop_rush_verdict(&war), Err(PopRushRefusal::BelowFloor));
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                citizens: 1,
                missing_shields: 18,
                ..war
            }),
            Ok(())
        );
        let settler = PopRushCandidate {
            size: 4,
            unit_pop_cost: 2,
            ..routine(PopRushClass::Expansion)
        };
        assert_eq!(pop_rush_verdict(&settler), Ok(()));
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate { size: 3, ..settler }),
            Err(PopRushRefusal::BelowFloor)
        );
    }

    #[test]
    fn endangered_defenders_may_cut_deeper_but_never_kill_or_riot() {
        let defense = PopRushCandidate {
            size: 3,
            citizens: 2,
            missing_shields: 25,
            shield_surplus: 20,
            recent_sacrifices: 3,
            ..routine(PopRushClass::Defense)
        };
        // Deeper cut, past resentment, wasteful and nearly done: still taken.
        assert_eq!(pop_rush_verdict(&defense), Ok(()));
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                citizens: 3,
                ..defense
            }),
            Err(PopRushRefusal::BelowFloor)
        );
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                disorder_after: true,
                ..defense
            }),
            Err(PopRushRefusal::Disorder)
        );
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                food_surplus_after: -1,
                ..defense
            }),
            Err(PopRushRefusal::Starvation)
        );
    }

    #[test]
    fn accumulated_whip_resentment_limits_routine_hurries() {
        let war = routine(PopRushClass::War);
        // Size 6 keeps 5 citizens: at most two may be resentful.
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                recent_sacrifices: 1,
                ..war
            }),
            Ok(())
        );
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                recent_sacrifices: 2,
                ..war
            }),
            Err(PopRushRefusal::Resentment)
        );
        // A size-4 city may carry one sacrifice at a time.
        let small = PopRushCandidate { size: 4, ..war };
        assert_eq!(pop_rush_verdict(&small), Ok(()));
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                recent_sacrifices: 1,
                ..small
            }),
            Err(PopRushRefusal::Resentment)
        );
    }

    #[test]
    fn hurries_that_riot_or_starve_are_refused() {
        let war = routine(PopRushClass::War);
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                disorder_after: true,
                ..war
            }),
            Err(PopRushRefusal::Disorder)
        );
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                food_surplus_after: -1,
                ..war
            }),
            Err(PopRushRefusal::Starvation)
        );
    }

    #[test]
    fn routine_hurries_must_use_the_citizen_and_save_turns() {
        let war = routine(PopRushClass::War);
        // 1 citizen buys 20 shields: 9 missing wastes 11.
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                missing_shields: 9,
                shield_surplus: 1,
                ..war
            }),
            Err(PopRushRefusal::Wasteful)
        );
        // 18 missing at 6 a turn takes three turns: worth a citizen.
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                shield_surplus: 6,
                ..war
            }),
            Ok(())
        );
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                shield_surplus: 9,
                ..war
            }),
            Err(PopRushRefusal::NotWorthIt)
        );
        // A stalled city always gains.
        assert_eq!(
            pop_rush_verdict(&PopRushCandidate {
                shield_surplus: 0,
                ..war
            }),
            Ok(())
        );
    }
}
