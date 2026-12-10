//! Advisor lists: the tabbed advisor screens and the city, culture, foreign, trade and unit lists.
//!
//! Moved here from the flat `client/` root; module names and paths are
//! unchanged (`client.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the client namespace through this group"
)]
use super::*;

pub(in crate::client) mod advisor_tabs;
pub(in crate::client) mod city_list;
pub(in crate::client) mod city_notices;
pub(in crate::client) mod culture_list;
pub(in crate::client) mod foreign_list;
pub(in crate::client) mod list_state;
pub(in crate::client) mod trade_list;
pub(in crate::client) mod unit_list;
