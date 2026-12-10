//! Cached access to the selected ruleset's combat settings.

use crate::rules::engine_rules::CombatRulesetSettings;

pub(in crate::sim) fn selected() -> &'static CombatRulesetSettings {
    &CombatRulesetSettings::CAMPAIGN
}

pub(in crate::sim) use crate::rules::engine_rules::POWER_FACTOR;

/// Divisor of the AI's unit ratings: Freeciv `ai/default/daiunit.h`
/// `POWER_DIVIDER` (`POWER_FACTOR * 3`).
pub(in crate::sim) const AI_POWER_DIVIDER: i32 = POWER_FACTOR * 3;

/// The AI's rating of a unit (Freeciv daiunit.c): power × hit points ×
/// firepower, over [`AI_POWER_DIVIDER`].
pub(in crate::sim) fn unit_rating(power: i32, hp: i32, firepower: i32) -> i32 {
    power * hp * firepower / AI_POWER_DIVIDER
}

/// Exact binomial probability that the attacker wins a Civ III combat
/// (`P(attacker hit) = A / (A + D)`, 1 HP lost per hit).
pub(in crate::sim) fn combat_win_chance(
    attack_strength: i32,
    attacker_hp: i32,
    defense_strength: i32,
    defender_hp: i32,
) -> f64 {
    if attacker_hp <= 0 {
        return 0.0;
    }
    if defender_hp <= 0 {
        return 1.0;
    }
    let total_strength = attack_strength + defense_strength;
    let attacker_round_loss = if total_strength <= 0 {
        0.5
    } else {
        defense_strength as f64 / total_strength as f64
    };
    let defender_round_loss = 1.0 - attacker_round_loss;

    let mut binomial_term = defender_round_loss.powi(defender_hp.saturating_sub(1));
    let mut accumulated = binomial_term;
    for lost_rounds in 1..attacker_hp {
        let series_length = lost_rounds + defender_hp - 1;
        binomial_term *= series_length as f64;
        binomial_term /= lost_rounds as f64;
        binomial_term *= attacker_round_loss;
        accumulated += binomial_term;
    }
    (accumulated * defender_round_loss).clamp(0.0, 1.0)
}
