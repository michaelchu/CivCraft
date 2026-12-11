//! City output, taxes, trade routes and output effects.
//!
//! Moved here from the flat `sim/` root; `sim.rs` re-exports each module.
//! This group does not glob the sim namespace: its modules name siblings as
//! `super::sibling` and everything else as `crate::sim::NAME` (B5, see
//! `layering_tests.rs`).

pub(in crate::sim) mod economy;
pub(in crate::sim) mod output_effects;
pub(in crate::sim) mod trade_routes;
pub(in crate::sim) mod treasury_news;
