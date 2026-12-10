//! Computer-player decisions: advisors, tactical AI, exploration, workers, guards and ferries.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod advisors;
pub(in crate::sim) mod ai;
pub(in crate::sim) mod ai_economy;
pub(in crate::sim) mod ai_memory;
pub(in crate::sim) mod ai_strategy;
pub(in crate::sim) mod ai_traits;
pub(in crate::sim) mod aircraft_ai;
pub(in crate::sim) mod exploration;
pub(in crate::sim) mod ferries;
pub(in crate::sim) mod guards;
pub(in crate::sim) mod leaders;
pub(in crate::sim) mod offense;
pub(in crate::sim) mod settlement_ferries;
pub(in crate::sim) mod turn;
pub(in crate::sim) mod workers;

#[cfg(test)]
mod boundary_tests;
