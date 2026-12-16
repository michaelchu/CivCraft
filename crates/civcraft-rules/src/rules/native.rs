//! Native TOML content for the CivCraft campaign.
//!
//! Catalogs decode directly into native definitions. Import records and BIQ
//! provenance are not required to construct or validate campaign rules.
//!
//! Each catalog lives in its own submodule with its schema, validation and
//! cached accessor; this module re-exports them so callers keep one path.

use std::sync::OnceLock;

mod bindings;
mod buildings;
mod civilizations;
mod culture;
mod economy;
mod experience;
mod governments;
mod policies;
mod settlements;
mod technologies;
mod units;
mod waste;

pub use buildings::*;
pub use civilizations::*;
pub use culture::*;
pub use economy::*;
pub use experience::*;
pub use governments::*;
pub use policies::*;
pub use settlements::*;
pub use technologies::*;
pub use units::*;
pub use waste::*;

fn validate_ids<'a>(ids: impl Iterator<Item = &'a str>, kind: &str) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        if id.is_empty() || !seen.insert(id) {
            return Err(format!("empty or duplicate native {kind} ID {id:?}"));
        }
    }
    Ok(())
}

/// Unified native content package validating every editable TOML file together.
#[cfg(test)]
pub struct ContentRuleset {
    pub units: UnitCatalog,
    pub civilizations: CivilizationCatalog,
    pub buildings: BuildingCatalog,
    pub technologies: TechnologyCatalog,
    pub experience: ExperienceCatalog,
    pub religion: ReligionCatalog,
}

#[cfg(test)]
impl ContentRuleset {
    pub fn load_from_directory(content_dir: &std::path::Path) -> Result<Self, String> {
        let read = |name: &str| {
            std::fs::read_to_string(content_dir.join(name))
                .map_err(|error| format!("failed to read {name}: {error}"))
        };
        let technologies = parse_technologies(&read("technologies.toml")?)?;
        let civilizations = parse_civilizations(&read("civilizations.toml")?)?;
        let units = parse_units(&read("units.toml")?, &technologies, &civilizations)?;
        let buildings = parse_buildings(&read("buildings.toml")?, &technologies)?;
        let experience = parse_experience(&read("experience_levels.toml")?)?;
        let religion = super::policies::parse_religion(&read("religion.toml")?, &technologies)?;
        Ok(Self {
            units,
            civilizations,
            buildings,
            technologies,
            experience,
            religion,
        })
    }
}

#[cfg(test)]
mod tests;
