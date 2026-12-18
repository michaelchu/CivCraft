//! AI advisor scoring used to choose city improvements, research, defense, and spending.

#[cfg(test)]
mod advisor_buildings;
#[cfg(test)]
mod advisor_defenders;
mod advisor_gold;
#[cfg(test)]
mod advisor_production;
mod advisor_threats;
mod caches;
pub(in crate::sim) use caches::AdvisorCaches;
mod planning;
pub(in crate::sim) use planning::GuardDangerCache;

#[cfg(test)]
use crate::sim::{Building, Tech};
use crate::sim::{City, Production, Simulation, UnitKind};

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
}

#[cfg(test)]
mod tests;
