//! Full-screen views and dialogs: the city screen and governor, diplomacy,
//! espionage, government and religion, research, the spaceship, demographics,
//! standings, ranking, the verdict and the era and wonder splashes.
//!
//! Moved here from the flat `client/` root; module names and paths are
//! unchanged (`client.rs` re-exports each module). This `screens` module is
//! unrelated to the `Screens` struct and the `Game::screens` field, which hold
//! open-screen state and live in other namespaces.

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the client namespace through this group"
)]
use super::*;

pub(in crate::client) mod city_manager;
pub(in crate::client) mod city_screen;
pub(in crate::client) mod demographics;
pub(in crate::client) mod diplomacy_screen;
pub(in crate::client) mod era_splash;
pub(in crate::client) mod espionage_view;
pub(in crate::client) mod government_view;
pub(in crate::client) mod ranking;
pub(in crate::client) mod research_art;
pub(in crate::client) mod research_tree;
pub(in crate::client) mod research_view;
pub(in crate::client) mod spaceship_view;
pub(in crate::client) mod standings;
pub(in crate::client) mod verdict;
pub(in crate::client) mod wonder_splash;
