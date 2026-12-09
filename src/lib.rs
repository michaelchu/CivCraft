//! Desktop application and binary entrypoints over the CivCraft workspace.
#![cfg_attr(not(feature = "desktop"), allow(dead_code))]
#![warn(clippy::wildcard_imports)]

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
#[cfg(feature = "desktop")]
use civcraft_sim as sim;
#[cfg(feature = "desktop")]
mod paths;
#[cfg(feature = "desktop")]
mod visual_test;

pub use civcraft_headless::{run_headless_cli, run_report_reader_cli};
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
