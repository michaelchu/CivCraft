//! Diplomacy, treaties, government, religion, civil war and how a game is scored and ended.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub(in crate::sim) mod civ_destroyed;
pub(in crate::sim) mod civil_war;
pub(in crate::sim) mod diplomacy;
pub(in crate::sim) mod government;
pub mod religion;
pub(in crate::sim) mod score;
pub(in crate::sim) mod tech_trade;
pub(in crate::sim) mod united_nations;
pub(in crate::sim) mod verdict;
