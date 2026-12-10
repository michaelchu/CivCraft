//! Unit rules, catalog, lifecycle, upkeep and experience.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod action_rules;
pub(in crate::sim) mod civilization_start_rules;
pub(in crate::sim) mod combat_rules;
pub(in crate::sim) mod movement_rules;
pub(in crate::sim) mod native_unit_rules;
pub(in crate::sim) mod unit_catalog;
pub(in crate::sim) mod unit_catalog_data;
pub(in crate::sim) mod unit_lifecycle;
pub(in crate::sim) mod unit_recovery;
pub(in crate::sim) mod unit_rules;
pub(in crate::sim) mod upgrades;
pub(in crate::sim) mod upkeep;
pub(in crate::sim) mod veterancy;
