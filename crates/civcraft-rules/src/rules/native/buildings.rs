//! Building catalog schema, requirement resolution and accessors.

use super::{OnceLock, TechnologyCatalog, technologies, validate_ids};
use serde::Deserialize;

/// Resource names a building requirement may target, in resolved-index order.
const RESOURCE_TARGETS: [&str; 9] = [
    "Aluminum",
    "Coal",
    "Horses",
    "Iron",
    "Oil",
    "Rubber",
    "Saltpeter",
    "Uranium",
    "Ivory",
];

#[allow(
    dead_code,
    reason = "schema_version and source are required for strict TOML decoding but not read at runtime"
)]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingCatalog {
    pub schema_version: u32,
    pub source: String,
    #[serde(default)]
    pub rules: Vec<NativeBuildingRule>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeBuildingRule {
    pub id: String,
    #[serde(skip)]
    pub legacy_runtime_index: usize,
    pub name: String,
    pub genus: crate::rules::Genus,
    pub cost: i32,
    pub upkeep: i32,
    #[serde(default)]
    pub culture_per_turn: i32,
    /// BIQ BLDG `pollution`: pollution points this improvement adds to its city.
    #[serde(default)]
    pub pollution: i32,
    /// BIQ BLDG flag `tradeInstallation`: Smith's Trading Company pays this
    /// improvement's upkeep.
    #[serde(default)]
    pub trade_installation: bool,
    /// BIQ BLDG flag `touristAttraction` (Civilopedia `GCON_Tourist_Attraction`).
    #[serde(default)]
    pub tourist_attraction: bool,
    /// BIQ BLDG `gainOnContinent`: the id of the improvement this wonder gives
    /// its owner's cities on its landmass.
    pub gain_on_continent: Option<String>,
    #[serde(default)]
    pub requirements: Vec<NativeBuildingRequirement>,
    #[serde(default)]
    pub obsolete: Vec<NativeBuildingRequirement>,
    #[serde(default)]
    pub flags: Vec<String>,
    #[serde(default)]
    pub selected_obsolescence: bool,
    /// Trait flags of the Conquests `BLDG` record ("other characteristics",
    /// `conquests.biq`). A civilization with one of these traits builds a
    /// regular improvement for less (Civilopedia `GCON_Strengths`).
    #[serde(default)]
    pub traits: Vec<super::CivTrait>,
}

/// Requirement vocabulary accepted in `buildings.toml`; an unknown name is a
/// parse error rather than a later string mismatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum NativeRequirementKind {
    Tech,
    Improvement,
    River,
    /// What stands in for an Aqueduct: see `world::has_fresh_water`.
    FreshWater,
    Sea,
    Water,
    MinSize,
    /// Half the map size's optimal number of cities (the Forbidden Palace).
    OwnerHalfOptimalCities,
    /// The government named by `target`.
    Government,
    OwnerArmyCount,
    OwnerBuildingCount,
    Resource,
    /// BIQ BLDG flag `goodsMustBeInCityRadius`.
    ResourceInCityRadius,
    OwnerArmyVictory,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeBuildingRequirement {
    pub target: Option<String>,
    pub kind: NativeRequirementKind,
    #[serde(default)]
    pub value: i32,
    #[serde(default)]
    #[serde(rename = "count", alias = "second_value")]
    pub second_value: i32,
    pub present: bool,
}

pub fn parse_buildings(
    source: &str,
    technologies: &TechnologyCatalog,
) -> Result<BuildingCatalog, String> {
    let mut catalog: BuildingCatalog = toml::from_str(source).map_err(|error| error.to_string())?;
    validate_ids(
        catalog.rules.iter().map(|rule| rule.id.as_str()),
        "building",
    )?;
    for (index, rule) in catalog.rules.iter_mut().enumerate() {
        rule.legacy_runtime_index = index;
    }
    let building_ids: std::collections::HashMap<String, usize> = catalog
        .rules
        .iter()
        .map(|rule| (rule.id.clone(), rule.legacy_runtime_index))
        .collect();
    // Validate each requirement and resolve its named target to a runtime
    // index once, for every consumer including advisors that inspect the
    // native requirement records directly rather than BuildingData.
    for rule in &mut catalog.rules {
        let rule_id = rule.id.clone();
        if let Some(gained) = &rule.gain_on_continent
            && !building_ids.contains_key(gained)
        {
            return Err(format!("unknown gain_on_continent target in {rule_id}"));
        }
        for requirement in rule.requirements.iter_mut().chain(&mut rule.obsolete) {
            resolve_requirement(&rule_id, requirement, technologies, &building_ids)?;
        }
    }
    Ok(catalog)
}

fn resolve_requirement(
    rule_id: &str,
    requirement: &mut NativeBuildingRequirement,
    technologies: &TechnologyCatalog,
    building_ids: &std::collections::HashMap<String, usize>,
) -> Result<(), String> {
    let target = requirement.target.as_deref();
    let resolved = match requirement.kind {
        NativeRequirementKind::Tech => Some(
            target
                .and_then(|id| crate::rules::technologies::runtime_index_in(technologies, id))
                .ok_or_else(|| format!("unknown technology target in {rule_id}"))?,
        ),
        NativeRequirementKind::Improvement | NativeRequirementKind::OwnerBuildingCount => Some(
            target
                .and_then(|id| building_ids.get(id).copied())
                .ok_or_else(|| format!("unknown building target in {rule_id}"))?,
        ),
        NativeRequirementKind::Government => Some(
            target
                .and_then(|id| {
                    super::governments()
                        .governments
                        .iter()
                        .position(|government| government.government == id)
                })
                .ok_or_else(|| format!("unknown government target in {rule_id}"))?,
        ),
        NativeRequirementKind::Resource | NativeRequirementKind::ResourceInCityRadius => Some(
            target
                .and_then(|id| RESOURCE_TARGETS.iter().position(|name| *name == id))
                .ok_or_else(|| format!("unknown resource target in {rule_id}"))?,
        ),
        NativeRequirementKind::River
        | NativeRequirementKind::FreshWater
        | NativeRequirementKind::Sea
        | NativeRequirementKind::Water
        | NativeRequirementKind::MinSize
        | NativeRequirementKind::OwnerHalfOptimalCities
        | NativeRequirementKind::OwnerArmyVictory
        | NativeRequirementKind::OwnerArmyCount => {
            if target.is_some() {
                return Err(format!("unexpected named target in {rule_id}"));
            }
            None
        }
    };
    if requirement.value < 0 || requirement.second_value < 0 {
        return Err(format!("negative building requirement in {rule_id}"));
    }
    if let Some(index) = resolved {
        requirement.value =
            i32::try_from(index).map_err(|_| "resolved rule index overflows i32")?;
    }
    Ok(())
}

pub fn buildings() -> &'static BuildingCatalog {
    static CATALOG: OnceLock<BuildingCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        parse_buildings(
            include_str!("../../../../../data/rulesets/civcraft/content/buildings.toml"),
            technologies(),
        )
        .unwrap_or_else(|error| panic!("invalid native buildings TOML: {error}"))
    })
}

pub fn building_rule(runtime_index: usize) -> Option<&'static NativeBuildingRule> {
    // `parse_buildings` assigns `legacy_runtime_index` from the rule's position.
    buildings().rules.get(runtime_index)
}
