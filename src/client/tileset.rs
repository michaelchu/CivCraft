//! Civ III sheet decoding. Both map views keep the same projection and painter passes.
use super::asset_error::{AssetError, AssetResult};
use super::media::MediaResolver;
#[cfg(all(test, feature = "desktop-audio"))]
use super::media::resolve_case_insensitive_path;
use super::{
    BLANK, Color, DrawTextureParams, FilterMode, Game, Image, ImageFormat, Mesh, Rect,
    RenderedUnitView, Resource, Terrain, Texture2D, UnitKind, Vec2, Vertex, WHITE, WORLD_ART_SCALE,
    draw_mesh, draw_texture_ex, get_time, vec2,
};
use crate::sim::{UnitDress, UnitLook};
use crate::{sim::RenderTileView, world::TerrainBase};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

const WIDTH: usize = 128;
const HEIGHT: usize = 64;
const CELL_W: usize = WIDTH + 2;
const CELL_H: usize = HEIGHT + 2;
const PAGE: usize = 12;
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const UNIT_TEAM_PALETTE_COUNT: usize = 32;
type UnitTeamPalette = [[u8; 3]; 256];
// OpenCiv3's PCX loader uses the same default palette transparency indices.
const DEFAULT_PCX_TRANSPARENT_INDICES: [u8; 2] = [254, 255];
const TERRITORY_PCX_TRANSPARENT_INDICES: [u8; 3] = [1, 254, 255];
// 1.0 preserves the source alpha; higher values tighten the black fog fade.
const FOG_ALPHA_GAMMA: f32 = 1.8;
// Lower gamma gives remembered terrain a stronger shade than current sight.
const REMEMBERED_FOG_ALPHA_GAMMA: f32 = 1.2;

/// Neighbor data used to choose Civ III's connected landform and vegetation
/// sprites. It is derived by the map painter, so every map generator shares
/// the same visual selection rules.
#[derive(Clone, Copy, Default)]
pub(super) struct TerrainOverlayContext {
    /// NW, NE, SW, SE bits used by the four-by-four hill/mountain atlases.
    pub(super) hilly_neighbors: u8,
    pub(super) base_terrain: TerrainBase,
    pub(super) dominant_vegetation: Option<Terrain>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Ground {
    Grass,
    Plains,
    Desert,
    Tundra,
    Coast,
    Sea,
    Ocean,
    Ice,
}
use Ground::*;

#[cfg(all(test, feature = "desktop-audio"))]
pub(crate) fn locate_source_root() -> AssetResult<PathBuf> {
    let root = std::env::var_os("CIVCRAFT_SOURCE_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| {
            "CIVCRAFT_SOURCE_DIR is required. Set it to the Civ III install folder containing Conquests/Art/Terrain before starting CivCraft.".to_owned()
        })?;
    if resolve_case_insensitive_path(&root, "Conquests/Art/Terrain").is_some_and(|p| p.is_dir()) {
        Ok(root)
    } else {
        Err(format!(
            "CIVCRAFT_SOURCE_DIR points to '{}', which does not look like a Civ III install folder (expected Conquests/Art/Terrain)",
            root.display()
        ).into())
    }
}

fn locate_default_art(media: &MediaResolver) -> AssetResult<PathBuf> {
    media.resolve("Art")
}

pub(crate) fn load_source_fog_atlas(media: &MediaResolver) -> AssetResult<Image> {
    // Preserve the selected base-game fog atlas as an explicit policy.
    let path = media.base_policy().resolve("Art/Terrain/FogOfWar.pcx")?;
    let bytes = fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
    let mut image =
        decode_pcx(&bytes, &[254, 255]).map_err(|error| AssetError::decode(&path, error))?;
    if (image.width, image.height) != (1152, 576) {
        return Err(format!(
            "{}: expected a 1152x576 Civ III fog atlas, got {}x{}",
            path.display(),
            image.width,
            image.height
        )
        .into());
    }
    // FogOfWar.pcx stores opacity inversely in its grayscale palette; magenta
    // color-key pixels stay transparent even though they also have a palette value.
    for (index, pixel) in image.bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let col = (index % 1152) / 128;
        let row = (index / 1152) / 64;
        // Each atlas axis encodes two base-three knowledge states: unknown=0,
        // remembered=1, visible=2. Strengthen cells with remembered corners;
        // keep the unknown/visible boundary's existing fade curve.
        let remembered = [col % 3, col / 3, row % 3, row / 3].contains(&1);
        let gamma = if remembered {
            REMEMBERED_FOG_ALPHA_GAMMA
        } else {
            FOG_ALPHA_GAMMA
        };
        let opacity = (255.0 - f32::from(pixel[0])) / 255.0;
        let curved_opacity = opacity.powf(gamma);
        pixel[3] = (f32::from(pixel[3]) * curved_opacity).round() as u8;
        pixel[0..3].fill(0);
    }
    Ok(image)
}

fn irrigation_source(index: usize) -> Rect {
    debug_assert!(index < 16, "irrigation source index must fit the 4x4 sheet");
    Rect::new(
        ((index % 4) * WIDTH) as f32,
        ((index / 4) * HEIGHT) as f32,
        WIDTH as f32,
        HEIGHT as f32,
    )
}

fn route_source(index: usize) -> Rect {
    debug_assert!(index < 256, "route source index must fit the 16x16 sheet");
    Rect::new(
        ((index % 16) * WIDTH) as f32,
        ((index / 16) * HEIGHT) as f32,
        WIDTH as f32,
        HEIGHT as f32,
    )
}

fn building_source(kind: TerrainBuilding) -> Rect {
    let (col, row) = match kind {
        TerrainBuilding::Fortress => (0, 0),
        TerrainBuilding::Mine => (2, 1),
    };
    Rect::new(
        (col * WIDTH) as f32,
        (row * HEIGHT) as f32,
        WIDTH as f32,
        HEIGHT as f32,
    )
}

const LAND_SHEETS: [(&str, &str, [Ground; 3]); 6] = [
    ("desert-grass-plains", "XDGP", [Desert, Grass, Plains]),
    ("desert-grass-coast", "XDGC", [Desert, Grass, Coast]),
    ("desert-plains-coast", "XDPC", [Desert, Plains, Coast]),
    ("plains-grass-coast", "XPGC", [Plains, Grass, Coast]),
    ("tundra-grass-coast", "XTGC", [Tundra, Grass, Coast]),
    ("grass-coast", "XGGC", [Grass, Grass, Coast]),
];
const OVERLAYS: [(&str, &str, u16, u16, usize); 16] = [
    ("vegetation", "grassland forests", 768, 616, 88),
    ("marsh", "marsh", 768, 264, 88),
    ("hills", "xhills", 512, 288, 72),
    ("mountains", "Mountains", 512, 352, 88),
    ("floodplains", "floodplains", 512, 256, 64),
    ("volcano", "Volcanos", 512, 352, 88),
    ("hills-forest", "hill forests", 512, 288, 72),
    ("hills-jungle", "hill jungle", 512, 288, 72),
    ("mountains-snow", "Mountains-snow", 512, 352, 88),
    ("mountains-forest", "mountain forests", 512, 352, 88),
    ("mountains-jungle", "mountain jungles", 512, 352, 88),
    ("volcano-forest", "Volcanos forests", 512, 352, 88),
    ("volcano-jungle", "Volcanos jungles", 512, 352, 88),
    ("vegetation-plains", "plains forests", 768, 616, 88),
    ("vegetation-tundra", "tundra forests", 768, 880, 88),
    ("volcano-snow", "Volcanos-snow", 512, 352, 88),
];
/// Native small vegetation rows and four-by-four connected relief cells.
fn overlay_cell(
    terrain: Terrain,
    context: TerrainOverlayContext,
    x: i32,
    y: i32,
) -> Option<(usize, usize, usize)> {
    let variant = |count| (i64::from(x) * 37 + i64::from(y) * 13).rem_euclid(count) as usize;
    let cold = matches!(context.base_terrain, TerrainBase::Tundra | TerrainBase::Ice);
    Some(match terrain {
        Terrain::Forest => match context.base_terrain {
            TerrainBase::Plains => (13, 6, variant(5)),
            TerrainBase::Tundra | TerrainBase::Ice => (14, 8 + variant(12) / 6, variant(6)),
            _ => (0, 6, variant(5)),
        },
        Terrain::Jungle => (0, 2, variant(6)),
        Terrain::Marsh => (1, 2, variant(6)),
        Terrain::Hills => {
            let index = match context.dominant_vegetation {
                Some(Terrain::Forest) => 6,
                Some(Terrain::Jungle) => 7,
                _ => 2,
            };
            let shape = usize::from(context.hilly_neighbors & 0x0f);
            (index, shape / 4, shape % 4)
        }
        Terrain::Mountains => {
            let index = match context.dominant_vegetation {
                _ if cold => 8,
                Some(Terrain::Forest) => 9,
                Some(Terrain::Jungle) => 10,
                _ => 3,
            };
            let shape = usize::from(context.hilly_neighbors & 0x0f);
            (index, shape / 4, shape % 4)
        }
        Terrain::FloodPlains => (4, 0, variant(4)),
        Terrain::Volcano => {
            let index = match context.dominant_vegetation {
                _ if cold => 15,
                Some(Terrain::Forest) => 11,
                Some(Terrain::Jungle) => 12,
                _ => 5,
            };
            let shape = usize::from(context.hilly_neighbors & 0x0f);
            (index, shape / 4, shape % 4)
        }
        _ => return None,
    })
}

/// Optional biome sheets fall back to the original manifest roles. A legacy
/// 616px vegetation sheet cannot supply pine rows, so also restore its row.
fn overlay_fallback(index: usize, row: usize, col: usize) -> Option<(usize, usize, usize)> {
    Some(match index {
        13 | 14 => (0, 6, col % 5),
        8..=10 => (3, row, col),
        11 | 12 | 15 => (5, row, col),
        6 | 7 => (2, row, col),
        _ => return None,
    })
}

const IRRIGATION: [(&str, &str); 4] = [
    ("irrigation", "irrigation"),
    ("irrigation-plains", "irrigation PLAINS"),
    ("irrigation-desert", "irrigation DESETT"),
    ("irrigation-tundra", "irrigation TUNDRA"),
];
const OPTIONAL_IMPROVEMENTS: [(&str, &str); 5] = [
    ("farmland", "farmland"),
    ("oil-well", "oil-well"),
    ("oil-platform", "oil-platform"),
    ("airstrip", "airstrip"),
    ("airbase", "airbase"),
];
const BONUS_GRASSLAND_ROW: usize = 3;
const BONUS_GRASSLAND_VARIANTS: usize = 3;

fn bonus_grassland_variant(x: i32, y: i32) -> usize {
    let mut value = (u64::from(x as u32) << 32) | u64::from(y as u32);
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^= value >> 31;
    (value % BONUS_GRASSLAND_VARIANTS as u64) as usize
}

/// A village's picture, fixed by where it stands.
fn village_source(x: i32, y: i32) -> Rect {
    // The sheet is three across with its ninth cell empty.
    let cell = (x.wrapping_mul(7).wrapping_add(y.wrapping_mul(3))).rem_euclid(8) as usize;
    Rect::new(
        ((cell % 3) * WIDTH) as f32,
        ((cell / 3) * HEIGHT) as f32,
        WIDTH as f32,
        HEIGHT as f32,
    )
}

/// Which part of a city sheet shows a city, and whether it is the walled one.
pub(super) struct CityPicture {
    pub(super) walls: bool,
    pub(super) source: Rect,
}

/// City sheets are four eras by three sizes. Walls only show around a town.
pub(super) fn city_picture(size: i32, era: u8, walled: bool) -> CityPicture {
    let column = match size {
        ..=6 => 0,
        7..=12 => 1,
        _ => 2,
    };
    CityPicture {
        walls: walled && column == 0,
        source: Rect::new(
            column as f32 * 167.0,
            f32::from(era.min(3)) * 95.0,
            167.0,
            95.0,
        ),
    }
}

/// What to draw for irrigated or farmed land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FieldArt {
    Themed(&'static str),
    Irrigation,
}

/// What to draw for a tile that is dug or drilled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum DigArt {
    Themed(&'static str),
    Mine,
}

/// The installation has no farmland picture, so only a theme can supply one.
pub(super) fn field_art(
    farmland: bool,
    irrigation: bool,
    themed: impl Fn(&str) -> bool,
) -> Option<FieldArt> {
    if farmland && themed("farmland") {
        Some(FieldArt::Themed("farmland"))
    } else {
        (farmland || irrigation).then_some(FieldArt::Irrigation)
    }
}

/// The installation has no oil pictures either; the mine stands in for them.
pub(super) fn dig_art(
    platform: bool,
    well: bool,
    mine: bool,
    themed: impl Fn(&str) -> bool,
) -> Option<DigArt> {
    let oil = if platform {
        Some("oil-platform")
    } else {
        well.then_some("oil-well")
    };
    match oil {
        Some(role) if themed(role) => Some(DigArt::Themed(role)),
        Some(_) => Some(DigArt::Mine),
        None => mine.then_some(DigArt::Mine),
    }
}

/// One cell from the top row of the airfields sheet, drawn over its shadow.
fn airfield_cell(sheet: &Image, shadows: Option<&Image>, column: u16) -> Image {
    let mut cell =
        Image::gen_image_color(WIDTH as u16, HEIGHT as u16, Color::from_rgba(0, 0, 0, 0));
    let left = usize::from(column) * WIDTH;
    let width = WIDTH;
    for (index, pixel) in cell.get_image_data_mut().iter_mut().enumerate() {
        let (x, y) = (left + index % width, index / width);
        let source = sheet.get_image_data()[y * sheet.width() + x];
        if source[3] != 0 {
            *pixel = source;
        } else if let Some(shadows) = shadows {
            *pixel = shadow_pixel(shadows.get_image_data()[y * shadows.width() + x]);
        }
    }
    cell
}

/// Civ III stores the shadow mask in green. The red channel carries inverse
/// opacity, so it is drawn as a neutral black shadow.
fn shadow_pixel(shadow: [u8; 4]) -> [u8; 4] {
    let opacity = 255u8.saturating_sub(shadow[0]);
    [
        0,
        0,
        0,
        ((u16::from(opacity) * u16::from(shadow[3])) / 255) as u8,
    ]
}

#[derive(Clone, Copy)]
pub(super) enum TerrainBuilding {
    Fortress,
    Mine,
}

pub(crate) enum Tileset {
    Art(PathBuf),
}

impl Tileset {
    pub(super) fn select(name: &str, media: &MediaResolver) -> AssetResult<Self> {
        match name {
            "civ3" | "conquests" => locate_default_art(media).map(Self::Art),
            "snoopy" | "snoopy-standard" | "snoopy-greener" | "snoopy-extended" => {
                let folder = match name {
                    "snoopy-standard" => "Sn00pys Terrain",
                    "snoopy-extended" => "Sn00pys TerrainX",
                    _ => "Sn00pys TerrainG",
                };
                media
                    .resolve(&format!("civ3PTW/Scenarios/{folder}/Art"))
                    .map(Self::Art)
            }
            _ => Err(format!(
                "Unknown tileset '{name}'. Available: civ3, conquests, snoopy-standard, snoopy-greener, snoopy-extended"
            ).into()),
        }
    }

    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Art(_) => "original-civ3-art",
        }
    }
}

struct Theme {
    media: MediaResolver,
    images: MediaResolver,
    paths: HashMap<String, String>,
    transparent_indices: HashMap<String, Vec<u8>>,
    civilization_city_styles: HashMap<String, String>,
}

