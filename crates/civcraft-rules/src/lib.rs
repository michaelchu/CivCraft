//! Neutral world data, map topology, deterministic campaign RNG, static
//! ruleset catalogs, Freeciv engine rules, AI policies, and graphics-independent
//! map palettes.
#![warn(clippy::wildcard_imports)]

pub mod map_palette;
pub mod random;
pub mod rules;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub mod world;

pub use rules::*;
