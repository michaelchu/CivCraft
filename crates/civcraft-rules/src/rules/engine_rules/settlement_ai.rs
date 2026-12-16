//! When a computer nation starts to keep one city for wonders.

use crate::rules::native::NativeSettlementAi;
use std::sync::OnceLock;

pub type SettlementAiSettings = NativeSettlementAi;

impl SettlementAiSettings {
    pub fn campaign() -> &'static Self {
        static SETTINGS: OnceLock<()> = OnceLock::new();
        let native = &crate::rules::native::settlements().ai;
        SETTINGS.get_or_init(|| {
            assert!(native.wonder_city_min_cities >= 0);
        });
        native
    }
}
