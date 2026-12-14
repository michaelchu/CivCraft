//! Accessors for AI strategy, diplomacy, vassalage and religion catalogs.

use super::{OnceLock, technologies};

pub use crate::rules::policies::{
    ClausePolicy, DiplomacyCatalog, FaithDefinition, GovernmentSituationCatalog, NegotiationPolicy,
    RelationshipPolicy, ReligionCatalog, ReligionId, StrategyCatalog, VassalageCatalog,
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

pub fn religion() -> &'static ReligionCatalog {
    static CATALOG: OnceLock<ReligionCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        crate::rules::policies::parse_religion(
            include_str!("../../../../../data/rulesets/civcraft/content/religion.toml"),
            technologies(),
        )
        .unwrap_or_else(|error| panic!("invalid native religion rules: {error}"))
    })
}

pub fn government_situation() -> &'static GovernmentSituationCatalog {
    static CATALOG: OnceLock<GovernmentSituationCatalog> = OnceLock::new();
    CATALOG.get_or_init(crate::rules::policies::default_government_situation)
}
