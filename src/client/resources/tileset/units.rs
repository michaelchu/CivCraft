//! Unit art: animation clips tinted per team, the unit cursor and team ring, icon sheets.
mod prewarm;
use super::ArtTileset;
use super::pcx::{
    DecodedPcx, UnitTeamPalette, decode_pcx_indexed, decode_pcx_palette, team_colored,
};
use super::sprite::nearest_texture;
use super::theme::Theme;
use super::unit_sources::{
    ENSLAVED_WORKER_ROLE, SCIENTIFIC_LEADER_ROLE, UnitAnimationSource, UnitAnimationSources,
    UnitSoundSource, load_unit_animation_sources,
};
use crate::client::asset_error::{AssetError, AssetResult};
use crate::client::performance::render::{CacheEvent, cache_event};
use crate::client::{
    Color, DrawTextureParams, FilterMode, Image, Rect, RenderedUnitView, Texture2D, UnitKind, Vec2,
    WHITE, WORLD_ART_SCALE, draw_texture_ex, get_time, vec2,
};
use crate::sim::{UnitDress, UnitLook};
use prewarm::{Images, Prepared, Prewarm};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const UNIT_TEAM_PALETTE_COUNT: usize = 32;
/// Upper bound on decoded unit FLC animation sheets kept resident simultaneously.
const UNIT_ART_CACHE_LIMIT: usize = 96;
/// Combined decoded frame and RGBA texture payload. Excludes driver overhead.
const UNIT_ART_CACHE_BYTES: usize = 256 * 1024 * 1024;

/// Civ III unit cursor art.
struct UnitCursor {
    texture: Texture2D,
    width: f32,
    height: f32,
    original_width: f32,
    original_height: f32,
    offset_left: f32,
    offset_top: f32,
    frame_count: usize,
    frame_columns: usize,
    frame_duration_seconds: f32,
}

/// Civ III unit art.
struct UnitArt {
    flic: crate::client::flc::Flic,
    untinted: Option<(Texture2D, Texture2D)>,
    team_textures: HashMap<u8, Texture2D>,
    last_used_tick: u64,
    payload_bytes: usize,
    width: f32,
    height: f32,
    frame_count: usize,
    frame_columns: usize,
    direction_count: usize,
    original_width: f32,
    original_height: f32,
    offset_left: f32,
    offset_top: f32,
    timing_seconds: Option<f32>,
    #[allow(dead_code)]
    normal_speed: Option<u32>,
    #[allow(dead_code)]
    fast_speed: Option<u32>,
}

fn flic_bytes(flic: &crate::client::flc::Flic) -> usize {
    let pixels: usize = flic.animations.iter().flatten().map(Vec::len).sum();
    let palettes: usize = flic
        .frame_palettes
        .iter()
        .map(|row| std::mem::size_of_val(row.as_slice()))
        .sum();
    pixels + palettes + std::mem::size_of_val(&flic.palette)
}

impl UnitArt {
    fn payload_bytes(&self) -> usize {
        self.payload_bytes
    }

    fn add_palette(&mut self, index: Option<u8>, bytes: usize) {
        self.payload_bytes += bytes;
        if self.payload_bytes > UNIT_ART_CACHE_BYTES {
            // Multiple palettes of the same very large animation can fill the
            // budget alone. Always leave the variant requested by this draw.
            self.team_textures.retain(|i, _| Some(*i) == index);
            if index.is_some() {
                self.untinted = None;
            }
            self.payload_bytes = flic_bytes(&self.flic) + bytes;
        }
    }
}

/// Demand loads protect the current draw. Unused speculative entries have
/// tick zero and are therefore evicted before any displayed animation.
fn trim_cache<T>(cache: &mut HashMap<String, T>, keep: &str, usage: impl Fn(&T) -> (u64, usize)) {
    let mut total = cache.values().map(|value| usage(value).1).sum::<usize>();
    while total > UNIT_ART_CACHE_BYTES || cache.len() > UNIT_ART_CACHE_LIMIT {
        let Some((oldest, value)) = cache
            .iter()
            .filter(|(key, _)| key.as_str() != keep)
            .min_by_key(|(_, value)| usage(value).0)
        else {
            break;
        };
        total -= usage(value).1;
        cache.remove(&oldest.clone());
    }
}

