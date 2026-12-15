//! Menu, campaign and diplomacy music loaded through configured media roots.
use super::super::asset_error::{AssetError, AssetResult};
use super::super::audio_assets::{AudioLibrary, decode};
use super::super::mixer::{Bus, Mixer};
use super::{MusicCue, TalksCue};
use crate::rules::TechEra;
#[cfg(test)]
use crate::sim::HUMAN;
use kira::{
    Easing, StartTime, Tween,
    sound::{
        FromFileError, PlaybackState,
        static_sound::{StaticSoundData, StaticSoundHandle},
        streaming::{StreamingSoundData, StreamingSoundHandle},
    },
};
#[cfg(test)]
use std::path::Path;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::Duration,
};

const CULTURE_GROUP_CODES: [&str; 5] = ["NA", "EC", "GR", "ME", "OR"];
const GENERIC_MODERN_TRACKS: [&str; 3] = [
    "build/IndModern/SmashFull.mp3",
    "build/IndModern/StarsFull.mp3",
    "build/IndModern/Techno MixFull.mp3",
];

/// Kira fades in decibels. These curves come close to an even change in
/// amplitude, so two cross-fading tracks do not both drop out halfway.
fn fade_in(after: Duration) -> Tween {
    Tween {
        start_time: StartTime::Delayed(after),
        easing: Easing::OutPowi(3),
        ..FADE_OUT
    }
}
const FADE_OUT: Tween = Tween {
    start_time: StartTime::Immediate,
    duration: Duration::from_millis(650),
    easing: Easing::InPowi(3),
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cue {
    Menu,
    Campaign(MusicCue),
    Talks {
        culture: &'static str,
        late: bool,
        at_war: bool,
    },
}

impl Cue {
    fn talks(TalksCue { leader, at_war }: TalksCue) -> Option<Self> {
        let late = matches!(leader.era, TechEra::Industrial | TechEra::Modern);
        let culture = match group_code(leader.culture_group)? {
            // There is no late Greco-Roman track, so they share the European one.
            "GR" if late => "EC",
            code => code,
        };
        Some(Self::Talks {
            culture,
            late,
            at_war,
        })
    }

    /// The catalog entry of a cue that always plays the same track.
    fn key(self) -> Option<String> {
        match self {
            Cue::Menu => Some("menu.main".to_owned()),
            Cue::Campaign(_) => None,
            Cue::Talks {
                culture,
                late,
                at_war,
            } => {
                let age = if late { "late" } else { "early" };
                let pact = if at_war { "war" } else { "peace" };
                Some(format!("diplomacy.{age}.{culture}.{pact}"))
            }
        }
    }
}

impl std::fmt::Display for Cue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Cue::Menu => write!(f, "the main menu"),
            Cue::Campaign(cue) => {
                write!(f, "{} culture group {}", cue.era.name(), cue.culture_group)
            }
            Cue::Talks {
                culture,
                late,
                at_war,
            } => {
                let age = if *late { "late" } else { "early" };
                let pact = if *at_war { "war" } else { "peace" };
                write!(f, "{age} {culture} talks at {pact}")
            }
        }
    }
}

#[cfg(test)]
fn human_music_cue(
    era_for_player: impl Fn(usize) -> TechEra,
    culture_group_for_player: impl Fn(usize) -> i32,
) -> MusicCue {
    MusicCue {
        era: era_for_player(HUMAN),
        culture_group: culture_group_for_player(HUMAN),
    }
}

fn request_music_cue(requested: &mut Option<Cue>, cue: Cue) -> bool {
    if *requested == Some(cue) {
        false
    } else {
        *requested = Some(cue);
        true
    }
}

pub(crate) struct MusicPlayer {
    /// Absent when audio is off.
    output: Option<Output>,
}

struct Output {
    library: Arc<AudioLibrary>,
    /// The menus and the campaign.
    main: Deck,
    /// Apart from `main`, so that it can wait in place while talks are open.
    talks: Deck,
    main_held: bool,
}

