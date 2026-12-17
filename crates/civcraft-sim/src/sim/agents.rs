//! Computer-player decisions: advisors, tactical AI, exploration, workers, guards and ships.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub(in crate::sim) mod advisors;
pub(in crate::sim) mod ai;
pub(in crate::sim) mod ai_economy;
pub(in crate::sim) mod ai_memory;
pub(in crate::sim) mod ai_strategy;
pub(in crate::sim) mod ai_traits;
pub(in crate::sim) mod aircraft_ai;
mod airdrops;
mod artillery;
pub(in crate::sim) mod attackers;
pub(in crate::sim) mod bombard_targets;
pub(in crate::sim) mod carriers;
pub(in crate::sim) mod city_choice;
pub(in crate::sim) mod classic_brain;
pub(in crate::sim) mod escorts;
pub(in crate::sim) mod exploration;
pub(in crate::sim) mod government_advisor;
pub(in crate::sim) mod guards;
mod helicopters;
pub(in crate::sim) mod land_targets;
mod nukes;
pub(in crate::sim) mod offense;
pub(in crate::sim) mod production_choice;
mod raiders;
pub(in crate::sim) mod religion_ai;
pub(in crate::sim) mod ships;
pub(in crate::sim) mod trade_policy;
pub(in crate::sim) mod transports;
pub(in crate::sim) mod turn;
pub(in crate::sim) mod war_planning;
pub(in crate::sim) mod warships;
pub(in crate::sim) mod workers;

#[cfg(test)]
mod boundary_tests;