/// Civ III unit animation actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(dead_code)] // Retain the full Civ III action vocabulary for INI animation mappings.
pub(in crate::client) enum UnitArtAction {
    #[default]
    Default,
    Blank,
    Walk,
    Run,
    Attack,
    Attack2,
    Attack3,
    Defend,
    Death,
    Dead,
    Victory,
    Fidget,
    Fortify,
    FortifyHold,
    TurnLeft,
    TurnRight,
    StopAtLastFrame,
    Build,
    Road,
    PauseRoad,
    Mine,
    PauseMine,
    Irrigate,
    PauseIrrigate,
    Forest,
    PauseForest,
    Jungle,
    Plant,
    Fortress,
    Capture,
}

impl UnitArtAction {
    fn fixed_frame(self, frame_count: usize, using_alternate_role: bool) -> Option<usize> {
        match self {
            // Without a dedicated hold clip, the fortify transition's final
            // frame is the resting pose. Dedicated hold and idle art start in pose.
            Self::FortifyHold if using_alternate_role => Some(frame_count.saturating_sub(1)),
            Self::FortifyHold | Self::Default => Some(0),
            _ => None,
        }
    }

    fn role_suffix(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::Blank => Some("-blank"),
            Self::Walk => Some("-walk"),
            Self::Run => Some("-run"),
            Self::Attack => Some("-attack"),
            Self::Attack2 => Some("-attack-2"),
            Self::Attack3 => Some("-attack-3"),
            Self::Defend => Some("-defend"),
            Self::Death => Some("-death"),
            Self::Dead => Some("-dead"),
            Self::Victory => Some("-victory"),
            Self::Fidget => Some("-fidget"),
            Self::Fortify => Some("-fortify"),
            Self::FortifyHold => Some("-fortify-hold"),
            Self::TurnLeft => Some("-turn-left"),
            Self::TurnRight => Some("-turn-right"),
            Self::StopAtLastFrame => Some("-stop-at-last-frame"),
            Self::Build => Some("-build"),
            Self::Road => Some("-road"),
            Self::PauseRoad => Some("-pause-road"),
            Self::Mine => Some("-mine"),
            Self::PauseMine => Some("-pause-mine"),
            Self::Irrigate => Some("-irrigate"),
            Self::PauseIrrigate => Some("-pause-irrigate"),
            Self::Forest => Some("-forest"),
            Self::PauseForest => Some("-pause-forest"),
            Self::Jungle => Some("-jungle"),
            Self::Plant => Some("-forest"),
            Self::Fortress => Some("-fortress"),
            Self::Capture => Some("-capture"),
        }
    }
}

/// The ring's palette entry in the interface sheet, and the sheet rectangle
/// (left, top, width, height) that holds one full ring.
const TEAM_DISC_RING: u8 = 247;
const TEAM_DISC_RECT: (usize, usize, usize, usize) = (291, 173, 64, 28);

/// The team-colour ring from the interface sheet, as white where the ring is
/// so that the owner's colour can tint it.
fn load_team_disc(theme: &Theme) -> AssetResult<Texture2D> {
    let path = theme.media.base_policy().resolve("Art/Cursor.pcx")?;
    let bytes = fs::read(&path).map_err(|error| AssetError::io("read art", &path, error))?;
    let sheet = decode_pcx_indexed(&bytes)?;
    let (left, top, width, height) = TEAM_DISC_RECT;
    let stride = usize::from(sheet.width);
    let mut data = Vec::with_capacity(width * height * 4);
    for y in top..top + height {
        for x in left..left + width {
            let on = sheet.indices[y * stride + x] == TEAM_DISC_RING;
            data.extend_from_slice(if on {
                &[255, 255, 255, 255]
            } else {
                &[0, 0, 0, 0]
            });
        }
    }
    let image = Image {
        width: width as u16,
        height: height as u16,
        bytes: data,
    };
    Ok(crate::client::ui::upload(&image))
}

