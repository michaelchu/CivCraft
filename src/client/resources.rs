//! Art and text loaders: asset errors, the asset cache and window config,
//! media roots, sprite metadata, FLC decoding, the bundled font, the Civ III
//! tileset, unit media and animation pacing, script text and leader clips.
//!
//! Moved here from the flat `client/` root; module names and paths are
//! unchanged (`client.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the client namespace through this group"
)]
use super::*;

pub(in crate::client) mod asset_error;
pub(in crate::client) mod assets;
pub(in crate::client) mod flc;
pub(in crate::client) mod font;
pub(in crate::client) mod leader_art;
pub(in crate::client) mod leader_clips;
pub(in crate::client) mod media;
pub(in crate::client) mod script_text;
pub(in crate::client) mod sprite_metadata;
pub(in crate::client) mod tileset;
pub(in crate::client) mod unit_animation_pacing;
pub(in crate::client) mod unit_media;
