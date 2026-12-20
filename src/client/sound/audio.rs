//! Menu and campaign music facade; delegates to the live backend when `desktop-audio` is enabled.

#[cfg(feature = "desktop-audio")]
mod backend;

use crate::rules::TechEra;

/// Whose nation the music is for: the player's own, or a leader's in talks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MusicCue {
    pub era: TechEra,
    pub culture_group: i32,
}

/// The leader we are talking to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TalksCue {
    pub leader: MusicCue,
    pub at_war: bool,
}

/// Plays the looping music of the menus, the campaign and talks with a leader.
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

    /// Plays the campaign's music, or the leader's while talks are open. Call
    /// once a frame during a game.
    pub(crate) fn update(
        &mut self,
        campaign: MusicCue,
        talks: Option<TalksCue>,
        (muted, volume): (bool, u8),
    ) {
        #[cfg(feature = "desktop-audio")]
        self.inner.update(campaign, talks, muted, volume);
        #[cfg(not(feature = "desktop-audio"))]
        {
            let _ = (campaign, talks, muted, volume);
        }
    }
}
