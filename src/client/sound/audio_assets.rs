//! Key-based audio lookup and shared decoding. Playback volume belongs to the mixer.
use super::asset_error::{AssetError, AssetResult};
use super::game_sounds::GameSound;
use super::media::MediaResolver;
use kira::sound::static_sound::StaticSoundData;
use serde::Deserialize;
use std::sync::Arc;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(in crate::client) enum AudioBus {
    Music,
    Sfx,
    Ui,
    Ambience,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::client) struct AudioCue {
    pub path: String,
    /// Part of the catalog format. Each player still picks its own bus.
    #[cfg_attr(not(test), allow(dead_code))]
    pub bus: AudioBus,
    pub looped: bool,
    #[serde(default)]
    pub required: bool,
}
// Built-in music mappings are code; only optional scenario/package overrides use TOML.
const MUSIC_AUDIO: &[(&str, &str)] = &[
    // The *Conquests* version wins under the media precedence.
    ("menu.main", "Sounds/Menu/Menu1.mp3"),
    ("campaign.ancient.NA", "Sounds/build/ancient/AncNAfull.mp3"),
    ("campaign.ancient.EC", "Sounds/build/ancient/AncECfull.mp3"),
    ("campaign.ancient.GR", "Sounds/build/ancient/AncGRfull.mp3"),
    ("campaign.ancient.ME", "Sounds/build/ancient/AncMEFull.mp3"),
    ("campaign.ancient.OR", "Sounds/build/ancient/AncORfull.mp3"),
    (
        "campaign.middle.NA",
        "Sounds/build/Middle Ages/MidNAFull.mp3",
    ),
    (
        "campaign.middle.EC",
        "Sounds/build/Middle Ages/MidECFull.mp3",
    ),
    (
        "campaign.middle.GR",
        "Sounds/build/Middle Ages/MidGRFull.mp3",
    ),
    (
        "campaign.middle.ME",
        "Sounds/build/Middle Ages/MidMEFull.mp3",
    ),
    (
        "campaign.middle.OR",
        "Sounds/build/Middle Ages/MidORFull.mp3",
    ),
    (
        "campaign.industrial.EC",
        "Sounds/build/IndModern/IndECFull.mp3",
    ),
    (
        "campaign.industrial.GR",
        "Sounds/build/IndModern/IndGRFull.mp3",
    ),
    (
        "campaign.industrial.ME",
        "Sounds/build/IndModern/IndMEFull.mp3",
    ),
    (
        "campaign.industrial.OR",
        "Sounds/build/IndModern/IndORFull.mp3",
    ),
    ("campaign.modern.0", "Sounds/build/IndModern/SmashFull.mp3"),
    ("campaign.modern.1", "Sounds/build/IndModern/StarsFull.mp3"),
    (
        "campaign.modern.2",
        "Sounds/build/IndModern/Techno MixFull.mp3",
    ),
    ("campaign.modern.3", "Sounds/build/Misc/NightengaleFull.mp3"),
    ("campaign.modern.4", "Sounds/build/Misc/ModernFull.mp3"),
    (
        "diplomacy.early.NA.peace",
        "Sounds/Diplomusic/DipNAEarlyPeace.mp3",
    ),
    (
        "diplomacy.early.NA.war",
        "Sounds/Diplomusic/DipNAEarlyWar.mp3",
    ),
    (
        "diplomacy.early.EC.peace",
        "Sounds/Diplomusic/DipECEarlyPeace.mp3",
    ),
    (
        "diplomacy.early.EC.war",
        "Sounds/Diplomusic/DipECEarlyWar.mp3",
    ),
    (
        "diplomacy.early.GR.peace",
        "Sounds/Diplomusic/DipGREarlyPeace.mp3",
    ),
    (
        "diplomacy.early.GR.war",
        "Sounds/Diplomusic/DipGREarlyWar.mp3",
    ),
    (
        "diplomacy.early.ME.peace",
        "Sounds/Diplomusic/DipMEEarlyPeace.mp3",
    ),
    (
        "diplomacy.early.ME.war",
        "Sounds/Diplomusic/DipMEEarlyWar.mp3",
    ),
    (
        "diplomacy.early.OR.peace",
        "Sounds/Diplomusic/DipASEarlyPeace.mp3",
    ),
    (
        "diplomacy.early.OR.war",
        "Sounds/Diplomusic/DipASEarlyWar.mp3",
    ),
    (
        "diplomacy.late.NA.peace",
        "Sounds/Diplomusic/DipNALatePeace.mp3",
    ),
    (
        "diplomacy.late.NA.war",
        "Sounds/Diplomusic/DipNALateWar.mp3",
    ),
    (
        "diplomacy.late.EC.peace",
        "Sounds/Diplomusic/DipEuLatePeace.mp3",
    ),
    (
        "diplomacy.late.EC.war",
        "Sounds/Diplomusic/DipEuLateWar.mp3",
    ),
    (
        "diplomacy.late.ME.peace",
        "Sounds/Diplomusic/DipMELatePeace.mp3",
    ),
    (
        "diplomacy.late.ME.war",
        "Sounds/Diplomusic/DipMELateWar.mp3",
    ),
    (
        "diplomacy.late.OR.peace",
        "Sounds/Diplomusic/DipASLatePeace-2.mp3",
    ),
    (
        "diplomacy.late.OR.war",
        "Sounds/Diplomusic/DipASLateWar.mp3",
    ),
];
const SFX_AUDIO: &[(&str, &str)] = &[("hut", "Sounds/Hut.wav")];

