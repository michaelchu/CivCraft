//! Civ III sheet decoding. Both map views keep the same projection and painter passes.
//!
//! [`ArtTileset`] is a handful of art groups, each a small struct in its own
//! file with its loader, its drawing code and its tests:
//!
//! - `ground`: base terrain junctions and their mesh atlas
//! - `territory`: recolourable border sheet and texture cache
//! - `overlays`: forests, hills, mountains, irrigation, rivers
//! - `improvements`: roads, rails, fortresses, mines, villages, pollution, airfields
//! - `markers`: movement LEDs, city banner icons, city markers, resources
//! - `cities`: regional city sheets, walls and ruins
//! - `units`: unit clips tinted per team, cursor, team ring, icon sheets
//! - `effects`: bomb, SAM/SDI, smoke, volcano, fireworks and trajectory clips
//!
//! Each group file also holds the one-line `ArtTileset` delegators for its
//! methods, so callers in `client` keep the method names they always used.
//! Shared plumbing: `theme` (manifest and sheet lookup), `unit_sources` (unit
//! INI expansion), `pcx` (decoding), `sprite` (texture and draw helpers) and
//! `fog_atlas`.
mod cities;
mod effects;
mod fog_atlas;
mod ground;
pub(in crate::client) use ground::GroundPattern;

/// SplitMix64 finalizer. Mix the full tile index, seed and layer separately
/// from gameplay RNG so nearby junctions do not alternate in lockstep.
pub(in crate::client) fn art_variant(seed: u64, index: usize, layer: u64, count: usize) -> usize {
    let mut z = seed ^ (index as u64).wrapping_mul(0x9e3779b97f4a7c15) ^ layer;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((z ^ (z >> 31)) % count as u64) as usize
}
mod improvements;
mod markers;
mod overlay_variants;
mod overlays;
mod pcx;
pub(in crate::client) use overlay_variants::{OverlayCache, edge_linked, overlay_choice};
mod sprite;
mod territory;
mod theme;
mod unit_sources;
mod units;
mod vegetation;

pub(in crate::client) use cities::city_picture;
pub(crate) use fog_atlas::load_source_fog_atlas;
pub(in crate::client) use improvements::{
    DigArt, FULL_CROSSINGS, FieldArt, TerrainBuilding, dig_art, field_art,
};
pub(in crate::client) use markers::{CityIcon, CityMarker};
pub(in crate::client) use overlays::TerrainOverlayContext;
pub(in crate::client) use pcx::decode_pcx;
#[cfg(test)]
pub(in crate::client) use pcx::is_team_entry;
pub(in crate::client) use units::UnitArtAction;

use super::asset_error::AssetResult;
use crate::client::media::MediaResolver;
#[cfg(all(test, feature = "desktop-audio"))]
use crate::client::media::resolve_case_insensitive_path;
use crate::client::unit_animation_pacing::UnitAnimationPacing;
use cities::{CityArt, load_city_art};
use effects::{EffectArt, load_effect_art};
use ground::BaseTerrain;
use improvements::{ImprovementArt, load_improvement_art};
use markers::{MarkerArt, load_marker_art};
use overlays::OverlayArt;
use std::path::{Path, PathBuf};
use territory::TerritoryArt;
use theme::Theme;
use units::{UnitSprites, load_unit_team_palettes};

/// The width and height of one Civ III terrain cell, in art pixels.
const WIDTH: usize = 128;
const HEIGHT: usize = 64;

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

const CIVCRAFT_ART: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data/tilesets/civcraft");

pub(crate) enum Tileset {
    Art(PathBuf),
}

impl Tileset {
    pub(in crate::client) fn select(name: &str, media: &MediaResolver) -> AssetResult<Self> {
        match name {
            "civcraft" => {
                let root = PathBuf::from(CIVCRAFT_ART);
                if !root.join("tileset.conf").is_file() {
                    return Err(format!("Missing CivCraft tileset in {}", root.display()).into());
                }
                Ok(Self::Art(root))
            }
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
                "Unknown tileset '{name}'. Available: civ3, conquests, civcraft, snoopy-standard, snoopy-greener, snoopy-extended"
            ).into()),
        }
    }

    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Art(path) if path == Path::new(CIVCRAFT_ART) => "civcraft",
            Self::Art(_) => "original-civ3-art",
        }
    }
}

/// The installed Civ III art, loaded as the game's tileset.
pub(in crate::client) struct ArtTileset {
    ground: BaseTerrain,
    territory: TerritoryArt,
    overlays: OverlayArt,
    improvements: ImprovementArt,
    markers: MarkerArt,
    cities: CityArt,
    units: UnitSprites,
    effects: EffectArt,
}

impl ArtTileset {
    pub(in crate::client) fn load(path: &Path, media: &MediaResolver) -> AssetResult<Self> {
        let animation_pacing = UnitAnimationPacing::load()?;
        let theme = Theme::read_with_media(path, media)?;
        let unit_team_palettes = load_unit_team_palettes(&theme)?;
        let ground = BaseTerrain::load(&theme)?;
        let territory = TerritoryArt::load(&theme, media)?;
        let overlays = OverlayArt::load(&theme)?;
        let improvements = load_improvement_art(&theme, media)?;
        let markers = load_marker_art(&theme, media)?;
        let cities = load_city_art(&theme, path)?;
        let units = UnitSprites::load(&theme, animation_pacing, unit_team_palettes)?;
        let effects = load_effect_art(&theme, units.team_palettes())?;
        Ok(Self {
            ground,
            territory,
            overlays,
            improvements,
            markers,
            cities,
            units,
            effects,
        })
    }
}