impl Theme {
    fn read_with_media(path: &Path, media: &MediaResolver) -> AssetResult<Self> {
        Self::read_inner(path, media, true)
    }
    #[cfg(test)]
    fn read(path: &Path) -> AssetResult<Self> {
        let root = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(Path::new("."))
        };
        let install = root
            .parent()
            .filter(|p| {
                p.file_name().is_some_and(|n| {
                    n.eq_ignore_ascii_case("Conquests") || n.eq_ignore_ascii_case("civ3PTW")
                })
            })
            .and_then(Path::parent);
        let media = install
            .map(MediaResolver::installation)
            .unwrap_or_else(|| MediaResolver::new(vec![root.to_owned()]));
        Self::read_inner(path, &media, false)
    }
    fn read_inner(path: &Path, media: &MediaResolver, load_units: bool) -> AssetResult<Self> {
        let (root, manifest) = if path.is_dir() {
            (path, path.join("tileset.conf"))
        } else {
            (path.parent().unwrap_or(Path::new(".")), path.to_owned())
        };
        let mut paths = HashMap::new();
        let mut transparent_indices = HashMap::new();
        let mut civilization_city_styles = HashMap::new();
        if !path.is_dir() || manifest.exists() {
            let contents = fs::read_to_string(&manifest)
                .map_err(|error| AssetError::io("read theme manifest", &manifest, error))?;
            for (index, line) in contents.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let entry = line
                    .split_once('=')
                    .map(|(key, value)| (key.trim(), value.trim()));
                let valid = |key: &str| {
                    LAND_SHEETS.iter().any(|entry| entry.0 == key)
                        || OVERLAYS.iter().any(|entry| entry.0 == key)
                        || IRRIGATION.iter().any(|entry| entry.0 == key)
                        || key.strip_prefix("unit-").is_some_and(|name| {
                            !name.is_empty()
                                && name.chars().all(|character| {
                                    character.is_ascii_lowercase()
                                        || character.is_ascii_digit()
                                        || character == '-'
                                })
                        })
                        || matches!(
                            key,
                            "water"
                                | "sea"
                                | "ocean"
                                | "polar"
                                | "river-delta"
                                | "river-mountain"
                                | "roads"
                                | "railroads"
                                | "terrain-buildings"
                                | "pollution"
                                | "craters"
                                | "oil-well"
                                | "farmland"
                                | "oil-platform"
                                | "airstrip"
                                | "airbase"
                                | "resources"
                                | "movement-indicators"
                                | "resource-shadows"
                                | "city-asian"
                                | "city-american"
                                | "city-european"
                                | "city-middle_eastern"
                                | "city-roman"
                                | "city-wall-asian"
                                | "city-wall-american"
                                | "city-wall-european"
                                | "city-wall-middle_eastern"
                                | "city-wall-roman"
                                | "goody-huts"
                                | "city-ruins"
                                | "territory"
                        )
                };
                let Some((key, value)) = entry else {
                    return Err(format!(
                        "{}:{}: expected a unique sheet role and path",
                        manifest.display(),
                        index + 1
                    )
                    .into());
                };
                if let Some(role) = key.strip_prefix("transparent-") {
                    let parsed = value
                        .split(',')
                        .map(str::trim)
                        .map(str::parse::<u8>)
                        .collect::<Result<Vec<_>, _>>();
                    match parsed {
                        Ok(indices)
                            if valid(role)
                                && !indices.is_empty()
                                && !transparent_indices.contains_key(role) =>
                        {
                            transparent_indices.insert(role.to_owned(), indices);
                        }
                        _ => {
                            return Err(format!(
                                "{}:{}: expected unique transparent palette indices 0–255 for a sheet role",
                                manifest.display(),
                                index + 1
                            ).into());
                        }
                    }
                } else if let Some(civilization) = key.strip_prefix("civilization-style.") {
                    let valid_civilization = !civilization.is_empty()
                        && civilization.chars().all(|character| {
                            character.is_ascii_lowercase()
                                || character.is_ascii_digit()
                                || character == '-'
                        });
                    let valid_style = CITY_STYLES.iter().any(|(style, _)| *style == value);
                    if valid_civilization
                        && valid_style
                        && !civilization_city_styles.contains_key(civilization)
                    {
                        civilization_city_styles.insert(civilization.to_owned(), value.to_owned());
                    } else {
                        return Err(format!(
                            "{}:{}: expected a unique civilization-style.<slug> mapping to one of {}",
                            manifest.display(),
                            index + 1,
                            CITY_STYLES
                                .iter()
                                .map(|(style, _)| *style)
                                .collect::<Vec<_>>()
                                .join(", ")
                        ).into());
                    }
                } else if valid(key) && !value.is_empty() && !paths.contains_key(key) {
                    paths.insert(key.to_owned(), value.to_owned());
                } else {
                    return Err(format!(
                        "{}:{}: expected a unique sheet role and path",
                        manifest.display(),
                        index + 1
                    )
                    .into());
                }
            }
        }
        let is_default = media
            .prefixed("Art")
            .roots()
            .any(|p| p.canonicalize().ok() == root.canonicalize().ok());
        let images = if is_default {
            media.prefixed("Art")
        } else {
            media.prefixed("Art").with_override(root)
        };
        let media = if is_default {
            media.clone()
        } else {
            media.with_override(root)
        };
        if load_units {
            load_campaign_unit_ini_paths_with_resolver(&media, &mut paths)?;
        }
        Ok(Self {
            media,
            images,
            paths,
            transparent_indices,
            civilization_city_styles,
        })
    }

    fn image(
        &self,
        key: &str,
        default: &str,
        size: (u16, u16),
        required: bool,
    ) -> AssetResult<Option<Image>> {
        let override_path = self.paths.get(key);
        let relative = override_path.map_or(default, String::as_str);
        let transparent_indices = self
            .transparent_indices
            .get(key)
            .map(Vec::as_slice)
            .unwrap_or(if key == "territory" {
                &TERRITORY_PCX_TRANSPARENT_INDICES
            } else {
                &DEFAULT_PCX_TRANSPARENT_INDICES
            });
        let mut names = vec![relative.to_owned()];
        if Path::new(relative)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            names.push(
                Path::new(relative)
                    .with_extension("pcx")
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        let resolved = self
            .images
            .lookup_variants(&names)
            .map_err(|e| e.context(relative))?;
        let Some(resolved) = resolved else {
            if !required && override_path.is_none() {
                return Ok(None);
            }
            return Err(self.images.missing(relative));
        };
        let path = resolved.path;
        let (_, image) = read_theme_image(&path, transparent_indices)?;
        if image.width < size.0 || image.height < size.1 {
            return Err(format!(
                "{}: expected at least {}×{} pixels",
                path.display(),
                size.0,
                size.1
            )
            .into());
        }
        Ok(Some(image))
    }

    fn territory_sheet(&self, required: bool) -> AssetResult<Option<TerritorySheet>> {
        let key = "territory";
        let default = "Terrain/Territory.pcx";
        let size = (256, 288);
        let override_path = self.paths.get(key);
        let relative = override_path.map_or(default, String::as_str);
        let transparent_indices = self
            .transparent_indices
            .get(key)
            .map(Vec::as_slice)
            .unwrap_or(&TERRITORY_PCX_TRANSPARENT_INDICES);
        let mut names = vec![relative.to_owned()];
        if Path::new(relative)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            names.push(
                Path::new(relative)
                    .with_extension("pcx")
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        let resolved = self
            .images
            .lookup_variants(&names)
            .map_err(|e| e.context(relative))?;
        let Some(resolved) = resolved else {
            if !required && override_path.is_none() {
                return Ok(None);
            }
            return Err(self.images.missing(relative));
        };
        let path = resolved.path;
        let sheet = read_territory_sheet(&path, transparent_indices)?;
        if sheet.width < size.0 || sheet.height < size.1 {
            return Err(format!(
                "{}: expected at least {}×{} pixels",
                path.display(),
                size.0,
                size.1
            )
            .into());
        }
        Ok(Some(sheet))
    }
}

const ENSLAVED_WORKER_ROLE: &str = "unit-enslaved-worker";
const SCIENTIFIC_LEADER_ROLE: &str = "unit-scientific-leader";

#[cfg(test)]
fn load_campaign_unit_ini_paths(
    source: &Path,
    paths: &mut HashMap<String, String>,
) -> AssetResult<()> {
    load_campaign_unit_ini_paths_with_resolver(&MediaResolver::installation(source), paths)
}
fn load_campaign_unit_ini_paths_with_resolver(
    media: &MediaResolver,
    paths: &mut HashMap<String, String>,
) -> AssetResult<()> {
    let mut identities = 0;
    for unit in &crate::rules::native::units().units {
        identities += 1;
        let role = format!("unit-{}", unit.id.replace('_', "-"));
        let folders = unit.art_folder.split('|').collect::<Vec<_>>();
        let labels = unit.art_root.split('|').collect::<Vec<_>>();
        if folders.len() != labels.len() {
            return Err(format!("{} has unmatched art folder/root variants", unit.name).into());
        }
        for (variant, (folder, label)) in folders.into_iter().zip(labels).enumerate() {
            let ini = super::unit_media::UnitMedia::new(media).catalog_ini(label, folder)?;
            let key = if variant == 0 {
                role.clone()
            } else {
                let era = [
                    "ancient-times",
                    "middle-ages",
                    "industrial-ages",
                    "modern-times",
                ]
                .get(variant)
                .ok_or_else(|| format!("{} has too many era art variants", unit.name))?;
                format!("{role}-era-{era}")
            };
            paths
                .entry(key)
                .or_insert_with(|| ini.to_string_lossy().into_owned());
        }
    }
    for (role, folder) in [
        (ENSLAVED_WORKER_ROLE, "Enslaved Worker"),
        (SCIENTIFIC_LEADER_ROLE, "SciLeader"),
    ] {
        let ini = super::unit_media::UnitMedia::new(media).catalog_ini("conquests", folder)?;
        paths
            .entry(role.to_owned())
            .or_insert_with(|| ini.to_string_lossy().into_owned());
    }
    let expected_units = crate::rules::native::units().units.len();
    if identities != expected_units {
        return Err(format!(
            "expected {expected_units} campaign units when loading art, got {identities}"
        )
        .into());
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct UnitAnimationSource {
    role: String,
    path: PathBuf,
    timing_seconds: Option<f32>,
    normal_speed: Option<u32>,
    fast_speed: Option<u32>,
}

#[derive(Clone, Debug)]
pub(super) struct UnitSoundSource {
    pub(super) path: PathBuf,
}

impl Theme {
    fn resolve_theme_file(&self, reference: &str) -> AssetResult<PathBuf> {
        if Path::new(reference).is_absolute() {
            return self.media.existing(Path::new(reference));
        }
        match self
            .images
            .lookup(reference)
            .map_err(|e| e.context(reference))?
        {
            Some(found) => Ok(found.path),
            None => self.media.resolve(reference),
        }
    }
    fn resolve_unit_file(&self, ini_path: &Path, reference: &str) -> AssetResult<PathBuf> {
        super::unit_media::UnitMedia::new(&self.media).resolve(ini_path, reference)
    }
}

fn expand_unit_animation_ini(
    theme: &Theme,
    role: &str,
    relative_path: &str,
) -> AssetResult<(Vec<UnitAnimationSource>, HashMap<String, UnitSoundSource>)> {
    let ini_path = theme.resolve_theme_file(relative_path)?;
    let contents = fs::read_to_string(&ini_path)
        .map_err(|error| AssetError::io("read unit INI", &ini_path, error))?;
    let mut section = String::new();
    let mut animations_raw = Vec::<(String, String)>::new();
    let mut timings = HashMap::<String, f32>::new();
    let mut normal_speed = None;
    let mut fast_speed = None;
    let mut animations = Vec::new();
    let mut sounds = HashMap::new();
    for line in contents.lines() {
        let line = line.split(';').next().unwrap_or_default().trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_uppercase();
            continue;
        }
        let Some((action, filename)) = line.split_once('=') else {
            continue;
        };
        let action = action.trim().to_ascii_uppercase();
        let value = filename.trim().trim_matches('"');
        match section.as_str() {
            "ANIMATIONS" if !value.is_empty() && value.to_ascii_lowercase().ends_with(".flc") => {
                animations_raw.push((action, value.to_owned()));
            }
            "TIMING" if !value.is_empty() => {
                let duration = value.parse::<f32>().map_err(|error| {
                    format!(
                        "{}: invalid [Timing] value for {action}: {error}",
                        ini_path.display()
                    )
                })?;
                if !duration.is_finite() || duration < 0.0 {
                    return Err(format!(
                        "{}: invalid negative/nonfinite timing for {action}",
                        ini_path.display()
                    )
                    .into());
                }
                timings.insert(action, duration);
            }
            "SPEED" if !value.is_empty() => {
                let speed = value.parse::<u32>().map_err(|error| {
                    format!(
                        "{}: invalid [Speed] value for {action}: {error}",
                        ini_path.display()
                    )
                })?;
                if speed == 0 {
                    return Err(format!(
                        "{}: [Speed] value for {action} must be positive",
                        ini_path.display()
                    )
                    .into());
                }
                let slot = match action.as_str() {
                    "NORMAL SPEED" => &mut normal_speed,
                    "FAST SPEED" => &mut fast_speed,
                    _ => continue,
                };
                if slot.is_some_and(|existing| existing != speed) {
                    return Err(format!(
                        "{}: conflicting [Speed] values for {action}",
                        ini_path.display()
                    )
                    .into());
                }
                *slot = Some(speed);
            }
            "SOUND EFFECTS" if !value.is_empty() => {
                match super::unit_media::UnitMedia::new(&theme.media)
                    .lookup(&ini_path, value)
                    .map_err(|e| e.context(format!("{}: sound {value}", ini_path.display())))?
                {
                    Some(found) => {
                        sounds.insert(action, UnitSoundSource { path: found.path });
                    }
                    None => eprintln!("{}: optional sound '{value}' missing", ini_path.display()),
                }
            }
            _ => {}
        }
    }
    for (action, filename) in animations_raw {
        let suffix = unit_animation_suffix(&action);
        let path = theme.resolve_unit_file(&ini_path, &filename)?;
        animations.push(UnitAnimationSource {
            role: format!("{role}{suffix}"),
            path,
            timing_seconds: timings.get(&action).copied(),
            normal_speed,
            fast_speed,
        });
    }
    if !animations.iter().any(|animation| animation.role == role) {
        return Err(format!("{}: [Animations] has no DEFAULT FLC", ini_path.display()).into());
    }
    Ok((animations, sounds))
}

fn unit_animation_suffix(action: &str) -> String {
    let suffix = match action {
        "DEFAULT" => return String::new(),
        "BLANK" => "blank",
        "WALK" => "walk",
        "RUN" => "run",
        "ATTACK1" => "attack",
        "ATTACK2" => "attack-2",
        "ATTACK3" => "attack-3",
        "DEFEND" => "defend",
        "DEATH" => "death",
        "DEAD" => "dead",
        "FORTIFY" => "fortify",
        "FORTIFYHOLD" => "fortify-hold",
        "FIDGET" => "fidget",
        "VICTORY" => "victory",
        "TURNLEFT" => "turn-left",
        "TURNRIGHT" => "turn-right",
        "BUILD" => "build",
        "ROAD" => "road",
        "STOP_AT_LAST_FRAME" => "stop-at-last-frame",
        "PAUSEROAD" => "pause-road",
        "PAUSEMINE" => "pause-mine",
        "PAUSEIRRIGATE" => "pause-irrigate",
        "MINE" => "mine",
        "IRRIGATE" => "irrigate",
        "FORTRESS" => "fortress",
        "CAPTURE" => "capture",
        "FOREST" => "forest",
        "PAUSEFOREST" => "pause-forest",
        "JUNGLE" => "jungle",
        _ => return format!("-{}", action.to_ascii_lowercase().replace('_', "-")),
    };
    format!("-{suffix}")
}

fn read_theme_image(path: &Path, transparent_indices: &[u8]) -> AssetResult<(PathBuf, Image)> {
    let bytes = fs::read(path).map_err(|e| AssetError::io("read image", path, e))?;
    let image = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pcx"))
    {
        decode_pcx(&bytes, transparent_indices).map_err(|e| AssetError::decode(path, e))?
    } else {
        Image::from_file_with_format(&bytes, Some(ImageFormat::Png))
            .map_err(|e| AssetError::decode(path, e))?
    };
    Ok((path.to_owned(), image))
}

fn read_territory_sheet(path: &Path, transparent_indices: &[u8]) -> AssetResult<TerritorySheet> {
    let bytes = fs::read(path).map_err(|e| AssetError::io("read image", path, e))?;
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pcx"))
    {
        let pcx = decode_pcx_indexed(&bytes).map_err(|e| AssetError::decode(path, e))?;
        Ok(TerritorySheet::from_indexed_pcx(&pcx, transparent_indices))
    } else {
        let image = Image::from_file_with_format(&bytes, Some(ImageFormat::Png))
            .map_err(|e| AssetError::decode(path, e))?;
        Ok(TerritorySheet::from_rgba_image(&image))
    }
}

struct DecodedPcx {
    width: u16,
    height: u16,
    indices: Vec<u8>,
    palette: UnitTeamPalette,
}

/// Decode the 8-bit, one-plane, indexed RLE PCX form used by Civ III terrain mods.
fn decode_pcx_indexed(bytes: &[u8]) -> AssetResult<DecodedPcx> {
    if bytes.len() < 897 || bytes[0] != 0x0a || bytes[2] != 1 || bytes[3] != 8 || bytes[65] != 1 {
        return Err("unsupported PCX: expected 8-bit, single-plane RLE image".into());
    }
    let le = |offset: usize| u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
    let xmin = le(4) as usize;
    let ymin = le(6) as usize;
    let xmax = le(8) as usize;
    let ymax = le(10) as usize;
    let width = xmax
        .checked_sub(xmin)
        .and_then(|v| v.checked_add(1))
        .ok_or("invalid PCX bounds")?;
    let height = ymax
        .checked_sub(ymin)
        .and_then(|v| v.checked_add(1))
        .ok_or("invalid PCX bounds")?;
    let bytes_per_line = le(66) as usize;
    if width == 0
        || height == 0
        || width > u16::MAX as usize
        || height > u16::MAX as usize
        || bytes_per_line < width
    {
        return Err("invalid PCX dimensions".into());
    }
    let palette_at = bytes.len() - 769;
    let palette = decode_pcx_palette(bytes)?;
    let pixel_count = width.checked_mul(height).ok_or("PCX dimensions overflow")?;
    let needed = bytes_per_line
        .checked_mul(height)
        .ok_or("PCX dimensions overflow")?;
    let mut raw_indices = Vec::with_capacity(needed);
    let mut cursor = 128;
    while raw_indices.len() < needed {
        if cursor >= palette_at {
            return Err("truncated PCX RLE data".into());
        }
        let value = bytes[cursor];
        cursor += 1;
        let (count, color) = if value & 0xc0 == 0xc0 {
            if cursor >= palette_at {
                return Err("truncated PCX run".into());
            }
            let count = (value & 0x3f) as usize;
            let color = bytes[cursor];
            cursor += 1;
            (count, color)
        } else {
            (1, value)
        };
        if count == 0 || raw_indices.len() + count > needed {
            return Err("invalid PCX RLE run length".into());
        }
        raw_indices.resize(raw_indices.len() + count, color);
    }
    let mut indices = Vec::with_capacity(pixel_count);
    for y in 0..height {
        indices.extend_from_slice(&raw_indices[y * bytes_per_line..y * bytes_per_line + width]);
    }
    Ok(DecodedPcx {
        width: width as u16,
        height: height as u16,
        indices,
        palette,
    })
}

pub(super) fn decode_pcx(bytes: &[u8], transparent_indices: &[u8]) -> AssetResult<Image> {
    let pcx = decode_pcx_indexed(bytes)?;
    let mut rgba = Vec::with_capacity(pcx.indices.len() * 4);
    for &index in &pcx.indices {
        let [red, green, blue] = pcx.palette[usize::from(index)];
        let alpha =
            if transparent_indices.contains(&index) || (red > 200 && green < 40 && blue > 200) {
                0 // Civ III PCX magenta color key.
            } else {
                255
            };
        rgba.extend_from_slice(&[red, green, blue, alpha]);
    }
    Ok(Image {
        width: pcx.width,
        height: pcx.height,
        bytes: rgba,
    })
}

/// Whether a palette entry of Civ III's unit art holds the team colour.
pub(super) fn is_team_entry(index: u8) -> bool {
    index < 16 || (index < 64 && index.is_multiple_of(2))
}

/// A picture with its team entries taken from `team`.
fn team_colored(picture: &DecodedPcx, team: &UnitTeamPalette) -> Image {
    let mut bytes = Vec::with_capacity(picture.indices.len() * 4);
    for &index in &picture.indices {
        let palette = if is_team_entry(index) {
            team
        } else {
            &picture.palette
        };
        let [red, green, blue] = palette[usize::from(index)];
        let clear = DEFAULT_PCX_TRANSPARENT_INDICES.contains(&index);
        bytes.extend_from_slice(&[red, green, blue, if clear { 0 } else { 255 }]);
    }
    Image {
        width: picture.width,
        height: picture.height,
        bytes,
    }
}

fn decode_pcx_palette(bytes: &[u8]) -> Result<UnitTeamPalette, String> {
    if bytes.len() < 897 || bytes[bytes.len() - 769] != 0x0c {
        return Err("PCX is missing its 256-color palette".into());
    }
    let mut palette = [[0u8; 3]; 256];
    for (index, color) in palette.iter_mut().enumerate() {
        let offset = bytes.len() - 768 + index * 3;
        color.copy_from_slice(&bytes[offset..offset + 3]);
    }
    Ok(palette)
}

fn load_unit_team_palettes(theme: &Theme) -> AssetResult<Vec<UnitTeamPalette>> {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Junction {
    ground: [Ground; 4],
    variant: u8,
}

fn spatial_variant_hash(x: i32, y: i32, choices: u8) -> u8 {
    let mut value = (u64::from(x as u32) << 32) | u64::from(y as u32);
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^= value >> 31;
    (value % u64::from(choices)) as u8
}

#[derive(Clone, Copy)]
struct SheetCell<'a> {
    image: &'a Image,
    offset: usize,
}

impl<'a> SheetCell<'a> {
    fn new(image: &'a Image, row: usize, col: usize) -> Self {
        Self {
            image,
            offset: row * HEIGHT * image.width() + col * WIDTH,
        }
    }

    fn lookup(image: &'a Image, [n, e, s, w]: [usize; 4]) -> Self {
        Self::new(image, e + 3 * s, n + 3 * w)
    }

    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        self.image.get_image_data()[self.offset + y * self.image.width() + x]
    }
}

struct GroundArt {
    land: Vec<Image>,
    water: Image,
    sea: Image,
    ocean: Image,
}

fn render_ground(tile: &RenderTileView) -> Ground {
    use Terrain::*;
    if TerrainBase::is_feature_terrain(tile.terrain) {
        return match tile.base_terrain {
            TerrainBase::Grassland => Ground::Grass,
            TerrainBase::Plains => Ground::Plains,
            TerrainBase::Desert => Ground::Desert,
            TerrainBase::Tundra => Ground::Tundra,
            TerrainBase::Coast => Ground::Coast,
            TerrainBase::Sea => Ground::Sea,
            TerrainBase::Ocean => Ground::Ocean,
            TerrainBase::Ice => Ground::Ice,
        };
    }
    match tile.terrain {
        Glacier => Ground::Ice,
        Tundra => Ground::Tundra,
        Coast | Lake => Ground::Coast,
        Sea => Ground::Sea,
        Ocean => Ground::Ocean,
        FloodPlains | Desert => Ground::Desert,
        Plains => Ground::Plains,
        Grassland | GrasslandShield => Ground::Grass,
        Forest | Jungle | Hills | Mountains | Marsh | Volcano => unreachable!(),
    }
}

fn smooth(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

fn mix(a: [u8; 4], b: [u8; 4], weight: f32) -> [u8; 4] {
    std::array::from_fn(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * weight).round() as u8
    })
}

