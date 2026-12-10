//! Cities: growth, buildings, citizens, governors, culture and settlement.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod achievements;
pub(in crate::sim) mod buildings;
pub(in crate::sim) mod cities;
pub(in crate::sim) mod citizens;
pub(in crate::sim) mod city_records;
pub(in crate::sim) mod culture;
pub(in crate::sim) mod governor;
pub(in crate::sim) mod governor_production;
pub(in crate::sim) mod migration;
pub(in crate::sim) mod settlement;
pub(in crate::sim) mod spaceship;
pub(in crate::sim) mod uprisings;
pub(in crate::sim) mod worklist;
