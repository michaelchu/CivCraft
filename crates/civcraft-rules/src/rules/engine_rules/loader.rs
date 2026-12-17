use crate::rules::engine_rules::RequirementKind;
use crate::rules::unit_capabilities::UnitClassFlag;
use crate::rules::{Building, Tech};
use crate::world::Terrain;

use super::{Requirement, RequirementValue, ResolvedRequirementValue};

pub(super) fn resolve_requirements(requirements: &mut [Requirement]) {
    for requirement in requirements {
        assert!(
            requirement_value_is_valid(requirement),
            "Invalid extra requirement {requirement:?}"
        );
        let RequirementValue::String(name) = &requirement.name else {
            continue;
        };
        let resolved = match requirement.kind {
            RequirementKind::Tech => resolve_tech(name).map(ResolvedRequirementValue::Tech),
            RequirementKind::Building => {
                resolve_building(name).map(ResolvedRequirementValue::Building)
            }
            RequirementKind::Terrain => {
                resolve_terrain(name).map(ResolvedRequirementValue::Terrain)
            }
            RequirementKind::UnitClassFlag => {
                UnitClassFlag::from_name(name).map(ResolvedRequirementValue::UnitClassFlag)
            }
            _ => None,
        };
        if let Some(resolved) = resolved {
            requirement.resolved = Some(resolved);
        }
    }
}

fn resolve_tech(name: &str) -> Option<Tech> {
    Tech::from_name(name)
}

fn resolve_building(name: &str) -> Option<Building> {
    Building::all().find(|building| building.data().name.eq_ignore_ascii_case(name))
}

fn resolve_terrain(name: &str) -> Option<Terrain> {
    match name.to_ascii_lowercase().as_str() {
        "ocean" => Some(Terrain::Sea),
        "deep ocean" => Some(Terrain::Ocean),
        "swamp" => Some(Terrain::Marsh),
        _ => [
            Terrain::Sea,
            Terrain::Ocean,
            Terrain::Lake,
            Terrain::Glacier,
            Terrain::Jungle,
            Terrain::Desert,
            Terrain::Forest,
            Terrain::Grassland,
            Terrain::Hills,
            Terrain::Mountains,
            Terrain::Plains,
            Terrain::Marsh,
            Terrain::Tundra,
            Terrain::Coast,
            Terrain::FloodPlains,
            Terrain::Volcano,
            Terrain::GrasslandShield,
        ]
        .into_iter()
        .find(|terrain| terrain.name().eq_ignore_ascii_case(name)),
    }
}

fn requirement_value_is_valid(requirement: &Requirement) -> bool {
    let Some(name) = requirement_name_text(&requirement.name) else {
        return false;
    };
    match requirement.kind {
        RequirementKind::None => true,
        RequirementKind::Activity => {
            super::identifiers::contains_case_insensitive(super::identifiers::ACTIVITY_NAMES, &name)
        }
        RequirementKind::Tech => Tech::from_name(&name).is_some(),
        RequirementKind::CityTile => super::identifiers::contains_case_insensitive(
            super::identifiers::CITY_TILE_NAMES,
            &name,
        ),
        RequirementKind::DiplRel => super::identifiers::contains_case_insensitive(
            super::identifiers::DIPLO_REL_NAMES,
            &name,
        ),
        RequirementKind::Extra => super::extra_by_name(&name).is_some(),
        RequirementKind::ExtraFlag => super::identifiers::contains_case_insensitive(
            super::identifiers::EXTRA_FLAG_NAMES,
            &name,
        ),
        // Only the eight Conquests GOVT records exist; a Freeciv-only
        // government (Tribal, Federation, Fundamentalism) is rejected.
        RequirementKind::Gov => crate::rules::native::governments().get(&name).is_some(),
        RequirementKind::Building => building_name_exists(&name),
        RequirementKind::MinMoveFrags | RequirementKind::MinSize => {
            integer_value(&name).is_some_and(|value| value > 0)
        }
        RequirementKind::OutputType => super::identifiers::contains_case_insensitive(
            super::identifiers::OUTPUT_TYPE_NAMES,
            &name,
        ),
        RequirementKind::Terrain => crate::rules::terrain_catalog::terrain_spec(&name).is_some(),
        RequirementKind::TerrainAlter => super::identifiers::contains_case_insensitive(
            super::identifiers::TERRAIN_ALTER_NAMES,
            &name,
        ),
        RequirementKind::TerrainClass => super::identifiers::contains_case_insensitive(
            super::identifiers::TERRAIN_CLASS_NAMES,
            &name,
        ),
        RequirementKind::TerrainFlag => super::identifiers::contains_case_insensitive(
            super::identifiers::TERRAIN_FLAG_NAMES,
            &name,
        ),
        RequirementKind::UnitClassFlag => UnitClassFlag::from_name(&name).is_some(),
        RequirementKind::UnitClass => super::identifiers::contains_case_insensitive(
            super::identifiers::UNIT_CLASS_NAMES,
            &name,
        ),
        RequirementKind::UnitState => super::identifiers::contains_case_insensitive(
            super::identifiers::UNIT_STATE_NAMES,
            &name,
        ),
        RequirementKind::UnitTypeFlag => super::identifiers::contains_case_insensitive(
            super::identifiers::UNIT_TYPE_FLAG_NAMES,
            &name,
        ),
    }
}

