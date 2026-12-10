//! Sound: music, ambience, unit sounds and the desktop-audio codecs and asset loaders.
//!
//! Moved here from the flat `client/` root; module names and paths are
//! unchanged (`client.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the client namespace through this group"
)]
use super::*;

#[cfg(feature = "desktop-audio")]
pub(in crate::client) mod amb;
pub(in crate::client) mod audio;
#[cfg(feature = "desktop-audio")]
pub(in crate::client) mod audio_assets;
#[cfg(feature = "desktop-audio")]
pub(in crate::client) mod audio_codecs;
pub(in crate::client) mod unit_sound;
