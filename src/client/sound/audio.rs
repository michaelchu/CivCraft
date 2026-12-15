//! Menu and campaign music facade; delegates to the live backend when `desktop-audio` is enabled.

#[cfg(feature = "desktop-audio")]
mod backend;

use crate::rules::TechEra;

/// Civ III's menu theme. The *Conquests* version wins under the media precedence.
#[cfg(feature = "desktop-audio")]
pub(super) const MENU_TRACK: &str = "Sounds/Menu/Menu1.mp3";

/// Manages the current looping music track for the menus and the campaign.
pub(crate) struct MusicPlayer {
    #[cfg(feature = "desktop-audio")]
    inner: backend::MusicPlayer,
}

impl MusicPlayer {
    pub(crate) fn new(context: &super::AssetContext, mixer: &mut super::Mixer) -> Self {
        #[cfg(feature = "desktop-audio")]
        {
            Self {
                inner: backend::MusicPlayer::new(context, mixer),
            }
        }
        #[cfg(not(feature = "desktop-audio"))]
        {
            let _ = (context, mixer);
            Self {}
        }
    }

    /// Plays the menu theme. Call once a frame while a menu is up.
    pub(crate) fn update_menu(&mut self, (muted, volume): (bool, u8)) {
        #[cfg(feature = "desktop-audio")]
        self.inner.update_menu(muted, volume);
        #[cfg(not(feature = "desktop-audio"))]
        {
            let _ = (muted, volume);
        }
    }

    /// Starts or changes music when the human player's era or culture changes.
    pub(crate) fn update(&mut self, era: TechEra, culture_group: i32, muted: bool, volume: u8) {
        #[cfg(feature = "desktop-audio")]
        self.inner.update(era, culture_group, muted, volume);
        #[cfg(not(feature = "desktop-audio"))]
        {
            let _ = (era, culture_group, muted, volume);
        }
    }
}
