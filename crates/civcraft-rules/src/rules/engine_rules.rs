//! The campaign's engine rules: extras and
//! settings, as Rust tables, plus the shared requirement evaluator.
//!
//! This module owns data shapes and shared conditional evaluation. It does not
//! own gameplay transitions; simulation subsystems provide a context that
//! resolves rule universals against their current state.

use std::path::PathBuf;

mod campaign;
mod combat;
mod conditions;

mod evaluator;
mod extras;
mod great_leader;
mod identifiers;
mod loader;
mod settlement_ai;
pub use campaign::{IGTER_COST, INITIAL_CITY_RADIUS_SQ, MOVE_FRAGMENTS, POWER_FACTOR};
pub use combat::BombardDefense;
pub use evaluator::{
    ActionEvaluationError, RequirementContext, RequirementEvaluationError, requirements_met,
};
pub use extras::{
    ExtraRule, RoadRule, campaign_extras, extra_by_any_name, extra_by_name, road_by_name,
};
pub use great_leader::GreatLeaderSettings;
pub use identifiers::{ActionId, ExtraFlag, RequirementKind, TechFlag, TerrainFlag};
pub use settlement_ai::SettlementAiSettings;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarSettings {
    pub start_year: i32,
    pub skip_year_0: bool,
    pub fragments_per_year: u32,
    pub positive_label: String,
    pub negative_label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VictoryCondition {
    SpaceRace,
    Domination,
    Diplomatic,
    Culture,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    /// Freeciv universal type, e.g. `Tech`, `Terrain`, or `UnitTypeFlag`,
    /// resolved from the rule file's spelling once at load.
    pub kind: RequirementKind,
    /// A string, integer, or boolean universal value. Native rulesets use
    /// strings for most names and may use integers for numeric universals.
    pub name: RequirementValue,
    /// Runtime identity resolved during ruleset loading for stable campaign
    /// catalogs; the original spelling remains available for diagnostics.
    pub resolved: Option<ResolvedRequirementValue>,
    pub range: RequirementRange,
    pub present: bool,
    pub survives: bool,
    pub quiet: bool,
    pub source: RuleSourceLocation,
}

impl Requirement {
    pub fn matches_name(&self, expected: &str) -> bool {
        match (&self.resolved, &self.name) {
            (Some(ResolvedRequirementValue::Tech(value)), _) => {
                value.name().eq_ignore_ascii_case(expected)
            }
            (Some(ResolvedRequirementValue::Building(value)), _) => {
                value.data().name.eq_ignore_ascii_case(expected)
            }
            (Some(ResolvedRequirementValue::Terrain(value)), _) => {
                value.name().eq_ignore_ascii_case(expected)
            }
            (Some(ResolvedRequirementValue::UnitClassFlag(value)), _) => {
                value.name().eq_ignore_ascii_case(expected)
            }
            (_, RequirementValue::String(value)) => value.eq_ignore_ascii_case(expected),
            (_, RequirementValue::Integer(value)) => {
                value.to_string().eq_ignore_ascii_case(expected)
            }
            (_, RequirementValue::Bool(value)) => {
                (*value && expected.eq_ignore_ascii_case("TRUE"))
                    || (!*value && expected.eq_ignore_ascii_case("FALSE"))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolvedRequirementValue {
    Tech(crate::rules::Tech),
    Building(crate::rules::Building),
    Terrain(crate::world::Terrain),
    UnitClassFlag(crate::rules::unit_capabilities::UnitClassFlag),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleSourceLocation {
    pub file: PathBuf,
    pub section: String,
    pub key: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "the tables name universals by string; numeric values are part of the Freeciv model"
)]
pub enum RequirementValue {
    String(String),
    Integer(i64),
    Bool(bool),
}

#[allow(
    dead_code,
    reason = "complete Freeciv range set; the tables use a subset"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequirementRange {
    Local,
    Tile,
    CAdjacent,
    Adjacent,
    City,
    Traderoute,
    Continent,
    Player,
    Team,
    Alliance,
    World,
}

/// Nominal local contributions. The simulation applies prerequisites,
/// obsolescence, continental grants and empire-wide wonder benefits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PublishedBuildingEffects {
    pub gold_bonus_pct: i32,
    pub luxury_bonus_pct: i32,
    pub science_bonus_pct: i32,
    pub shield_bonus_pct: i32,
    pub make_content: i32,
}

pub fn published_building_effects(building: crate::rules::Building) -> PublishedBuildingEffects {
    use crate::rules::Building as B;
    let mut result = PublishedBuildingEffects::default();
    match building {
        B::MARKETPLACE | B::BANK | B::STOCK_EXCHANGE => result.gold_bonus_pct = 50,
        B::LIBRARY | B::UNIVERSITY | B::RESEARCH_LAB => result.science_bonus_pct = 50,
        B::ISAAC_NEWTONS_COLLEGE | B::COPERNICUS_OBSERVATORY | B::SETI_PROGRAM => {
            result.science_bonus_pct = 100
        }
        B::FACTORY | B::MFG_PLANT | B::POWER_PLANT | B::HYDRO_PLANT | B::SOLAR_PLANT => {
            result.shield_bonus_pct = 50
        }
        B::NUCLEAR_PLANT | B::IRON_WORKS => result.shield_bonus_pct = 100,
        B::TEMPLE => result.make_content = 1,
        B::COLOSSEUM | B::HANGING_GARDENS => result.make_content = 2,
        B::CATHEDRAL | B::MAUSOLEUM_OF_MAUSOLOS => result.make_content = 3,
        B::SHAKESPEARES_THEATER => result.make_content = 8,
        _ => {}
    }
    result
}

#[cfg(test)]
mod tests;
