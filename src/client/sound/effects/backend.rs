//! Sound effect lookup and playback, kept separate from simulation and drawing.
use super::super::asset_error::AssetResult;
use super::super::audio_assets::AudioLibrary;
use super::super::game_sounds::GameSound;
use super::super::media::MediaResolver;
use super::super::mixer::{Bus, Mixer};
use super::worker;
use kira::{Tween, sound::static_sound::StaticSoundHandle};
use macroquad::time::get_time;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

// Cold assets and backgrounded windows must not produce a burst of old cues.
fn cue_is_fresh(at: f64, now: f64) -> bool {
    now - at <= 0.25
}

/// Plays one-shot sounds and the timed cues of unit actions.
pub(crate) struct EffectsPlayer {
    /// Absent when audio is off.
    output: Option<(worker::PreparationWorker, Bus)>,
    library: Option<Arc<AudioLibrary>>,
    /// Game sounds to start at the next update.
    due: Vec<(PathBuf, f64)>,
    prepared: HashMap<PathBuf, worker::Prepared>,
    /// When each sound still being prepared was due.
    waiting: HashMap<PathBuf, Vec<f64>>,
    scheduled: Scheduled,
}

/// The cues the mixer holds but has not started, with when each is due.
#[derive(Default)]
struct Scheduled(Vec<(f64, StaticSoundHandle)>);

impl Scheduled {
    /// Hands the cues to the mixer, which starts each one on its own clock.
    fn play(&mut self, bus: &mut Bus, prepared: &worker::PreparedSound, at: f64, now: f64) {
        for cue in &prepared.cues {
            let at = at + cue.delay_seconds;
            if !cue_is_fresh(at, now) {
                continue;
            }
            let delay = Duration::from_secs_f64((at - now).max(0.0));
            match bus.track.play(cue.sound.start_time(delay)) {
                Ok(sound) if at > now => self.0.push((at, sound)),
                Ok(_) => {}
                Err(error) => eprintln!("Could not play {}: {error}", cue.path.display()),
            }
        }
    }

    fn forget_started(&mut self, now: f64) {
        self.0.retain(|&(at, _)| at > now);
    }

    fn cancel(&mut self, now: f64) {
        self.forget_started(now);
        for (_, mut sound) in self.0.drain(..) {
            sound.stop(Tween::default());
        }
    }
}

impl EffectsPlayer {
    pub(super) fn new(context: &super::super::AssetContext, mixer: &mut Mixer) -> Self {
        let worker = context.audio.as_ref().and_then(|library| {
            worker::PreparationWorker::new(library.clone())
                .map_err(|error| eprintln!("Could not start sound effects worker: {error}"))
                .ok()
        });
        Self {
            output: worker.zip(mixer.bus()),
            library: context.audio.clone(),
            due: Vec::new(),
            prepared: HashMap::new(),
            waiting: HashMap::new(),
            scheduled: Scheduled::default(),
        }
    }

    /// Cues already playing are left to finish.
    pub(super) fn cancel_scheduled(&mut self) {
        self.waiting.clear();
        self.scheduled.cancel(get_time());
    }

    pub(super) fn play_after(&mut self, sound: GameSound, delay_seconds: f64) {
        let Some(library) = &self.library else {
            return;
        };
        match library.resolve_key(sound.source().0) {
            Ok(path) => self.due.extend(path.map(|path| (path, delay_seconds))),
            Err(error) => eprintln!("Could not find a sound: {error}"),
        }
    }

    pub(super) fn update(
        &mut self,
        paths: impl IntoIterator<Item = (PathBuf, f64)>,
        muted: bool,
        volume: u8,
    ) {
        let due = std::mem::take(&mut self.due);
        let paths = due.into_iter().chain(paths);
        let Some((worker, bus)) = &mut self.output else {
            return;
        };
        bus.set_level(muted, volume);
        if muted {
            self.waiting.clear();
        }
        let now = get_time();
        self.scheduled.forget_started(now);
        for (path, prepared) in worker.ready() {
            match &prepared {
                Ok(sound) => {
                    for at in self.waiting.remove(&path).unwrap_or_default() {
                        self.scheduled.play(bus, sound, at, now);
                    }
                }
                Err(error) => {
                    self.waiting.remove(&path);
                    eprintln!("Could not prepare sound {}: {error}", path.display());
                }
            }
            self.prepared.insert(path, prepared);
        }
        if muted {
            return;
        }
        for (path, delay) in paths {
            let at = now + delay.max(0.0);
            match self.prepared.get(&path) {
                Some(Ok(sound)) => self.scheduled.play(bus, sound, at, now),
                Some(Err(_)) => {}
                None if self.waiting.contains_key(&path) => {
                    self.waiting.entry(path).or_default().push(at);
                }
                None => match worker.request(path.clone()) {
                    Ok(()) => {
                        self.waiting.insert(path, vec![at]);
                    }
                    Err(error) => {
                        eprintln!("Could not request sound: {error}");
                        self.prepared.insert(path, Err(error));
                    }
                },
            }
        }
    }
}

