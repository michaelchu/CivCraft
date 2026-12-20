//! Unit rules, catalog, lifecycle, upkeep and experience.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub(in crate::sim) mod action_rules;
pub(in crate::sim) mod civilization_start_rules;
pub(in crate::sim) mod combat_rules;
pub(in crate::sim) mod disband_choice;
pub(in crate::sim) mod movement_rules;
pub(in crate::sim) mod unit_lifecycle;
pub(in crate::sim) mod unit_recovery;
pub(in crate::sim) mod upgrades;
pub(in crate::sim) mod upkeep;
pub(in crate::sim) mod veterancy;

#[cfg(test)]
mod agent_seat_tests;