fn load_unit_cursor(theme: &Theme) -> AssetResult<UnitCursor> {
    let cursor_path = theme
        .media
        .base_policy()
        .resolve("Art/Animations/Cursor/Cursor.flc")?;
    let cursor_bytes = fs::read(&cursor_path)
        .map_err(|error| AssetError::io("read animation", &cursor_path, error))?;
    let cursor_flic = crate::client::flc::decode_flic(&cursor_bytes)
        .map_err(|error| AssetError::decode(&cursor_path, error))?;
    let (mut cursor_image, cursor_tint) = cursor_flic
        .image_atlases()
        .map_err(|error| AssetError::decode(&cursor_path, error))?;
    // The cursor artwork is monochrome white. Civ III uses the unit shadow
    // palette range (240..=255) for some arrow pixels, but those indices
    // should fade the white cursor rather than draw black unit shadows.
    for (base, tint) in cursor_image
        .get_image_data_mut()
        .iter_mut()
        .zip(cursor_tint.get_image_data().iter())
    {
        let alpha = base[3].max(tint[3]);
        base[0] = 255;
        base[1] = 255;
        base[2] = 255;
        base[3] = alpha;
    }
    let cursor_texture = nearest_texture(&cursor_image);
    let cursor_frame_count = cursor_flic.animations[0].len();
    let unit_cursor = UnitCursor {
        texture: cursor_texture,
        width: cursor_flic.width as f32,
        height: cursor_flic.height as f32,
        original_width: cursor_flic.original_width.max(cursor_flic.width) as f32,
        original_height: cursor_flic.original_height.max(cursor_flic.height) as f32,
        offset_left: cursor_flic.offset_left as f32,
        offset_top: cursor_flic.offset_top as f32,
        frame_count: cursor_frame_count,
        frame_columns: cursor_frame_count.min(4096 / cursor_flic.width),
        frame_duration_seconds: (cursor_flic.animation_speed as f32 / 1000.0).max(0.001),
    };
    Ok(unit_cursor)
}

pub(super) fn load_unit_team_palettes(theme: &Theme) -> AssetResult<Vec<UnitTeamPalette>> {
    (0..UNIT_TEAM_PALETTE_COUNT)
        .map(|index| {
            let relative = format!("Units/Palettes/ntp{index:02}.pcx");
            let path = theme.images.resolve(&relative)?;
            let bytes = fs::read(&path)
                .map_err(|error| AssetError::io("read unit team palette", &path, error))?;
            decode_pcx_palette(&bytes).map_err(|error| AssetError::decode(&path, error))
        })
        .collect()
}

type ResolvedUnitRoleCache = HashMap<(UnitKind, UnitDress, UnitArtAction), Option<(String, bool)>>;

/// Everything the unit sprites need: clip sources, the team palettes they are
/// tinted with, and the textures built from them on demand.
pub(super) struct UnitSprites {
    unit_art: RefCell<HashMap<String, UnitArt>>,
    unit_art_tick: Cell<u64>,
    prewarm: RefCell<Prewarm>,
    unit_team_palettes: Vec<UnitTeamPalette>,
    /// Cached decoded `units_32.pcx` indexed sheet, reused across team palettes.
    icon_sheet_source: RefCell<Option<(PathBuf, DecodedPcx)>>,
    /// The unit icon sheet in each team colour drawn so far.
    team_icon_sheets: RefCell<HashMap<u8, Texture2D>>,
    unit_cursor: UnitCursor,
    /// The team-colour ring under units, as a white mask to tint.
    team_disc: Texture2D,
    unit_animation_sources: HashMap<String, UnitAnimationSource>,
    unit_sound_sources: HashMap<String, HashMap<String, UnitSoundSource>>,
    resolved_roles: RefCell<ResolvedUnitRoleCache>,
    flc_timing_seconds: RefCell<HashMap<String, Option<f32>>>,
}

impl UnitSprites {
    /// Loads the clip sources, the cursor and the team ring, in that order.
    pub(super) fn load(
        theme: &Theme,
        unit_team_palettes: Vec<UnitTeamPalette>,
    ) -> AssetResult<Self> {
        let UnitAnimationSources {
            animations: unit_animation_sources,
            sounds: unit_sound_sources,
        } = load_unit_animation_sources(theme)?;
        let unit_cursor = load_unit_cursor(theme)?;
        let team_disc = load_team_disc(theme)?;
        Ok(Self {
            unit_art: RefCell::default(),
            unit_art_tick: Cell::new(0),
            prewarm: RefCell::default(),
            unit_team_palettes,
            icon_sheet_source: RefCell::default(),
            team_icon_sheets: RefCell::default(),
            unit_cursor,
            team_disc,
            unit_animation_sources,
            unit_sound_sources,
            resolved_roles: RefCell::default(),
            flc_timing_seconds: RefCell::default(),
        })
    }

    pub(super) fn team_palettes(&self) -> &[UnitTeamPalette] {
        &self.unit_team_palettes
    }

    pub(super) fn team_palette(&self, palette_index: u8) -> Option<&UnitTeamPalette> {
        self.unit_team_palettes.get(usize::from(palette_index))
    }

