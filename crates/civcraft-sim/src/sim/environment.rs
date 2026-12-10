//! Natural world: climate, disasters, disease, volcanoes, pollution, borders, villages and the observed map.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod borders;
pub(in crate::sim) mod climate;
pub(in crate::sim) mod disasters;
pub(in crate::sim) mod disease;
pub(in crate::sim) mod harbor_network;
pub(in crate::sim) mod observed_map;
pub(in crate::sim) mod pollution;
pub(in crate::sim) mod sea_hazard;
pub(in crate::sim) mod terrain_work;
pub(in crate::sim) mod villages;
pub(in crate::sim) mod volcanoes;
