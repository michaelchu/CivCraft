//! Menus outside a campaign: the title screen, main menu, new-game setup, preferences and save browser.
//!
//! Moved here from the flat `client/` root; module names and paths are
//! unchanged (`client.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the client namespace through this group"
)]
use super::*;

pub(in crate::client) mod main_menu;
pub(in crate::client) mod new_game;
pub(in crate::client) mod new_game_art;
pub(in crate::client) mod preferences_screen;
pub(in crate::client) mod saves;
pub(in crate::client) mod title_screen;
