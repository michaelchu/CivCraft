//! Terrain drawn over the ground: forests, hills, mountains, irrigation, rivers.
use super::atlas::{AtlasSheet, Sheet, upload};
use super::sprite::prepare_keyed_overlay;
use super::theme::Theme;
use super::{ArtTileset, HEIGHT, WIDTH};
use crate::client::asset_error::AssetResult;
use crate::client::{DrawTextureParams, Game, Rect, Terrain, Vec2, WHITE, draw_texture_ex, vec2};
use crate::{sim::RenderTileView, world::TerrainBase};

/// Neighbor data used to choose Civ III's connected landform and vegetation
/// sprites. It is derived by the map painter, so every map generator shares
/// the same visual selection rules.
#[derive(Clone, Copy, Default)]
pub(in crate::client) struct TerrainOverlayContext {
    /// NW, NE, SW, SE bits used by the four-by-four hill/mountain atlases.
    pub(in crate::client) hilly_neighbors: u8,
    pub(in crate::client) base_terrain: TerrainBase,
    pub(in crate::client) dominant_vegetation: Option<Terrain>,
}

pub(super) const OVERLAYS: [(&str, &str, u16, u16, usize); 16] = [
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

pub(super) const IRRIGATION: [(&str, &str); 4] = [
    ("irrigation", "irrigation"),
    ("irrigation-plains", "irrigation PLAINS"),
    ("irrigation-desert", "irrigation DESETT"),
    ("irrigation-tundra", "irrigation TUNDRA"),
];

fn irrigation_source(index: usize) -> Rect {
    debug_assert!(index < 16, "irrigation source index must fit the 4x4 sheet");
    Rect::new(
        ((index % 4) * WIDTH) as f32,
        ((index / 4) * HEIGHT) as f32,
        WIDTH as f32,
        HEIGHT as f32,
    )
}

/// Native small vegetation rows and four-by-four connected relief cells.
pub(in crate::client) fn overlay_cell(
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

/// Forest, hill and mountain sheets, bonus grassland, irrigation and river sheets.
pub(super) struct OverlayArt {
    overlays: Vec<Option<AtlasSheet>>,
    bonus_grassland: AtlasSheet,
    irrigation: Vec<Option<AtlasSheet>>,
    river_delta: AtlasSheet,
    river_mountain: AtlasSheet,
}

impl OverlayArt {
    pub(super) fn load(theme: &Theme) -> AssetResult<Self> {
        let required = |key: &str, file: &str, size| theme.required_terrain_sheet(key, file, size);
        let optional = |key, file, w, h, cell| -> AssetResult<_> {
            Ok(theme
                .image(key, &format!("Terrain/{file}.png"), (w, h), false)?
                .map(|mut image| {
                    if key == "floodplains" || key.starts_with("volcano") {
                        prepare_keyed_overlay(&mut image);
                    }
                    Sheet::new(image, w, h, cell)
                }))
        };
        let mut land = OVERLAYS
            .iter()
            .map(|&(key, file, w, h, cell)| optional(key, file, w, h, cell))
            .collect::<Result<Vec<_>, _>>()?;
        let bonus = required("bonus-grassland", "tnt", (384, 384))?.sub_image(Rect::new(
            0.,
            (BONUS_GRASSLAND_ROW * HEIGHT) as f32,
            384.,
            64.,
        ));
        land.push(Some(Sheet::new(bonus, 384, 64, HEIGHT)));
        let mut overlays = upload(land);
        let bonus_grassland = overlays.pop().flatten().expect("required bonus grassland");

        let mut water = IRRIGATION
            .iter()
            .map(|&(key, file)| optional(key, file, 512, 256, HEIGHT))
            .collect::<Result<Vec<_>, _>>()?;
        for (key, file) in [
            ("river-delta", "deltaRivers"),
            ("river-mountain", "mtnRivers"),
        ] {
            water.push(Some(Sheet::new(
                required(key, file, (512, 256))?,
                512,
                256,
                HEIGHT,
            )));
        }
        let mut irrigation = upload(water);
        let river_mountain = irrigation.pop().flatten().expect("required mountain river");
        let river_delta = irrigation.pop().flatten().expect("required delta river");
        Ok(Self {
            overlays,
            bonus_grassland,
            irrigation,
            river_delta,
            river_mountain,
        })
    }

    fn draw_river(
        &self,
        river: (crate::client::rivers::RiverSheet, usize),
        center: Vec2,
        size: Vec2,
    ) {
        use crate::client::rivers::RiverSheet;
        let (sheet, index) = river;
        let texture = match sheet {
            RiverSheet::Delta => &self.river_delta,
            RiverSheet::Mountain => &self.river_mountain,
        };
        draw_texture_ex(
            &texture.texture,
            center.x,
            center.y - size.y * 0.5,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(texture.source(crate::client::rivers::river_sprite(index))),
                ..Default::default()
            },
        );
    }

    fn draw_overlay(
        &self,
        terrain: Terrain,
        cell: Option<(usize, usize, usize)>,
        (x, y): (i32, i32),
        center: Vec2,
        size: Vec2,
    ) -> bool {
        if terrain == Terrain::GrasslandShield {
            // OpenCiv3 uses the first cell of row 3 in Art/Terrain/tnt.pcx.
            // The official sheet has three cells for this marker; vary among
            // them by map position without consuming gameplay RNG.
            let variant = bonus_grassland_variant(x, y);
            self.bonus_grassland.draw(
                center,
                size,
                Rect::new(
                    variant as f32 * WIDTH as f32,
                    0.0,
                    WIDTH as f32,
                    HEIGHT as f32,
                ),
            );
            return true;
        }
        let Some((mut index, mut row, mut col)) = cell else {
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
        texture.draw(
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

    fn draw_irrigation(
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
        texture.draw(center, size, irrigation_source(index));
        true
    }
}

pub(in crate::client) fn river_cell(
    game: &Game,
    x: i32,
    y: i32,
) -> Option<(crate::client::rivers::RiverSheet, usize)> {
    let wrap = game.sim.map_wrap();
    let at = |direction| {
        wrap.eight_way_neighbor(x, y, direction)
            .map(|(nx, ny)| game.sim.render_tile_view(nx, ny))
    };
    let north = at(1)?;
    let east = at(2)?;
    let south = at(3)?;
    let west = game.sim.render_tile_view(x, y);
    if !west.seen {
        return None;
    }
    let edges = |tile: &RenderTileView| if tile.seen { tile.river_edges } else { 0 };
    let index = crate::client::rivers::river_junction_index(
        edges(&north),
        edges(&east),
        edges(&south),
        edges(&west),
    )?;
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
    Some((
        crate::client::rivers::river_sheet_cell(index, is_mouth),
        index,
    ))
}

impl ArtTileset {
    pub(in crate::client) fn draw_overlay(
        &self,
        terrain: Terrain,
        cell: Option<(usize, usize, usize)>,
        (x, y): (i32, i32),
        center: Vec2,
        size: Vec2,
    ) -> bool {
        self.overlays
            .draw_overlay(terrain, cell, (x, y), center, size)
    }

    pub(in crate::client) fn draw_irrigation(
        &self,
        terrain: TerrainBase,
        center: Vec2,
        size: Vec2,
        index: usize,
    ) -> bool {
        self.overlays.draw_irrigation(terrain, center, size, index)
    }

    pub(in crate::client) fn draw_river(
        &self,
        river: (crate::client::rivers::RiverSheet, usize),
        center: Vec2,
        size: Vec2,
    ) {
        self.overlays.draw_river(river, center, size)
    }
}

#[cfg(test)]
mod tests {
    use super::super::WIDTH;
    use super::{
        OVERLAYS, TerrainOverlayContext, irrigation_source, overlay_cell, overlay_fallback,
    };
    use crate::client::{Rect, Terrain};
    use crate::world::TerrainBase;

    #[test]
    fn biome_overlay_selection_keeps_native_cells_and_safe_fallbacks() {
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
    fn irrigation_mask_selects_the_expected_cell_in_the_four_by_four_sheet() {
        assert_eq!(irrigation_source(0), Rect::new(0.0, 0.0, 128.0, 64.0));
        assert_eq!(irrigation_source(3), Rect::new(384.0, 0.0, 128.0, 64.0));
        assert_eq!(irrigation_source(4), Rect::new(0.0, 64.0, 128.0, 64.0));
        assert_eq!(irrigation_source(15), Rect::new(384.0, 192.0, 128.0, 64.0));
    }
}
