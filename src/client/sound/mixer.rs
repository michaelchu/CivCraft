//! The audio device and its volume buses. Silent without `desktop-audio`.

#[cfg(feature = "desktop-audio")]
use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween,
    backend::Backend,
    track::{TrackBuilder, TrackHandle},
};

/// Owns the audio device, so it must outlive the players.
pub(crate) struct Mixer {
    #[cfg(feature = "desktop-audio")]
    manager: Option<AudioManager<DefaultBackend>>,
}

impl Mixer {
    /// Stays silent when audio is off or no device can be opened.
    pub(crate) fn open(context: &super::AssetContext) -> Self {
        #[cfg(feature = "desktop-audio")]
        {
            let manager = context.audio.as_ref().and_then(|_| {
                AudioManager::new(AudioManagerSettings::default())
                    .map_err(|error| eprintln!("Could not open an audio device: {error}"))
                    .ok()
            });
            Self { manager }
        }
        #[cfg(not(feature = "desktop-audio"))]
        {
            let _ = context;
            Self {}
        }
    }

    #[cfg(feature = "desktop-audio")]
    pub(in crate::client) fn bus(&mut self) -> Option<Bus> {
        Bus::new(self.manager.as_mut()?)
            .map_err(|error| eprintln!("Could not add an audio bus: {error}"))
            .ok()
    }
}

/// Sounds that share one volume setting.
#[cfg(feature = "desktop-audio")]
pub(in crate::client) struct Bus {
    pub track: TrackHandle,
    level: Option<(bool, u8)>,
}

#[cfg(feature = "desktop-audio")]
impl Bus {
    /// Enough for a busy turn's unit cues, which are queued ahead of time.
    const SOUNDS: usize = 512;

    pub fn new<B: Backend>(
        manager: &mut AudioManager<B>,
    ) -> Result<Self, kira::ResourceLimitReached> {
        let track = manager.add_sub_track(
            TrackBuilder::new()
                .volume(Decibels::SILENCE)
                .sound_capacity(Self::SOUNDS),
        )?;
        Ok(Self { track, level: None })
    }

    /// Follows the player's setting. Cheap to call every frame.
    pub fn set_level(&mut self, muted: bool, volume: u8) {
        if self.level != Some((muted, volume)) {
            self.level = Some((muted, volume));
            self.track
                .set_volume(decibels(muted, volume), Tween::default());
        }
    }
}

/// The setting is a share of full amplitude, not of loudness in decibels.
#[cfg(feature = "desktop-audio")]
fn decibels(muted: bool, volume: u8) -> Decibels {
    if muted || volume == 0 {
        Decibels::SILENCE
    } else {
        Decibels(20.0 * (f32::from(volume.min(100)) / 100.0).log10())
    }
}

/// A device that is stepped by hand, to test players without sound hardware.
#[cfg(all(test, feature = "desktop-audio"))]
pub(in crate::client) mod test_device {
    use kira::{
        AudioManager, AudioManagerSettings,
        backend::mock::{MockBackend, MockBackendSettings},
    };

    const RATE: u32 = 1280;

    pub struct TestDevice(pub AudioManager<MockBackend>);

    impl TestDevice {
        pub fn new() -> Self {
            Self(
                AudioManager::new(AudioManagerSettings {
                    backend_settings: MockBackendSettings { sample_rate: RATE },
                    ..Default::default()
                })
                .unwrap(),
            )
        }

        /// Plays on in steps of a tenth of a second.
        pub fn run(&mut self, tenths: usize) {
            for _ in 0..tenths {
                self.0.backend_mut().on_start_processing();
                self.0.backend_mut().process();
            }
            // Publishes what the last step changed.
            self.0.backend_mut().on_start_processing();
        }
    }
}

#[cfg(all(test, feature = "desktop-audio"))]
mod tests {
    use super::*;

    #[test]
    fn the_volume_setting_is_a_share_of_full_amplitude() {
        for volume in [1, 25, 50, 100] {
            let amplitude = decibels(false, volume).as_amplitude();
            assert!((amplitude - f32::from(volume) / 100.0).abs() < 1e-4);
        }
        assert_eq!(decibels(false, 0).as_amplitude(), 0.0);
        assert_eq!(decibels(true, 100).as_amplitude(), 0.0);
    }
}