    /// Draws the team-colour ring centred on a tile.
    fn draw_team_disc(&self, center: Vec2, zoom: f32, color: Color) {
        let scale = WORLD_ART_SCALE * zoom;
        let size = vec2(TEAM_DISC_RECT.2 as f32, TEAM_DISC_RECT.3 as f32) * scale;
        draw_texture_ex(
            &self.team_disc,
            center.x - size.x * 0.5,
            center.y - size.y * 0.5,
            color,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
    }

    fn draw_unit_cursor(&self, center: Vec2, zoom: f32) {
        let cursor = &self.unit_cursor;
        let elapsed = get_time() as f32;
        let frame =
            ((elapsed / cursor.frame_duration_seconds).floor() as usize) % cursor.frame_count;
        let source = Rect::new(
            (frame % cursor.frame_columns) as f32 * cursor.width,
            (frame / cursor.frame_columns) as f32 * cursor.height,
            cursor.width,
            cursor.height,
        );
        // Match the shared world-art scale used by city and unit sprites.
        let scale = WORLD_ART_SCALE * zoom;
        let size = vec2(cursor.width * scale, cursor.height * scale);
        let position = center
            - vec2(
                cursor.original_width * scale,
                cursor.original_height * scale,
            ) * 0.5
            + vec2(cursor.offset_left * scale, cursor.offset_top * scale);
        draw_texture_ex(
            &cursor.texture,
            position.x,
            position.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(source),
                ..Default::default()
            },
        );
    }

    /// The unit icon sheet at `path` in a team's colour.
    fn team_icon_sheet(&self, path: &Path, palette_index: u8) -> Option<Texture2D> {
        if let Some(sheet) = self.team_icon_sheets.borrow().get(&palette_index) {
            return Some(sheet.clone());
        }
        let team = self.unit_team_palettes.get(usize::from(palette_index))?;
        let mut source = self.icon_sheet_source.borrow_mut();
        if source.as_ref().is_none_or(|(cached, _)| cached != path) {
            let picture = decode_pcx_indexed(&fs::read(path).ok()?).ok()?;
            *source = Some((path.to_path_buf(), picture));
        }
        let (_, picture) = source.as_ref()?;
        let texture = crate::client::ui::upload(&team_colored(picture, team));
        self.team_icon_sheets
            .borrow_mut()
            .insert(palette_index, texture.clone());
        Some(texture)
    }

    fn unit_animation_role(&self, kind: UnitKind, dress: UnitDress) -> String {
        let special = match dress.look {
            UnitLook::Plain => None,
            UnitLook::Enslaved => Some(ENSLAVED_WORKER_ROLE),
            UnitLook::Scientist => Some(SCIENTIFIC_LEADER_ROLE),
        };
        // A theme may map the unit art itself and leave these out.
        if let Some(role) = special.filter(|role| self.unit_animation_sources.contains_key(*role)) {
            return role.to_owned();
        }
        let role = crate::client::sprite_metadata::unit_art_role(kind);
        let era_suffix = [
            "ancient-times",
            "middle-ages",
            "industrial-ages",
            "modern-times",
        ]
        .get(dress.era)
        .copied()
        .unwrap_or("modern-times");
        let era_role = format!("{role}-era-{era_suffix}");
        if self.unit_animation_sources.contains_key(&era_role) {
            era_role
        } else {
            role
        }
    }

    fn unit_sound_source(
        &self,
        kind: UnitKind,
        dress: UnitDress,
        action: &str,
    ) -> Option<&UnitSoundSource> {
        let role = self.unit_animation_role(kind, dress);
        let base_role = crate::client::sprite_metadata::unit_art_role(kind);
        let action = action.to_ascii_uppercase();
        let source = self
            .unit_sound_sources
            .get(&role)
            .and_then(|sounds| sounds.get(&action))
            .or_else(|| {
                self.unit_sound_sources
                    .get(&base_role)
                    .and_then(|sounds| sounds.get(&action))
            });
        source.or_else(|| {
            matches!(action.as_str(), "DEFEND" | "ATTACK2" | "ATTACK3")
                .then(|| self.unit_sound_source(kind, dress, "ATTACK1"))
                .flatten()
        })
    }

    fn source_timing_seconds(&self, source: &UnitAnimationSource) -> Option<f32> {
        if let Some(loaded) = self.unit_art.borrow().get(&source.role) {
            return loaded.timing_seconds;
        }
        if let Some(cached) = self.flc_timing_seconds.borrow().get(&source.role) {
            return *cached;
        }
        let flc_timing = fs::File::open(&source.path).ok().and_then(|mut file| {
            let mut header = [0u8; 128];
            file.read_exact(&mut header).ok()?;
            crate::client::flc::decode_flic_timing_seconds(&header)
        });
        let resolved = flc_timing.or(source.timing_seconds);
        self.flc_timing_seconds
            .borrow_mut()
            .insert(source.role.clone(), resolved);
        resolved
    }

