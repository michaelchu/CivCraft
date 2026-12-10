//! Unit movement, path finding, route previews and aircraft.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub(in crate::sim) mod aviation;
pub(in crate::sim) mod fuel_paths;
pub(in crate::sim) mod movement;
pub(in crate::sim) mod normal_paths;
pub(in crate::sim) mod pathfinding;
pub(in crate::sim) mod pf_actions;
pub(in crate::sim) mod route_preview;
pub(in crate::sim) mod search_queue;
