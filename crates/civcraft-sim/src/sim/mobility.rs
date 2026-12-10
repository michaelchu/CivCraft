//! Unit movement, path finding, route previews and aircraft.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod aviation;
pub(in crate::sim) mod fuel_paths;
pub(in crate::sim) mod movement;
pub(in crate::sim) mod movement_rules;
pub(in crate::sim) mod normal_paths;
pub(in crate::sim) mod pathfinding;
pub(in crate::sim) mod pf_actions;
pub(in crate::sim) mod route_preview;
pub(in crate::sim) mod search_queue;