    /// Resolve combat timing without loading GPU textures during event setup.
    fn combat_clip_seconds(&self, unit: &RenderedUnitView, action: UnitArtAction) -> f64 {
        let role = self.unit_animation_role(unit.kind, unit.dress);
        let primary = action.role_suffix().map(|suffix| format!("{role}{suffix}"));
        let fallback = matches!(
            action,
            UnitArtAction::Attack2 | UnitArtAction::Attack3 | UnitArtAction::Defend
        )
        .then(|| format!("{role}-attack"));
        let source = primary
            .iter()
            .chain(fallback.iter())
            .chain(std::iter::once(&role))
            .find_map(|role| self.unit_animation_sources.get(role));
        let seconds = source
            .and_then(|source| self.source_timing_seconds(source))
            .unwrap_or(0.5);
        f64::from(seconds.max(0.05))
    }

    fn load_unit_animation(&self, role: &str, palette_index: Option<u8>) -> AssetResult<()> {
        if self.unit_art.borrow().contains_key(role) {
            return Ok(());
        }
        cache_event(CacheEvent::Animation);
        let source = self
            .unit_animation_sources
            .get(role)
            .ok_or_else(|| format!("no Civ III animation is mapped for {role}"))?;
        let team = palette_index.and_then(|i| self.team_palette(i).map(|palette| (i, palette)));
        let clip = Prepared::load(&source.path, team)?;
        let next_tick = self.unit_art_tick.get().wrapping_add(1);
        self.unit_art_tick.set(next_tick);
        self.install_animation(source, clip, next_tick);
        Ok(())
    }

    /// All uploads, including prepared clips, happen on the drawing thread.
    fn install_animation(&self, source: &UnitAnimationSource, clip: Prepared, last_used_tick: u64) {
        let payload_bytes = clip.payload_bytes();
        let Prepared { flic, images } = clip;
        let mut team_textures = HashMap::new();
        let mut untinted = None;
        match images {
            Images::Team(index, image) => {
                team_textures.insert(index, nearest_texture(&image));
            }
            Images::Untinted(base, tint) => {
                untinted = Some((nearest_texture(&base), nearest_texture(&tint)));
            }
        }
        let width = flic.width as f32;
        let height = flic.height as f32;
        let frame_count = flic.animations[0].len();
        let frame_columns = frame_count.min(4096 / flic.width);
        let direction_count = flic.animations.len();
        let original_width = flic.original_width.max(flic.width) as f32;
        let original_height = flic.original_height.max(flic.height) as f32;
        let offset_left = flic.offset_left as f32;
        let offset_top = flic.offset_top as f32;
        let timing_seconds = flic.animation_time_seconds.or(source.timing_seconds);
        let mut cache = self.unit_art.borrow_mut();
        cache.insert(
            source.role.clone(),
            UnitArt {
                flic,
                untinted,
                team_textures,
                last_used_tick,
                payload_bytes,
                width,
                height,
                frame_count,
                frame_columns,
                direction_count,
                original_width,
                original_height,
                offset_left,
                offset_top,
                timing_seconds,
                normal_speed: source.normal_speed,
                fast_speed: source.fast_speed,
            },
        );
        trim_cache(&mut cache, &source.role, |art| {
            (art.last_used_tick, art.payload_bytes)
        });
    }

    fn ensure_unit_palette_texture(
        &self,
        role: &str,
        palette_index: Option<u8>,
    ) -> AssetResult<()> {
        let source = self
            .unit_animation_sources
            .get(role)
            .ok_or_else(|| format!("no Civ III animation is mapped for {role}"))?;
        let mut unit_art = self.unit_art.borrow_mut();
        let art = unit_art
            .get_mut(role)
            .ok_or_else(|| format!("Civ III animation {role} was not loaded"))?;
        if let Some(index) = palette_index {
            if art.team_textures.contains_key(&index) {
                return Ok(());
            }
            cache_event(CacheEvent::Palette);
            let palette = self
                .unit_team_palettes
                .get(usize::from(index))
                .ok_or_else(|| format!("invalid Civ III team palette index {index}"))?;
            let image = art
                .flic
                .team_color_atlas(palette)
                .map_err(|error| AssetError::decode(&source.path, error))?;
            let texture = nearest_texture(&image);
            art.team_textures.insert(index, texture);
            art.add_palette(Some(index), image.bytes.len());
        } else if art.untinted.is_none() {
            cache_event(CacheEvent::Palette);
            let (base_image, tint_image) = art
                .flic
                .image_atlases()
                .map_err(|error| AssetError::decode(&source.path, error))?;
            let base = Texture2D::from_image(&base_image);
            let tint = Texture2D::from_image(&tint_image);
            base.set_filter(FilterMode::Nearest);
            tint.set_filter(FilterMode::Nearest);
            art.untinted = Some((base, tint));
            art.add_palette(None, base_image.bytes.len() + tint_image.bytes.len());
        } else {
            return Ok(());
        }
        trim_cache(&mut unit_art, role, |art| {
            (art.last_used_tick, art.payload_bytes)
        });
        Ok(())
    }

