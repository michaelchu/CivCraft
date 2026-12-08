//! Civ III Great Leader creation odds, loaded from the native settlement rules.
//!
//! Each value is the denominator of a "1 in N" chance per eligible kill. They
//! come from the community guide for Civ III patch 1.29f and live in data so
//! they can be tuned without code changes.

use crate::rules::native::NativeGreatLeaderRules;
use std::sync::OnceLock;

/// The validated native Great Leader odds (one definition, no mirror).
pub(crate) type GreatLeaderSettings = NativeGreatLeaderRules;

impl GreatLeaderSettings {
    pub(crate) fn campaign() -> &'static Self {
        static VALIDATED: OnceLock<()> = OnceLock::new();
        let native = &crate::rules::native::settlements().great_leader;
        VALIDATED.get_or_init(|| {
            assert!(native.cities_per_army > 0);
            assert!(native.attack_denominator > 0);
            assert!(native.attack_heroic_epic_denominator > 0);
            assert!(native.defense_denominator > 0);
            assert!(native.defense_heroic_epic_denominator > 0);
            assert!((0..=100).contains(&native.min_victory_strength_percent));
            assert!((0..=100).contains(&native.scientific_leader_percent));
            assert!((0..=100).contains(&native.scientific_leader_trait_percent));
        });
        native
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn great_leader_odds_match_the_design() {
        let settings = GreatLeaderSettings::campaign();
        assert_eq!(settings.attack_denominator, 16);
        assert_eq!(settings.attack_heroic_epic_denominator, 12);
        assert_eq!(settings.defense_denominator, 32);
        assert_eq!(settings.defense_heroic_epic_denominator, 24);
        assert_eq!(settings.min_victory_strength_percent, 50);
        assert_eq!(settings.scientific_leader_percent, 3);
        assert_eq!(settings.scientific_leader_trait_percent, 5);
    }
}
