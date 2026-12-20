//! Campaign units and calendar conventions.

use super::CalendarSettings;
use std::sync::OnceLock;

/// Existing saves store movement in sixths. Conquests RULE permits three
/// road steps per move, so one third is two stored fragments.
pub const MOVE_FRAGMENTS: i32 = 6;
pub const ROAD_STEP: i32 = MOVE_FRAGMENTS / 3;

/// The scale of attack and defense strengths. One bonus percent of a unit's
/// attack or defense is one unit of strength, so Civ III's
/// `strength × (100 + bonuses)` is held exactly.
pub const POWER_FACTOR: i32 = 100;

impl CalendarSettings {
    /// The campaign starts in 4000 BCE.
    pub fn campaign() -> &'static Self {
        static SETTINGS: OnceLock<CalendarSettings> = OnceLock::new();
        SETTINGS.get_or_init(|| Self {
            start_year: -4000,
            positive_label: "CE".to_owned(),
            negative_label: "BCE".to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_starts_in_4000_bce() {
        let calendar = CalendarSettings::campaign();
        assert_eq!(calendar.start_year, -4000);
        assert_eq!(
            (
                calendar.positive_label.as_str(),
                calendar.negative_label.as_str()
            ),
            ("CE", "BCE")
        );
    }
}
