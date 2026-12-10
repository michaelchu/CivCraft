//! Persistence and passive reporting: saves, traces and observation providers.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub mod lifecycle;
pub mod military_observation;
pub mod observation;
pub mod research_observation;
pub(in crate::sim) mod save;
pub mod trace;