    fn resolve_role(&self, kind: UnitKind, dress: UnitDress, action: UnitArtAction) {
        let key = (kind, dress, action);
        if self.resolved_roles.borrow().contains_key(&key) {
            return;
        }
        let role = self.unit_animation_role(kind, dress);
        let action_role = action
            .role_suffix()
            .map_or_else(|| role.clone(), |suffix| format!("{role}{suffix}"));
        let alternate_role = match action {
            UnitArtAction::Attack2 | UnitArtAction::Attack3 | UnitArtAction::Defend => {
                Some(format!("{role}-attack"))
            }
            UnitArtAction::FortifyHold => Some(format!("{role}-fortify")),
            UnitArtAction::PauseRoad => Some(format!("{role}-road")),
            UnitArtAction::PauseMine => Some(format!("{role}-mine")),
            UnitArtAction::PauseIrrigate => Some(format!("{role}-irrigate")),
            UnitArtAction::PauseForest => Some(format!("{role}-forest")),
            UnitArtAction::Plant => Some(format!("{role}-jungle")),
            _ => None,
        };
        let selected = [
            Some(action_role.as_str()),
            alternate_role.as_deref(),
            Some(role.as_str()),
        ]
        .into_iter()
        .flatten()
        .find(|candidate| self.unit_animation_sources.contains_key(*candidate))
        .map(|candidate| {
            let used_alternate = alternate_role.as_deref() == Some(candidate);
            (candidate.to_owned(), used_alternate)
        });
        self.resolved_roles.borrow_mut().insert(key, selected);
    }

