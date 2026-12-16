//! How a computer nation chooses its government, as in Conquests (AI-01).

use crate::rules::native::{CivTrait, CorruptionClass};
use crate::sim::action_rules::SimulationRequirementContext;
use crate::sim::government::{GovernmentAdvisorCache, observation};
use crate::sim::{EffectKind, Government, Simulation, Tech, trace};

/// Average war weariness from which Democracy is no choice.
const WEARY_AVERAGE: i64 = 90;
/// Turns without a review after a revolution, besides the anarchy.
const REVIEW_DELAY: i32 = 16;

/// How much one war weighs at these war weariness points.
fn war_weight(points: i32) -> i32 {
    match points {
        ..=30 => 0,
        31..=60 => 1,
        61..=120 => 2,
        _ => 4,
    }
}

/// An eighth up for a favorite government, down for a shunned one. A score
/// below zero moves the same way.
fn lean(score: i32, favorite: bool) -> i32 {
    if (score > 0) == favorite {
        score * 9 / 8
    } else {
        score * 7 / 8
    }
}

/// What the odds of a review depend on (`0x446800`).
struct Review<'a> {
    golden_age: bool,
    religious: bool,
    plans_war: bool,
    /// The current government's war weariness level.
    weariness: i32,
    /// The points about each enemy.
    wars: &'a [i32],
}

impl Review<'_> {
    /// A review comes once in this many turns.
    fn odds(&self) -> i32 {
        let mut odds = if self.golden_age { 128 } else { 64 };
        if self.wars.is_empty() && !self.plans_war {
            odds /= 2;
        }
        if self.religious {
            odds /= 2;
        }
        if self.weariness > 0 {
            for &points in self.wars {
                odds /= (war_weight(points) * self.weariness).max(1);
            }
        } else {
            odds *= self.wars.len() as i32 + 1;
        }
        odds.max(1)
    }
}

impl Simulation {
    pub(in crate::sim) fn government_available(
        &self,
        owner: usize,
        government: Government,
    ) -> bool {
        self.government_requirements_met(owner, government)
    }

    /// The points of `owner` about each nation it is at war with.
    fn points_about_enemies(&self, owner: usize) -> Vec<i32> {
        let points = &self.diplomacy.weariness.points;
        self.war_enemies(owner)
            .map(|enemy| points.get(&(owner, enemy)).copied().unwrap_or(0))
            .collect()
    }

    /// What `government` is worth to `owner` (`0x4464c0`), `None` when barred.
    pub(in crate::sim) fn government_score(
        &self,
        owner: usize,
        government: Government,
    ) -> Option<i32> {
        let rule = government.native_record()?;
        if rule.war_weariness == 2 && self.average_war_weariness(owner) >= WEARY_AVERAGE {
            return None;
        }
        let mut per_city = rule.military_police_limit
            + match rule.corruption {
                CorruptionClass::Minimal => 12,
                CorruptionClass::Nuisance => 8,
                CorruptionClass::Problematic | CorruptionClass::Communal => 4,
                CorruptionClass::Rampant => 2,
                CorruptionClass::Catastrophic => 0,
            };
        let tile_penalty = SimulationRequirementContext::for_player_at(self, owner, None)
            .with_government(government)
            .with_output_type("Shield")
            .effect_i32(EffectKind::OutputPenaltyTile);
        if tile_penalty == 0 {
            per_city += 8;
        }
        if government.has_flag("CommerceBonus") {
            per_city += 8;
        }
        for points in self.points_about_enemies(owner) {
            per_city -= 2 * war_weight(points) * rule.war_weariness;
        }
        let cities = self.cities_owned_by(owner).count() as i32;
        let buildings: i32 = self
            .cities_owned_by(owner)
            .map(|city| self.building_upkeep_under(city, government))
            .sum();
        let units = self
            .national_unit_gold_upkeep_for_government(owner, government)
            .total();
        let mut score = per_city * cities - units - buildings;
        if let Some((favorite, shunned)) = self.players[owner]
            .civilization_id
            .as_deref()
            .and_then(crate::rules::civilizations::favorite_and_shunned_governments)
        {
            if rule.name == favorite {
                score = lean(score, true);
            }
            if rule.name == shunned {
                score = lean(score, false);
            }
        }
        Some(score)
    }

