//! Registered deterministic gameplay scenarios for headless verification.
#![warn(clippy::wildcard_imports)]

#[cfg(any(test, feature = "scenarios"))]
use civcraft_mapgen as mapgen;
#[cfg(any(test, feature = "scenarios"))]
use civcraft_rules as rules;
use civcraft_rules::world;
use civcraft_sim::scenario as sim;
#[cfg(test)]
mod test_support {
    pub(crate) use civcraft_mapgen::seeded_map;
}

pub mod scenarios;

pub use scenarios::*;
