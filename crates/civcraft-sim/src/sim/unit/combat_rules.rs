//! Cached access to the selected ruleset's combat settings.

use crate::rules::engine_rules::CombatRulesetSettings;

pub(in crate::sim) fn selected() -> &'static CombatRulesetSettings {
    &CombatRulesetSettings::CAMPAIGN
}

pub(in crate::sim) use crate::rules::engine_rules::POWER_FACTOR;

/// Divisor of the AI's unit ratings: Freeciv `ai/default/daiunit.h`
/// `POWER_DIVIDER` (`POWER_FACTOR * 3`).
pub(in crate::sim) const AI_POWER_DIVIDER: i32 = POWER_FACTOR * 3;

/// How many [`POWER_FACTOR`] power units one point of the defense of a city's
/// citizens, buildings and walls, or of a tile's improvements, is worth
/// against a bombardment.
pub(in crate::sim) const OBJECT_STRENGTH: i32 = POWER_FACTOR / 10;

/// The AI's rating of a unit (Freeciv daiunit.c): power × hit points ×
/// firepower, over [`AI_POWER_DIVIDER`].
pub(in crate::sim) fn unit_rating(power: i32, hp: i32, firepower: i32) -> i32 {
    power * hp * firepower / AI_POWER_DIVIDER
}
