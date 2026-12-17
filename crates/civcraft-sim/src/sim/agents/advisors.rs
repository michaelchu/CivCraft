//! AI advisor scoring used to choose city improvements, research, defense, and spending.

mod advisor_buildings;
mod advisor_defenders;
mod advisor_gold;
mod advisor_production;
mod advisor_research;
mod advisor_threats;
pub(in crate::sim) use advisor_threats::advisor_wall_value;
mod caches;
pub(in crate::sim) use caches::AdvisorCaches;
mod planning;
#[cfg(test)]
use advisor_buildings::DefenseEffectContext;
pub(in crate::sim) use planning::GuardDangerCache;

use crate::sim::unit_catalog::UnitFlag;
use crate::sim::{Building, City, Production, Simulation, Tech, UnitKind};

use crate::rules::Requirement;

const FOOD_WEIGHT: i32 = 30;
const SHIELD_WEIGHT: i32 = 17;
const TRADE_WEIGHT: i32 = 18;

#[derive(Clone, Copy, Debug)]
pub struct AiBuildChoice {
    pub production: Production,
    pub want: f64,
}

#[derive(Clone, Copy)]
pub(in crate::sim) struct GuardCityAssessment {
    pub(in crate::sim) danger: i32,
    pub(in crate::sim) urgency: i32,
    pub(in crate::sim) grave: i32,
    pub(in crate::sim) defense: i32,
    pub(in crate::sim) defense_igwall: i32,
}

#[cfg(test)]
mod tests;