    /// Draw a compact unit portrait using the same source FLC art as the map.
    #[expect(
        clippy::too_many_arguments,
        reason = "Icon rendering combines unit identity, owner styling, and viewport geometry."
    )]
    fn draw_unit_icon(
        &self,
        kind: UnitKind,
        owner: usize,
        team_palette_index: Option<u8>,
        dress: UnitDress,
        center: Vec2,
        bounds: Vec2,
        has_moves: bool,
    ) -> bool {
        let key = (kind, dress, UnitArtAction::Default);
        self.resolve_role(kind, dress, UnitArtAction::Default);
        let role = {
            let roles = self.resolved_roles.borrow();
            let Some((selected_role, _)) = roles.get(&key).and_then(Option::as_ref) else {
                return false;
            };
            selected_role.clone()
        };
        if !self.unit_art.borrow().contains_key(&role)
            && self.load_unit_animation(&role, team_palette_index).is_err()
        {
            return false;
        }
        let (frame_width, frame_height, original_width, original_height, offset_left, offset_top) = {
            let loaded = self.unit_art.borrow();
            let Some(art) = loaded.get(&role) else {
                return false;
            };
            (
                art.width.max(1.0),
                art.height.max(1.0),
                art.original_width.max(1.0),
                art.original_height.max(1.0),
                art.offset_left,
                art.offset_top,
            )
        };
        let scale = (bounds.x / frame_width).min(bounds.y / frame_height);
        let canvas_center = center
            + vec2(
                (original_width - frame_width) * 0.5 - offset_left,
                (original_height - frame_height) * 0.5 - offset_top,
            ) * scale;
        self.draw_unit(
            kind,
            owner,
            team_palette_index,
            2,
            dress,
            UnitArtAction::Default,
            0.0,
            None,
            canvas_center,
            scale,
            has_moves,
        )
    }

    /// Draw the first frame for a unit's current direction from a mod FLC.
    #[expect(
        clippy::too_many_arguments,
        reason = "Animation rendering combines unit identity, playback state, and viewport geometry."
    )]
    fn draw_unit(
        &self,
        kind: UnitKind,
        owner: usize,
        team_palette_index: Option<u8>,
        facing: u8,
        dress: UnitDress,
        action: UnitArtAction,
        progress: f32,
        playback_duration_seconds: Option<f32>,
        center: Vec2,
        zoom: f32,
        _has_moves: bool,
    ) -> bool {
        let key = (kind, dress, action);
        self.resolve_role(kind, dress, action);
        let roles = self.resolved_roles.borrow();
        let Some((selected_role, used_alternate)) = roles.get(&key).and_then(Option::as_ref) else {
            return false;
        };
        let selected_role = selected_role.as_str();
        let used_alternate = *used_alternate;
        let ready = {
            let loaded = self.unit_art.borrow();
            loaded
                .get(selected_role)
                .is_some_and(|art| match team_palette_index {
                    Some(index) => art.team_textures.contains_key(&index),
                    None => art.untinted.is_some(),
                })
        };
        if !ready {
            if self
                .load_unit_animation(selected_role, team_palette_index)
                .is_err()
            {
                return false;
            }
            let _ = self.ensure_unit_palette_texture(selected_role, team_palette_index);
        }
        let next_tick = self.unit_art_tick.get().wrapping_add(1);
        self.unit_art_tick.set(next_tick);
        let mut loaded_unit_art = self.unit_art.borrow_mut();
        let art = loaded_unit_art.get_mut(selected_role).unwrap();
        art.last_used_tick = next_tick;
        let frame = if let Some(still) = action.fixed_frame(art.frame_count, used_alternate) {
            still
        } else {
            let event_duration = playback_duration_seconds.unwrap_or(1.0).max(0.001);
            // Ambient fidgets are scheduled as one finite gesture by the world
            // renderer; don't replay the clip several times during that window.
            let source_cycle_duration = art
                .timing_seconds
                .filter(|seconds| *seconds > 0.0)
                .unwrap_or(event_duration);
            let cycle_duration = match action {
                UnitArtAction::Fidget => event_duration,
                UnitArtAction::StopAtLastFrame
                | UnitArtAction::Attack
                | UnitArtAction::Attack2
                | UnitArtAction::Attack3
                | UnitArtAction::Defend
                | UnitArtAction::Death
                | UnitArtAction::Victory => source_cycle_duration.min(event_duration),
                _ => source_cycle_duration,
            };
            let elapsed_cycles = progress.clamp(0.0, 1.0) * event_duration / cycle_duration;
            let cycle_progress = match action {
                UnitArtAction::StopAtLastFrame
                | UnitArtAction::Attack
                | UnitArtAction::Attack2
                | UnitArtAction::Attack3
                | UnitArtAction::Defend
                | UnitArtAction::Death
                | UnitArtAction::Victory => elapsed_cycles.min(1.0),
                UnitArtAction::Fortify => (progress.max(0.0) / cycle_duration).min(1.0),
                _ => elapsed_cycles.fract(),
            };
            ((cycle_progress * art.frame_count as f32).floor() as usize)
                .min(art.frame_count.saturating_sub(1))
        };
        let direction = if usize::from(facing) < art.direction_count {
            usize::from(facing)
        } else if art.direction_count > 2 {
            2
        } else {
            0
        };
        let source = Rect::new(
            (frame % art.frame_columns) as f32 * art.width,
            (direction * art.frame_count.div_ceil(art.frame_columns) + frame / art.frame_columns)
                as f32
                * art.height,
            art.width,
            art.height,
        );
        let scale = zoom;
        let size = vec2(art.width * scale, art.height * scale);
        let position = center - vec2(art.original_width * scale, art.original_height * scale) * 0.5
            + vec2(art.offset_left * scale, art.offset_top * scale);
        // Movement exhaustion is shown by the movement indicator; it does not
        // change sight or the unit's map colors.
        let base_tint = WHITE;
        let team_tint = crate::client::player_color(team_palette_index, owner);
        let draw_layer = |texture: &Texture2D, tint| {
            draw_texture_ex(
                texture,
                position.x,
                position.y,
                tint,
                DrawTextureParams {
                    dest_size: Some(size),
                    source: Some(source),
                    ..Default::default()
                },
            );
        };
        if let Some(texture) = team_palette_index.and_then(|index| art.team_textures.get(&index)) {
            draw_layer(texture, base_tint);
        } else if let Some((base, tint)) = &art.untinted {
            for (texture, tint) in [(base, base_tint), (tint, team_tint)] {
                draw_layer(texture, tint);
            }
        }
        true
    }
}

impl ArtTileset {
    pub(in crate::client) fn prewarm_unit_animations<'a>(
        &self,
        units: impl IntoIterator<Item = (&'a RenderedUnitView, Option<u8>)>,
    ) {
        self.units.prewarm(units, true);
    }

    pub(in crate::client) fn poll_unit_animations<'a>(
        &self,
        units: impl IntoIterator<Item = (&'a RenderedUnitView, Option<u8>)>,
    ) {
        self.units.prewarm(units, false);
    }