fn water_depth(ground: Ground) -> usize {
    match ground {
        Coast => 0,
        Sea => 1,
        _ => 2,
    }
}

fn is_water(ground: Ground) -> bool {
    matches!(ground, Coast | Sea | Ocean)
}

impl GroundArt {
    fn land_sheet(&self, ground: [Ground; 4], tip: Option<Ground>) -> usize {
        if tip.is_none()
            && ground.contains(&Coast)
            && ground.contains(&Grass)
            && ground.iter().all(|&tile| tile == Grass || tile == Coast)
        {
            return 5;
        }
        let mut best = (0, 0);
        for (index, (_, _, codes)) in LAND_SHEETS.iter().enumerate() {
            let score = ground.iter().filter(|tile| codes.contains(tile)).count()
                + 5 * usize::from(tip.is_some_and(|tile| codes.contains(&tile)));
            if score > best.1 {
                best = (index, score);
            }
        }
        best.0
    }

    fn rasterize_base(&self, key: Junction) -> Image {
        let mut image = self.rasterize_cell(key);
        if key.ground.iter().all(|&ground| ground == key.ground[0])
            || key.ground.iter().all(|&ground| is_water(ground))
        {
            return image;
        }
        // A junction's remote corners may require another atlas. Along a
        // shared edge, however, both junctions must use only its two endpoints.
        // Blend a narrow rim from that canonical two-terrain cell so changing
        // either remote corner cannot cut a different biome into the edge.
        let [n, e, south, w] = key.ground;
        let edges = [
            [n, e, e, n],
            [e, e, south, south],
            [w, south, south, w],
            [n, n, w, w],
        ];
        let rims = edges.map(|ground| self.rasterize_cell(Junction { ground, variant: 0 }));
        for (index, pixel) in image.get_image_data_mut().iter_mut().enumerate() {
            let y = (index / CELL_W).saturating_sub(1).clamp(1, HEIGHT - 2);
            let half = (2 * y.min(HEIGHT - 1 - y)).saturating_sub(1).max(1);
            let x = (index % CELL_W)
                .saturating_sub(1)
                .clamp(64 - half, 63 + half);
            let dx = (x as f32 + 0.5) / 64.0 - 1.0;
            let dy = (y as f32 + 0.5) / 32.0 - 1.0;
            let distances = [1.0 - dx + dy, 1.0 - dx - dy, 1.0 + dx - dy, 1.0 + dx + dy];
            for (edge, distance) in distances.into_iter().enumerate() {
                let weight = 1.0 - smooth((distance - 0.05) / 0.20);
                if weight > 0.0 {
                    *pixel = mix(*pixel, rims[edge].get_image_data()[index], weight);
                }
            }
        }
        image
    }

    fn rasterize_land_blend(&self, ground: [Ground; 4]) -> Image {
        // No native atlas contains both tundra and desert/plains. Blend the
        // actual biome textures directly instead of leaving the grass proxy
        // around a snowy tile and cutting another atlas into a triangular tip.
        let cells = ground.map(|tile| {
            let sheet = self.land_sheet([tile; 4], Some(tile));
            let code = LAND_SHEETS[sheet]
                .2
                .iter()
                .position(|&g| g == tile)
                .unwrap();
            SheetCell::lookup(&self.land[sheet], [code; 4])
        });
        let mut image = Image::gen_image_color(CELL_W as u16, CELL_H as u16, BLANK);
        for (index, pixel) in image.get_image_data_mut().iter_mut().enumerate() {
            let y = (index / CELL_W).saturating_sub(1).clamp(1, HEIGHT - 2);
            let half = (2 * y.min(HEIGHT - 1 - y)).saturating_sub(1).max(1);
            let x = (index % CELL_W)
                .saturating_sub(1)
                .clamp(64 - half, 63 + half);
            let dx = (x as f32 + 0.5) / 64.0 - 1.0;
            let dy = (y as f32 + 0.5) / 32.0 - 1.0;
            let weights = [-dy - dx.abs(), dx - dy.abs(), dy - dx.abs(), -dx - dy.abs()]
                .map(|distance| smooth(0.5 + distance / 0.75));
            let total: f32 = weights.iter().sum();
            let colors = cells.map(|cell| cell.pixel(x, y));
            // Normalize all four contributions, including three-biome corners.
            *pixel = std::array::from_fn(|channel| {
                (colors
                    .iter()
                    .zip(weights)
                    .map(|(color, weight)| f32::from(color[channel]) * weight)
                    .sum::<f32>()
                    / total)
                    .round() as u8
            });
        }
        image
    }

    fn rasterize_cell(&self, key: Junction) -> Image {
        // Ice is a legacy land marker, not a water depth. Bounded off-map
        // water is supplied by junctions rather than masquerading as Ice.
        let ground = key
            .ground
            .map(|tile| if tile == Ice { Tundra } else { tile });
        if ground.contains(&Tundra)
            && ground.iter().any(|&tile| matches!(tile, Desert | Plains))
            && !ground.iter().any(|&tile| is_water(tile))
        {
            return self.rasterize_land_blend(ground);
        }
        let variant = usize::from(key.variant);
        let pure_water = ground.iter().all(|&tile| is_water(tile));
        let depths = ground.map(water_depth);
        let water_transition = SheetCell::lookup(&self.water, depths);
        let land_water_transition = SheetCell::lookup(
            &self.water,
            ground.map(|tile| match tile {
                Coast => 0,
                Sea => 1,
                Ocean => 2,
                // The water atlas has no land entries. Use its shallow-water
                // edge for land corners when drawing a land/water junction.
                _ => 0,
            }),
        );
        let mut patch = [None, None, None, None];
        let mut tundra_blend = false;
        let blend_land_water = !pure_water && ground.iter().any(|&tile| is_water(tile));
        let main = if pure_water && depths == [1; 4] {
            SheetCell::new(&self.sea, variant, (variant * 5) % 9)
        } else if pure_water && depths == [2; 4] {
            SheetCell::new(&self.ocean, variant, (variant * 5) % 9)
        } else if pure_water {
            water_transition
        } else {
            let land = ground.map(|tile| match tile {
                Ice => Tundra,
                Sea | Ocean => Coast,
                tile => tile,
            });
            tundra_blend = land.contains(&Tundra)
                && land
                    .iter()
                    .any(|tile| ![Tundra, Grass, Coast].contains(tile));
            let index = if tundra_blend {
                4
            } else {
                self.land_sheet(land, None)
            };
            let codes = LAND_SHEETS[index].2;
            for (i, tile) in land.into_iter().enumerate() {
                if !codes.contains(&tile) {
                    let other = self.land_sheet(land, Some(tile));
                    let other_codes = LAND_SHEETS[other].2;
                    let fallback = other_codes
                        .iter()
                        .position(|&code| code == tile)
                        .unwrap_or(0);
                    patch[i] = Some(SheetCell::lookup(
                        &self.land[other],
                        land.map(|t| {
                            other_codes
                                .iter()
                                .position(|&code| code == t)
                                .unwrap_or(fallback)
                        }),
                    ));
                }
            }
            SheetCell::lookup(
                &self.land[index],
                land.map(|tile| {
                    codes
                        .iter()
                        .position(|&code| code == tile)
                        .unwrap_or(usize::from(tundra_blend))
                }),
            )
        };
        let mut image = Image::gen_image_color(CELL_W as u16, CELL_H as u16, BLANK);
        for (index, pixel) in image.get_image_data_mut().iter_mut().enumerate() {
            let y = (index / CELL_W).saturating_sub(1).clamp(1, HEIGHT - 2);
            // Extend the diamond colors into its transparent perimeter. The
            // mesh clips to the diamond, so fractional zoom samples real art.
            let half = (2 * y.min(HEIGHT - 1 - y)).saturating_sub(1).max(1);
            let x = (index % CELL_W)
                .saturating_sub(1)
                .clamp(64 - half, 63 + half);
            let dx = (x as f32 + 0.5) / 64.0 - 1.0;
            let dy = (y as f32 + 0.5) / 32.0 - 1.0;
            let mut color = main.pixel(x, y);
            let signed_tip = [-dy - dx.abs(), dx - dy.abs(), dy - dx.abs(), -dx - dy.abs()];
            for (i, distance) in signed_tip.into_iter().enumerate() {
                if blend_land_water && is_water(ground[i]) {
                    // Keep the selected land sprite on the shore side, while
                    // carrying the generated water depths into the junction.
                    color = mix(
                        color,
                        land_water_transition.pixel(x, y),
                        // Fade the shoreline art across the mixed junction so
                        // its edge does not read as a clipped tile.
                        smooth(0.5 + distance / 0.5),
                    );
                } else if let Some(other) = &patch[i] {
                    let width = if tundra_blend { 0.28 } else { 0.08 };
                    color = mix(color, other.pixel(x, y), smooth(0.5 + distance / width));
                }
            }
            *pixel = [color[0], color[1], color[2], 255];
        }
        image
    }
}

#[derive(Default)]
struct Atlas {
    cells: HashMap<Junction, usize>,
    pages: Vec<Mesh>,
}

/// The installed Civ III art, loaded as the game's tileset.
pub(super) struct ArtTileset {
    art: GroundArt,
    atlas: RefCell<Atlas>,
    overlays: Vec<Option<Texture2D>>,
    bonus_grassland: Texture2D,
    irrigation: Vec<Option<Texture2D>>,
    roads: Option<Texture2D>,
    railroads: Option<Texture2D>,
    terrain_buildings: Option<Texture2D>,
    villages: Option<Texture2D>,
    ruins: Option<Texture2D>,
    city_walls: HashMap<&'static str, Texture2D>,
    pollution: Option<Texture2D>,
    craters: Option<Texture2D>,
    optional_improvements: HashMap<&'static str, Texture2D>,
    unit_art: RefCell<HashMap<String, UnitArt>>,
    unit_team_palettes: Vec<UnitTeamPalette>,
    /// The unit icon sheet in each team colour drawn so far.
    team_icon_sheets: RefCell<HashMap<u8, Texture2D>>,
    unit_cursor: UnitCursor,
    /// The team-colour ring under units, as a white mask to tint.
    team_disc: Texture2D,
    bomb_effect: Option<EffectAnimation>,
    trajectories: [Option<EffectAnimation>; 6],
    fireworks: [Option<EffectAnimation>; 2],
    sam_effect: Option<EffectAnimation>,
    sdi_effect: Option<EffectAnimation>,
    disorder_effect: Option<EffectAnimation>,
    eruption_effect: Option<EffectAnimation>,
    volcano_smoke_effect: Option<EffectAnimation>,
    unit_animation_sources: HashMap<String, UnitAnimationSource>,
    unit_sound_sources: HashMap<String, HashMap<String, UnitSoundSource>>,
    animation_pacing: super::unit_animation_pacing::UnitAnimationPacing,
    river_delta: Texture2D,
    river_mountain: Texture2D,
    movement_indicators: Texture2D,
    city_icons: Texture2D,
    air_and_harbor_markers: Texture2D,
    barracks_marker: Texture2D,
    resources: Option<ResourceArt>,
    cities: HashMap<&'static str, Texture2D>,
    territory: TerritoryArt,
    civilization_city_styles: HashMap<String, String>,
}