pub(super) fn resolve_amb_component(
    media: &MediaResolver,
    amb_path: &Path,
    reference: &str,
    index: &mut Option<HashMap<String, PathBuf>>,
) -> AssetResult<Option<PathBuf>> {
    if let Some(found) = super::super::unit_media::UnitMedia::new(media)
        .lookup(amb_path, reference)
        .map_err(|e| e.context(format!("AMB {}", amb_path.display())))?
    {
        return Ok(Some(found.path));
    }
    if index.is_none() {
        *index = Some(super::super::unit_media::build_unit_audio_index(media)?);
    }
    Ok(index
        .as_ref()
        .and_then(|index| index.get(&reference.to_ascii_lowercase()).cloned()))
}

#[cfg(test)]
mod tests {
    use super::super::super::audio_assets::decode;
    use super::super::super::mixer::test_device::TestDevice;
    use super::*;
    use std::fs;

    #[test]
    fn cues_wait_for_their_delay_and_then_end() {
        let root = std::env::temp_dir().join(format!("civcraft-unit-cues-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("tone.ogg");
        fs::write(
            &path,
            include_bytes!("../../../../tests/fixtures/audio/tone.ogg"),
        )
        .unwrap();
        let sound = decode(&path).unwrap();
        let length = (sound.duration().as_secs_f64() * 10.0).ceil() as usize;
        let cue = |delay_seconds| worker::PreparedCue {
            path: path.clone(),
            delay_seconds,
            sound: sound.clone(),
        };
        let prepared = worker::PreparedSound {
            cues: vec![cue(0.0), cue(2.0)],
        };
        let mut device = TestDevice::new();
        let mut bus = Bus::new(&mut device.0).unwrap();
        let mut scheduled = Scheduled::default();
        scheduled.play(&mut bus, &prepared, 10.0, 10.0);
        assert_eq!(bus.track.num_sounds(), 2);
        device.run(length + 2);
        assert_eq!(bus.track.num_sounds(), 1, "the second is still waiting");
        device.run(20 + length);
        assert_eq!(bus.track.num_sounds(), 0);

        // Loaded a second late: the first cue is stale, the second is not.
        scheduled.play(&mut bus, &prepared, 10.0, 11.0);
        assert_eq!(bus.track.num_sounds(), 1);
        device.run(20 + length);
        assert_eq!(bus.track.num_sounds(), 0);

        // Cancelled at once: only the cue that is already due still plays.
        scheduled.forget_started(20.0);
        scheduled.play(&mut bus, &prepared, 20.0, 20.0);
        assert_eq!(bus.track.num_sounds(), 2);
        assert_eq!(scheduled.0.len(), 1);
        scheduled.cancel(20.0);
        device.run(length + 2);
        assert_eq!(bus.track.num_sounds(), 0, "the later cue never starts");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn overdue_cues_expire_instead_of_catching_up_after_loading() {
        assert!(cue_is_fresh(10.0, 10.0));
        assert!(cue_is_fresh(11.0, 10.0));
        assert!(cue_is_fresh(10.0, 10.25));
        assert!(!cue_is_fresh(10.0, 10.251));
    }

    #[test]
    fn amb_global_fallback_is_deterministic_and_obeys_edition_precedence() {
        let root = std::env::temp_dir().join(format!("civcraft-amb-media-{}", std::process::id()));
        let owner = root.join("Conquests/Art/Units/Archer/run.amb");
        fs::create_dir_all(owner.parent().unwrap()).unwrap();
        fs::write(&owner, "cue").unwrap();
        let expansion = root.join("Conquests/Art/Units/Other/Shared.WAV");
        let base = root.join("Art/Units/Other/shared.wav");
        for path in [&expansion, &base] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "wav").unwrap();
        }
        let media = MediaResolver::installation(&root);
        let mut index = None;
        let found = resolve_amb_component(&media, &owner, "shared.wav", &mut index)
            .unwrap()
            .unwrap();
        assert_eq!(found, expansion.canonicalize().unwrap());
        assert!(index.is_some());
        assert!(
            resolve_amb_component(&media, &owner, "missing.wav", &mut index)
                .unwrap()
                .is_none()
        );
        assert!(resolve_amb_component(&media, &owner, "/absolute", &mut index).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