    pub(in crate::client) fn animation_cache_bytes(&self) -> usize {
        self.units
            .unit_art
            .borrow()
            .values()
            .map(UnitArt::payload_bytes)
            .sum()
    }

    /// Draws the team-colour ring centred on a tile.
    pub(in crate::client) fn draw_team_disc(&self, center: Vec2, zoom: f32, color: Color) {
        self.units.draw_team_disc(center, zoom, color)
    }

    pub(in crate::client) fn draw_unit_cursor(&self, center: Vec2, zoom: f32) {
        self.units.draw_unit_cursor(center, zoom)
    }

    /// The unit icon sheet at `path` in a team's colour.
    pub(in crate::client) fn team_icon_sheet(
        &self,
        path: &Path,
        palette_index: u8,
    ) -> Option<Texture2D> {
        self.units.team_icon_sheet(path, palette_index)
    }

    pub(in crate::client) fn unit_sound_source(
        &self,
        kind: UnitKind,
        dress: UnitDress,
        action: &str,
    ) -> Option<&UnitSoundSource> {
        self.units.unit_sound_source(kind, dress, action)
    }

    /// Resolve combat timing without loading GPU textures during event setup.
    pub(in crate::client) fn combat_clip_seconds(
        &self,
        unit: &RenderedUnitView,
        action: UnitArtAction,
    ) -> f64 {
        self.units.combat_clip_seconds(unit, action)
    }

    /// Draw a compact unit portrait using the same source FLC art as the map.
    #[expect(
        clippy::too_many_arguments,
        reason = "Icon rendering combines unit identity, owner styling, and viewport geometry."
    )]
    pub(in crate::client) fn draw_unit_icon(
        &self,
        kind: UnitKind,
        owner: usize,
        team_palette_index: Option<u8>,
        dress: UnitDress,
        center: Vec2,
        bounds: Vec2,
        has_moves: bool,
    ) -> bool {
        self.units.draw_unit_icon(
            kind,
            owner,
            team_palette_index,
            dress,
            center,
            bounds,
            has_moves,
        )
    }

    /// Draw the first frame for a unit's current direction from a mod FLC.
    #[expect(
        clippy::too_many_arguments,
        reason = "Animation rendering combines unit identity, playback state, and viewport geometry."
    )]
    pub(in crate::client) fn draw_unit(
        &self,
        kind: UnitKind,
        owner: usize,
        team_palette_index: Option<u8>,
        facing: u8,
        dress: UnitDress,
        action: UnitArtAction,
        progress: f32,
        playback_duration_seconds: Option<f32>,
        center: Vec2,
        zoom: f32,
        has_moves: bool,
    ) -> bool {
        self.units.draw_unit(
            kind,
            owner,
            team_palette_index,
            facing,
            dress,
            action,
            progress,
            playback_duration_seconds,
            center,
            zoom,
            has_moves,
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cache_obeys_both_limits_and_protects_the_demanded_role() {
        use super::{UNIT_ART_CACHE_BYTES, UNIT_ART_CACHE_LIMIT, trim_cache};
        use std::collections::HashMap;
        let mut cache = HashMap::from([
            (String::from("wanted"), (1, UNIT_ART_CACHE_BYTES / 2)),
            (String::from("prefetched"), (0, 500)),
            (String::from("older"), (2, UNIT_ART_CACHE_BYTES / 2)),
            (String::from("recent"), (3, 1000)),
        ]);
        trim_cache(&mut cache, "wanted", |usage| *usage);
        assert_eq!(cache.len(), 2);
        assert!(cache.contains_key("wanted"));
        assert!(cache.contains_key("recent"));
        for i in 0..UNIT_ART_CACHE_LIMIT {
            cache.insert(i.to_string(), (10 + i as u64, 1));
        }
        trim_cache(&mut cache, "wanted", |usage| *usage);
        assert_eq!(cache.len(), UNIT_ART_CACHE_LIMIT);
        assert!(cache.contains_key("wanted"));
        assert!(!cache.contains_key("recent"));
    }

    #[test]
    fn fortified_units_hold_a_pose_for_each_available_clip() {
        use super::UnitArtAction::{Fortify, FortifyHold};

        assert_eq!(Fortify.fixed_frame(8, false), None);
        assert_eq!(FortifyHold.fixed_frame(8, true), Some(7));
        assert_eq!(FortifyHold.fixed_frame(1, true), Some(0));
        assert_eq!(FortifyHold.fixed_frame(8, false), Some(0));
    }
}