/// One looping track at a time, on a bus of its own.
struct Deck {
    bus: Bus,
    requested_cue: Option<Cue>,
    pending_load: Option<Receiver<AssetResult<PreparedMusic>>>,
    playing: Option<Playing>,
}

struct PreparedMusic {
    intro: Option<StaticSoundData>,
    full_track: StreamingSoundData<FromFileError>,
}

impl PreparedMusic {
    fn load(paths: &MusicPaths, looped: bool) -> AssetResult<Self> {
        let mut full_track = StreamingSoundData::from_file(&paths.full_track)
            .map_err(|error| AssetError::decode(&paths.full_track, error))?;
        if looped {
            full_track = full_track.loop_region(..);
        }
        Ok(Self {
            intro: join_clips(&paths.clips)?,
            full_track,
        })
    }
}

/// Joins an Ancient track's intro clips into one sound.
fn join_clips(paths: &[PathBuf]) -> AssetResult<Option<StaticSoundData>> {
    let mut joined: Option<StaticSoundData> = None;
    let mut frames = Vec::new();
    for path in paths {
        let clip = decode(path)?;
        frames.extend_from_slice(&clip.frames);
        let rate = joined.get_or_insert_with(|| clip.clone()).sample_rate;
        if clip.sample_rate != rate {
            return Err(AssetError::decode(
                path,
                "Ancient intro clips do not share a sample rate",
            ));
        }
    }
    Ok(joined.map(|first| StaticSoundData {
        frames: frames.into(),
        ..first
    }))
}

struct Playing {
    intro: Option<StaticSoundHandle>,
    full_track: StreamingSoundHandle<FromFileError>,
}

impl Playing {
    /// Queues the full track behind its intro, if it has one.
    fn start(bus: &mut Bus, prepared: PreparedMusic) -> Result<Self, String> {
        let intro_length = prepared
            .intro
            .as_ref()
            .map_or(Duration::ZERO, StaticSoundData::duration);
        let full_track = bus
            .track
            .play(
                prepared
                    .full_track
                    .start_time(intro_length)
                    .fade_in_tween(fade_in(intro_length)),
            )
            .map_err(|error| error.to_string())?;
        let mut playing = Self {
            intro: None,
            full_track,
        };
        if let Some(intro) = prepared.intro {
            match bus.track.play(intro.fade_in_tween(fade_in(Duration::ZERO))) {
                Ok(intro) => playing.intro = Some(intro),
                Err(error) => {
                    playing.fade_out();
                    return Err(error.to_string());
                }
            }
        }
        Ok(playing)
    }

    fn fade_out(mut self) {
        if let Some(intro) = &mut self.intro {
            intro.stop(FADE_OUT);
        }
        self.full_track.stop(FADE_OUT);
    }
}

impl MusicPlayer {
    pub(super) fn new(context: &super::super::AssetContext, mixer: &mut Mixer) -> Self {
        let output = context.audio.clone().and_then(|library| {
            let (main, talks) = (mixer.bus()?, mixer.bus()?);
            Some(Output::new(library, main, talks))
        });
        Self { output }
    }

    pub(super) fn update(
        &mut self,
        campaign: MusicCue,
        talks: Option<TalksCue>,
        muted: bool,
        volume: u8,
    ) {
        let talks = talks.and_then(Cue::talks);
        self.play(Cue::Campaign(campaign), talks, muted, volume);
    }

    pub(super) fn update_menu(&mut self, muted: bool, volume: u8) {
        self.play(Cue::Menu, None, muted, volume);
    }

    fn play(&mut self, main: Cue, talks: Option<Cue>, muted: bool, volume: u8) {
        if let Some(output) = &mut self.output {
            output.main.bus.set_level(muted, volume);
            output.talks.bus.set_level(muted, volume);
            output.play(main, talks);
        }
    }
}

impl Output {
    fn new(library: Arc<AudioLibrary>, main: Bus, talks: Bus) -> Self {
        Self {
            library,
            main: Deck::new(main),
            talks: Deck::new(talks),
            main_held: false,
        }
    }

