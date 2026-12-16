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
