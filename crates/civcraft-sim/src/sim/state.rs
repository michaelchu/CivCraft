//! Persistent campaign state, ids, caches, ordering and shared small utilities.
//!
//! Moved here from the flat `sim/` root; module names and paths are unchanged
//! (`sim.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the sim namespace through this group"
)]
use super::*;

pub(in crate::sim) mod caches;
pub(in crate::sim) mod fast_hash;
pub(in crate::sim) mod goto_orders;
pub(in crate::sim) mod ids;
pub(in crate::sim) mod list_order;
pub(in crate::sim) mod model;
pub(in crate::sim) mod native_unit_rules;
pub(in crate::sim) mod notifications;
pub(in crate::sim) mod random_state;
pub(in crate::sim) mod seats;
pub mod topology;
pub(in crate::sim) mod unit_catalog;
pub(in crate::sim) mod unit_catalog_data;
pub(in crate::sim) mod unit_rules;