fn requirement_name_text(value: &RequirementValue) -> Option<String> {
    match value {
        RequirementValue::String(value) => Some(value.clone()),
        RequirementValue::Integer(value) => Some(value.to_string()),
        RequirementValue::Bool(value) => Some(if *value { "TRUE" } else { "FALSE" }.to_owned()),
    }
}

fn integer_value(value: &str) -> Option<i64> {
    value
        .parse::<i64>()
        .ok()
        .filter(|number| i32::try_from(*number).is_ok())
}

fn building_name_exists(name: &str) -> bool {
    resolve_building(name).is_some()
}

#[cfg(test)]
mod bundle_tests {
    use super::*;

    #[test]
    fn unit_class_flag_requirements_resolve_and_unknown_names_are_rejected() {
        let mut unknown = super::super::campaign_extras()
            .iter()
            .flat_map(|e| &e.requirements)
            .next()
            .unwrap()
            .clone();
        unknown.kind = RequirementKind::UnitClassFlag;
        unknown.resolved = None;
        unknown.name = RequirementValue::String("ground".into());
        assert!(requirement_value_is_valid(&unknown));
        resolve_requirements(std::slice::from_mut(&mut unknown));
        assert!(matches!(
            unknown.resolved,
            Some(ResolvedRequirementValue::UnitClassFlag(_))
        ));
        unknown.resolved = None;
        unknown.name = RequirementValue::String("Flying".into());
        assert!(!requirement_value_is_valid(&unknown));
    }

    /// conquests.biq has eight GOVT records; Freeciv's Tribal, Federation and
    /// Fundamentalism are not among them and cannot appear in a requirement.
    #[test]
    fn government_requirements_name_only_conquests_governments() {
        let mut government = super::super::campaign_extras()
            .iter()
            .flat_map(|e| &e.requirements)
            .next()
            .unwrap()
            .clone();
        government.kind = RequirementKind::Gov;
        for freeciv_only in ["Tribal", "Federation", "Fundamentalism"] {
            government.name = RequirementValue::String(freeciv_only.into());
            assert!(!requirement_value_is_valid(&government), "{freeciv_only}");
        }
        let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../../../tests/fixtures/civ3_government_records.json"
        ))
        .unwrap();
        assert_eq!(records.len(), 8);
        for record in &records {
            let name = record["name"].as_str().unwrap();
            government.name = RequirementValue::String(name.into());
            assert!(requirement_value_is_valid(&government), "{name}");
        }
    }

    #[test]
    fn compiled_requirements_and_runtime_use_the_same_technology_aliases() {
        assert_eq!(Tech::from_name("Nationalism"), Some(Tech::NATIONALISM));
        // Freeciv-only names no longer resolve.
        for freeciv_only in [
            "Radio",
            "Plastics",
            "Railroad",
            "Conscription",
            "Fusion Power",
        ] {
            assert_eq!(Tech::from_name(freeciv_only), None, "{freeciv_only}");
        }
        assert_eq!(Tech::from_name("Unknown modification"), None);
    }
}
