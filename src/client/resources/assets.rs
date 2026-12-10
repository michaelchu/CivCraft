//! Loading and preparing textures, sprites, and other renderer assets.

use super::{Conf, FilterMode, Mesh, Texture2D, Tileset};
use super::{
    asset_error::AssetResult,
    media::{AssetRoots, MediaResolver},
};
use crate::sim::UnitDress;
use std::cell::OnceCell;
use std::sync::Arc;

/// One startup configuration snapshot shared by every asset consumer.
pub(crate) struct AssetContext {
    pub(in crate::client) media: Arc<MediaResolver>,
    #[cfg(feature = "desktop-audio")]
    pub(in crate::client) audio: Option<Arc<super::audio_assets::AudioLibrary>>,
}
impl AssetContext {
    pub(crate) fn from_env(audio_enabled: bool) -> AssetResult<Self> {
        Self::new(
            AssetRoots::from_env()?,
            audio_enabled,
            std::env::var_os("CIVCRAFT_MEDIA_TRACE").is_some(),
        )
    }
    pub(in crate::client) fn new(
        roots: AssetRoots,
        audio_enabled: bool,
        trace: bool,
    ) -> AssetResult<Self> {
        let media = Arc::new(MediaResolver::from_config(&roots).tracing(trace));
        #[cfg(feature = "desktop-audio")]
        let audio = if audio_enabled {
            match super::audio_assets::AudioLibrary::new(media.clone()) {
                Ok(library) => Some(Arc::new(library)),
                Err(error) => {
                    eprintln!("Could not configure audio: {error}");
                    None
                }
            }
        } else {
            None
        };
        #[cfg(not(feature = "desktop-audio"))]
        let _ = audio_enabled;
        Ok(Self {
            media,
            #[cfg(feature = "desktop-audio")]
            audio,
        })
    }
    pub(crate) fn select_tileset(&self, name: &str) -> AssetResult<Tileset> {
        Tileset::select(name, &self.media)
    }
}

/// Smallest window size, and the width-to-height ratio that every window size
/// keeps, in both the launch size and the user's resizes. This is the smallest
/// 16:9 size that shows Civ III's 1024x768 screens unscaled.
const WINDOW_MIN_SIZE: (i32, i32) = (1376, 774);
const WINDOW_ASPECT_RATIO: (i32, i32) = (16, 9);

/// Quads one batched `draw_mesh` call may hold. Macroquad clamps a draw call
/// at its default capacity of 10,000 vertices and 5,000 indices, warning
/// "geometry() exceeded max drawcall size", and the rest is never drawn.
const MAX_MESH_QUADS: usize = 5000 / 6 - 1;

/// Whether a quad batch must be drawn and cleared before another quad (four
/// vertices, six indices) is added.
pub(crate) fn mesh_is_full(mesh: &Mesh) -> bool {
    mesh.indices.len() >= 6 * MAX_MESH_QUADS
}

pub(crate) fn window_conf() -> Conf {
    let args: Vec<_> = std::env::args().collect();
    let size = args
        .windows(2)
        .find(|a| a[0] == "--window-size")
        .and_then(|a| a[1].split_once('x'))
        .and_then(|(w, h)| Some((w.parse::<i32>().ok()?, h.parse::<i32>().ok()?)))
        .filter(|&(w, h)| {
            w >= WINDOW_MIN_SIZE.0
                && h >= WINDOW_MIN_SIZE.1
                && w * WINDOW_ASPECT_RATIO.1 == h * WINDOW_ASPECT_RATIO.0
        })
        .unwrap_or(WINDOW_MIN_SIZE);
    let conf = Conf {
        window_title: "CivCraft".to_owned(),
        window_width: size.0,
        window_height: size.1,
        window_resizable: true,
        window_min_size: Some(WINDOW_MIN_SIZE),
        window_aspect_ratio: Some(WINDOW_ASPECT_RATIO),
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    };
    // Miniquad defaults to the deprecated OpenGL backend on macOS. Its
    // NSOpenGLPixelFormat request can fail before the window is created on
    // current macOS display setups, while the supported Metal backend avoids
    // that context-creation path.
    #[cfg(target_os = "macos")]
    {
        let mut conf = conf;
        conf.platform.apple_gfx_api = macroquad::miniquad::conf::AppleGfxApi::Metal;
        // Miniquad's Metal render pipelines are single-sampled. The window
        // framebuffer has to match the pipeline's sample count.
        conf.sample_count = 1;
        conf
    }
    #[cfg(not(target_os = "macos"))]
    {
        conf
    }
}