    /// The first government with the highest score (`0x4466f0`).
    pub(in crate::sim) fn best_government(&self, owner: usize) -> Government {
        let mut best = (i32::MIN, self.players[owner].government);
        for &government in Government::targets() {
            if self.government_available(owner, government)
                && let Some(score) = self.government_score(owner, government)
                && score > best.0
            {
                best = (score, government);
            }
        }
        best.1
    }

    fn government_review_odds(&self, owner: usize) -> i32 {
        Review {
            golden_age: self.in_golden_age(owner),
            religious: self.is_religious(owner),
            plans_war: self.prepares_war(owner),
            weariness: self.players[owner].government.war_weariness(),
            wars: &self.points_about_enemies(owner),
        }
        .odds()
    }

    fn is_religious(&self, owner: usize) -> bool {
        self.ai_civilization(owner)
            .is_some_and(|civ| civ.has_trait(CivTrait::Religious))
    }

    /// The turn's chance that a computer nation thinks about its government
    /// (`0x446800`).
    pub(in crate::sim) fn review_ai_government(&mut self, owner: usize) {
        if self.government_change_barred(owner) {
            return;
        }
        let odds = self.government_review_odds(owner);
        if self.rand_below(odds) == 0 {
            self.reconsider_ai_government(owner);
        }
    }

    /// A computer nation that receives an advance some government requires
    /// thinks about its government at once, without the turn's chance
    /// (`0x56df58`).
    pub(in crate::sim) fn review_government_after_advance(&mut self, owner: usize, tech: Tech) {
        let opens_government = Government::targets()
            .iter()
            .any(|government| government.requirement() == Some(tech));
        if opens_government && self.is_classic(owner) {
            self.reconsider_ai_government(owner);
        }
    }

    /// Whether the delay after a revolution, or Anarchy, rules out a change.
    fn government_change_barred(&self, owner: usize) -> bool {
        let cache = self.ai.memory.government_cache.get(&owner);
        cache.is_some_and(|cache| self.turn < cache.next_evaluation)
            || self.players[owner].government == Government::during_revolution()
    }

    /// Starts a revolution if another government is better (`0x446760`). What
    /// follows is chosen when the anarchy ends.
    pub(in crate::sim) fn reconsider_ai_government(&mut self, owner: usize) {
        if self.government_change_barred(owner) {
            return;
        }
        let advice = self.government_advice(owner);
        let best = self.best_government(owner);
        let revolts = best != self.players[owner].government && self.begin_revolution(owner);
        let outcome = if revolts {
            "revolution_started"
        } else {
            "retained"
        };
        self.trace_government_decision(advice, best, outcome);
        if !revolts {
            return;
        }
        if !self.is_religious(owner) {
            let ends = self.players[owner].revolution_turn.unwrap_or(self.turn);
            self.ai.memory.government_cache.insert(
                owner,
                GovernmentAdvisorCache {
                    evaluated_turn: self.turn,
                    next_evaluation: ends + REVIEW_DELAY + 1,
                    scores: Vec::new(),
                },
            );
        }
        // Without anarchy the choice is due at once.
        self.choose_ai_government(owner);
    }

    /// Takes the best government once the anarchy is over.
    pub(in crate::sim) fn choose_ai_government(&mut self, owner: usize) {
        if !self.government_choice_due(owner) {
            return;
        }
        let advice = self.government_advice(owner);
        let best = self.best_government(owner);
        self.change_government(owner, best);
        self.trace_government_decision(advice, best, "adopted");
    }

    fn government_advice(&self, owner: usize) -> Option<observation::GovernmentSnapshot> {
        self.trace
            .wants::<observation::GovernmentDecision>()
            .then(|| self.observe_government(owner))
    }

    fn trace_government_decision(
        &mut self,
        advice: Option<observation::GovernmentSnapshot>,
        selected: Government,
        outcome: &str,
    ) {
        if let Some(advice) = advice {
            let owner = advice.owner;
            self.trace.emit(
                self.turn,
                || vec![trace::Entity::Civilization(owner)],
                || observation::GovernmentDecision {
                    advice,
                    selected,
                    outcome: outcome.into(),
                },
            );
        }
    }
}

#[cfg(test)]
mod tests;
