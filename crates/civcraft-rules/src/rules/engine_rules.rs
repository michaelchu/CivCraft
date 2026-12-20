//! Campaign settings, orders and terrain records.

mod campaign;
mod combat;

mod great_leader;
mod identifiers;

mod settlement_ai;
pub use campaign::{MOVE_FRAGMENTS, POWER_FACTOR, ROAD_STEP};
pub use combat::BombardDefense;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionEvaluationError {
    UnsupportedTerrain {
        job: &'static str,
        terrain: crate::world::Terrain,
    },
}
pub use great_leader::GreatLeaderSettings;
pub use identifiers::ActionId;

/// Conquests RULE riverDefensiveBonus, in percent.
pub const RIVER_DEFENSE: i32 = 25;
pub use settlement_ai::SettlementAiSettings;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarSettings {
    pub start_year: i32,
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
