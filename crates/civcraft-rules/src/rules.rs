//! Static ruleset catalogs used by map, simulation, and client systems.
//!
//! Buildings and technologies are represented by compact identifiers with
//! associated catalog data, requirements, and display names. Civilization
//! data and city artwork are kept in their own modules. These catalogs describe
//! available rules; systems under `sim` decide when and how those rules apply.
//!
//! Catalog ordering can be observable in saves, UI lists, AI tie-breaking, and
//! reference parity. Prefer stable identifiers and explicit order when adding
//! or revising entries.

mod buildings;
pub use buildings::{Building, Genus, Requirement};

mod research;
pub use research::{Tech, TechEra};

pub mod city_build;
pub mod civilizations;
pub mod game_rules;
pub mod native;

// The shared model keeps engine mechanics data separate from Civ III source
// content; simulation adapters bind source identities to stable wrappers.
pub mod engine_rules;

pub mod civ3_terrain;
pub mod policies;
pub mod seating;
pub mod technologies;
pub mod terrain_catalog;
pub mod unit_capabilities;
