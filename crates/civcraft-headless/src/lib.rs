//! Headless AI simulation runner, report reader, and analytics pipeline.
#![warn(clippy::wildcard_imports)]

use civcraft_mapgen as mapgen;
use civcraft_mapgen::world_setup;
use civcraft_scenarios as scenarios;
use civcraft_sim::scenario as sim;

pub mod analytics;
pub mod headless;

pub use civcraft_sim::agent_api::AgentRegistry;
pub use headless::read_report::run as run_report_reader_cli;
pub use headless::run_cli as run_headless_cli;
