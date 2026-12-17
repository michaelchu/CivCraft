//! CivCraft's campaign engine settings, owned directly by the code.
//!
//! The values are fixed for the campaign, so they are compile-time constants.
//! Each comment names the pinned Freeciv `civ2civ3` ruleset section or server
//! setting the value comes from, and the Freeciv engine default where the
//! ruleset leaves a setting unspecified.

use super::CalendarSettings;
use std::sync::OnceLock;

/// `game.ruleset [civstyle] init_city_radius_sq`: the radius of a new city's
/// work area, as a squared distance.
pub const INITIAL_CITY_RADIUS_SQ: i64 = 5;

/// `terrain.ruleset [parameters] move_fragments`: the fragments in one whole
/// movement point. Road `move_cost` values are already in these fragments.
pub const MOVE_FRAGMENTS: i32 = 6;

/// `terrain.ruleset [parameters] igter_cost`: the move fragments one step
/// costs a unit that ignores terrain (`IgTer`).
pub const IGTER_COST: i32 = 2;

/// The scale of attack and defense strengths. One bonus percent of a unit's
/// attack or defense is one unit of strength, so Civ III's
/// `strength × (100 + bonuses)` is held exactly.
pub const POWER_FACTOR: i32 = 100;

impl CalendarSettings {
    /// `game.ruleset [calendar]`.
    pub fn campaign() -> &'static Self {
        static SETTINGS: OnceLock<CalendarSettings> = OnceLock::new();
        SETTINGS.get_or_init(|| Self {
            start_year: -4000,
            skip_year_0: true,
            fragments_per_year: 0,
            positive_label: "CE".to_owned(),
            negative_label: "BCE".to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_runs_from_4000_bce_without_a_year_zero() {
        let calendar = CalendarSettings::campaign();
        assert_eq!(calendar.start_year, -4000);
        assert!(calendar.skip_year_0);
        assert_eq!(calendar.fragments_per_year, 0);
        assert_eq!(
            (
                calendar.positive_label.as_str(),
                calendar.negative_label.as_str()
            ),
            ("CE", "BCE")
        );
    }
}
