//! Shared soil and overlay edits before resources are assigned.
use super::{GeneratedTile, Terrain, TerrainBase};
// Keep the overlay and the soil used by the transition atlas in sync.
// Forest is the only lowland overlay that can retain several soil types.
pub(super) fn set_lowland(tile: &mut GeneratedTile, next: Terrain) {
    use Terrain::*;
    tile.base_terrain = match next {
        Forest => tile.base_terrain,
        Grassland | Jungle | Marsh => TerrainBase::Grassland,
        Plains => TerrainBase::Plains,
        Desert | FloodPlains => TerrainBase::Desert,
        Tundra => TerrainBase::Tundra,
        _ => unreachable!("invalid lowland edit {next:?}"),
    };
    tile.terrain = next;
}

pub(super) fn exposed_ground(t: &GeneratedTile, rain: f32) -> Terrain {
    match t.base_terrain {
        TerrainBase::Grassland => Terrain::Grassland,
        TerrainBase::Desert if t.river => Terrain::FloodPlains,
        TerrainBase::Desert if rain >= 0.40 => Terrain::Plains,
        TerrainBase::Desert => Terrain::Desert,
        _ => Terrain::Plains,
    }
}
