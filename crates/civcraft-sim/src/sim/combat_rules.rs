//! Cached access to the selected ruleset's combat settings.

use crate::rules::engine_rules::CombatRulesetSettings;

pub(super) fn selected() -> &'static CombatRulesetSettings {
    &CombatRulesetSettings::CAMPAIGN
}

/// Freeciv combat power scale (`POWER_FACTOR` in common/combat.h).
pub(super) const POWER_FACTOR: i32 = 10;
pub(super) const CITY_DEFEND_BONUS: i32 = 50;
pub(super) const LARGE_CITY_DEFEND_BONUS: i32 = 50;
pub(super) const LARGE_CITY_SIZE: i32 = 9;
pub(super) const FORTIFY_DEFENSE_BONUS: i32 = 50;

/// The AI's rating of a unit (Freeciv daiunit.c): power × hit points ×
/// firepower, over `POWER_FACTOR * 3`.
pub(super) fn unit_rating(power: i32, hp: i32, firepower: i32) -> i32 {
    power * hp * firepower / (POWER_FACTOR * 3)
}

// common/combat.c:win_chance. This is the probability that the attacker
// scores every required hit before the defender does, including unequal HP
// and firepower. The native defender-selection path uses this exact result.
pub(super) fn combat_win_chance(
    attack_strength: i32,
    attacker_hp: i32,
    attacker_firepower: i32,
    defense_strength: i32,
    defender_hp: i32,
    defender_firepower: i32,
) -> f64 {
    let attacker_rounds_to_lose = (attacker_hp + defender_firepower - 1) / defender_firepower;
    let defender_rounds_to_lose = (defender_hp + attacker_firepower - 1) / attacker_firepower;
    let total_strength = attack_strength + defense_strength;
    let attacker_round_loss = if total_strength == 0 {
        0.5
    } else {
        defense_strength as f64 / total_strength as f64
    };
    let defender_round_loss = 1.0 - attacker_round_loss;

    let mut binomial_term = defender_round_loss.powi(defender_rounds_to_lose.saturating_sub(1));
    let mut accumulated = binomial_term;
    for lost_rounds in 1..attacker_rounds_to_lose {
        let series_length = lost_rounds + defender_rounds_to_lose - 1;
        binomial_term *= series_length as f64;
        binomial_term /= lost_rounds as f64;
        binomial_term *= attacker_round_loss;
        accumulated += binomial_term;
    }
    (accumulated * defender_round_loss).clamp(0.0, 1.0)
}
