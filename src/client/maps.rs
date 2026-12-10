//! Map drawing: the world painter, map view and layers, fog, rivers, routes, diamond projection and on-map city and tile panels.
//!
//! Moved here from the flat `client/` root; module names and paths are
//! unchanged (`client.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the client namespace through this group"
)]
use super::*;

pub(in crate::client) mod city_bar;
pub(in crate::client) mod city_map;
#[allow(dead_code)] // Standalone projection helpers are retained for geometry regression fixtures.
pub(in crate::client) mod diamond_geometry;
pub(in crate::client) mod diamond_projection;
pub(in crate::client) mod fog;
pub(in crate::client) mod map_layers;
pub(in crate::client) mod map_overlays;
pub(in crate::client) mod map_view;
pub(in crate::client) mod rivers;
pub(in crate::client) mod routes;
pub(in crate::client) mod stack_menu;
pub(in crate::client) mod tile_info;
pub(in crate::client) mod world;
