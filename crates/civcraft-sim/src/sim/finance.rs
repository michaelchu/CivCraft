//! City output, taxes, trade routes and output effects.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod economy;
pub(in crate::sim) mod output_effects;
pub(in crate::sim) mod trade_routes;