    fn play(&mut self, main: Cue, talks: Option<Cue>) {
        self.main.play(&self.library, main);
        match talks {
            Some(cue) => self.talks.play(&self.library, cue),
            None => self.talks.stop(),
        }
        // Held only once there is something to hear instead.
        let hold = self.talks.is_playing();
        if hold != self.main_held {
            self.main_held = hold;
            if hold {
                self.main.bus.track.pause(FADE_OUT);
            } else {
                self.main.bus.track.resume(fade_in(Duration::ZERO));
            }
        }
    }
}

impl Deck {
    fn new(bus: Bus) -> Self {
        Self {
            bus,
            requested_cue: None,
            pending_load: None,
            playing: None,
        }
    }

    fn play(&mut self, library: &AudioLibrary, cue: Cue) {
        if request_music_cue(&mut self.requested_cue, cue) {
            // Dropping an unfinished load keeps its track from starting.
            self.pending_load = None;
            match resolve_library_music(library, cue) {
                Ok(Some((paths, looped))) => {
                    let (sender, receiver) = mpsc::channel();
                    thread::spawn(move || {
                        // Nobody is listening once another track is wanted.
                        let _ = sender.send(PreparedMusic::load(&paths, looped));
                    });
                    self.pending_load = Some(receiver);
                }
                Ok(None) => {
                    self.fade_out();
                    eprintln!("No Civ III music track found for {cue}");
                }
                Err(error) => {
                    self.fade_out();
                    eprintln!("Could not resolve music: {error}");
                }
            }
        }
        self.start_loaded();
        if let Some(playing) = &mut self.playing {
            while let Some(error) = playing.full_track.pop_error() {
                eprintln!("Could not stream music: {error}");
            }
        }
    }

    fn stop(&mut self) {
        self.requested_cue = None;
        self.pending_load = None;
        self.fade_out();
    }

    /// False once a track that does not loop has ended.
    fn is_playing(&self) -> bool {
        self.playing
            .as_ref()
            .is_some_and(|playing| playing.full_track.state() != PlaybackState::Stopped)
    }

    /// The last track plays on until the next one is ready to fade in.
    fn start_loaded(&mut self) {
        let Some(receiver) = &self.pending_load else {
            return;
        };
        let loaded = match receiver.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("the loading thread ended before returning a track".to_owned())
            }
            Ok(loaded) => loaded.map_err(|error| error.to_string()),
        };
        self.pending_load = None;
        self.fade_out();
        match loaded.and_then(|prepared| Playing::start(&mut self.bus, prepared)) {
            Ok(playing) => self.playing = Some(playing),
            Err(error) => eprintln!("Could not play music: {error}"),
        }
    }

    fn fade_out(&mut self) {
        if let Some(playing) = self.playing.take() {
            playing.fade_out();
        }
    }
}

struct MusicPaths {
    clips: Vec<PathBuf>,
    full_track: PathBuf,
}

#[cfg(test)]
fn resolve_music_file(root: &Path, relative: &Path) -> Option<PathBuf> {
    let roots = if root.file_name().is_some_and(|name| name == "Sounds") {
        let install = root.parent()?;
        vec![
            install.join("Conquests/Sounds"),
            install.join("civ3PTW/Sounds"),
            root.to_owned(),
        ]
    } else {
        vec![root.to_owned()]
    };
    super::super::media::MediaResolver::new(roots)
        .resolve(relative.to_str()?)
        .ok()
        .filter(|p| p.is_file())
}