fn default_cues() -> HashMap<String, AudioCue> {
    MUSIC_AUDIO
        .iter()
        .map(|&(key, path)| {
            (
                key.to_owned(),
                AudioCue {
                    path: path.to_owned(),
                    bus: AudioBus::Music,
                    looped: true,
                    required: false,
                },
            )
        })
        .chain(SFX_AUDIO.iter().map(|&(key, path)| {
            (
                key.to_owned(),
                AudioCue {
                    path: path.to_owned(),
                    bus: AudioBus::Sfx,
                    looped: false,
                    required: false,
                },
            )
        }))
        .chain(GameSound::ALL.iter().map(|sound| {
            let (key, path) = sound.source();
            (
                key.to_owned(),
                AudioCue {
                    path: path.to_owned(),
                    bus: match key.split_once('.') {
                        Some(("ui", _)) => AudioBus::Ui,
                        Some(("ambience", _)) => AudioBus::Ambience,
                        _ => AudioBus::Sfx,
                    },
                    looped: false,
                    required: false,
                },
            )
        }))
        .collect()
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    cues: HashMap<String, AudioCue>,
}
#[derive(Clone)]
pub(in crate::client) struct AudioLibrary {
    pub media: Arc<MediaResolver>,
    cues: HashMap<String, AudioCue>,
    defaults: HashMap<String, String>,
}
impl AudioLibrary {
    pub fn new(media: Arc<MediaResolver>) -> AssetResult<Self> {
        let mut cues = default_cues();
        let paths = cues
            .iter()
            .map(|(key, cue)| (cue.path.clone(), key.clone()))
            .collect();
        // Lowest precedence first so the first configured root wins by key.
        let roots: Vec<_> = media.catalog_roots().collect();
        for root in roots.into_iter().rev() {
            if let Some(file) = MediaResolver::new(vec![root.to_owned()]).lookup("audio.toml")? {
                let catalog: Catalog = toml::from_str(
                    &fs::read_to_string(&file.path)
                        .map_err(|e| AssetError::io("read audio catalog", &file.path, e))?,
                )
                .map_err(|source| AssetError::Configuration {
                    path: file.path.clone(),
                    source,
                })?;
                cues.extend(catalog.cues);
            }
        }
        Ok(Self {
            media,
            cues,
            defaults: paths,
        })
    }
    pub fn cue(&self, key: &str) -> AssetResult<&AudioCue> {
        self.cues.get(key).ok_or_else(|| AssetError::UnknownCue {
            key: key.to_owned(),
        })
    }
    pub fn resolve_key(&self, key: &str) -> AssetResult<Option<PathBuf>> {
        let cue = self.cue(key)?;
        let found = self
            .media
            .lookup(&cue.path)
            .map_err(|e| e.context(format!("Audio '{key}' ({})", cue.path)))?;
        match found {
            Some(found) => Ok(Some(found.path)),
            None if cue.required => Err(self
                .media
                .missing(&cue.path)
                .context(format!("Audio '{key}'"))),
            None => Ok(None),
        }
    }
    pub fn resolve_default(&self, path: &str) -> AssetResult<Option<PathBuf>> {
        if let Some(key) = self.defaults.get(path) {
            self.resolve_key(key)
        } else {
            Ok(self
                .media
                .lookup(path)
                .map_err(|e| e.context(format!("Audio '{path}'")))?
                .map(|p| p.path))
        }
    }
    pub fn default_looped(&self, path: &str) -> bool {
        self.defaults
            .get(path)
            .and_then(|key| self.cues.get(key))
            .is_some_and(|cue| cue.looped)
    }
}

