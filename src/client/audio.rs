//! Campaign music facade; delegates to the live backend when `desktop-audio` is enabled.

#[cfg(feature = "desktop-audio")]
mod backend;

use crate::rules::TechEra;

/// Manages the current looping music track for an interactive campaign.
pub(crate) struct MusicPlayer {
    #[cfg(feature = "desktop-audio")]
    inner: backend::MusicPlayer,
}

impl MusicPlayer {
    pub(crate) fn new(context: &super::AssetContext) -> Self {
        #[cfg(feature = "desktop-audio")]
        {
            Self {
                inner: backend::MusicPlayer::new(context),
            }
        }
        #[cfg(not(feature = "desktop-audio"))]
        {
            let _ = context;
            Self {}
        }
    }

    /// Starts or changes music when the human player's era or culture changes.
    pub(crate) async fn update(
        &mut self,
        era: TechEra,
        culture_group: i32,
        muted: bool,
        volume: u8,
    ) {
        #[cfg(feature = "desktop-audio")]
        self.inner.update(era, culture_group, muted, volume).await;
        #[cfg(not(feature = "desktop-audio"))]
        {
            let _ = (era, culture_group, muted, volume);
        }
    }
}