#[cfg(test)]
fn resolve_music_paths(root: &Path, cue: MusicCue) -> Option<MusicPaths> {
    let full_track = resolve_track(root, cue.era, cue.culture_group)?;
    let clips = if cue.era == TechEra::Ancient {
        if let Some(code) = group_code(cue.culture_group) {
            (b'a'..=b'i')
                .filter_map(|letter| {
                    resolve_music_file(
                        root,
                        Path::new(&format!("build/ancient/Anc{code}{}.wav", letter as char)),
                    )
                })
                .collect()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    Some(MusicPaths { clips, full_track })
}

fn group_code(group: i32) -> Option<&'static str> {
    CULTURE_GROUP_CODES
        .get(usize::try_from(group).ok()?)
        .copied()
}

fn exact_track(era: TechEra, group: i32) -> Option<PathBuf> {
    let code = group_code(group)?;
    let relative = match era {
        TechEra::Ancient => {
            let full = if code == "ME" { "Full" } else { "full" };
            format!("build/ancient/Anc{code}{full}.mp3")
        }
        TechEra::MiddleAges => {
            format!("build/Middle Ages/Mid{code}Full.mp3")
        }
        TechEra::Industrial => {
            format!("build/IndModern/Ind{code}Full.mp3")
        }
        TechEra::Modern => return None,
    };
    Some(PathBuf::from(relative))
}

fn ordered_group_codes(group: i32) -> impl Iterator<Item = &'static str> {
    let offset = usize::try_from(group).unwrap_or_default() % CULTURE_GROUP_CODES.len();
    (0..CULTURE_GROUP_CODES.len())
        .map(move |index| CULTURE_GROUP_CODES[(offset + index) % CULTURE_GROUP_CODES.len()])
}