fn territory_sprite_rect(center: Vec2, zoom: f32) -> Rect {
    let scale = WORLD_ART_SCALE * zoom;
    // Source cells have 8px of headroom above their 128×64 tile diamond.
    Rect::new(
        center.x - 64.0 * scale,
        center.y - 40.0 * scale,
        128.0 * scale,
        72.0 * scale,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TerritoryPixel {
    Transparent,
    Main,
    Secondary,
    Shadow(u8),
    Fixed([u8; 4]),
}

struct TerritorySheet {
    width: u16,
    height: u16,
    pixels: Vec<TerritoryPixel>,
}

impl TerritorySheet {
    fn from_indexed_pcx(pcx: &DecodedPcx, transparent_indices: &[u8]) -> Self {
        let pixels = pcx
            .indices
            .iter()
            .map(|&index| {
                let [red, green, blue] = pcx.palette[usize::from(index)];
                if transparent_indices.contains(&index) {
                    TerritoryPixel::Transparent
                } else if index == 64 {
                    TerritoryPixel::Main
                } else if index == 65 {
                    TerritoryPixel::Secondary
                } else if (240..=253).contains(&index) {
                    TerritoryPixel::Shadow(255u8.saturating_sub(green))
                } else if red > 200 && green < 40 && blue > 200 {
                    TerritoryPixel::Transparent
                } else {
                    TerritoryPixel::Fixed([red, green, blue, 255])
                }
            })
            .collect();
        Self {
            width: pcx.width,
            height: pcx.height,
            pixels,
        }
    }

    fn from_rgba_image(image: &Image) -> Self {
        let pixels = image
            .get_image_data()
            .iter()
            .map(|&pixel| {
                if pixel[3] == 0 {
                    TerritoryPixel::Transparent
                } else if pixel[0..3] == [236, 255, 0] {
                    TerritoryPixel::Main
                } else if pixel[0..3] == [255, 0, 0] {
                    TerritoryPixel::Secondary
                } else if pixel[0] == 255 && pixel[2] == 255 {
                    TerritoryPixel::Shadow(255u8.saturating_sub(pixel[1]))
                } else {
                    TerritoryPixel::Fixed(pixel)
                }
            })
            .collect();
        Self {
            width: image.width,
            height: image.height,
            pixels,
        }
    }

    fn rasterize(&self, main: [u8; 3], secondary: [u8; 3]) -> Image {
        let mut bytes = Vec::with_capacity(self.pixels.len() * 4);
        for &pixel in &self.pixels {
            let rgba = match pixel {
                TerritoryPixel::Transparent => [0, 0, 0, 0],
                TerritoryPixel::Main => [main[0], main[1], main[2], 255],
                TerritoryPixel::Secondary => [secondary[0], secondary[1], secondary[2], 255],
                TerritoryPixel::Shadow(alpha) => [0, 0, 0, alpha],
                TerritoryPixel::Fixed(rgba) => rgba,
            };
            bytes.extend_from_slice(&rgba);
        }
        Image {
            width: self.width,
            height: self.height,
            bytes,
        }
    }
}

type TerritoryColorPair = ([u8; 3], [u8; 3]);

struct TerritoryArt {
    source: TerritorySheet,
    textures: RefCell<HashMap<TerritoryColorPair, Texture2D>>,
    cache_hits: Cell<u64>,
    cache_misses: Cell<u64>,
}

impl TerritoryArt {
    fn new(source: TerritorySheet) -> Self {
        Self {
            source,
            textures: RefCell::default(),
            cache_hits: Cell::new(0),
            cache_misses: Cell::new(0),
        }
    }

    fn draw(&self, center: Vec2, row: usize, hilly: bool, colors: TerritoryColorPair, zoom: f32) {
        let mut textures = self.textures.borrow_mut();
        if let std::collections::hash_map::Entry::Vacant(e) = textures.entry(colors) {
            let image = self.source.rasterize(colors.0, colors.1);
            let texture = nearest_texture(&image);
            e.insert(texture);
            self.cache_misses.set(self.cache_misses.get() + 1);
        } else {
            self.cache_hits.set(self.cache_hits.get() + 1);
        }
        let texture = textures.get(&colors).unwrap();
        let rect = territory_sprite_rect(center, zoom);
        let size = vec2(rect.w, rect.h);
        let position = vec2(rect.x, rect.y);
        draw_texture_ex(
            texture,
            position.x,
            position.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(Rect::new(
                    if hilly { 128.0 } else { 0.0 },
                    row as f32 * 72.0,
                    128.0,
                    72.0,
                )),
                ..Default::default()
            },
        );
    }

    fn cache_stats(&self) -> (u64, u64, usize) {
        (
            self.cache_hits.get(),
            self.cache_misses.get(),
            self.textures.borrow().len(),
        )
    }
}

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

/// The hit clips in the order they take turns, then the two misses.
const TRAJECTORY_CLIPS: [&str; 6] = ["hit", "hit2", "hit3", "hit5", "miss", "water miss"];

fn trajectory_clip(trajectory: crate::sim::Trajectory) -> usize {
    match trajectory {
        crate::sim::Trajectory::Hit(clip) => usize::from(clip % crate::sim::Trajectory::HIT_CLIPS),
        crate::sim::Trajectory::MissLand => 4,
        crate::sim::Trajectory::MissWater => 5,
    }
}

/// Civ III effect animation data.
struct EffectAnimation {
    texture: Texture2D,
    width: f32,
    height: f32,
    original_width: f32,
    original_height: f32,
    offset_left: f32,
    offset_top: f32,
    direction_count: usize,
    frame_count: usize,
    frame_columns: usize,
    frame_rows: usize,
    duration_seconds: f64,
    /// The FLC's own delay between frames, for effects that loop.
    frame_seconds: f64,
}

/// The three 18-pixel cells of Civ III's `city icons.pcx`, made to be
/// stacked on one another.
#[derive(Clone, Copy)]
pub(super) enum CityIcon {
    EspionageShield,
    CapitalStar,
    CapitalDot,
}

impl CityIcon {
    fn source(self) -> Rect {
        Rect::new(1.0 + 19.0 * self as u8 as f32, 1.0, 18.0, 18.0)
    }
}

/// The map markers beside a city, from `airAndHarb.pcx` and `barracks.pcx`.
#[derive(Clone, Copy)]
pub(super) enum CityMarker {
    Harbor,
    Barracks,
    Airport,
}

impl CityMarker {
    /// The marker's middle, in art pixels from the city's tile center, as
    /// measured from Civ III screenshots.
    fn offset(self) -> Vec2 {
        match self {
            Self::Harbor => vec2(-64.0, 28.0),
            Self::Barracks => vec2(64.0, 6.0),
            Self::Airport => vec2(64.0, 26.0),
        }
    }

    /// The marker's cell in its sheet, inside the one-pixel grid.
    fn source(self) -> Rect {
        let left = match self {
            Self::Harbor => 27.0,
            Self::Barracks | Self::Airport => 1.0,
        };
        Rect::new(left, 1.0, 25.0, 17.0)
    }
}

/// Which frame of a looping animation shows `elapsed` seconds into play.
fn looping_frame(elapsed: f64, frame_seconds: f64, frame_count: usize) -> usize {
    (elapsed.max(0.0) / frame_seconds.max(0.001)) as usize % frame_count.max(1)
}

/// Civ III's two fireworks clips: one bursts red, the other blue and white.
const FIREWORKS_CLIPS: [&str; 2] = ["FireworksDefault", "Fireworks"];

/// The two clips to alternate. A mod may bring only one, which then follows
/// itself.
fn taking_turns<T: Copy>(clips: [Option<T>; 2]) -> Option<[T; 2]> {
    let either = clips[0].or(clips[1])?;
    Some(clips.map(|clip| clip.unwrap_or(either)))
}

/// How far below their own place the bursts are drawn, in art pixels, so that
/// they pop just over the buildings.
const FIREWORKS_DROP: f32 = 32.0;

/// Which of two looping clips shows `elapsed` seconds into play, and which of
/// its frames. Each is `(seconds per frame, frames)`; they take turns.
fn alternating_frame(elapsed: f64, clips: [(f64, usize); 2]) -> (usize, usize) {
    let lasts = clips.map(|(seconds, frames)| seconds * frames as f64);
    let into = elapsed.max(0.0) % (lasts[0] + lasts[1]).max(0.001);
    let (clip, into) = if into < lasts[0] {
        (0, into)
    } else {
        (1, into - lasts[0])
    };
    (clip, looping_frame(into, clips[clip].0, clips[clip].1))
}

/// The decoder gives smoke pixels as see-through white, which suits gun
/// smoke. Civ III burns a rioting city with dark smoke.
fn darken_smoke(image: &mut Image) {
    for pixel in image.get_image_data_mut() {
        if pixel[..3] == [255, 255, 255] {
            pixel[..3].copy_from_slice(&[58, 56, 60]);
        }
    }
}

/// Where an effect takes the palette entries that unit art tints.
#[derive(Clone, Copy)]
enum EffectColors<'a> {
    /// From a team palette, or left see-through when there is none.
    Team(Option<&'a [[u8; 3]; 256]>),
    /// From the clip itself.
    Own,
    /// From each frame's palette, for light that changes colour.
    Glow,
}

fn load_optional_effect_animation(
    media: &super::media::MediaResolver,
    relative_path: &str,
    colors: EffectColors,
    adjust: fn(&mut Image),
) -> AssetResult<Option<EffectAnimation>> {
    let Some(found) = media.lookup(relative_path)? else {
        return Ok(None);
    };
    let bytes = fs::read(&found.path)
        .map_err(|error| AssetError::io("read animation", &found.path, error))?;
    let flic =
        super::flc::decode_flic(&bytes).map_err(|error| AssetError::decode(&found.path, error))?;
    let mut image = match colors {
        EffectColors::Team(Some(palette)) => flic.team_color_atlas(palette),
        EffectColors::Team(None) => flic.image_atlases().map(|(base, _)| base),
        EffectColors::Own => flic.team_color_atlas(&flic.palette),
        EffectColors::Glow => flic.glow_atlas(),
    }
    .map_err(|error| AssetError::decode(&found.path, error))?;
    adjust(&mut image);
    let texture = nearest_texture(&image);
    let direction_count = flic.animations.len().max(1);
    let frame_count = flic.animations[0].len().max(1);
    let frame_columns = frame_count.min((4096 / flic.width.max(1)).max(1));
    let frame_rows = frame_count.div_ceil(frame_columns);
    // Civ III's Bombs.INI and Sam.INI both use Normal Speed=175 / Timing=0.5s.
    // Scale raw FLC frame delay into a crisp 0.55..=0.85s visual clip.
    let raw_seconds = (flic.animation_speed as f64 / 1000.0) * frame_count as f64;
    let duration_seconds = (raw_seconds * 0.5).clamp(0.55, 0.85);
    Ok(Some(EffectAnimation {
        texture,
        width: flic.width as f32,
        height: flic.height as f32,
        original_width: flic.original_width.max(flic.width) as f32,
        original_height: flic.original_height.max(flic.height) as f32,
        offset_left: flic.offset_left as f32,
        offset_top: flic.offset_top as f32,
        direction_count,
        frame_count,
        frame_columns,
        frame_rows,
        duration_seconds,
        frame_seconds: flic.animation_speed as f64 / 1000.0,
    }))
}

/// Civ III unit art.
struct UnitArt {
    flic: super::flc::Flic,
    untinted: Option<(Texture2D, Texture2D)>,
    team_textures: HashMap<u8, Texture2D>,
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

/// Civ III unit animation actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)] // Retain the full Civ III action vocabulary for INI animation mappings.
pub(super) enum UnitArtAction {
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

    fn pacing_key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Blank => "blank",
            Self::Walk => "walk",
            Self::Run => "run",
            Self::Attack => "attack",
            Self::Attack2 => "attack2",
            Self::Attack3 => "attack3",
            Self::Defend => "defend",
            Self::Death => "death",
            Self::Dead => "dead",
            Self::Victory => "victory",
            Self::Fidget => "fidget",
            Self::Fortify => "fortify",
            Self::FortifyHold => "fortifyhold",
            Self::TurnLeft => "turnleft",
            Self::TurnRight => "turnright",
            Self::StopAtLastFrame => "stop_at_last_frame",
            Self::Build => "build",
            Self::Road => "road",
            Self::PauseRoad => "pauseroad",
            Self::Mine => "mine",
            Self::PauseMine => "pausemine",
            Self::Irrigate => "irrigate",
            Self::PauseIrrigate => "pauseirrigate",
            Self::Forest => "forest",
            Self::PauseForest => "pauseforest",
            Self::Jungle => "jungle",
            Self::Plant => "plant",
            Self::Fortress => "fortress",
            Self::Capture => "capture",
        }
    }

    fn is_work_action(self) -> bool {
        matches!(
            self,
            Self::Build
                | Self::Road
                | Self::PauseRoad
                | Self::Mine
                | Self::PauseMine
                | Self::Irrigate
                | Self::PauseIrrigate
                | Self::Forest
                | Self::PauseForest
                | Self::Jungle
                | Self::Plant
                | Self::Fortress
        )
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

const CITY_STYLES: [(&str, &str); 5] = [
    ("asian", "rASIAN"),
    ("american", "rAMER"),
    ("european", "rEURO"),
    ("middle_eastern", "rMIDEAST"),
    ("roman", "rROMAN"),
];

fn civilization_city_style<'a>(
    civilization_name: &str,
    mappings: &'a HashMap<String, String>,
) -> Option<&'a str> {
    let slug = civilization_name.to_ascii_lowercase().replace(' ', "-");
    mappings.get(&slug).map(String::as_str)
}

/// Textures for roads, rails and the tile improvements drawn over terrain.
struct ImprovementArt {
    roads: Option<Texture2D>,
    railroads: Option<Texture2D>,
    terrain_buildings: Option<Texture2D>,
    villages: Option<Texture2D>,
    pollution: Option<Texture2D>,
    craters: Option<Texture2D>,
    optional_improvements: HashMap<&'static str, Texture2D>,
}

fn load_improvement_art(theme: &Theme, media: &MediaResolver) -> AssetResult<ImprovementArt> {
    let mut fallback_theme = None;
    let route_texture = |key: &str,
                         file: &str,
                         fallback_theme: &mut Option<Theme>|
     -> AssetResult<Option<Texture2D>> {
        let default = format!("Terrain/{file}.png");
        let image = theme.image(key, &default, (2048, 1024), false)?;
        let image = if image.is_some() {
            image
        } else {
            if fallback_theme.is_none() {
                *fallback_theme = Some(Theme::read_with_media(&locate_default_art(media)?, media)?);
            }
            fallback_theme
                .as_ref()
                .unwrap()
                .image(key, &default, (2048, 1024), false)?
        };
        Ok(image.map(|image| nearest_texture(&image)))
    };
    let roads = route_texture("roads", "roads", &mut fallback_theme)?;
    let railroads = route_texture("railroads", "railroads", &mut fallback_theme)?;
    let improvement_texture = |key: &str,
                               file: &str,
                               size: (u16, u16),
                               fallback_theme: &mut Option<Theme>|
     -> AssetResult<Option<Texture2D>> {
        let default = format!("Terrain/{file}.png");
        let image = theme.image(key, &default, size, false)?;
        let image = if image.is_some() {
            image
        } else {
            if fallback_theme.is_none() {
                *fallback_theme = Some(Theme::read_with_media(&locate_default_art(media)?, media)?);
            }
            fallback_theme
                .as_ref()
                .unwrap()
                .image(key, &default, size, false)?
        };
        Ok(image.map(|mut image| {
            prepare_keyed_overlay(&mut image);
            nearest_texture(&image)
        }))
    };
    let terrain_buildings = improvement_texture(
        "terrain-buildings",
        "TerrainBuildings",
        (384, 256),
        &mut fallback_theme,
    )?;
    let villages = improvement_texture("goody-huts", "goodyhuts", (384, 192), &mut fallback_theme)?;
    let pollution = improvement_texture("pollution", "pollution", (640, 320), &mut fallback_theme)?;
    let craters = improvement_texture("craters", "craters", (640, 320), &mut fallback_theme)?;
    let mut optional_improvements = HashMap::new();
    for (role, file) in OPTIONAL_IMPROVEMENTS {
        if let Some(mut image) = theme.image(
            role,
            &format!("Terrain/{file}.png"),
            (WIDTH as u16, HEIGHT as u16),
            false,
        )? {
            prepare_keyed_overlay(&mut image);
            let texture = nearest_texture(&image);
            optional_improvements.insert(role, texture);
        }
    }
    let airfields = theme_or_default_airfields(theme, &mut fallback_theme, media)?;
    if let Some((sheet, shadows)) = airfields {
        for (column, role) in ["airstrip", "airbase"].into_iter().enumerate() {
            optional_improvements.entry(role).or_insert_with(|| {
                let cell = airfield_cell(&sheet, shadows.as_ref(), column as u16);
                nearest_texture(&cell)
            });
        }
    }
    Ok(ImprovementArt {
        roads,
        railroads,
        terrain_buildings,
        villages,
        pollution,
        craters,
        optional_improvements,
    })
}

/// The movement LEDs, city icon sheets, and resource icons.
struct MarkerArt {
    movement_indicators: Texture2D,
    city_icons: Texture2D,
    air_and_harbor_markers: Texture2D,
    barracks_marker: Texture2D,
    resources: Option<ResourceArt>,
}

fn load_marker_art(theme: &Theme, media: &MediaResolver) -> AssetResult<MarkerArt> {
    let movement_image = theme.image(
        "movement-indicators",
        "interface/MovementLED.PCX",
        (36, 8),
        false,
    )?;
    let movement_image = if let Some(image) = movement_image {
        image
    } else {
        Theme::read_with_media(&locate_default_art(media)?, media)?
            .image(
                "movement-indicators",
                "interface/MovementLED.PCX",
                (36, 8),
                true,
            )?
            .expect("required unit movement indicator texture")
    };
    let movement_indicators = nearest_texture(&movement_image);
    let icons_path = theme
        .media
        .base_policy()
        .resolve("Art/Cities/city icons.pcx")?;
    let icons_bytes =
        fs::read(&icons_path).map_err(|error| AssetError::io("read asset", &icons_path, error))?;
    let icons_image = decode_pcx(&icons_bytes, &DEFAULT_PCX_TRANSPARENT_INDICES)
        .map_err(|error| AssetError::decode(&icons_path, error))?;
    let city_icons = nearest_texture(&icons_image);
    let marker_sheet = |name: &str| {
        let path = theme.media.resolve(name)?;
        let bytes = fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
        let image = decode_pcx(&bytes, &DEFAULT_PCX_TRANSPARENT_INDICES)
            .map_err(|error| AssetError::decode(&path, error))?;
        let texture = nearest_texture(&image);
        Ok::<_, AssetError>(texture)
    };
    let air_and_harbor_markers = marker_sheet("Art/Cities/airAndHarb.pcx")?;
    let barracks_marker = marker_sheet("Art/Cities/barracks.pcx")?;
    let resources = theme.image("resources", "resources.png", (300, 300), false)?;
    let shadows = theme.image(
        "resource-shadows",
        "resources_shadows.png",
        (300, 300),
        false,
    )?;
    let resources = resources.map(|mut image| {
        let present = prepare_resource_sheet(&mut image, shadows.as_ref());
        let texture = nearest_texture(&image);
        ResourceArt { texture, present }
    });
    Ok(MarkerArt {
        movement_indicators,
        city_icons,
        air_and_harbor_markers,
        barracks_marker,
        resources,
    })
}

