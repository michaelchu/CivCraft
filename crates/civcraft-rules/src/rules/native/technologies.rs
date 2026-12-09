//! Technology catalog schema, validation and accessor.

use super::OnceLock;
use serde::Deserialize;

#[allow(
    dead_code,
    reason = "schema_version and source are required for strict TOML decoding but not read at runtime"
)]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechnologyCatalog {
    pub schema_version: u32,
    pub source: String,
    pub technologies: Vec<NativeTechnology>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeTechnology {
    pub id: String,
    /// Stable serialized `Tech` index, bound in `bindings.rs` rather than the TOML.
    #[serde(skip)]
    pub runtime_index: usize,
    pub name: String,
    #[serde(default)]
    pub display_name: Option<String>,
    pub cost: i32,
    pub era: i32,
    /// Card placement on the era's research screen; see `research_tree.rs`.
    #[serde(default)]
    pub position: Option<[i32; 2]>,
    /// Card size on that screen, `a` to `d`.
    #[serde(default)]
    pub card: Option<char>,
    #[serde(default)]
    pub prerequisites: Vec<String>,
    #[serde(default)]
    pub flags: Vec<String>,
    #[serde(default = "native_required_for_era")]
    pub required_for_era: bool,
    #[serde(default)]
    pub era_gate: Option<i32>,
}

fn native_required_for_era() -> bool {
    true
}

pub fn parse_technologies(source: &str) -> Result<TechnologyCatalog, String> {
    let mut catalog: TechnologyCatalog =
        toml::from_str(source).map_err(|error| error.to_string())?;
    for technology in &mut catalog.technologies {
        technology.runtime_index = super::bindings::technology_save_index(&technology.id)
            .ok_or_else(|| format!("technology {} has no saved index binding", technology.id))?;
    }
    crate::rules::technologies::validate(&catalog.technologies)?;
    Ok(catalog)
}

pub fn technologies() -> &'static TechnologyCatalog {
    static CATALOG: OnceLock<TechnologyCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        parse_technologies(include_str!(
            "../../../../../data/rulesets/civcraft/content/technologies.toml"
        ))
        .unwrap_or_else(|error| panic!("invalid native technology catalog: {error}"))
    })
}
