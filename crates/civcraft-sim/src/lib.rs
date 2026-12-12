//! Core deterministic CivCraft gameplay simulation.
#![cfg_attr(not(feature = "desktop"), allow(dead_code))]
#![warn(clippy::wildcard_imports)]

#[cfg(test)]
use civcraft_mapgen as mapgen;
use civcraft_rules as rules;
#[cfg(any(test, feature = "minimap-png", feature = "desktop"))]
use civcraft_rules::map_palette;
use civcraft_rules::random;
use civcraft_rules::world;
#[cfg(test)]
mod test_support {
    pub(crate) use civcraft_mapgen::seeded_map;
    pub(crate) use civcraft_rules::test_support::assert_index_constants_match_catalog;
}

mod sim;

// Consumer facades are the crate's whole public surface: the desktop crate
// imports `client`, scenarios and the headless runner import `scenario`,
// computer players (`civcraft-agents`) and the headless runner import
// `agent_api`, and desktop tests and the UI review gallery may also use the
// hidden `review` fixtures. Everything else stays private to the crate.
#[cfg(feature = "desktop")]
pub use sim::client;
#[cfg(any(test, feature = "desktop"))]
#[doc(hidden)]
pub use sim::review;
pub use sim::scenario;
// What a computer player's agent plays through.
pub use sim::agent_api;

// In-crate tests still spell the government vocabulary `crate::Government`.
#[cfg(test)]
use sim::Government;