/// City ruins, walls and the five regional city sheets.
struct CityArt {
    ruins: Option<Texture2D>,
    city_walls: HashMap<&'static str, Texture2D>,
    cities: HashMap<&'static str, Texture2D>,
}

fn load_city_art(theme: &Theme, path: &Path) -> AssetResult<CityArt> {
    // Ruins sit beside the city sheets, three sizes in a row.
    let ruins = theme
        .image("city-ruins", "Cities/destroy.pcx", (501, 95), false)?
        .map(|mut image| {
            prepare_keyed_overlay(&mut image);
            nearest_texture(&image)
        });
    let mut city_walls = HashMap::new();
    for (style, file) in CITY_STYLES {
        let wall = format!("{}WALL", file.trim_start_matches('r'));
        let key = format!("city-wall-{style}");
        let default = format!("Cities/{wall}.pcx");
        if let Some(mut image) = theme.image(&key, &default, (167, 380), false)? {
            prepare_keyed_overlay(&mut image);
            let texture = nearest_texture(&image);
            city_walls.insert(style, texture);
        }
    }
    let mut cities = HashMap::new();
    for (style, file) in CITY_STYLES {
        let key = format!("city-{style}");
        let default = format!("Cities/{file}.png");
        let mut image = theme
            .image(&key, &default, (501, 380), true)?
            .expect("required city image");
        if image.width() < 501 || image.height() < 380 {
            return Err(format!("{}: expected at least 501×380 pixels", path.display()).into());
        }
        // Civ III city sheets use the bright magenta key color for transparency.
        for pixel in image.get_image_data_mut() {
            if pixel[0] > 200 && pixel[1] < 40 && pixel[2] > 200 {
                pixel[3] = 0;
            }
        }
        let texture = nearest_texture(&image);
        cities.insert(style, texture);
    }
    Ok(CityArt {
        ruins,
        city_walls,
        cities,
    })
}

/// Where each unit animation and its sounds are found.
struct UnitAnimationSources {
    animations: HashMap<String, UnitAnimationSource>,
    sounds: HashMap<String, HashMap<String, UnitSoundSource>>,
}

