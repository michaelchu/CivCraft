//! Sound effects facade and shared request type; delegates playback when `desktop-audio` is enabled.

#[cfg(feature = "desktop-audio")]
mod backend;
#[cfg(feature = "desktop-audio")]
mod worker;

use super::GameSound;
use crate::sim::{UnitDress, UnitId, UnitKind};
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub(crate) enum Sound {
    /// An action of a unit's INI.
    Unit {
        #[cfg_attr(not(test), allow(dead_code))]
        id: UnitId,
        kind: UnitKind,
        dress: UnitDress,
        action: &'static str,
    },
    Game(GameSound),
}

#[derive(Clone, Copy)]
pub(crate) struct SoundRequest {
    pub(crate) sound: Sound,
    pub(crate) delay_seconds: f64,
}

impl SoundRequest {
    pub(crate) fn unit(
        id: UnitId,
        (kind, dress): (UnitKind, UnitDress),
        action: &'static str,
        delay_seconds: f64,
    ) -> Self {
        Self {
            sound: Sound::Unit {
                id,
                kind,
                dress,
                action,
            },
            delay_seconds,
        }
    }

    pub(crate) fn game(sound: GameSound, delay_seconds: f64) -> Self {
        Self {
            sound: Sound::Game(sound),
            delay_seconds,
        }
    }
}

#[cfg(test)]
impl SoundRequest {
    /// The INI action, or the game sound's name.
    pub(crate) fn name(&self) -> &'static str {
        match self.sound {
            Sound::Unit { action, .. } => action,
            Sound::Game(sound) => sound.name(),
        }
    }

    pub(crate) fn of_unit(&self) -> (UnitId, UnitKind) {
        match self.sound {
            Sound::Unit { id, kind, .. } => (id, kind),
            Sound::Game(sound) => panic!("{sound:?} belongs to no unit"),
        }
    }
}

/// Plays one-shot sounds and the timed cues of unit actions.
pub(crate) struct EffectsPlayer {
    #[cfg(feature = "desktop-audio")]
    inner: backend::EffectsPlayer,
}

impl EffectsPlayer {
    pub(crate) fn new(context: &super::AssetContext, mixer: &mut super::Mixer) -> Self {
        #[cfg(feature = "desktop-audio")]
        {
            Self {
                inner: backend::EffectsPlayer::new(context, mixer),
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

    /// Plays `sound` at the next update.
    pub(crate) fn play(&mut self, sound: GameSound) {
        self.play_after(sound, 0.0);
    }

    /// Plays `sound` that long after the next update.
    pub(crate) fn play_after(&mut self, sound: GameSound, delay_seconds: f64) {
        #[cfg(feature = "desktop-audio")]
        self.inner.play_after(sound, delay_seconds);
        #[cfg(not(feature = "desktop-audio"))]
        let _ = (sound, delay_seconds);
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
