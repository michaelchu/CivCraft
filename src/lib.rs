//! Desktop application and binary entrypoints over the CivCraft workspace.
#![cfg_attr(not(feature = "desktop"), allow(dead_code))]
#![warn(clippy::wildcard_imports)]
// `clippy.toml` disallows the simulation's UI review fixtures; only tests and
// the review gallery may use them.
#![cfg_attr(
    any(test, feature = "ui-review"),
    allow(clippy::disallowed_methods, clippy::disallowed_types)
)]

// Only the review gallery and tests compare images. Desktop builds still depend
// on the crate so that `cargo build` and `cargo test` resolve the same features
// and share compiled workspace crates (see `desktop` in `Cargo.toml`).
#[cfg(all(feature = "desktop", not(any(test, feature = "ui-review"))))]
use image_compare as _;

#[cfg(feature = "desktop")]
mod background;
#[cfg(feature = "desktop")]
mod client;
#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "desktop")]
use civcraft_mapgen as mapgen;
#[cfg(feature = "desktop")]
use civcraft_mapgen::world_setup;
#[cfg(feature = "desktop")]
use civcraft_rules as rules;
#[cfg(feature = "desktop")]
use civcraft_rules::map_palette;
#[cfg(feature = "desktop")]
use civcraft_rules::world;
// The desktop crate reaches the simulation only through its client facade,
// which does not export the campaign model `Simulation`.
#[cfg(all(feature = "desktop", not(test)))]
use civcraft_sim::client as sim;
/// Tests also stage campaigns on the model itself, built through the scenario
/// facade, and wrap them with `ClientSimulation::from_simulation`.
#[cfg(all(test, feature = "desktop"))]
mod sim {
    #[allow(
        clippy::wildcard_imports,
        reason = "tests see the whole client facade under the same `sim` name"
    )]
    pub(crate) use civcraft_sim::client::*;
    pub(crate) use civcraft_sim::scenario::Simulation;
}
#[cfg(feature = "desktop")]
mod paths;
#[cfg(feature = "desktop")]
mod visual_test;

pub use civcraft_headless::{AgentRegistry, run_headless_cli, run_report_reader_cli};
#[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
pub use client::capture_island;
#[cfg(feature = "desktop")]
pub use desktop::run_desktop;

/// Window configuration for the desktop executable's Macroquad entry point.
#[cfg(feature = "desktop")]
pub fn desktop_window_conf() -> macroquad::prelude::Conf {
    client::window_conf()
}

#[cfg(all(test, feature = "desktop"))]
mod test_support;

#[cfg(test)]
mod layering_tests;
