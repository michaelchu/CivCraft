//! Cities: growth, buildings, citizens, governors, culture and settlement.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub(in crate::sim) mod achievements;
pub(in crate::sim) mod buildings;
pub(in crate::sim) mod cities;
pub(in crate::sim) mod citizens;
pub(in crate::sim) mod city_records;
pub(in crate::sim) mod colonies;
pub(in crate::sim) mod conversion;
pub(in crate::sim) mod culture;
pub(in crate::sim) mod golden_age;
pub(in crate::sim) mod governor;
pub(in crate::sim) mod governor_production;
mod hurry_discount;
pub(in crate::sim) mod migration;
pub(in crate::sim) mod ransack;
pub(in crate::sim) mod resource_depletion;
pub(in crate::sim) mod resource_news;
mod riots;
pub(in crate::sim) mod settlement;
pub(in crate::sim) mod settler_danger;
pub(in crate::sim) mod site_score;
pub(in crate::sim) mod spaceship;
pub(in crate::sim) mod statue_of_zeus;
pub(in crate::sim) mod uprisings;
pub(in crate::sim) mod wonder_news;
pub(in crate::sim) mod worklist;