/// Decodes a whole WAV, MP3 or Ogg Vorbis file.
pub(in crate::client) fn decode(path: &Path) -> AssetResult<StaticSoundData> {
    StaticSoundData::from_file(path).map_err(|error| AssetError::decode(path, error))
}

#[cfg(test)]
mod tests {
    use super::super::media::AssetRoots;
    use super::*;
    #[test]
    fn catalog_override_keys_metadata_and_missing_policy() {
        let root =
            std::env::temp_dir().join(format!("civcraft-audio-catalog-{}", std::process::id()));
        let package = root.join("package");
        let scenario = root.join("scenario");
        fs::create_dir_all(&package).unwrap();
        fs::create_dir_all(&scenario).unwrap();
        fs::write(package.join("audio.toml"),"[cues.\\\"campaign.ancient.GR\\\"]\npath=\\\"package.wav\\\"\nbus=\\\"music\\\"\nlooped=true\n".replace("\\\"","\"")).unwrap();
        fs::write(
            scenario.join("audio.toml"),
            r#"
[cues."campaign.ancient.GR"]
path="scenario.ogg"
bus="music"
looped=false
[cues.click]
path="absent.wav"
bus="ui"
looped=false
[cues.needed]
path="absent.wav"
bus="sfx"
looped=false
required=true
"#,
        )
        .unwrap();
        fs::write(scenario.join("scenario.ogg"), "fixture").unwrap();
        let library = AudioLibrary::new(Arc::new(MediaResolver::from_config(&AssetRoots {
            scenarios: vec![scenario.clone()],
            packaged: vec![package],
            ..Default::default()
        })))
        .unwrap();
        assert_eq!(
            library
                .resolve_default("Sounds/build/ancient/AncGRfull.mp3")
                .unwrap()
                .unwrap(),
            scenario.join("scenario.ogg").canonicalize().unwrap()
        );
        assert!(!library.default_looped("Sounds/build/ancient/AncGRfull.mp3"));
        assert_eq!(library.cue("hut").unwrap().path, "Sounds/Hut.wav");
        assert_eq!(library.cue("hut").unwrap().bus, AudioBus::Sfx);
        assert!(!library.cue("hut").unwrap().looped);
        assert_eq!(library.cue("click").unwrap().bus, AudioBus::Ui);
        assert!(library.resolve_key("click").unwrap().is_none());
        assert!(
            matches!(library.cue("unknown"),Err(AssetError::UnknownCue {key}) if key=="unknown")
        );
        assert!(
            matches!(library.resolve_key("needed"),Err(AssetError::Context {source,..}) if matches!(&*source,AssetError::Missing {..}))
        );

        assert!(
            library
                .resolve_key("needed")
                .unwrap_err()
                .to_string()
                .contains("needed")
        );
        fs::write(scenario.join("audio.toml"), "invalid TOML [").unwrap();
        assert!(matches!(
            AudioLibrary::new(library.media),
            Err(AssetError::Configuration { .. })
        ));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn decode_supported_formats_and_reject_malformed_audio() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio");
        for name in ["tone.mp3", "tone.ogg"] {
            assert!(decode(&fixtures.join(name)).unwrap().num_frames() > 0);
        }
        let bad =
            std::env::temp_dir().join(format!("civcraft-malformed-{}.wav", std::process::id()));
        fs::write(&bad, b"malformed").unwrap();
        assert!(matches!(decode(&bad), Err(AssetError::Decode { path, .. }) if path == bad));
        fs::remove_file(bad).unwrap();
    }
}