/// The action name of the cue for a new era.
pub(in crate::client) const ERA_CHANGE: &str = "ERA_CHANGE";

/// The advisor-screen furniture every screen shares, loaded once: the exit
/// button, the advisor's speech bubble and the scroll arrows. Textures are
/// handles, so a screen's art clones them instead of loading its own copy.
pub(in crate::client) struct UiChrome {
    pub(in crate::client) exit: Texture2D,
    pub(in crate::client) speech: Texture2D,
    pub(in crate::client) scroll: Texture2D,
}

impl UiChrome {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        Ok(Self {
            exit: super::ui::exit_art(media)?,
            speech: super::ui::speech_art(media)?,
            scroll: super::ui::scroll_art(media)?,
        })
    }
}

pub(crate) struct Assets {
    media: Arc<MediaResolver>,
    chrome: UiChrome,
    era: OnceCell<super::era_splash::EraArt>,
    wonders: OnceCell<super::wonder_splash::WonderArt>,
    era_sound: Option<std::path::PathBuf>,
    pub(in crate::client) art_tileset: super::tileset::ArtTileset,
    pub(in crate::client) research: super::research_art::ResearchArt,
    pub(in crate::client) domestic: super::city_list::DomesticArt,
    pub(in crate::client) military: super::unit_list::MilitaryArt,
    pub(in crate::client) culture: super::culture_list::CultureArt,
    pub(in crate::client) trade: super::trade_list::TradeArt,
    pub(in crate::client) advisor_tabs: super::advisor_tabs::AdvisorTabs,
    pub(in crate::client) foreign: super::foreign_list::ForeignArt,
    standings: OnceCell<super::standings::StandingsArt>,
    advisor_heads: OnceCell<super::advisor_popup::AdvisorHeads>,
    demographics: OnceCell<super::demographics::DemographicsArt>,
    ranking: OnceCell<super::ranking::RankingArt>,
    verdict: OnceCell<super::verdict::VerdictArt>,
    espionage: OnceCell<super::espionage_view::EspionageArt>,
    spaceship: OnceCell<super::spaceship_view::SpaceshipArt>,
    pub(in crate::client) menu: super::main_menu::MenuArt,
    pub(in crate::client) console: super::hud::ConsoleArt,
    pub(in crate::client) city_screen: super::city_screen::CityScreenArt,
    diplomacy: OnceCell<super::diplomacy_screen::DiplomacyArt>,
    pub(in crate::client) source_fog: Texture2D,
    pub(in crate::client) hut_sound: Option<std::path::PathBuf>,
    pub(in crate::client) sam_sound: Option<std::path::PathBuf>,
    pub(in crate::client) sdi_sound: Option<std::path::PathBuf>,
    /// A bombarding shot landing: a hit, a miss on land and one in water.
    pub(in crate::client) trajectory_sounds: [Option<std::path::PathBuf>; 3],
}

impl Assets {
    pub(in crate::client) fn era(&self) -> &super::era_splash::EraArt {
        self.era.get_or_init(|| {
            super::era_splash::EraArt::load(&self.media)
                .unwrap_or_else(|error| panic!("could not load era art: {error}"))
        })
    }

    pub(in crate::client) fn wonders(&self) -> &super::wonder_splash::WonderArt {
        self.wonders.get_or_init(|| {
            super::wonder_splash::WonderArt::load(&self.media)
                .unwrap_or_else(|error| panic!("could not load wonder splash art: {error}"))
        })
    }

    pub(in crate::client) fn standings(&self) -> &super::standings::StandingsArt {
        self.standings.get_or_init(|| {
            super::standings::StandingsArt::load(&self.media, &self.chrome)
                .unwrap_or_else(|error| panic!("could not load standings art: {error}"))
        })
    }

    pub(in crate::client) fn advisor_heads(&self) -> &super::advisor_popup::AdvisorHeads {
        self.advisor_heads.get_or_init(|| {
            super::advisor_popup::AdvisorHeads::load(&self.media)
                .unwrap_or_else(|error| panic!("could not load advisor heads: {error}"))
        })
    }

    pub(in crate::client) fn demographics(&self) -> &super::demographics::DemographicsArt {
        self.demographics.get_or_init(|| {
            super::demographics::DemographicsArt::load(&self.media, &self.chrome)
                .unwrap_or_else(|error| panic!("could not load demographics art: {error}"))
        })
    }

