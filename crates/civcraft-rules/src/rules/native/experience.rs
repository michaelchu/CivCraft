//! Experience level catalog.

use super::{OnceLock, validate_ids};
use serde::Deserialize;

#[allow(
    dead_code,
    reason = "schema_version and source are required for strict TOML decoding but not read at runtime"
)]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperienceCatalog {
    pub schema_version: u32,
    pub source: String,
    pub levels: Vec<NativeExperienceLevel>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeExperienceLevel {
    pub id: String,
    pub name: String,
    pub base_hit_points: i32,
    pub retreat_bonus_percent: i32,
    pub promotion_chance_per_mille: i32,
    pub default_rank: bool,
}

pub fn parse_experience(source: &str) -> Result<ExperienceCatalog, String> {
    let catalog: ExperienceCatalog = toml::from_str(source).map_err(|error| error.to_string())?;
    validate_ids(
        catalog.levels.iter().map(|level| level.id.as_str()),
        "experience level",
    )?;
    Ok(catalog)
}

pub fn experience() -> &'static ExperienceCatalog {
    static CATALOG: OnceLock<ExperienceCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        parse_experience(include_str!(
            "../../../../../data/rulesets/civcraft/content/experience_levels.toml"
        ))
        .unwrap_or_else(|error| panic!("invalid native experience TOML: {error}"))
    })
}
