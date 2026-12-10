//! Combat, armies, nuclear weapons, conquest aftermath and war weariness.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod armies;
pub(in crate::sim) mod bases;
pub(in crate::sim) mod combat;
pub(in crate::sim) mod combat_rules;
pub(in crate::sim) mod draft;
pub(in crate::sim) mod great_leader;
pub(in crate::sim) mod nuclear;
pub(in crate::sim) mod partisans;
pub(in crate::sim) mod pillage;
pub(in crate::sim) mod raze;
pub(in crate::sim) mod resistance;
pub(in crate::sim) mod war_weariness;
