//! Accessors for AI strategy, diplomacy and vassalage catalogs.

use super::OnceLock;

pub use crate::rules::policies::{
    ClausePolicy, DiplomacyCatalog, NegotiationPolicy, StrategyCatalog, VassalageCatalog,
};

pub fn strategy() -> &'static StrategyCatalog {
    static CATALOG: OnceLock<StrategyCatalog> = OnceLock::new();
    CATALOG.get_or_init(crate::rules::policies::default_strategy)
}

pub fn diplomacy() -> &'static DiplomacyCatalog {
    static CATALOG: OnceLock<DiplomacyCatalog> = OnceLock::new();
    CATALOG.get_or_init(crate::rules::policies::default_diplomacy)
}

pub fn vassalage() -> &'static VassalageCatalog {
    static CATALOG: OnceLock<VassalageCatalog> = OnceLock::new();
    CATALOG.get_or_init(crate::rules::policies::default_vassalage)
}