    pub(in crate::client) fn ranking(&self) -> &super::ranking::RankingArt {
        self.ranking.get_or_init(|| {
            super::ranking::RankingArt::load(&self.media, &self.chrome)
                .unwrap_or_else(|error| panic!("could not load ranking art: {error}"))
        })
    }

    pub(in crate::client) fn verdict(&self) -> &super::verdict::VerdictArt {
        self.verdict.get_or_init(|| {
            super::verdict::VerdictArt::load(&self.media, &self.chrome)
                .unwrap_or_else(|error| panic!("could not load verdict art: {error}"))
        })
    }

    pub(in crate::client) fn espionage(&self) -> &super::espionage_view::EspionageArt {
        self.espionage.get_or_init(|| {
            super::espionage_view::EspionageArt::load(&self.media, &self.chrome)
                .unwrap_or_else(|error| panic!("could not load espionage art: {error}"))
        })
    }

    pub(in crate::client) fn spaceship(&self) -> &super::spaceship_view::SpaceshipArt {
        self.spaceship.get_or_init(|| {
            super::spaceship_view::SpaceshipArt::load(&self.media, &self.chrome)
                .unwrap_or_else(|error| panic!("could not load spaceship art: {error}"))
        })
    }

    pub(in crate::client) fn diplomacy(&self) -> &super::diplomacy_screen::DiplomacyArt {
        self.diplomacy.get_or_init(|| {
            super::diplomacy_screen::DiplomacyArt::load(&self.media)
                .unwrap_or_else(|error| panic!("could not load diplomacy art: {error}"))
        })
    }
    pub(crate) fn unit_sound_path(
        &self,
        kind: crate::sim::UnitKind,
        dress: UnitDress,
        action: &str,
    ) -> Option<std::path::PathBuf> {
        if action == ERA_CHANGE {
            return self.era_sound.clone();
        }
        if action.eq_ignore_ascii_case("HUT") {
            return self.hut_sound.clone();
        }
        if action.eq_ignore_ascii_case("SAM_EFFECT") {
            return self.sam_sound.clone();
        }
        if action.eq_ignore_ascii_case("SDI_EFFECT") {
            return self.sdi_sound.clone();
        }
        for (name, sound) in [
            "TRAJECTORY_HIT",
            "TRAJECTORY_MISS_LAND",
            "TRAJECTORY_MISS_WATER",
        ]
        .into_iter()
        .zip(&self.trajectory_sounds)
        {
            if action.eq_ignore_ascii_case(name) {
                return sound.clone();
            }
        }
        self.art_tileset
            .unit_sound_source(kind, dress, action)
            .map(|source| source.path.clone())
    }

