//! Persistent campaign state, ids, caches, ordering and shared small utilities.
//!
//! The lowest sim folder: `model` also holds the campaign kinds every rule
//! folder names (`Government`, `Pact`, `TreatyMap`, `Base`, `PillageTarget`,
//! `Contamination`, `VictoryKind`, `GovernorSettings`), and `unit_lookups`
//! the static per-`UnitKind` rule lookups.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub(in crate::sim) mod brains;
pub(in crate::sim) mod caches;
pub(in crate::sim) mod calendar;
pub(in crate::sim) mod deeds;
pub(in crate::sim) mod entity_ids;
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
pub(in crate::sim) mod unit_lookups;
pub(in crate::sim) mod unit_rules;
pub(in crate::sim) mod watched;

pub(in crate::sim) mod war_damage;
