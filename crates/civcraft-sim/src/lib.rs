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
#[cfg(any(test, feature = "test-support"))]
mod test_support {
    pub(crate) use civcraft_mapgen::seeded_map;
    #[cfg(test)]
    pub(crate) use civcraft_rules::test_support::assert_index_constants_match_catalog;
}

mod sim;

pub use sim::*;
