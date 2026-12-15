//! Sound effects facade and shared request type; delegates playback when `desktop-audio` is enabled.

#[cfg(feature = "desktop-audio")]
mod backend;
#[cfg(feature = "desktop-audio")]
mod worker;

#[cfg(test)]
use crate::sim::UnitId;
use crate::sim::{UnitDress, UnitKind};
use std::path::PathBuf;

#[derive(Clone)]
pub(crate) struct UnitSoundRequest {
    #[cfg(test)]
    pub(crate) unit_id: UnitId,
    pub(crate) kind: UnitKind,
    pub(crate) dress: UnitDress,
    pub(crate) action: String,
    pub(crate) delay_seconds: f64,
}

/// Plays one-shot sounds and the timed cues of unit actions.
pub(crate) struct UnitSoundPlayer {
    #[cfg(feature = "desktop-audio")]
    inner: backend::UnitSoundPlayer,
}

impl UnitSoundPlayer {
    pub(crate) fn new(context: &super::AssetContext, mixer: &mut super::Mixer) -> Self {
        #[cfg(feature = "desktop-audio")]
        {
            Self {
                inner: backend::UnitSoundPlayer::new(context, mixer),
            }
        }
        #[cfg(not(feature = "desktop-audio"))]
        {
            let _ = (context, mixer);
            Self {}
        }
    }

    /// Drops the cues that have not played yet.
    pub(crate) fn cancel_scheduled(&mut self) {
        #[cfg(feature = "desktop-audio")]
        self.inner.cancel_scheduled();
    }

    /// Plays a sound of the interface, an event or the map at the next update.
    pub(crate) fn play(&mut self, sound: super::GameSound) {
        #[cfg(feature = "desktop-audio")]
        self.inner.play(sound);
        #[cfg(not(feature = "desktop-audio"))]
        let _ = sound;
    }

    pub(crate) fn update(
        &mut self,
        paths: impl IntoIterator<Item = (PathBuf, f64)>,
        muted: bool,
        volume: u8,
    ) {
        #[cfg(feature = "desktop-audio")]
        self.inner.update(paths, muted, volume);
        #[cfg(not(feature = "desktop-audio"))]
        {
            let _ = (paths, muted, volume);
        }
    }
}
