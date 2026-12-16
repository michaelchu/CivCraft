//! Natural world: climate, disasters, disease, volcanoes, pollution, borders, villages and the observed map.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub(in crate::sim) mod borders;
pub(in crate::sim) mod camps;
pub(in crate::sim) mod climate;
pub(in crate::sim) mod disasters;
pub(in crate::sim) mod disease;
pub(in crate::sim) mod harbor_network;
pub(in crate::sim) mod observed_map;
pub(in crate::sim) mod pollution;
pub(in crate::sim) mod sea_hazard;
pub(in crate::sim) mod sight;
pub(in crate::sim) mod terrain_work;
pub(in crate::sim) mod villages;
pub(in crate::sim) mod volcanoes;