    pub(crate) fn new(tileset: &super::Tileset, context: &AssetContext) -> AssetResult<Self> {
        let art_tileset = match tileset {
            super::Tileset::Art(path) => super::tileset::ArtTileset::load(path, &context.media)?,
        };
        let source_fog_image = super::tileset::load_source_fog_atlas(&context.media)?;
        let source_fog = Texture2D::from_image(&source_fog_image);
        // Match OpenCiv3's nearest-filter sampling of the source fog atlas.
        source_fog.set_filter(FilterMode::Nearest);
        #[cfg(feature = "desktop-audio")]
        let hut_sound = match context.audio.as_ref() {
            Some(library) => library.resolve_key("hut")?,
            None => context
                .media
                .lookup("Sounds/Hut.wav")?
                .map(|found| found.path),
        };
        #[cfg(not(feature = "desktop-audio"))]
        let hut_sound = context
            .media
            .lookup("Sounds/Hut.wav")?
            .map(|found| found.path);
        let era_sound = context
            .media
            .lookup(super::era_splash::ERA_FANFARE)?
            .map(|found| found.path);
        let sam_sound = context
            .media
            .base_policy()
            .lookup("Art/Animations/SAM/SAMAttack.wav")?
            .map(|found| found.path);
        let sdi_sound = context
            .media
            .base_policy()
            .lookup("Art/Animations/SDI/Laser.wav")?
            .map(|found| found.path);
        let mut trajectory_sounds: [Option<std::path::PathBuf>; 3] = Default::default();
        for (sound, name) in trajectory_sounds
            .iter_mut()
            .zip(["Hit", "MissLand", "MissWater"])
        {
            *sound = context
                .media
                .lookup(&format!("Art/Animations/Trajectory/{name}.wav"))?
                .map(|found| found.path);
        }
        let chrome = UiChrome::load(&context.media)?;
        let research = super::research_art::ResearchArt::load(&context.media)?;
        let domestic = super::city_list::DomesticArt::load(&context.media, &chrome)?;
        let military = super::unit_list::MilitaryArt::load(&context.media, &chrome)?;
        let culture = super::culture_list::CultureArt::load(&context.media, &chrome)?;
        let advisor_tabs = super::advisor_tabs::AdvisorTabs::load(&context.media)?;
        let trade = super::trade_list::TradeArt::load(&context.media, &chrome)?;
        let foreign = super::foreign_list::ForeignArt::load(&context.media, &chrome)?;
        let menu = super::main_menu::MenuArt::load(&context.media, &chrome)?;
        let console = super::hud::ConsoleArt::load(&context.media)?;
        let city_screen = super::city_screen::CityScreenArt::load(&context.media, &chrome)?;
        Ok(Self {
            media: context.media.clone(),
            chrome,
            art_tileset,
            domestic,
            military,
            culture,
            foreign,
            standings: OnceCell::new(),
            advisor_heads: OnceCell::new(),
            demographics: OnceCell::new(),
            ranking: OnceCell::new(),
            verdict: OnceCell::new(),
            menu,
            console,
            city_screen,
            trade,
            advisor_tabs,
            diplomacy: OnceCell::new(),
            espionage: OnceCell::new(),
            spaceship: OnceCell::new(),
            research,
            source_fog,
            era: OnceCell::new(),
            wonders: OnceCell::new(),
            era_sound,
            hut_sound,
            sam_sound,
            sdi_sound,
            trajectory_sounds,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_full_quad_batch_still_fits_one_macroquad_draw_call() {
        // The desktop window uses this configuration, so its draw calls have
        // macroquad's default capacity.
        let conf = macroquad::conf::Conf::from(super::window_conf());
        let quads = super::MAX_MESH_QUADS;
        assert!(6 * quads < conf.draw_call_index_capacity);
        assert!(4 * quads < conf.draw_call_vertex_capacity);
        let mut mesh = super::Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            texture: None,
        };
        for _ in 0..quads {
            assert!(!super::mesh_is_full(&mesh));
            mesh.indices.extend_from_slice(&[0; 6]);
        }
        assert!(super::mesh_is_full(&mesh));
    }

    use super::*;
    use std::fs;
    #[test]
    fn injected_context_keeps_one_configuration_snapshot() {
        let root =
            std::env::temp_dir().join(format!("civcraft-asset-context-{}", std::process::id()));
        fs::create_dir_all(root.join("Conquests/Art")).unwrap();
        let roots = AssetRoots {
            install: Some(root.clone()),
            ..Default::default()
        };
        let context = AssetContext::new(roots, false, false).unwrap();
        let Tileset::Art(selected) = context.select_tileset("civ3").unwrap();
        assert_eq!(selected, root.join("Conquests/Art").canonicalize().unwrap());
        assert_eq!(context.media.resolve("Art").unwrap(), selected);
        #[cfg(feature = "desktop-audio")]
        {
            let package = root.join("package");
            fs::create_dir_all(&package).unwrap();
            let catalog = package.join("audio.toml");
            fs::write(
                &catalog,
                "[cues.click]\npath='click.wav'\nbus='ui'\nlooped=false\n",
            )
            .unwrap();
            let context = AssetContext::new(
                AssetRoots {
                    install: Some(root.clone()),
                    packaged: vec![package],
                    ..Default::default()
                },
                true,
                false,
            )
            .unwrap();
            let library = context.audio.as_ref().unwrap();
            assert!(Arc::ptr_eq(&context.media, &library.media));
            let loader = super::super::audio_assets::AudioAssetLoader::new(library.clone());
            assert!(Arc::ptr_eq(library, &loader.library));
            fs::write(&catalog, "broken TOML [").unwrap();
            // Consumers keep the parsed catalog; later disk edits cannot change it.
            assert_eq!(loader.library.cue("click").unwrap().path, "click.wav");
        }
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn smallest_window_is_exactly_wide_and_fits_a_civ3_screen() {
        let (width, height) = WINDOW_MIN_SIZE;
        assert_eq!(
            width * WINDOW_ASPECT_RATIO.1,
            height * WINDOW_ASPECT_RATIO.0
        );
        assert!(width >= 1024 && height >= 768);
    }
}
