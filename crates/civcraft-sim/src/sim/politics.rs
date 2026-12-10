//! Diplomacy, treaties, government, religion, civil war and how a game is scored and ended.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod civil_war;
pub(in crate::sim) mod diplomacy;
pub(in crate::sim) mod government;
pub mod religion;
pub(in crate::sim) mod score;
pub(in crate::sim) mod tech_trade;
pub(in crate::sim) mod united_nations;
pub(in crate::sim) mod verdict;
