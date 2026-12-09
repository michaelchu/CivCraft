//! Shared application code. Both executables use this single module tree so
//! shared unit tests are compiled and run once.
// The headless runner exposes the same engine without the desktop command
// surface. The client's view builders (`client_views`, `ui_review`, the
// presentation projection) are gated on `feature = "desktop"`. What remains
// unused without it is small and cannot be gated cleanly: fields of the
// engine's presentation events that only the client reads, and a few
// accessors shared with it. Keep the lint active in the default, full build.
#![cfg_attr(not(feature = "desktop"), allow(dead_code))]
#![warn(clippy::wildcard_imports)]

mod analytics;
#[cfg(feature = "desktop")]
mod background;
#[cfg(feature = "desktop")]
mod client;
#[cfg(feature = "desktop")]
mod desktop;
mod headless;
use civcraft_mapgen as mapgen;
use civcraft_mapgen::world_setup;
use civcraft_rules as rules;
use civcraft_rules::map_palette;
use civcraft_rules::random;
use civcraft_rules::world;
mod paths;
mod scenarios;
mod sim;
#[cfg(feature = "desktop")]
mod visual_test;

#[cfg(feature = "desktop")]
pub use desktop::run_desktop;
pub use headless::read_report::run as run_report_reader_cli;
pub use headless::run_cli as run_headless_cli;

/// Window configuration for the desktop executable's Macroquad entry point.
#[cfg(feature = "desktop")]
pub fn desktop_window_conf() -> macroquad::prelude::Conf {
    client::window_conf()
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod layering_tests;