fn music_candidates(era: TechEra, group: i32) -> Vec<PathBuf> {
    let mut candidates: Vec<_> = exact_track(era, group).into_iter().collect();
    let fallbacks: Vec<_> = match era {
        TechEra::Ancient => ordered_group_codes(group)
            .map(|code| {
                let full = if code == "ME" { "Full" } else { "full" };
                PathBuf::from(format!("build/ancient/Anc{code}{full}.mp3"))
            })
            .collect(),
        TechEra::MiddleAges => ordered_group_codes(group)
            .map(|code| PathBuf::from(format!("build/Middle Ages/Mid{code}Full.mp3")))
            .collect(),
        TechEra::Industrial => ordered_group_codes(group)
            .map(|code| PathBuf::from(format!("build/IndModern/Ind{code}Full.mp3")))
            .collect(),
        TechEra::Modern => {
            let offset = usize::try_from(group).unwrap_or_default() % GENERIC_MODERN_TRACKS.len();
            (0..GENERIC_MODERN_TRACKS.len())
                .map(|i| {
                    PathBuf::from(GENERIC_MODERN_TRACKS[(offset + i) % GENERIC_MODERN_TRACKS.len()])
                })
                .collect()
        }
    };
    candidates.extend(fallbacks);
    candidates
}
#[cfg(test)]
fn resolve_track(root: &Path, era: TechEra, group: i32) -> Option<PathBuf> {
    music_candidates(era, group)
        .into_iter()
        .find_map(|p| resolve_music_file(root, &p))
}
fn resolve_library_music(
    library: &AudioLibrary,
    cue: Cue,
) -> AssetResult<Option<(MusicPaths, bool)>> {
    if let Some(key) = cue.key() {
        let looped = library.cue(&key)?.looped;
        return Ok(library.resolve_key(&key)?.map(|full_track| {
            let clips = Vec::new();
            (MusicPaths { clips, full_track }, looped)
        }));
    }
    let Cue::Campaign(cue) = cue else {
        return Ok(None);
    };
    for candidate in music_candidates(cue.era, cue.culture_group) {
        let logical = format!("Sounds/{}", candidate.to_string_lossy());
        if let Some(full_track) = library.resolve_default(&logical)? {
            let mut clips = Vec::new();
            if cue.era == TechEra::Ancient
                && let Some(code) = group_code(cue.culture_group)
            {
                for letter in b'a'..=b'i' {
                    if let Some(path) = library.resolve_default(&format!(
                        "Sounds/build/ancient/Anc{code}{}.wav",
                        letter as char
                    ))? {
                        clips.push(path);
                    }
                }
            }
            return Ok(Some((
                MusicPaths { clips, full_track },
                library.default_looped(&logical),
            )));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::super::super::media::{AssetRoots, MediaResolver};
    use super::super::super::mixer::test_device::TestDevice;
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_sounds() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "civcraft-audio-{}-{}",
            std::process::id(),
            TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        root.canonicalize().unwrap()
    }

    #[test]
    fn music_uses_expansion_precedence_and_case_insensitive_clip_names() {
        let install = temp_sounds();
        let root = install.join("Sounds");
        let base = root.join("build/ancient");
        let expansion = install.join("conquests/sounds/BUILD/ANCIENT");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(&expansion).unwrap();
        fs::write(base.join("AncGRfull.mp3"), "base").unwrap();
        let track = expansion.join("ancgrFULL.MP3");
        let clip = expansion.join("ancgrA.WAV");
        fs::write(&track, "expansion").unwrap();
        fs::write(&clip, "intro").unwrap();
        let paths = resolve_music_paths(
            &root,
            MusicCue {
                era: TechEra::Ancient,
                culture_group: 2,
            },
        )
        .unwrap();
        assert_eq!(paths.full_track, track);
        assert_eq!(paths.clips, vec![clip]);
        fs::remove_dir_all(install).unwrap();
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn culture_groups_map_to_the_native_music_codes() {
        assert_eq!(group_code(0), Some("NA"));
        assert_eq!(group_code(1), Some("EC"));
        assert_eq!(group_code(2), Some("GR"));
        assert_eq!(group_code(3), Some("ME"));
        assert_eq!(group_code(4), Some("OR"));
        assert_eq!(group_code(5), None);
    }

    #[test]
    fn human_era_change_requests_a_track_once() {
        let mut requested = None;
        let ancient = MusicCue {
            era: TechEra::Ancient,
            culture_group: 2,
        };
        let middle_ages = MusicCue {
            era: TechEra::MiddleAges,
            culture_group: 2,
        };

        assert!(request_music_cue(&mut requested, Cue::Campaign(ancient)));
        assert!(!request_music_cue(&mut requested, Cue::Campaign(ancient)));
        assert!(request_music_cue(
            &mut requested,
            Cue::Campaign(middle_ages)
        ));
        assert!(!request_music_cue(
            &mut requested,
            Cue::Campaign(middle_ages)
        ));
    }

    #[test]
    fn ai_era_changes_do_not_change_the_human_music_cue() {
        let mut eras = [TechEra::Ancient, TechEra::Ancient];
        let groups = [2, 4];
        let initial = human_music_cue(|owner| eras[owner], |owner| groups[owner]);

        eras[1] = TechEra::Modern;
        assert_eq!(
            human_music_cue(|owner| eras[owner], |owner| groups[owner]),
            initial
        );

        eras[HUMAN] = TechEra::MiddleAges;
        let after_human_discovery = human_music_cue(|owner| eras[owner], |owner| groups[owner]);
        assert_eq!(after_human_discovery.era, TechEra::MiddleAges);
        assert_ne!(after_human_discovery, initial);
    }

    #[test]
    fn changing_culture_group_also_requests_a_new_track_once() {
        let mut requested = None;
        let ancient_greek = MusicCue {
            era: TechEra::Ancient,
            culture_group: 2,
        };
        let ancient_oriental = MusicCue {
            era: TechEra::Ancient,
            culture_group: 4,
        };

        assert!(request_music_cue(
            &mut requested,
            Cue::Campaign(ancient_greek)
        ));
        assert!(request_music_cue(
            &mut requested,
            Cue::Campaign(ancient_oriental)
        ));
        assert!(!request_music_cue(
            &mut requested,
            Cue::Campaign(ancient_oriental)
        ));
    }

    #[test]
    fn entering_and_leaving_the_menu_each_request_a_track_once() {
        let mut requested = None;
        let campaign = Cue::Campaign(MusicCue {
            era: TechEra::Ancient,
            culture_group: 2,
        });

        for cue in [Cue::Menu, campaign, Cue::Menu] {
            assert!(request_music_cue(&mut requested, cue));
            assert!(!request_music_cue(&mut requested, cue));
        }
    }

    #[test]
    fn menu_theme_prefers_conquests_and_loops() {
        let install = temp_sounds();
        let base = install.join("Sounds/Menu");
        let expansion = install.join("Conquests/sounds/Menu");
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("Menu1.mp3"), "base").unwrap();
        let library =
            AudioLibrary::new(std::sync::Arc::new(MediaResolver::installation(&install))).unwrap();
        let (paths, _) = resolve_library_music(&library, Cue::Menu).unwrap().unwrap();
        assert_eq!(paths.full_track, base.join("Menu1.mp3"));

        fs::create_dir_all(&expansion).unwrap();
        fs::write(expansion.join("Menu1.mp3"), "expansion").unwrap();
        let library =
            AudioLibrary::new(std::sync::Arc::new(MediaResolver::installation(&install))).unwrap();
        let (paths, looped) = resolve_library_music(&library, Cue::Menu).unwrap().unwrap();
        assert_eq!(paths.full_track, expansion.join("Menu1.mp3"));
        assert!(paths.clips.is_empty());
        assert!(looped);
        fs::remove_dir_all(install).unwrap();
    }

    #[test]
    fn an_install_without_the_menu_theme_has_no_menu_track() {
        let install = temp_sounds();
        let library =
            AudioLibrary::new(std::sync::Arc::new(MediaResolver::installation(&install))).unwrap();
        assert!(
            resolve_library_music(&library, Cue::Menu)
                .unwrap()
                .is_none()
        );
        fs::remove_dir_all(install).unwrap();
    }

    #[test]
    fn exact_tracks_resolve_for_all_ancient_and_medieval_groups() {
        let root = temp_sounds();
        for era in [TechEra::Ancient, TechEra::MiddleAges] {
            for group in 0..5 {
                let relative = exact_track(era, group).unwrap();
                let full_path = root.join(relative);
                fs::create_dir_all(full_path.parent().unwrap()).unwrap();
                fs::write(&full_path, b"track").unwrap();
                assert_eq!(resolve_track(&root, era, group), Some(full_path));
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn industrial_missing_group_uses_an_industrial_fallback() {
        let root = temp_sounds();
        let fallback = root.join("build/IndModern/IndECFull.mp3");
        fs::create_dir_all(fallback.parent().unwrap()).unwrap();
        fs::write(&fallback, b"track").unwrap();
        assert_eq!(resolve_track(&root, TechEra::Industrial, 0), Some(fallback));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn modern_tracks_resolve_from_the_generic_modern_pool() {
        let root = temp_sounds();
        let fallback = root.join("build/IndModern/StarsFull.mp3");
        fs::create_dir_all(fallback.parent().unwrap()).unwrap();
        fs::write(&fallback, b"track").unwrap();
        assert_eq!(resolve_track(&root, TechEra::Modern, 1), Some(fallback));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn every_era_and_culture_group_has_a_resolvable_track_or_fallback() {
        let root = temp_sounds();
        let groups = [0, 1, 2, 3, 4];
        for group in groups {
            for era in [TechEra::Ancient, TechEra::MiddleAges, TechEra::Industrial] {
                if let Some(relative) = exact_track(era, group)
                    && (era != TechEra::Industrial || group != 0)
                {
                    let path = root.join(relative);
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, b"track").unwrap();
                }
            }
        }
        for relative in GENERIC_MODERN_TRACKS {
            let path = root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"track").unwrap();
        }

        for era in TechEra::ALL {
            for group in groups {
                assert!(
                    resolve_track(&root, era, group).is_some(),
                    "{era:?}, group {group}"
                );
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    fn write_wav(path: &Path, seconds: u32, rate: u32) {
        let data = vec![64_u8; (seconds * rate * 2) as usize];
        let size = data.len() as u32;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + size).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend([1_u16, 1].map(u16::to_le_bytes).concat());
        wav.extend([rate, rate * 2].map(u32::to_le_bytes).concat());
        wav.extend([2_u16, 16].map(u16::to_le_bytes).concat());
        wav.extend(b"data");
        wav.extend(size.to_le_bytes());
        wav.extend(data);
        fs::write(path, wav).unwrap();
    }

    fn prepared(root: &Path, clips: &[u32]) -> PreparedMusic {
        let full_track = root.join("full.wav");
        write_wav(&full_track, 8, 1000);
        let clips = clips
            .iter()
            .enumerate()
            .map(|(index, &seconds)| {
                let path = root.join(format!("{index}.wav"));
                write_wav(&path, seconds, 1000);
                path
            })
            .collect();
        PreparedMusic::load(&MusicPaths { clips, full_track }, true).unwrap()
    }

    /// Streams decode on their own thread, so give it time to fill up.
    fn settle() {
        thread::sleep(Duration::from_millis(50));
    }

    #[test]
    fn the_full_track_follows_its_intro_and_loops() {
        let root = temp_sounds();
        let mut device = TestDevice::new();
        let mut bus = Bus::new(&mut device.0).unwrap();
        let mut playing = Playing::start(&mut bus, prepared(&root, &[1, 2])).unwrap();
        settle();
        device.run(25);
        let intro = playing.intro.as_ref().unwrap();
        assert_eq!(intro.state(), PlaybackState::Playing);
        assert!(intro.position() > 2.0, "both clips are joined");
        assert_eq!(playing.full_track.position(), 0.0);
        device.run(15);
        assert_eq!(
            playing.intro.as_ref().unwrap().state(),
            PlaybackState::Stopped
        );
        let position = playing.full_track.position();
        // A queued sound may start one buffer early, which is a tenth here.
        assert!((0.8..1.2).contains(&position), "{position}");
        // Past its end it is still playing, from the start again.
        device.run(80);
        assert_eq!(playing.full_track.state(), PlaybackState::Playing);
        assert!(playing.full_track.position() < 2.0);
        assert!(playing.full_track.pop_error().is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fading_out_during_the_intro_also_cancels_the_full_track() {
        let root = temp_sounds();
        let mut device = TestDevice::new();
        let mut bus = Bus::new(&mut device.0).unwrap();
        let playing = Playing::start(&mut bus, prepared(&root, &[2])).unwrap();
        settle();
        device.run(5);
        assert_eq!(bus.track.num_sounds(), 2);
        playing.fade_out();
        device.run(3);
        assert_eq!(bus.track.num_sounds(), 2, "still fading");
        device.run(6);
        assert_eq!(bus.track.num_sounds(), 0);
        fs::remove_dir_all(root).unwrap();
    }

    /// Talks with a leader pause the campaign's music this way.
    #[test]
    fn pausing_the_bus_mid_intro_keeps_the_full_track_queued_behind_it() {
        let root = temp_sounds();
        let mut device = TestDevice::new();
        let mut bus = Bus::new(&mut device.0).unwrap();
        let playing = Playing::start(&mut bus, prepared(&root, &[2])).unwrap();
        settle();
        device.run(10);
        bus.track.pause(Tween::default());
        device.run(50);
        assert_eq!(playing.full_track.position(), 0.0);
        bus.track.resume(Tween::default());
        device.run(5);
        assert_eq!(playing.full_track.position(), 0.0);
        device.run(10);
        assert!(playing.full_track.position() > 0.2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn every_installed_track_loads_when_source_is_configured() {
        let Ok(root) = super::super::super::tileset::locate_source_root() else {
            return;
        };
        let library = AudioLibrary::new(Arc::new(MediaResolver::installation(&root))).unwrap();
        let campaign = TechEra::ALL.into_iter().flat_map(|era| {
            (0..5).map(move |culture_group| Cue::Campaign(MusicCue { era, culture_group }))
        });
        let talks = TechEra::ALL
            .into_iter()
            .flat_map(|era| (0..5).map(move |group| (era, group)))
            .flat_map(|(era, group)| [false, true].map(|at_war| talks_with(era, group, at_war)));
        for cue in campaign.chain([Cue::Menu]).chain(talks) {
            let (paths, looped) = resolve_library_music(&library, cue).unwrap().unwrap();
            let music = PreparedMusic::load(&paths, looped).unwrap();
            assert!(looped);
            let shortest = if matches!(cue, Cue::Talks { .. }) {
                20
            } else {
                60
            };
            assert!(music.full_track.duration().as_secs() > shortest, "{cue}");
            assert_eq!(music.intro.is_some(), !paths.clips.is_empty());
        }
    }

    fn talks_with(era: TechEra, culture_group: i32, at_war: bool) -> Cue {
        let leader = MusicCue { era, culture_group };
        Cue::talks(TalksCue { leader, at_war }).unwrap()
    }

    #[test]
    fn talks_follow_the_leaders_culture_age_and_the_pact() {
        let key = |era, group, at_war| talks_with(era, group, at_war).key().unwrap();
        assert_eq!(key(TechEra::Ancient, 2, true), "diplomacy.early.GR.war");
        assert_eq!(
            key(TechEra::MiddleAges, 4, false),
            "diplomacy.early.OR.peace"
        );
        assert_eq!(
            key(TechEra::Industrial, 0, false),
            "diplomacy.late.NA.peace"
        );
        // Late Greco-Roman leaders share the European track, so moving between
        // the two does not restart it.
        assert_eq!(
            talks_with(TechEra::Modern, 2, true),
            talks_with(TechEra::Industrial, 1, true)
        );
        let leader = MusicCue {
            era: TechEra::Ancient,
            culture_group: 9,
        };
        let at_war = false;
        assert_eq!(Cue::talks(TalksCue { leader, at_war }), None);
    }

    /// Frames go by until the wanted track has loaded.
    fn play_until(output: &mut Output, main: Cue, talks: Option<Cue>, ready: fn(&Output) -> bool) {
        for _ in 0..500 {
            output.play(main, talks);
            if ready(output) {
                settle();
                return;
            }
            thread::sleep(Duration::from_millis(2));
        }
        panic!("the track never started");
    }

    #[test]
    fn talks_hold_the_campaign_track_in_place() {
        let install = temp_sounds();
        write_wav(&install.join("campaign.wav"), 60, 1000);
        write_wav(&install.join("leader.wav"), 8, 1000);
        fs::write(
            install.join("audio.toml"),
            r#"
[cues."campaign.ancient.GR"]
path = "campaign.wav"
bus = "music"
looped = true
[cues."diplomacy.early.EC.peace"]
path = "leader.wav"
bus = "music"
looped = true
"#,
        )
        .unwrap();
        let media = MediaResolver::from_config(&AssetRoots {
            scenarios: vec![install.clone()],
            ..Default::default()
        });
        let library = Arc::new(AudioLibrary::new(Arc::new(media)).unwrap());
        let mut device = TestDevice::new();
        let [main, talks] = [(); 2].map(|()| Bus::new(&mut device.0).unwrap());
        let mut output = Output::new(library, main, talks);
        let campaign = Cue::Campaign(MusicCue {
            era: TechEra::Ancient,
            culture_group: 2,
        });
        let place = |output: &Output| output.main.playing.as_ref().unwrap().full_track.position();

        play_until(&mut output, campaign, None, |output| {
            output.main.is_playing()
        });
        device.run(20);

        // A leader without a track leaves the campaign's playing.
        let silent = talks_with(TechEra::Ancient, 0, false);
        output.play(campaign, Some(silent));
        assert!(!output.main_held);
        device.run(10);
        assert!(place(&output) > 2.5);

        let leader = talks_with(TechEra::Ancient, 1, false);
        play_until(&mut output, campaign, Some(leader), |output| {
            output.talks.is_playing()
        });
        device.run(10);
        let held = place(&output);
        output.play(campaign, Some(leader));
        device.run(100);
        assert!(output.talks.is_playing(), "it loops");
        assert_eq!(place(&output), held);

        output.play(campaign, None);
        device.run(10);
        assert_eq!(output.talks.bus.track.num_sounds(), 0);
        let resumed = place(&output) - held;
        assert!((0.5..1.5).contains(&resumed), "{resumed}");
        fs::remove_dir_all(install).unwrap();
    }

    #[test]
    fn intro_clips_must_share_a_sample_rate_and_decode() {
        let root = temp_sounds();
        let [first, other, bad] = ["a.wav", "b.wav", "c.wav"].map(|name| root.join(name));
        write_wav(&first, 1, 1000);
        write_wav(&other, 1, 2000);
        fs::write(&bad, "malformed").unwrap();
        assert!(join_clips(&[]).unwrap().is_none());
        assert!(join_clips(&[first.clone(), other]).is_err());
        assert!(join_clips(&[first, bad]).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
