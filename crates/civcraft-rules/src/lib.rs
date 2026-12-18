//! Neutral world data, map topology, deterministic campaign RNG, static
//! campaign catalogs, order identifiers, AI policies, and graphics-independent
//! map palettes.
#![warn(clippy::wildcard_imports)]

pub mod map_palette;
pub mod random;
pub mod rules;
#[doc(hidden)]
pub mod test_support;
pub mod world;

pub use rules::*;
