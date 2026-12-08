//! CivCraft's ruleset-backed tuning for the Freeciv settler advisor.
//!
//! These include ported Freeciv AI values and explicit CivCraft balance tuning.
//! They live in the selected CivCraft ruleset so scenario or balance variants
//! can tune them without editing the algorithm.

use crate::rules::native::NativeSettlementAi;
use std::sync::OnceLock;

/// The validated native settler-advisor tuning (one definition, no mirror).
pub(crate) type SettlementAiSettings = NativeSettlementAi;

impl SettlementAiSettings {
    pub(crate) fn campaign() -> &'static Self {
        static SETTINGS: OnceLock<()> = OnceLock::new();
        let native = &crate::rules::native::settlements().ai;
        SETTINGS.get_or_init(|| {
            assert!(native.growth_potential_deemphasis > 0);
            assert!(native.preferred_land_tiles_per_city > 0);
            assert!(native.expansion_cost_priority >= 0);
            assert!(native.free_expansion_cities >= 0);
            assert!(native.discount_period > 0);
            assert!(native.wonder_city_min_cities >= 0);
            assert!(native.wonder_city_pop_founder_divisor > 0);
            assert!(native.wonder_city_other_founder_divisor > 0);
            assert!(native.expansionist_trait_baseline > 0);
            assert!(native.ferry_cost_divisor > 0);
        });
        native
    }
}
