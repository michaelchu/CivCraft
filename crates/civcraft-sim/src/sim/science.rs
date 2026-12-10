//! Technology research and threat-driven research feedback.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod military_research;
pub(in crate::sim) mod research;
