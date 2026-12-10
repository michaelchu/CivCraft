//! Persistence and passive reporting: saves, traces and observation providers.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub mod lifecycle;
pub mod military_observation;
pub mod observation;
pub mod research_observation;
pub(in crate::sim) mod save;
pub mod trace;
