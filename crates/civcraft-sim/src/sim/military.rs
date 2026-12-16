//! Combat, armies, nuclear weapons, conquest aftermath and war weariness.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub(in crate::sim) mod armies;
pub(in crate::sim) mod bases;
mod capture;
pub(in crate::sim) mod combat;
pub(in crate::sim) mod draft;
pub(in crate::sim) mod enslave;
pub(in crate::sim) mod fight;
pub(in crate::sim) mod great_leader;
pub(in crate::sim) mod nuclear;
pub(in crate::sim) mod partisans;
pub(in crate::sim) mod pillage;
pub(in crate::sim) mod radar_towers;
pub(in crate::sim) mod raze;
pub(in crate::sim) mod resistance;
pub(in crate::sim) mod retreat;
pub(in crate::sim) mod war_weariness;