fn load_unit_animation_sources(theme: &Theme) -> AssetResult<UnitAnimationSources> {
    let unit_paths = theme
        .paths
        .iter()
        .filter(|(role, _)| role.starts_with("unit-"))
        .collect::<Vec<_>>();
    let mut resolved_unit_paths = HashMap::<String, UnitAnimationSource>::new();
    let mut unit_sound_sources = HashMap::<String, HashMap<String, UnitSoundSource>>::new();
    for (role, relative_path) in unit_paths.iter().copied().filter(|(_, path)| {
        !Path::new(path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
    }) {
        resolved_unit_paths.insert(
            role.clone(),
            UnitAnimationSource {
                role: role.clone(),
                path: theme.resolve_theme_file(relative_path)?,
                timing_seconds: None,
                normal_speed: None,
                fast_speed: None,
            },
        );
    }
    for (role, relative_path) in unit_paths.iter().copied().filter(|(_, path)| {
        Path::new(path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
    }) {
        let (animations, sounds) = expand_unit_animation_ini(theme, role, relative_path)?;
        if !sounds.is_empty() {
            unit_sound_sources.entry(role.clone()).or_insert(sounds);
        }
        for animation in animations {
            resolved_unit_paths
                .entry(animation.role.clone())
                .or_insert(animation);
        }
    }
    Ok(UnitAnimationSources {
        animations: resolved_unit_paths,
        sounds: unit_sound_sources,
    })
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
    Ok(super::ui::upload(&image))
}

fn load_unit_cursor(theme: &Theme) -> AssetResult<UnitCursor> {
    let cursor_path = theme
        .media
        .base_policy()
        .resolve("Art/Animations/Cursor/Cursor.flc")?;
    let cursor_bytes = fs::read(&cursor_path)
        .map_err(|error| AssetError::io("read animation", &cursor_path, error))?;
    let cursor_flic = super::flc::decode_flic(&cursor_bytes)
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

/// The bomb, SAM, SDI, disorder, volcano, firework and trajectory clips.
struct EffectArt {
    bomb_effect: Option<EffectAnimation>,
    sam_effect: Option<EffectAnimation>,
    sdi_effect: Option<EffectAnimation>,
    disorder_effect: Option<EffectAnimation>,
    eruption_effect: Option<EffectAnimation>,
    volcano_smoke_effect: Option<EffectAnimation>,
    fireworks: [Option<EffectAnimation>; 2],
    trajectories: [Option<EffectAnimation>; 6],
}

fn load_effect_art(
    theme: &Theme,
    unit_team_palettes: &[UnitTeamPalette],
) -> AssetResult<EffectArt> {
    let default_team_palette = unit_team_palettes.first();
    let base_media = theme.media.base_policy();
    let bomb_effect = load_optional_effect_animation(
        &base_media,
        "Art/Animations/Bombs/Bomb.flc",
        EffectColors::Team(default_team_palette),
        |_| {},
    )?;
    let sam_effect = load_optional_effect_animation(
        &base_media,
        "Art/Animations/SAM/SamAttackA.flc",
        EffectColors::Team(default_team_palette),
        |_| {},
    )?;
    let sdi_effect = load_optional_effect_animation(
        &base_media,
        "Art/Animations/SDI/Laser.flc",
        EffectColors::Team(default_team_palette),
        |_| {},
    )?;
    let disorder_effect = load_optional_effect_animation(
        &base_media,
        "Art/Animations/Disorder/CivilDisorder.flc",
        EffectColors::Team(None),
        darken_smoke,
    )?;
    // Both volcano clips come with Conquests.
    let eruption_effect = load_optional_effect_animation(
        &theme.media,
        "Art/Animations/Eruption/eruption.flc",
        EffectColors::Own,
        |_| {},
    )?;
    let volcano_smoke_effect = load_optional_effect_animation(
        &theme.media,
        "Art/Animations/Smolder/Volcano smoke.flc",
        EffectColors::Own,
        |_| {},
    )?;
    let mut fireworks: [Option<EffectAnimation>; 2] = Default::default();
    for (effect, name) in fireworks.iter_mut().zip(FIREWORKS_CLIPS) {
        *effect = load_optional_effect_animation(
            &base_media,
            &format!("Art/Animations/Fireworks/{name}.flc"),
            EffectColors::Glow,
            |_| {},
        )?;
    }
    // The trajectory clips come with Play the World.
    let mut trajectories: [Option<EffectAnimation>; 6] = Default::default();
    for (effect, name) in trajectories.iter_mut().zip(TRAJECTORY_CLIPS) {
        *effect = load_optional_effect_animation(
            &theme.media,
            &format!("Art/Animations/Trajectory/{name}.flc"),
            EffectColors::Own,
            |_| {},
        )?;
    }
    Ok(EffectArt {
        bomb_effect,
        sam_effect,
        sdi_effect,
        disorder_effect,
        eruption_effect,
        volcano_smoke_effect,
        fireworks,
        trajectories,
    })
}

/// An uploaded texture sampled without smoothing, as all pixel art is.
fn nearest_texture(image: &Image) -> Texture2D {
    let texture = Texture2D::from_image(image);
    texture.set_filter(FilterMode::Nearest);
    texture
}

impl ArtTileset {
    pub(super) fn load(path: &Path, media: &MediaResolver) -> AssetResult<Self> {
        let animation_pacing = super::unit_animation_pacing::UnitAnimationPacing::load()?;
        let theme = Theme::read_with_media(path, media)?;
        let unit_team_palettes = load_unit_team_palettes(&theme)?;
        let required = |key: &str, file: &str, size| {
            theme
                .image(key, &format!("Terrain/{file}.png"), size, true)
                .map(Option::unwrap)
        };
        let land = LAND_SHEETS
            .iter()
            .map(|(key, file, _)| required(key, file, (1152, 576)))
            .collect::<Result<Vec<_>, _>>()?;
        let art = GroundArt {
            land,
            water: required("water", "wCSO", (1152, 576))?,
            sea: required("sea", "wSSS", (1152, 576))?,
            ocean: required("ocean", "wOOO", (1152, 576))?,
        };
        let territory_sheet = match theme.territory_sheet(false)? {
            Some(sheet) => sheet,
            None => Theme::read_with_media(&locate_default_art(media)?, media)?
                .territory_sheet(true)?
                .expect("required territory border texture"),
        };
        let territory = TerritoryArt::new(territory_sheet);
        let optional = |key, file, size| -> AssetResult<_> {
            Ok(theme
                .image(key, &format!("Terrain/{file}.png"), size, false)?
                .map(|mut image| {
                    if key == "floodplains" || key.starts_with("volcano") {
                        prepare_keyed_overlay(&mut image);
                    }
                    nearest_texture(&image)
                }))
        };
        let overlays = OVERLAYS
            .iter()
            .map(|(key, file, w, h, _)| optional(key, file, (*w, *h)))
            .collect::<Result<_, _>>()?;
        let bonus_grassland_image = required("bonus-grassland", "tnt", (384, 384))?;
        let bonus_grassland = nearest_texture(&bonus_grassland_image);
        let irrigation = IRRIGATION
            .iter()
            .map(|(key, file)| optional(key, file, (512, 256)))
            .collect::<Result<_, _>>()?;
        let river_texture = |key, file| -> AssetResult<Texture2D> {
            let image = required(key, file, (512, 256))?;
            let texture = nearest_texture(&image);
            Ok(texture)
        };
        let river_delta = river_texture("river-delta", "deltaRivers")?;
        let river_mountain = river_texture("river-mountain", "mtnRivers")?;
        let ImprovementArt {
            roads,
            railroads,
            terrain_buildings,
            villages,
            pollution,
            craters,
            optional_improvements,
        } = load_improvement_art(&theme, media)?;
        let MarkerArt {
            movement_indicators,
            city_icons,
            air_and_harbor_markers,
            barracks_marker,
            resources,
        } = load_marker_art(&theme, media)?;
        let CityArt {
            ruins,
            city_walls,
            cities,
        } = load_city_art(&theme, path)?;
        let UnitAnimationSources {
            animations: unit_animation_sources,
            sounds: unit_sound_sources,
        } = load_unit_animation_sources(&theme)?;
        let unit_cursor = load_unit_cursor(&theme)?;
        let team_disc = load_team_disc(&theme)?;
        let EffectArt {
            bomb_effect,
            sam_effect,
            sdi_effect,
            disorder_effect,
            eruption_effect,
            volcano_smoke_effect,
            fireworks,
            trajectories,
        } = load_effect_art(&theme, &unit_team_palettes)?;
        Ok(Self {
            art,
            atlas: RefCell::default(),
            overlays,
            bonus_grassland,
            irrigation,
            roads,
            railroads,
            terrain_buildings,
            villages,
            ruins,
            city_walls,
            pollution,
            craters,
            optional_improvements,
            unit_art: RefCell::default(),
            unit_team_palettes,
            team_icon_sheets: RefCell::default(),
            unit_cursor,
            team_disc,
            bomb_effect,
            trajectories,
            fireworks,
            sam_effect,
            sdi_effect,
            disorder_effect,
            eruption_effect,
            volcano_smoke_effect,
            unit_animation_sources,
            unit_sound_sources,
            animation_pacing,
            river_delta,
            river_mountain,
            movement_indicators,
            city_icons,
            air_and_harbor_markers,
            barracks_marker,
            resources,
            cities,
            territory,
            civilization_city_styles: theme.civilization_city_styles.clone(),
        })
    }

    fn draw_effect_animation(
        effect: &EffectAnimation,
        facing: u8,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) {
        let direction = if usize::from(facing) < effect.direction_count {
            usize::from(facing)
        } else {
            0
        };
        let frame = ((progress.clamp(0.0, 1.0) * effect.frame_count as f32).floor() as usize)
            .min(effect.frame_count.saturating_sub(1));
        let source = Rect::new(
            (frame % effect.frame_columns) as f32 * effect.width,
            (direction * effect.frame_rows + frame / effect.frame_columns) as f32 * effect.height,
            effect.width,
            effect.height,
        );
        let scale = WORLD_ART_SCALE * zoom;
        let size = vec2(effect.width * scale, effect.height * scale);
        let position = center
            - vec2(
                effect.original_width * scale,
                effect.original_height * scale,
            ) * 0.5
            + vec2(effect.offset_left * scale, effect.offset_top * scale);
        draw_texture_ex(
            &effect.texture,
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

    pub(super) fn draw_volcano_smoke(&self, elapsed: f64, center: Vec2, zoom: f32) {
        if let Some(effect) = self.volcano_smoke_effect.as_ref() {
            Self::draw_looping(effect, elapsed, center, zoom);
        }
    }

    pub(super) fn draw_eruption(&self, progress: f32, center: Vec2, zoom: f32) {
        if let Some(effect) = self.eruption_effect.as_ref() {
            Self::draw_effect_animation(effect, 0, progress, center, zoom);
        }
    }

    pub(super) fn eruption_duration_seconds(&self) -> Option<f64> {
        self.eruption_effect
            .as_ref()
            .map(|effect| effect.frame_seconds * effect.frame_count as f64)
    }

    /// Civ III's smoke and fire over a city in civil disorder.
    pub(super) fn draw_disorder_smoke(&self, elapsed: f64, center: Vec2, zoom: f32) {
        let Some(effect) = self.disorder_effect.as_ref() else {
            return;
        };
        Self::draw_looping(effect, elapsed, center, zoom);
    }

    fn draw_looping(effect: &EffectAnimation, elapsed: f64, center: Vec2, zoom: f32) {
        let frame = looping_frame(elapsed, effect.frame_seconds, effect.frame_count);
        // Aim at the middle of the frame's slot: draw_effect_animation floors.
        let progress = (frame as f32 + 0.5) / effect.frame_count as f32;
        Self::draw_effect_animation(effect, 0, progress, center, zoom);
    }

    /// One of the icons on a city's banner, `size` pixels square.
    pub(super) fn draw_city_icon(&self, icon: CityIcon, position: Vec2, size: f32) {
        draw_texture_ex(
            &self.city_icons,
            position.x.round(),
            position.y.round(),
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(size, size)),
                source: Some(icon.source()),
                ..Default::default()
            },
        );
    }

    /// A marker beside the city whose tile center is `center`. `scale` is the
    /// screen pixels per art pixel.
    pub(super) fn draw_city_marker(&self, marker: CityMarker, center: Vec2, scale: f32) {
        let texture = match marker {
            CityMarker::Barracks => &self.barracks_marker,
            CityMarker::Harbor | CityMarker::Airport => &self.air_and_harbor_markers,
        };
        let source = marker.source();
        let size = source.size() * scale;
        let position = center + marker.offset() * scale - size * 0.5;
        draw_texture_ex(
            texture,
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

    pub(super) fn draw_bomb_effect(
        &self,
        facing: u8,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) -> bool {
        let Some(effect) = self.bomb_effect.as_ref() else {
            return false;
        };
        Self::draw_effect_animation(effect, facing, progress, center, zoom);
        true
    }

    /// Bursts that repeat over a celebrating city, with the clips' own pauses.
    pub(super) fn draw_fireworks(&self, elapsed: f64, center: Vec2, zoom: f32) {
        let Some(effects) = taking_turns(self.fireworks.each_ref().map(Option::as_ref)) else {
            return;
        };
        let (clip, frame) = alternating_frame(
            elapsed,
            effects.map(|effect| (effect.frame_seconds, effect.frame_count)),
        );
        let effect = effects[clip];
        let center = center + vec2(0.0, FIREWORKS_DROP * WORLD_ART_SCALE * zoom);
        // Aim at the middle of the frame's slot: draw_effect_animation floors.
        let progress = (frame as f32 + 0.5) / effect.frame_count as f32;
        Self::draw_effect_animation(effect, 0, progress, center, zoom);
    }

    pub(super) fn draw_trajectory(
        &self,
        trajectory: crate::sim::Trajectory,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) -> bool {
        let Some(effect) = self.trajectories[trajectory_clip(trajectory)].as_ref() else {
            return false;
        };
        Self::draw_effect_animation(effect, 0, progress, center, zoom);
        true
    }

    pub(super) fn trajectory_duration_seconds(
        &self,
        trajectory: crate::sim::Trajectory,
    ) -> Option<f64> {
        self.trajectories[trajectory_clip(trajectory)]
            .as_ref()
            .map(|effect| effect.duration_seconds)
    }

    pub(super) fn draw_sam_effect(
        &self,
        facing: u8,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) -> bool {
        let Some(effect) = self.sam_effect.as_ref() else {
            return false;
        };
        Self::draw_effect_animation(effect, facing, progress, center, zoom);
        true
    }

    pub(super) fn sam_effect_duration_seconds(&self) -> Option<f64> {
        self.sam_effect
            .as_ref()
            .map(|effect| effect.duration_seconds)
    }

    pub(super) fn draw_sdi_effect(
        &self,
        facing: u8,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) -> bool {
        let Some(effect) = self.sdi_effect.as_ref() else {
            return false;
        };
        Self::draw_effect_animation(effect, facing, progress, center, zoom);
        true
    }

    pub(super) fn sdi_effect_duration_seconds(&self) -> Option<f64> {
        self.sdi_effect
            .as_ref()
            .map(|effect| effect.duration_seconds)
    }

    /// Draws the team-colour ring centred on a tile.
    pub(super) fn draw_team_disc(&self, center: Vec2, zoom: f32, color: Color) {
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

    pub(super) fn draw_unit_cursor(&self, center: Vec2, zoom: f32) {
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

    pub(super) fn draw_unit_movement_indicator(
        &self,
        bar_origin: Vec2,
        moves_left: i32,
        full_movement: i32,
        camera_zoom: f32,
    ) {
        let index = if moves_left <= 0 {
            4
        } else if moves_left >= full_movement {
            0
        } else {
            2
        };
        let crop_size = vec2(6.0, 6.0);
        let size = crop_size / camera_zoom;
        let position = bar_origin - vec2(2.0, 6.0) / camera_zoom;
        draw_texture_ex(
            &self.movement_indicators,
            position.x,
            position.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(Rect::new(1.0 + 7.0 * index as f32, 1.0, 6.0, 6.0)),
                ..Default::default()
            },
        );
    }

    pub(super) fn city_texture(&self, style: &str) -> &Texture2D {
        self.cities.get(style).unwrap_or(&self.cities["european"])
    }

    /// The unit icon sheet at `path` in a team's colour.
    pub(super) fn team_icon_sheet(&self, path: &Path, palette_index: u8) -> Option<Texture2D> {
        if let Some(sheet) = self.team_icon_sheets.borrow().get(&palette_index) {
            return Some(sheet.clone());
        }
        let team = self.unit_team_palettes.get(usize::from(palette_index))?;
        let picture = decode_pcx_indexed(&fs::read(path).ok()?).ok()?;
        let texture = super::ui::upload(&team_colored(&picture, team));
        self.team_icon_sheets
            .borrow_mut()
            .insert(palette_index, texture.clone());
        Some(texture)
    }

    pub(super) fn draw_territory_border(
        &self,
        center: Vec2,
        row: usize,
        hilly: bool,
        palette_index: Option<u8>,
        owner: usize,
        zoom: f32,
    ) {
        let colors = palette_index
            .and_then(|index| self.unit_team_palettes.get(usize::from(index)))
            .map(|palette| (palette[64], palette[65]))
            .unwrap_or_else(|| crate::map_palette::border_colors_for_palette(palette_index, owner));
        self.territory.draw(center, row, hilly, colors, zoom);
    }

    pub(super) fn territory_cache_stats(&self) -> (u64, u64, usize) {
        self.territory.cache_stats()
    }

    pub(super) fn fidget_pacing(
        &self,
        kind: UnitKind,
    ) -> super::unit_animation_pacing::FidgetPacing {
        self.animation_pacing.fidget(kind)
    }

    /// The sheet for a city: its walled one if asked and the art has it.
    pub(super) fn city_texture_at(
        &self,
        style: u8,
        civilization_id: Option<&str>,
        walls: bool,
    ) -> &Texture2D {
        if let Some(civilization) = civilization_id.and_then(crate::rules::civilizations::by_id)
            && let Some(style) =
                civilization_city_style(&civilization.name, &self.civilization_city_styles)
        {
            return self.walled_or_open(style, walls);
        }
        let style = ["asian", "american", "european", "middle_eastern", "roman"]
            .get(style as usize)
            .copied()
            .unwrap_or("european");
        self.walled_or_open(style, walls)
    }

    fn walled_or_open(&self, style: &str, walls: bool) -> &Texture2D {
        match self.city_walls.get(style) {
            Some(texture) if walls => texture,
            _ => self.city_texture(style),
        }
    }

    /// Ruins are drawn like a city: native size, scaled by the world zoom.
    pub(super) fn draw_ruins(&self, ruin: u8, center: Vec2, zoom: f32) {
        if let Some(texture) = &self.ruins {
            let size = vec2(167.0, 95.0) * zoom;
            let source = Rect::new(f32::from(ruin.min(2)) * 167.0, 0.0, 167.0, 95.0);
            draw_sprite(texture, center, size, source);
        }
    }

    pub(super) fn draw_village(&self, x: i32, y: i32, center: Vec2, size: Vec2) {
        if let Some(texture) = &self.villages {
            draw_sprite(texture, center, size, village_source(x, y));
        }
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
        let role = super::sprite_metadata::unit_art_role(kind);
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

    pub(super) fn unit_sound_source(
        &self,
        kind: UnitKind,
        dress: UnitDress,
        action: &str,
    ) -> Option<&UnitSoundSource> {
        let role = self.unit_animation_role(kind, dress);
        let base_role = super::sprite_metadata::unit_art_role(kind);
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

    /// Resolve combat timing without loading GPU textures during event setup.
    pub(super) fn combat_clip_seconds(
        &self,
        unit: &RenderedUnitView,
        action: UnitArtAction,
    ) -> f64 {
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
            .and_then(|source| source.timing_seconds)
            .unwrap_or(0.5);
        f64::from(
            (seconds
                * self.animation_pacing.cycle_duration_multiplier(
                    unit.kind,
                    action.pacing_key(),
                    false,
                ))
            .max(0.05),
        )
    }

    fn load_unit_animation(&self, role: &str, palette_index: Option<u8>) -> AssetResult<()> {
        if self.unit_art.borrow().contains_key(role) {
            return Ok(());
        }
        let source = self
            .unit_animation_sources
            .get(role)
            .ok_or_else(|| format!("no Civ III animation is mapped for {role}"))?;
        let bytes = fs::read(&source.path)
            .map_err(|error| AssetError::io("read animation", &source.path, error))?;
        let flic = super::flc::decode_flic(&bytes)
            .map_err(|error| AssetError::decode(&source.path, error))?;
        let mut team_textures = HashMap::new();
        let mut untinted = None;
        if let Some((index, palette)) = palette_index.and_then(|index| {
            self.unit_team_palettes
                .get(usize::from(index))
                .map(|palette| (index, palette))
        }) {
            let image = flic
                .team_color_atlas(palette)
                .map_err(|error| AssetError::decode(&source.path, error))?;
            let texture = nearest_texture(&image);
            team_textures.insert(index, texture);
        } else {
            let (base_image, tint_image) = flic
                .image_atlases()
                .map_err(|error| AssetError::decode(&source.path, error))?;
            let base = Texture2D::from_image(&base_image);
            let tint = Texture2D::from_image(&tint_image);
            base.set_filter(FilterMode::Nearest);
            tint.set_filter(FilterMode::Nearest);
            untinted = Some((base, tint));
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
        self.unit_art.borrow_mut().insert(
            role.to_owned(),
            UnitArt {
                flic,
                untinted,
                team_textures,
                width,
                height,
                frame_count,
                frame_columns,
                direction_count,
                original_width,
                original_height,
                offset_left,
                offset_top,
                timing_seconds: source.timing_seconds,
                normal_speed: source.normal_speed,
                fast_speed: source.fast_speed,
            },
        );
        Ok(())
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
        } else if art.untinted.is_none() {
            let (base_image, tint_image) = art
                .flic
                .image_atlases()
                .map_err(|error| AssetError::decode(&source.path, error))?;
            let base = Texture2D::from_image(&base_image);
            let tint = Texture2D::from_image(&tint_image);
            base.set_filter(FilterMode::Nearest);
            tint.set_filter(FilterMode::Nearest);
            art.untinted = Some((base, tint));
        }
        Ok(())
    }

    /// Draw a compact unit portrait using the same source FLC art as the map.
    #[expect(
        clippy::too_many_arguments,
        reason = "Icon rendering combines unit identity, owner styling, and viewport geometry."
    )]
    pub(super) fn draw_unit_icon(
        &self,
        kind: UnitKind,
        owner: usize,
        team_palette_index: Option<u8>,
        dress: UnitDress,
        center: Vec2,
        bounds: Vec2,
        has_moves: bool,
    ) -> bool {
        let role = self.unit_animation_role(kind, dress);
        if self.load_unit_animation(&role, team_palette_index).is_err() {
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
    pub(super) fn draw_unit(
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
        let selected_role = [
            Some(action_role.as_str()),
            alternate_role.as_deref(),
            Some(role.as_str()),
        ]
        .into_iter()
        .flatten()
        .find(|candidate| self.unit_animation_sources.contains_key(*candidate));
        let Some(selected_role) = selected_role else {
            return false;
        };
        if self
            .load_unit_animation(selected_role, team_palette_index)
            .is_err()
        {
            return false;
        }
        let _ = self.ensure_unit_palette_texture(selected_role, team_palette_index);
        let loaded_unit_art = self.unit_art.borrow();
        let art = loaded_unit_art.get(selected_role).unwrap();
        let frame = if let Some(still) = action.fixed_frame(
            art.frame_count,
            alternate_role.as_deref() == Some(selected_role),
        ) {
            still
        } else {
            let event_duration = playback_duration_seconds.unwrap_or(1.0).max(0.001);
            // Ambient fidgets are scheduled as one finite gesture by the world
            // renderer; don't replay the clip several times during that window.
            let source_cycle_duration = art
                .timing_seconds
                .filter(|seconds| *seconds > 0.0)
                .unwrap_or(event_duration);
            let cycle_duration = if action == UnitArtAction::Fidget {
                event_duration
            } else {
                source_cycle_duration
                    * self.animation_pacing.cycle_duration_multiplier(
                        kind,
                        action.pacing_key(),
                        action.is_work_action(),
                    )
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
        let team_tint = super::player_color(team_palette_index, owner);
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

    pub(super) fn draw_river(&self, game: &Game, x: i32, y: i32, center: Vec2, size: Vec2) {
        use super::rivers::RiverSheet;

        let wrap = game.sim.map_wrap();
        let at = |direction| {
            wrap.eight_way_neighbor(x, y, direction)
                .map(|(nx, ny)| game.sim.render_tile_view(nx, ny))
        };
        let Some(north) = at(1) else { return };
        let Some(east) = at(2) else { return };
        let Some(south) = at(3) else { return };
        let west = game.sim.render_tile_view(x, y);
        if !west.seen {
            return;
        }
        let edges = |tile: &RenderTileView| if tile.seen { tile.river_edges } else { 0 };
        let Some(index) = super::rivers::river_junction_index(
            edges(&north),
            edges(&east),
            edges(&south),
            edges(&west),
        ) else {
            return;
        };
        // A nearby water tile is not enough to make this a river mouth: that
        // promoted every coastal junction to a delta. The mouth is the tile
        // whose own river edge crosses into water; this also keeps the fan
        // anchored to the shoreline tile rather than its offshore neighbor.
        let is_mouth = !west.terrain.is_water()
            && (0..8).any(|direction| {
                west.river_edges & (1 << direction) != 0
                    && wrap
                        .eight_way_neighbor(x, y, direction)
                        .is_some_and(|(nx, ny)| {
                            let neighbor = game.sim.render_tile_view(nx, ny);
                            neighbor.seen && neighbor.terrain.is_water()
                        })
            });
        let texture = match super::rivers::river_sheet_cell(index, is_mouth) {
            RiverSheet::Delta => &self.river_delta,
            RiverSheet::Mountain => &self.river_mountain,
        };
        draw_texture_ex(
            texture,
            center.x,
            center.y - size.y * 0.5,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(super::rivers::river_sprite(index)),
                ..Default::default()
            },
        );
    }

    pub(super) fn draw_road(&self, index: usize, center: Vec2, size: Vec2) -> bool {
        let Some(texture) = &self.roads else {
            return false;
        };
        draw_sprite(texture, center, size, route_source(index));
        true
    }

    pub(super) fn draw_railroad(&self, index: usize, center: Vec2, size: Vec2) -> bool {
        let Some(texture) = &self.railroads else {
            return false;
        };
        draw_sprite(texture, center, size, route_source(index));
        true
    }

    /// Terrain improvement art uses the original TerrainBuildings sheet.
    pub(super) fn draw_terrain_building(
        &self,
        kind: TerrainBuilding,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        let Some(texture) = &self.terrain_buildings else {
            return false;
        };
        draw_sprite(texture, center, size, building_source(kind));
        true
    }

    pub(super) fn has_optional_improvement(&self, role: &str) -> bool {
        self.optional_improvements.contains_key(role)
    }

    /// Optional one-cell Civ III mod art for improvements not present in the
    /// original game or selected theme terrain sheet.
    pub(super) fn draw_optional_improvement(
        &self,
        role: &'static str,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        let Some(texture) = self.optional_improvements.get(role) else {
            return false;
        };
        draw_sprite(
            texture,
            center,
            size,
            Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        );
        true
    }

    /// The referenced pollution/crater sheets use 5x5 128x64 cells. The index
    /// comes from the neighbor mask and stable single-tile variant selection.
    pub(super) fn draw_contamination(
        &self,
        craters: bool,
        index: usize,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        let texture = if craters {
            &self.craters
        } else {
            &self.pollution
        };
        let Some(texture) = texture else { return false };
        draw_sprite(
            texture,
            center,
            size,
            Rect::new(
                ((index % 5) * WIDTH) as f32,
                ((index / 5) * HEIGHT) as f32,
                WIDTH as f32,
                HEIGHT as f32,
            ),
        );
        true
    }

    fn draw_corner(&self, key: Junction, side: usize, center: Vec2, size: Vec2) {
        let mut atlas = self.atlas.borrow_mut();
        let next = atlas.cells.len();
        let index = *atlas.cells.entry(key).or_insert(next);
        let page = index / (PAGE * PAGE);
        let cell = index % (PAGE * PAGE);
        let (left, top) = (cell % PAGE * CELL_W, cell / PAGE * CELL_H);
        if page == atlas.pages.len() {
            let image =
                Image::gen_image_color((PAGE * CELL_W) as u16, (PAGE * CELL_H) as u16, BLANK);
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Linear);
            atlas.pages.push(Mesh {
                vertices: vec![Vertex::new(0., 0., 0., 0., 0., WHITE); 4],
                indices: vec![0, 1, 2, 0, 2, 3],
                texture: Some(texture),
            });
        }
        let mesh = &mut atlas.pages[page];
        if index == next {
            let image = self.art.rasterize_base(key);
            mesh.texture.as_ref().unwrap().update_part(
                &image,
                left as i32,
                top as i32,
                CELL_W as i32,
                CELL_H as i32,
            );
        }
        let (sx, sy) = SIDES[side];
        for (vertex, (mut x, mut y)) in
            mesh.vertices
                .iter_mut()
                .zip([(0.0, 0.0), (0.25, -0.25), (0.0, -0.5), (-0.25, -0.25)])
        {
            for _ in 0..side {
                (x, y) = (-y, x);
            }
            let u = (left as f32 + 1.0 + (0.5 + x - sx as f32 * 0.5) * WIDTH as f32)
                / (PAGE * CELL_W) as f32;
            let v = (top as f32 + 1.0 + (0.5 + y - sy as f32 * 0.5) * HEIGHT as f32)
                / (PAGE * CELL_H) as f32;
            *vertex = Vertex::new(
                center.x + x * size.x,
                center.y + y * size.y,
                0.0,
                u,
                v,
                WHITE,
            );
        }
        draw_mesh(mesh);
    }

    fn junctions(game: &Game, x: i32, y: i32) -> [Junction; 4] {
        let wrap = game.sim.map_wrap();
        let px = 2 * x + y.rem_euclid(2);
        // Use neighboring base art beneath the fog overlay, including for
        // unexplored cells. This preserves terrain transitions at the known
        // frontier without drawing hidden overlays or units.
        let ground = |x: i32, y: i32| {
            wrap.normalize(x.div_euclid(2), y)
                .map_or(Ocean, |(nx, ny)| {
                    render_ground(&game.sim.render_tile_view(nx, ny))
                })
        };
        std::array::from_fn(|side| {
            let (dx, dy) = SIDES[side];
            let (jx, jy) = (px + dx, y + dy);
            let tiles = SIDES.map(|(sx, sy)| ground(jx + sx, jy + sy));
            let variant = if tiles == [Ocean; 4] {
                let x = jx.rem_euclid(2 * wrap.width());
                let y = jy;
                spatial_variant_hash(x, y, 8)
            } else {
                0
            };
            Junction {
                ground: tiles,
                variant,
            }
        })
    }

    pub(super) fn draw_base(&self, game: &Game, x: i32, y: i32, center: Vec2, size: Vec2) {
        for (side, key) in Self::junctions(game, x, y).into_iter().enumerate() {
            self.draw_corner(key, side, center, size);
        }
    }

    pub(super) fn draw_overlay(
        &self,
        terrain: Terrain,
        context: TerrainOverlayContext,
        (x, y): (i32, i32),
        center: Vec2,
        size: Vec2,
    ) -> bool {
        if terrain == Terrain::GrasslandShield {
            // OpenCiv3 uses the first cell of row 3 in Art/Terrain/tnt.pcx.
            // The official sheet has three cells for this marker; vary among
            // them by map position without consuming gameplay RNG.
            let variant = bonus_grassland_variant(x, y);
            draw_sprite(
                &self.bonus_grassland,
                center,
                size,
                Rect::new(
                    variant as f32 * WIDTH as f32,
                    BONUS_GRASSLAND_ROW as f32 * HEIGHT as f32,
                    WIDTH as f32,
                    HEIGHT as f32,
                ),
            );
            return true;
        }
        let Some((mut index, mut row, mut col)) = overlay_cell(terrain, context, x, y) else {
            return true;
        };
        if self.overlays[index].is_none()
            && let Some(fallback) = overlay_fallback(index, row, col)
        {
            (index, row, col) = fallback;
        }
        let Some(texture) = &self.overlays[index] else {
            return false;
        };
        let height = OVERLAYS[index].4 as f32;
        let col = col as f32;
        let dest = vec2(size.x, size.y * height / HEIGHT as f32);
        draw_sprite(
            texture,
            center + vec2(0.0, (size.y - dest.y) * 0.5),
            dest,
            Rect::new(
                col * WIDTH as f32,
                row as f32 * height,
                WIDTH as f32,
                height,
            ),
        );
        true
    }

    pub(super) fn draw_irrigation(
        &self,
        terrain: TerrainBase,
        center: Vec2,
        size: Vec2,
        index: usize,
    ) -> bool {
        let terrain_index = match terrain {
            TerrainBase::Plains => 1,
            TerrainBase::Desert => 2,
            TerrainBase::Tundra => 3,
            _ => 0,
        };
        let Some(texture) = &self.irrigation[terrain_index] else {
            return false;
        };
        draw_sprite(texture, center, size, irrigation_source(index));
        true
    }

    pub(super) fn draw_resource(&self, resource: Resource, center: Vec2, size: Vec2) -> bool {
        let Some(art) = &self.resources else {
            return false;
        };
        let (row, col) = resource_cell(resource);
        if !art.present[row][col] {
            return false;
        }
        let width = size.x * 0.44;
        draw_sprite(
            &art.texture,
            center - vec2(0.0, size.y * 0.05),
            vec2(width, width),
            Rect::new((col * 50 + 1) as f32, (row * 50 + 1) as f32, 49.0, 49.0),
        );
        true
    }
}

/// The sheet and its shadows, from the theme or else the original art.
fn theme_or_default_airfields(
    theme: &Theme,
    fallback: &mut Option<Theme>,
    media: &MediaResolver,
) -> AssetResult<Option<(Image, Option<Image>)>> {
    const SIZE: (u16, u16) = (2 * WIDTH as u16, HEIGHT as u16);
    const SHEET: &str = "Terrain/x_airfields and detect.pcx";
    const SHADOWS: &str = "Terrain/X_AIRfields and detect_shadow.pcx";
    let mut source = theme;
    if theme.image("airfields", SHEET, SIZE, false)?.is_none() {
        if fallback.is_none() {
            *fallback = Some(Theme::read_with_media(&locate_default_art(media)?, media)?);
        }
        source = fallback.as_ref().expect("fallback theme was just read");
    }
    let Some(mut sheet) = source.image("airfields", SHEET, SIZE, false)? else {
        return Ok(None);
    };
    prepare_keyed_overlay(&mut sheet);
    let shadows = source.image("airfield-shadows", SHADOWS, SIZE, false)?;
    Ok(Some((sheet, shadows)))
}

fn prepare_keyed_overlay(image: &mut Image) {
    for pixel in image.get_image_data_mut() {
        let magenta = pixel[0] > 200 && pixel[1] < 40 && pixel[2] > 200;
        let green = pixel[0] < 40 && pixel[1] > 200 && pixel[2] < 40;
        if magenta || green {
            pixel[3] = 0;
        }
    }
}

struct ResourceArt {
    texture: Texture2D,
    present: [[bool; 6]; 6],
}

fn resource_cell(resource: Resource) -> (usize, usize) {
    use Resource::*;
    match resource {
        Horses => (0, 0),
        Iron => (0, 1),
        Saltpeter => (0, 2),
        Coal => (0, 3),
        Oil => (0, 4),
        Rubber => (0, 5),
        Aluminum => (1, 0),
        Uranium => (1, 1),
        Wine => (1, 2),
        Furs => (1, 3),
        Dyes => (1, 4),
        Incense => (1, 5),
        Spice => (2, 0),
        Ivory => (2, 1),
        Silk => (2, 2),
        Gems => (2, 3),
        Whales => (2, 4),
        Game => (2, 5),
        Fish => (3, 0),
        Cattle => (3, 1),
        Wheat => (3, 2),
        Gold => (3, 3),
        TropicalFruit => (3, 4),
        Oasis => (3, 5),
        Sugar => (4, 0),
        Tobacco => (4, 1),
    }
}

fn prepare_resource_sheet(image: &mut Image, shadows: Option<&Image>) -> [[bool; 6]; 6] {
    let mut present = [[false; 6]; 6];
    let width = image.width();
    let pixels = image.get_image_data_mut();
    for y in 0..300 {
        for x in 0..300 {
            let pixel = &mut pixels[y * width + x];
            if x % 50 == 0 || y % 50 == 0 {
                // The original atlas grid is opaque. Clear its pixels before
                // upload so exact UV endpoints cannot sample a magenta line.
                *pixel = [0; 4];
            } else if pixel[3] != 0 {
                present[y / 50][x / 50] = true;
            } else if let Some(shadows) = shadows {
                let shadow = shadows.get_image_data()[y * shadows.width() + x];
                *pixel = shadow_pixel(shadow);
            }
        }
    }
    present
}

fn draw_sprite(texture: &Texture2D, center: Vec2, size: Vec2, source: Rect) {
    draw_texture_ex(
        texture,
        center.x - size.x * 0.5,
        center.y - size.y * 0.5,
        WHITE,
        DrawTextureParams {
            dest_size: Some(size),
            source: Some(source),
            ..Default::default()
        },
    );
}

#[cfg(test)]
mod tests {
    use super::super::{BLACK, BLUE, DARKBLUE, GREEN};
    #[test]
    fn villages_vary_across_the_eight_pictures_of_their_sheet() {
        let cells: std::collections::HashSet<(i32, i32)> = (0..20)
            .flat_map(|x| (0..20).map(move |y| super::village_source(x, y)))
            .map(|cell| (cell.x as i32 / 128, cell.y as i32 / 64))
            .collect();
        assert_eq!(cells.len(), 8);
        assert!(
            cells
                .iter()
                .all(|&(x, y)| x < 3 && y < 3 && (x, y) != (2, 2))
        );
        assert_eq!(super::village_source(3, 4), super::village_source(3, 4));
    }

    #[test]
    fn only_a_walled_town_shows_its_walls() {
        let town = super::city_picture(6, 2, true);
        assert!(town.walls);
        assert_eq!(town.source, Rect::new(0.0, 190.0, 167.0, 95.0));
        assert!(!super::city_picture(6, 2, false).walls);
        let city = super::city_picture(7, 2, true);
        assert!(!city.walls);
        assert_eq!(city.source, Rect::new(167.0, 190.0, 167.0, 95.0));
        assert_eq!(super::city_picture(13, 9, false).source.x, 334.0);
        assert_eq!(super::city_picture(13, 9, false).source.y, 285.0);
    }

    #[test]
    fn farmland_without_its_own_art_shows_irrigation() {
        use super::FieldArt;
        let none = |_: &str| false;
        assert_eq!(
            super::field_art(true, false, none),
            Some(FieldArt::Irrigation)
        );
        assert_eq!(
            super::field_art(false, true, none),
            Some(FieldArt::Irrigation)
        );
        assert_eq!(
            super::field_art(true, true, |role| role == "farmland"),
            Some(FieldArt::Themed("farmland"))
        );
        assert_eq!(super::field_art(false, false, none), None);
    }

    #[test]
    fn oil_works_without_their_own_art_show_the_mine() {
        use super::DigArt;
        let none = |_: &str| false;
        assert_eq!(super::dig_art(false, true, false, none), Some(DigArt::Mine));
        assert_eq!(super::dig_art(true, false, false, none), Some(DigArt::Mine));
        assert_eq!(super::dig_art(false, false, true, none), Some(DigArt::Mine));
        assert_eq!(
            super::dig_art(true, false, false, |_| true),
            Some(DigArt::Themed("oil-platform"))
        );
        assert_eq!(
            super::dig_art(false, true, true, |_| true),
            Some(DigArt::Themed("oil-well"))
        );
        assert_eq!(super::dig_art(false, false, false, none), None);
    }

    #[test]
    fn an_airfield_cell_is_cut_from_the_sheet_over_its_shadow() {
        let mut sheet = Image::gen_image_color(256, 64, Color::from_rgba(0, 0, 0, 0));
        sheet.get_image_data_mut()[128] = [9, 8, 7, 255];
        let mut shadows = Image::gen_image_color(256, 64, Color::from_rgba(0, 0, 0, 0));
        shadows.get_image_data_mut()[128] = [0, 255, 0, 255];
        shadows.get_image_data_mut()[129] = [55, 255, 0, 255];
        let cell = super::airfield_cell(&sheet, Some(&shadows), 1);
        assert_eq!((cell.width(), cell.height()), (128, 64));
        assert_eq!(cell.get_image_data()[0], [9, 8, 7, 255]);
        assert_eq!(cell.get_image_data()[1], [0, 0, 0, 200]);
        assert_eq!(cell.get_image_data()[2][3], 0);
    }

    #[test]
    fn disorder_smoke_turns_dark_and_keeps_its_shape_and_fire() {
        let mut image = Image::gen_image_color(2, 1, Color::from_rgba(255, 255, 255, 128));
        image.get_image_data_mut()[1] = [240, 181, 58, 255];
        super::darken_smoke(&mut image);
        assert_eq!(image.get_image_data()[0], [58, 56, 60, 128]);
        assert_eq!(image.get_image_data()[1], [240, 181, 58, 255]);
    }

    #[test]
    fn a_looping_effect_steps_through_its_frames_and_starts_over() {
        assert_eq!(super::looping_frame(0.0, 0.1, 20), 0);
        assert_eq!(super::looping_frame(0.25, 0.1, 20), 2);
        assert_eq!(super::looping_frame(2.05, 0.1, 20), 0);
        assert_eq!(super::looping_frame(1.0, 0.0, 0), 0);
    }

    #[test]
    fn a_lone_fireworks_clip_plays_by_itself() {
        use super::taking_turns;
        assert_eq!(taking_turns([Some(1), Some(2)]), Some([1, 2]));
        assert_eq!(taking_turns([None, Some(2)]), Some([2, 2]));
        assert_eq!(taking_turns([Some(1), None]), Some([1, 1]));
        assert_eq!(taking_turns::<u8>([None, None]), None);
    }

    #[test]
    fn two_clips_take_turns_each_at_its_own_pace() {
        let clips = [(0.1, 10), (0.2, 5)];
        assert_eq!(super::alternating_frame(0.05, clips), (0, 0));
        assert_eq!(super::alternating_frame(0.95, clips), (0, 9));
        assert_eq!(super::alternating_frame(1.05, clips), (1, 0));
        assert_eq!(super::alternating_frame(1.95, clips), (1, 4));
        assert_eq!(super::alternating_frame(2.05, clips), (0, 0));
    }

    #[test]
    fn tundra_transition_uses_only_the_biomes_that_are_present() {
        // Green is a sentinel for the old grass proxy. Only native pure-biome
        // cells are white/red/blue, so any proxy halo fails these assertions.
        let land = LAND_SHEETS
            .iter()
            .map(|(_, _, codes)| {
                let mut image = Image::gen_image_color(1152, 576, GREEN);
                for (code, ground) in codes.iter().enumerate() {
                    let color = match ground {
                        Tundra => WHITE,
                        Desert => Color::from_rgba(255, 0, 0, 255),
                        Plains => Color::from_rgba(0, 0, 255, 255),
                        _ => continue,
                    };
                    for y in code * 4 * HEIGHT..(code * 4 + 1) * HEIGHT {
                        for x in code * 4 * WIDTH..(code * 4 + 1) * WIDTH {
                            image.set_pixel(x as u32, y as u32, color);
                        }
                    }
                }
                image
            })
            .collect::<Vec<_>>();
        let art = GroundArt {
            land,
            water: Image::gen_image_color(1152, 576, GREEN),
            sea: Image::gen_image_color(1152, 576, GREEN),
            ocean: Image::gen_image_color(1152, 576, GREEN),
        };
        for neighbor in [Desert, Plains] {
            for rotation in 0..4 {
                let mut ground = [Tundra, neighbor, neighbor, Tundra];
                ground.rotate_left(rotation);
                let image = art.rasterize_base(Junction { ground, variant: 0 });
                let channel = if neighbor == Desert { 0 } else { 2 };
                for pixel in image.get_image_data() {
                    assert_eq!(pixel[channel], 255, "grass proxy at {ground:?}");
                    assert_eq!(pixel[3], 255);
                }
                let channel_values: std::collections::HashSet<_> =
                    image.get_image_data().iter().map(|p| p[1]).collect();
                assert!(channel_values.len() > 32, "transition must fade, not cut");
            }
        }
    }

    #[test]
    fn shared_edge_art_does_not_depend_on_remote_junction_corners() {
        let sheet = |color| Image::gen_image_color(1152, 576, color);
        let art = GroundArt {
            land: (0..6)
                .map(|i| sheet(Color::from_rgba(30 + i * 20, 90, 40, 255)))
                .collect(),
            water: sheet(BLUE),
            sea: sheet(DARKBLUE),
            ocean: sheet(BLACK),
        };
        for (edge, (x, y)) in [(94, 16), (94, 47), (33, 47), (33, 16)]
            .into_iter()
            .enumerate()
        {
            let mut a = [Grass, Coast, Desert, Tundra];
            let mut b = [Grass, Coast, Plains, Ocean];
            a.rotate_right(edge);
            b.rotate_right(edge);
            let a = art.rasterize_base(Junction {
                ground: a,
                variant: 0,
            });
            let b = art.rasterize_base(Junction {
                ground: b,
                variant: 0,
            });
            let index = (y + 1) * CELL_W + x + 1;
            assert_eq!(
                a.get_image_data()[index],
                b.get_image_data()[index],
                "edge {edge}"
            );
        }
    }

    #[test]
    fn legacy_ice_uses_land_transitions_in_every_neighbor_context() {
        // Distinct atlas colors expose the old switch from water to land
        // when a third terrain entered an Ice/Sea junction.
        let sheet = |color| Image::gen_image_color(1152, 576, color);
        let art = GroundArt {
            land: (0..6)
                .map(|i| sheet(Color::from_rgba(30 + i * 20, 90, 40, 255)))
                .collect(),
            water: sheet(BLUE),
            sea: sheet(DARKBLUE),
            ocean: sheet(BLACK),
        };
        for neighbor in [Grass, Plains, Desert, Tundra, Coast, Sea, Ocean, Ice] {
            for position in 0..4 {
                let mut ground = [Ice, Sea, neighbor, neighbor];
                ground.rotate_left(position);
                let ice = art.rasterize_base(Junction { ground, variant: 0 });
                let tundra = art.rasterize_base(Junction {
                    ground: ground.map(|g| if g == Ice { Tundra } else { g }),
                    variant: 0,
                });
                assert_eq!(ice.bytes, tundra.bytes, "{ground:?}");
            }
        }
        let land = art.rasterize_base(Junction {
            ground: [Ice; 4],
            variant: 0,
        });
        assert_ne!(
            land.bytes,
            art.rasterize_base(Junction {
                ground: [Ocean; 4],
                variant: 0
            })
            .bytes
        );
    }

    #[test]
    fn biome_overlay_selection_keeps_native_cells_and_safe_fallbacks() {
        use super::*;
        for base in [
            TerrainBase::Grassland,
            TerrainBase::Plains,
            TerrainBase::Tundra,
            TerrainBase::Ice,
        ] {
            for x in -16..16 {
                let context = TerrainOverlayContext {
                    base_terrain: base,
                    hilly_neighbors: x as u8,
                    dominant_vegetation: Some(Terrain::Forest),
                };
                for terrain in [
                    Terrain::Forest,
                    Terrain::Jungle,
                    Terrain::Mountains,
                    Terrain::Volcano,
                ] {
                    let (sheet, row, col) = overlay_cell(terrain, context, x, 7).unwrap();
                    let (_, _, width, height, cell_height) = OVERLAYS[sheet];
                    assert!((col + 1) * WIDTH <= width as usize);
                    assert!((row + 1) * cell_height <= height as usize);
                    if terrain == Terrain::Jungle {
                        assert_eq!((sheet, row), (0, 2));
                    }
                    if terrain == Terrain::Forest && base == TerrainBase::Plains {
                        assert_eq!((sheet, row), (13, 6));
                    }
                    if terrain == Terrain::Forest && base == TerrainBase::Tundra {
                        assert_eq!(sheet, 14);
                        assert!((8..=9).contains(&row));
                    }
                    if matches!(base, TerrainBase::Tundra | TerrainBase::Ice)
                        && terrain == Terrain::Mountains
                    {
                        assert_eq!(sheet, 8);
                    }
                    if matches!(base, TerrainBase::Tundra | TerrainBase::Ice)
                        && terrain == Terrain::Volcano
                    {
                        assert_eq!(sheet, 15);
                    }
                    if let Some((fallback, r, c)) = overlay_fallback(sheet, row, col) {
                        let (_, _, w, h, cell) = OVERLAYS[fallback];
                        assert!((c + 1) * WIDTH <= w as usize && (r + 1) * cell <= h as usize);
                    }
                }
            }
        }
        assert_eq!(overlay_fallback(14, 9, 5), Some((0, 6, 0)));
        assert_eq!(overlay_fallback(15, 3, 3), Some((5, 3, 3)));
    }

    #[test]
    fn biome_manifest_roles_are_optional_and_preserve_legacy_vegetation() {
        use super::*;
        let directory =
            std::env::temp_dir().join(format!("civ3-biome-theme-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(&manifest, "vegetation = Terrain/legacy.png\nvegetation-plains = Terrain/plains.pcx\nvegetation-tundra = Terrain/pines.pcx\nvolcano-snow = Terrain/snow.pcx\n").unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(theme.paths["vegetation"], "Terrain/legacy.png");
        assert_eq!(theme.paths["vegetation-tundra"], "Terrain/pines.pcx");
        fs::remove_file(&manifest).unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert!(
            theme
                .image("vegetation-tundra", "missing.pcx", (768, 880), false)
                .unwrap()
                .is_none()
        );
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn fortified_units_hold_a_pose_for_each_available_clip() {
        use super::UnitArtAction::{Fortify, FortifyHold};

        assert_eq!(Fortify.fixed_frame(8, false), None);
        assert_eq!(FortifyHold.fixed_frame(8, true), Some(7));
        assert_eq!(FortifyHold.fixed_frame(1, true), Some(0));
        assert_eq!(FortifyHold.fixed_frame(8, false), Some(0));
    }

    #[test]
    fn campaign_ini_selection_uses_catalog_names_with_mixed_case_directories() {
        let install =
            std::env::temp_dir().join(format!("civcraft-unit-media-{}", std::process::id()));
        for unit in &crate::rules::native::units().units {
            for (folder, label) in unit.art_folder.split('|').zip(unit.art_root.split('|')) {
                let edition = match label {
                    "base" => "art/units",
                    "ptw" => "civ3ptw/art/units",
                    "conquests" => "conquests/art/units",
                    _ => unreachable!(),
                };
                let directory = install.join(edition).join(folder.to_ascii_lowercase());
                std::fs::create_dir_all(&directory).unwrap();
                std::fs::write(directory.join("unrelated.ini"), "wrong").unwrap();
                std::fs::write(
                    directory.join(format!("{}.ini", folder.to_ascii_lowercase())),
                    "selected",
                )
                .unwrap();
            }
        }
        for folder in ["enslaved worker", "scileader"] {
            let directory = install.join("conquests/art/units").join(folder);
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(directory.join(format!("{folder}.ini")), "selected").unwrap();
        }
        let mut paths = std::collections::HashMap::new();
        super::load_campaign_unit_ini_paths(&install, &mut paths).unwrap();
        // One per identity, plus three later eras for each of four with era art.
        // And the two special looks.
        assert_eq!(paths.len(), 106);
        assert!(paths.contains_key("unit-enslaved-worker"));
        assert!(paths.contains_key("unit-scientific-leader"));
        for ini in paths.values() {
            assert_eq!(std::fs::read_to_string(ini).unwrap(), "selected");
        }
        std::fs::remove_dir_all(install).unwrap();
    }

    #[test]
    fn arbitrary_install_name_falls_back_and_resolves_image_directories() {
        let install =
            std::env::temp_dir().join(format!("civcraft-complete-{}", std::process::id()));
        let root = install.join("Conquests/Art");
        std::fs::create_dir_all(&root).unwrap();
        let base = install.join("Art/tErRaIn");
        std::fs::create_dir_all(&base).unwrap();
        image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255]))
            .save(base.join("MiXeD.png"))
            .unwrap();
        let theme = super::Theme::read(&root).unwrap();
        let loaded = theme
            .image("fixture", "Terrain/mixed.png", (1, 1), true)
            .unwrap()
            .unwrap();
        assert_eq!(loaded.get_image_data(), &[[1, 2, 3, 255]]);
        std::fs::remove_dir_all(install).unwrap();
    }

    use super::*;

    #[test]
    fn irrigation_mask_selects_the_expected_cell_in_the_four_by_four_sheet() {
        assert_eq!(irrigation_source(0), Rect::new(0.0, 0.0, 128.0, 64.0));
        assert_eq!(irrigation_source(3), Rect::new(384.0, 0.0, 128.0, 64.0));
        assert_eq!(irrigation_source(4), Rect::new(0.0, 64.0, 128.0, 64.0));
        assert_eq!(irrigation_source(15), Rect::new(384.0, 192.0, 128.0, 64.0));
    }

    #[test]
    fn decodes_indexed_pcx_palette_and_scanline_padding() {
        let mut bytes = vec![0u8; 128];
        bytes[0] = 0x0a;
        bytes[2] = 1;
        bytes[3] = 8;
        bytes[8..10].copy_from_slice(&2u16.to_le_bytes()); // xmax: three pixels
        bytes[10..12].copy_from_slice(&0u16.to_le_bytes());
        bytes[65] = 1;
        bytes[66..68].copy_from_slice(&4u16.to_le_bytes()); // one padded scanline
        bytes.extend_from_slice(&[1, 2, 0xc1, 3, 4]);
        bytes.push(0x0c);
        let mut palette = vec![0u8; 768];
        palette[3..6].copy_from_slice(&[10, 20, 30]);
        palette[6..9].copy_from_slice(&[40, 50, 60]);
        palette[9..12].copy_from_slice(&[255, 0, 255]);
        bytes.extend_from_slice(&palette);

        let image = decode_pcx(&bytes, &DEFAULT_PCX_TRANSPARENT_INDICES).unwrap();
        assert_eq!((image.width, image.height), (3, 1));
        assert_eq!(
            image.get_image_data(),
            &[[10, 20, 30, 255], [40, 50, 60, 255], [255, 0, 255, 0]]
        );
    }

    #[test]
    fn pcx_transparency_can_use_palette_indices_with_nonmagenta_colors() {
        let mut bytes = vec![0u8; 128];
        bytes[0] = 0x0a;
        bytes[2] = 1;
        bytes[3] = 8;
        bytes[8..10].copy_from_slice(&0u16.to_le_bytes());
        bytes[10..12].copy_from_slice(&0u16.to_le_bytes());
        bytes[65] = 1;
        bytes[66..68].copy_from_slice(&1u16.to_le_bytes());
        bytes.push(1);
        bytes.push(0x0c);
        let mut palette = vec![0u8; 768];
        palette[3..6].copy_from_slice(&[0, 255, 0]);
        bytes.extend_from_slice(&palette);

        let image = decode_pcx(&bytes, &[1]).unwrap();
        assert_eq!(image.get_image_data(), &[[0, 255, 0, 0]]);
    }

    #[test]
    fn rejects_non_indexed_pcx() {
        let mut bytes = vec![0u8; 897];
        bytes[0] = 0x0a;
        assert!(
            decode_pcx(&bytes, &DEFAULT_PCX_TRANSPARENT_INDICES)
                .unwrap_err()
                .to_string()
                .contains("8-bit, single-plane")
        );
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn theme_manifest_accepts_original_native_river_sheet_roles() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-river-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(
            &manifest,
            "river-delta = Terrain/deltaRivers.pcx\nriver-mountain = Terrain/mtnRivers.pcx\ntransparent-river-delta = 254,255\ntransparent-river-mountain = 254,255\n",
        )
        .unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(
            theme.paths.get("river-delta").map(String::as_str),
            Some("Terrain/deltaRivers.pcx")
        );
        assert_eq!(
            theme.paths.get("river-mountain").map(String::as_str),
            Some("Terrain/mtnRivers.pcx")
        );
        assert_eq!(theme.transparent_indices["river-delta"], [254, 255]);
        assert_eq!(theme.transparent_indices["river-mountain"], [254, 255]);
        fs::remove_file(manifest).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn theme_manifest_maps_civilizations_to_native_city_styles() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-city-style-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(
            &manifest,
            "civilization-style.romans = roman\ncivilization-style.greeks = european\ncivilization-style.egyptians = middle_eastern\n",
        )
        .unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(theme.civilization_city_styles["romans"], "roman");
        assert_eq!(theme.civilization_city_styles["greeks"], "european");
        assert_eq!(
            theme.civilization_city_styles["egyptians"],
            "middle_eastern"
        );
        assert_eq!(
            civilization_city_style("Romans", &theme.civilization_city_styles),
            Some("roman")
        );
        assert_eq!(
            civilization_city_style("Greeks", &theme.civilization_city_styles),
            Some("european")
        );

        fs::write(&manifest, "civilization-style.romans = nonexistent\n").unwrap();
        assert!(
            Theme::read(&directory)
                .err()
                .unwrap()
                .to_string()
                .contains("civilization-style")
        );
        fs::remove_file(manifest).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn theme_manifest_accepts_pc_or_png_road_sheet_roles() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-road-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(
            &manifest,
            "roads = Terrain/roads.pcx\nrailroads = Terrain/railroads.png\n",
        )
        .unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(theme.paths["roads"], "Terrain/roads.pcx");
        assert_eq!(theme.paths["railroads"], "Terrain/railroads.png");
        fs::remove_file(manifest).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn theme_manifest_accepts_native_improvement_sheet_roles() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-improvement-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(
            &manifest,
            "terrain-buildings = Terrain/TerrainBuildings.pcx\npollution = Terrain/pollution.pcx\ncraters = Terrain/craters.png\nfarmland = Terrain/farmland.pcx\noil-well = Terrain/oil-well.pcx\noil-platform = Terrain/oil-platform.png\nairstrip = Terrain/airstrip.pcx\nairbase = Terrain/airbase.png\nunit-warrior = Units/Warrior/Default.flc\nunit-warrior-run = Units/Warrior/Run.flc\nunit-warrior-attack = Units/Warrior/Attack.flc\nunit-stealth-fighter = Units/Stealth Fighter/Default.flc\n",
        )
        .unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(
            theme.paths["terrain-buildings"],
            "Terrain/TerrainBuildings.pcx"
        );
        assert_eq!(theme.paths["pollution"], "Terrain/pollution.pcx");
        assert_eq!(theme.paths["craters"], "Terrain/craters.png");
        for (role, _) in OPTIONAL_IMPROVEMENTS {
            assert!(theme.paths.contains_key(role));
        }
        assert_eq!(theme.paths["unit-warrior"], "Units/Warrior/Default.flc");
        assert_eq!(theme.paths["unit-warrior-run"], "Units/Warrior/Run.flc");
        assert_eq!(
            theme.paths["unit-warrior-attack"],
            "Units/Warrior/Attack.flc"
        );
        assert_eq!(
            theme.paths["unit-stealth-fighter"],
            "Units/Stealth Fighter/Default.flc"
        );
        fs::remove_file(manifest).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_unit_ini_expands_all_states_timings_and_shared_windows_paths() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-unit-ini-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let unit_directory = directory.join("civ3PTW/Art/Units/Berserk");
        let shared_directory = directory.join("Art/Units/Longbowman");
        fs::create_dir_all(&unit_directory).unwrap();
        fs::create_dir_all(&shared_directory).unwrap();
        let ini = unit_directory.join("Berserk.INI");
        fs::write(
            &ini,
            "[Speed]\nFast Speed=225\n[Animations]\nDEFAULT=Default.flc\nRUN=Run.flc\nATTACK1=AttackA.flc\nATTACK2=..\\..\\..\\..\\Art\\Units\\Longbowman\\AttackB.FLC\nDEATH=Death.flc\nFIDGET=Fidget.flc\nCAPTURE=Capture.flc\n[Timing]\nDEFAULT=0.5\nRUN=0.25\nATTACK1=0.4\nATTACK2=0.75\nDEATH=0.8\nFIDGET=1.25\nCAPTURE=0.5\n[Sound Effects]\nATTACK1=Attack.wav\nRUN=Run.amb\nBLANK=\n",
        )
        .unwrap();
        for filename in [
            "Default.flc",
            "Run.flc",
            "AttackA.flc",
            "Death.flc",
            "Fidget.flc",
            "Capture.flc",
        ] {
            fs::write(unit_directory.join(filename), b"stub").unwrap();
        }
        fs::write(unit_directory.join("Attack.wav"), b"wav").unwrap();
        fs::write(unit_directory.join("Run.amb"), b"amb").unwrap();
        let shared_attack = shared_directory.join("AttackB.flc");
        fs::write(&shared_attack, b"stub").unwrap();
        let theme = Theme::read(&directory.join("civ3PTW/Art")).unwrap();
        let (animations, sounds) =
            expand_unit_animation_ini(&theme, "unit-berserk", "Units/Berserk/Berserk.INI").unwrap();
        let by_role = animations
            .iter()
            .map(|animation| (animation.role.as_str(), animation))
            .collect::<HashMap<_, _>>();
        assert_eq!(by_role["unit-berserk"].timing_seconds, Some(0.5));
        assert_eq!(by_role["unit-berserk-run"].timing_seconds, Some(0.25));
        assert_eq!(by_role["unit-berserk-attack"].timing_seconds, Some(0.4));
        assert_eq!(by_role["unit-berserk-attack-2"].timing_seconds, Some(0.75));
        assert_eq!(by_role["unit-berserk-death"].timing_seconds, Some(0.8));
        assert_eq!(by_role["unit-berserk-fidget"].timing_seconds, Some(1.25));
        assert_eq!(by_role["unit-berserk-capture"].timing_seconds, Some(0.5));
        assert!(
            by_role["unit-berserk-attack-2"]
                .path
                // The resolver returns canonical paths; macOS temp directories
                // may be reached through symlinks such as /var -> /private/var.
                .starts_with(shared_directory.canonicalize().unwrap())
        );
        assert!(by_role["unit-berserk-attack-2"].path.is_file());
        assert!(sounds["ATTACK1"].path.ends_with("Attack.wav"));
        assert!(sounds["RUN"].path.ends_with("Run.amb"));
        fs::remove_file(ini).unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn resources_keep_art_and_shadows_without_sampling_the_grid() {
        let mut image = Image::gen_image_color(300, 300, BLANK);
        let shadows = Image::gen_image_color(300, 300, BLACK);
        image.get_image_data_mut()[50] = [200, 0, 200, 255];
        image.get_image_data_mut()[301] = [23, 44, 55, 255];
        let present = prepare_resource_sheet(&mut image, Some(&shadows));
        assert!(present[0][0]);
        assert!(!present[0][1], "a shadow alone cannot supply an icon");
        let pixels = image.get_image_data();
        assert_eq!(pixels[50], [0; 4]);
        assert_eq!(pixels[350], [0; 4]);
        assert_eq!(pixels[301], [23, 44, 55, 255]);
        assert_eq!(pixels[302], [0, 0, 0, 255]);
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_optional_overlay_key_colors_are_transparent() {
        let mut image = Image::gen_image_color(2, 1, BLANK);
        image.get_image_data_mut()[0] = [255, 0, 255, 255];
        image.get_image_data_mut()[1] = [0, 255, 0, 255];
        prepare_keyed_overlay(&mut image);
        assert_eq!(image.get_image_data(), &[[255, 0, 255, 0], [0, 255, 0, 0]]);
    }
}

#[cfg(test)]
mod territory_alignment_tests {
    use super::super::{TILE_H, TILE_W};
    use super::*;

    #[test]
    fn source_diamond_vertices_match_the_tile_grid_at_every_zoom() {
        let center = vec2(320.0, 240.0);
        for zoom in [0.5, 0.78, 1.0, 1.5, 2.0] {
            let rect = territory_sprite_rect(center, zoom);
            let scale = WORLD_ART_SCALE * zoom;
            for (source, target) in [
                (vec2(64.0, 8.0), center - vec2(0.0, TILE_H * zoom * 0.5)),
                (vec2(128.0, 40.0), center + vec2(TILE_W * zoom * 0.5, 0.0)),
                (vec2(64.0, 72.0), center + vec2(0.0, TILE_H * zoom * 0.5)),
                (vec2(0.0, 40.0), center - vec2(TILE_W * zoom * 0.5, 0.0)),
            ] {
                assert!((vec2(rect.x, rect.y) + source * scale).distance(target) < 0.001);
            }
        }
    }

    #[test]
    fn territory_recoloring_tints_border_dashes_and_converts_magenta_shadow_beads() {
        let mut palette = [[0u8; 3]; 256];
        palette[1] = [177, 177, 177];
        // Indexed PCX mapping uses palette indices 64 and 65 directly even if a
        // mod changes their placeholder RGB values in Territory.pcx.
        palette[64] = [12, 34, 56];
        palette[65] = [78, 90, 12];
        palette[249] = [255, 163, 255];
        palette[252] = [255, 218, 255];
        palette[255] = [128, 0, 128];

        let pcx = DecodedPcx {
            width: 5,
            height: 1,
            indices: vec![64, 65, 249, 252, 1],
            palette,
        };
        let sheet = TerritorySheet::from_indexed_pcx(&pcx, &TERRITORY_PCX_TRANSPARENT_INDICES);
        let (rome_main, rome_secondary) = crate::map_palette::border_colors_for_palette(Some(1), 0);
        assert_eq!(rome_main, [227, 10, 10]);
        assert_eq!(rome_secondary, [176, 8, 8]);

        let recolored = sheet.rasterize(rome_main, rome_secondary);
        assert_eq!(
            recolored.get_image_data(),
            &[
                [227, 10, 10, 255],
                [176, 8, 8, 255],
                [0, 0, 0, 92],
                [0, 0, 0, 37],
                [0, 0, 0, 0],
            ]
        );
    }
}

#[cfg(test)]
mod team_icon_tests {
    use super::*;

    #[test]
    fn only_the_team_ramp_of_a_picture_takes_the_team_colour() {
        let palette = [[10, 20, 30]; 256];
        let picture = DecodedPcx {
            width: 5,
            height: 1,
            indices: vec![0, 15, 16, 17, 255],
            palette,
        };
        let image = team_colored(&picture, &[[1, 2, 3]; 256]);
        let pixels: Vec<_> = image.bytes.chunks(4).collect();
        assert_eq!(pixels[0], [1, 2, 3, 255]);
        assert_eq!(pixels[1], [1, 2, 3, 255]);
        assert_eq!(pixels[2], [1, 2, 3, 255]);
        assert_eq!(pixels[3], [10, 20, 30, 255]);
        assert_eq!(pixels[4][3], 0);
    }
}
