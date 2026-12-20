//! Terrain drawn over the ground: forests, hills, mountains, irrigation, rivers.
use super::atlas::{AtlasSheet, Sheet, upload};
use super::sprite::prepare_keyed_overlay;
use super::theme::Theme;
use super::vegetation::Vegetation;
use super::{ArtTileset, HEIGHT, WIDTH};
use crate::client::asset_error::AssetResult;
use crate::client::rivers::RiverSheet;
use crate::client::{DrawTextureParams, Game, Rect, Terrain, Vec2, WHITE, draw_texture_ex, vec2};
use crate::{sim::RenderTileView, world::TerrainBase};

/// Neighbor data used to choose Civ III's connected landform and vegetation
/// sprites. It is derived by the map painter, so every map generator shares
/// the same visual selection rules.
#[derive(Clone, Copy, Default)]
pub(in crate::client) struct TerrainOverlayContext {
    pub(in crate::client) small: bool,
    pub(in crate::client) terrain_yields: bool,
    pub(in crate::client) seed: u64,
    pub(in crate::client) index: usize,
    pub(in crate::client) wrap: crate::world::topology::MapWrap,
    /// NW, NE, SW, SE bits used by the four-by-four hill/mountain atlases.
    pub(in crate::client) hilly_neighbors: u8,
    pub(in crate::client) water_edges: u8,
    pub(in crate::client) plains_hill: bool,
    /// Draw a mountain or volcano from its snowy sheet.
    pub(in crate::client) snow: bool,
    pub(in crate::client) detail_variant: u8,
    pub(in crate::client) base_terrain: TerrainBase,
    pub(in crate::client) dominant_vegetation: Option<Terrain>,
}

pub(super) const OVERLAYS: [(&str, &str, u16, u16, usize); 17] = [
    ("vegetation", "grassland forests", 768, 704, 88),
    ("marsh", "marsh", 768, 352, 88),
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
    ("vegetation-plains", "plains forests", 768, 704, 88),
    ("vegetation-tundra", "tundra forests", 768, 880, 88),
    ("volcano-snow", "Volcanos-snow", 512, 352, 88),
    ("hills-plains", "hills-plains", 512, 288, 72),
];

// CivCraft extends the four rows of peaks upward. Legacy sheets and
// vegetation keep their original cell height, including padded sheets.
fn overlay_height(index: usize, sheet_height: usize) -> usize {
    let (key, _, _, _, height) = OVERLAYS[index];
    if sheet_height == 4 * 104 && (key.starts_with("mountains") || key.starts_with("volcano")) {
        104
    } else {
        height
    }
}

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

// Ignore transparent cells and isolated stray pixels in optional atlas rows.
fn forest_cells_present(
    image: &crate::client::Image,
    rows: std::ops::Range<usize>,
    cols: std::ops::Range<usize>,
) -> bool {
    let w = image.width();
    if rows.end * 88 > image.height() || cols.end * WIDTH > w {
        return false;
    }
    let pixels = image.get_image_data();
    rows.into_iter().all(|row| {
        cols.clone().all(|col| {
            (row * 88..(row + 1) * 88)
                .flat_map(|y| {
                    let start = y * w + col * WIDTH;
                    &pixels[start..start + WIDTH]
                })
                .filter(|p| p[3] > 0)
                .nth(63)
                .is_some()
        })
    })
}

/// Share of tundra forests drawn as pines. The tiles of Civ III's own
/// `Scenarios/Earth (Huge).bic` and `Earth (Standard).bic` carry the pine flag
/// (0x20) on 403 of 550 tundra forests, or 73%.
const TUNDRA_PINE_PERCENT: usize = 75;

/// Native large and small vegetation rows and four-by-four connected relief cells.
fn overlay_cell(
    terrain: Terrain,
    context: TerrainOverlayContext,
    vegetation: &Vegetation,
) -> Option<(usize, usize, usize)> {
    let group = |sheet, row, columns| {
        let v = vegetation.variant(context.seed, context.wrap, context.index, 2 * columns);
        (sheet, row + v / columns, v % columns)
    };
    // Never mirror these sprites. Their slopes and shading only meet the
    // neighboring sprites the way they are painted.
    let shape = usize::from(context.hilly_neighbors & 15);
    let cold = matches!(context.base_terrain, TerrainBase::Tundra | TerrainBase::Ice);
    Some(match terrain {
        // Genesis carries climate through the base terrain, without a separate pine flag.
        Terrain::Forest => {
            // The tundra sheet is only accepted with its pine rows.
            let (sheet, pines) = match context.base_terrain {
                TerrainBase::Tundra | TerrainBase::Ice => (14, true),
                TerrainBase::Plains => (13, vegetation.pines[1]),
                _ => (0, vegetation.pines[0]),
            };
            // Use the matching soil's pine rows near the poles. Taper
            // their frequency inland to avoid a straight latitude cutoff.
            let pine_chance = if cold {
                TUNDRA_PINE_PERCENT
            } else {
                let (_, y) = context.wrap.position(context.index);
                let height = context.wrap.height();
                let distance = y.min(height - 1 - y);
                (90 - 400 * distance / height).max(0) as usize
            };
            if pines
                && super::art_variant(context.seed, context.index, 0x70696e65, 100) < pine_chance
            {
                group(sheet, 8, 6)
            } else if context.small {
                group(sheet, 6, 5)
            } else if sheet == 13 && vegetation.extra_plains {
                group(sheet, 4, 5)
            } else {
                group(sheet, 4, 4)
            }
        }
        Terrain::Jungle if context.small => group(0, 2, 6),
        Terrain::Jungle => group(0, 0, 4),
        Terrain::Marsh if context.small => group(1, 2, 5),
        Terrain::Marsh => group(1, 0, 4),
        Terrain::Hills => {
            let index = match context.dominant_vegetation {
                Some(Terrain::Forest) => 6,
                Some(Terrain::Jungle) => 7,
                _ if context.plains_hill => 16,
                _ => 2,
            };
            (index, shape / 4, shape % 4)
        }
        Terrain::Mountains => {
            let index = match context.dominant_vegetation {
                _ if context.snow => 8,
                Some(Terrain::Forest) => 9,
                Some(Terrain::Jungle) => 10,
                _ => 3,
            };
            (index, shape / 4, shape % 4)
        }

        Terrain::Volcano => {
            let index = match context.dominant_vegetation {
                _ if context.snow => 15,
                Some(Terrain::Forest) => 11,
                Some(Terrain::Jungle) => 12,
                _ => 5,
            };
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
        6 | 7 | 16 => (2, row, col),
        _ => return None,
    })
}

/// Physical TNT rows selected by the Conquests terrain detail preference.
pub(super) fn detail_row(terrain: Terrain, enabled: bool) -> Option<usize> {
    match (terrain, enabled) {
        (Terrain::GrasslandShield, false) => Some(3),
        (Terrain::Grassland, true) => Some(0),
        (Terrain::GrasslandShield, true) => Some(1),
        (Terrain::Plains, true) => Some(2),
        (Terrain::Desert, true) => Some(3),
        (Terrain::Tundra, true) => Some(4),
        (Terrain::FloodPlains, true) => Some(5),
        _ => None,
    }
}

fn channel_sheet(pass: RiverSheet, cell: usize, flood: usize, variant: u8) -> RiverSheet {
    if pass == RiverSheet::Mountain && cell.count_ones() > 1 && (flood != 0 || variant == 0) {
        RiverSheet::Delta
    } else {
        pass
    }
}

/// Forest, hill and mountain sheets, bonus grassland, irrigation and river sheets.
pub(super) struct OverlayArt {
    vegetation: Vegetation,
    overlays: Vec<Option<AtlasSheet>>,
    bonus_grassland: AtlasSheet,
    irrigation: Vec<Option<AtlasSheet>>,
    river_delta: AtlasSheet,
    river_mountain: AtlasSheet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::client) struct RiverArt {
    flood: usize,
    delta: Option<(RiverSheet, usize)>,
    inland: Option<(RiverSheet, usize)>,
}

pub(in crate::client) fn river_art(game: &Game, x: i32, y: i32, variant: u8) -> Option<RiverArt> {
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
    // Floodplains follow the incident edges belonging to floodplain banks.
    let [n, e, s, w] = [&north, &east, &south, &west].map(|t| {
        if t.terrain == Terrain::FloodPlains {
            edges(t)
        } else {
            0
        }
    });
    let flood = crate::client::rivers::river_junction_index(n, e, s, w).unwrap_or(0);
    let banks = [&north, &east, &south, &west].map(|t| t.seen.then(|| t.terrain.is_water()));
    let pick = |pass| {
        let cell = crate::client::rivers::river_cell(index, banks, pass)?;
        Some((channel_sheet(pass, cell, flood, variant), cell))
    };
    Some(RiverArt {
        flood,
        delta: pick(RiverSheet::Delta),
        inland: pick(RiverSheet::Mountain),
    })
}

impl OverlayArt {
    pub(super) fn load(theme: &Theme) -> AssetResult<Self> {
        let required = |key: &str, file: &str, size| theme.required_terrain_sheet(key, file, size);
        let mut vegetation = Vegetation::default();
        let mut optional = |key, file, size| -> AssetResult<_> {
            Ok(theme
                .image(key, &format!("Terrain/{file}.png"), size, false)?
                .map(|mut image| {
                    if key == "vegetation-plains" {
                        vegetation.extra_plains = forest_cells_present(&image, 4..6, 4..5);
                    }
                    if matches!(key, "vegetation" | "vegetation-plains") {
                        vegetation.pines[usize::from(key == "vegetation-plains")] =
                            forest_cells_present(&image, 8..10, 0..6);
                    }
                    if key == "floodplains" || key.starts_with("volcano") {
                        prepare_keyed_overlay(&mut image);
                    }
                    image
                }))
        };
        let overlays = OVERLAYS
            .iter()
            .enumerate()
            .map(|(index, (key, file, w, h, _))| {
                // Older packs can be missing the last small vegetation row.
                let minimum = match *key {
                    "vegetation" | "vegetation-plains" => 616,
                    "marsh" => 264,
                    _ => *h,
                };
                Ok::<_, crate::client::asset_error::AssetError>(
                    optional(key, file, (*w, minimum))?.map(|image| {
                        let cell = overlay_height(index, image.height as usize);
                        let (width, height) = if matches!(*key, "hills" | "hills-plains")
                            && (image.width, image.height) == (2048, 1152)
                        {
                            (2048, 1152)
                        } else if matches!(*key, "vegetation" | "vegetation-plains" | "marsh") {
                            (*w, image.height.min(880))
                        } else {
                            (*w, (*h as usize / OVERLAYS[index].4 * cell) as u16)
                        };
                        Sheet::new(image, width, height, cell)
                    }),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut land = overlays;
        land.push(Some(Sheet::new(
            required("bonus-grassland", "tnt", (384, 384))?,
            384,
            384,
            HEIGHT,
        )));
        let mut overlays = upload(land);
        let bonus_grassland = overlays.pop().flatten().expect("required terrain details");
        let mut water = IRRIGATION
            .iter()
            .map(|(key, file)| {
                optional(key, file, (512, 256))
                    .map(|image| image.map(|im| Sheet::new(im, 512, 256, HEIGHT)))
            })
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
        let river_mountain = irrigation.pop().flatten().expect("required river");
        let river_delta = irrigation.pop().flatten().expect("required delta");
        Ok(Self {
            vegetation,
            overlays,
            bonus_grassland,
            irrigation,
            river_delta,
            river_mountain,
        })
    }

    fn draw_river(&self, river: RiverArt, center: Vec2, size: Vec2, pass: RiverSheet) {
        let flood = river.flood;
        if pass == RiverSheet::Delta
            && flood != 0
            && let Some(texture) = &self.overlays[4]
        {
            #[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
            crate::client::island::showcase::record(center + vec2(size.x * 0.5, 0.), || {
                format!("floodplains {flood}")
            });
            let (texture, source) = texture.source(crate::client::rivers::river_sprite(flood));
            draw_texture_ex(
                texture,
                center.x,
                center.y - size.y * 0.5,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(size),
                    source: Some(source),
                    ..Default::default()
                },
            );
        }
        let Some((sheet, cell)) = (if pass == RiverSheet::Delta {
            river.delta
        } else {
            river.inland
        }) else {
            return;
        };
        let texture = match sheet {
            RiverSheet::Delta => &self.river_delta,
            RiverSheet::Mountain => &self.river_mountain,
        };
        #[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
        crate::client::island::showcase::record(center + vec2(size.x * 0.5, 0.), || {
            format!("river-{sheet:?} {cell}")
        });
        let (texture, source) = texture.source(crate::client::rivers::river_sprite(cell));
        draw_texture_ex(
            texture,
            center.x,
            center.y - size.y * 0.5,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(source),
                ..Default::default()
            },
        );
    }

    fn draw_overlay(
        &self,
        terrain: Terrain,
        context: TerrainOverlayContext,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        if let Some(row) = detail_row(terrain, context.terrain_yields) {
            #[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
            crate::client::island::showcase::record(center, || {
                format!("tnt {}", row * 3 + usize::from(context.detail_variant))
            });
            let variant = usize::from(context.detail_variant);
            self.bonus_grassland.draw(
                center,
                size,
                Rect::new(
                    variant as f32 * WIDTH as f32,
                    row as f32 * HEIGHT as f32,
                    WIDTH as f32,
                    HEIGHT as f32,
                ),
            );
            return true;
        }
        let Some((mut index, mut row, mut col)) = overlay_cell(terrain, context, &self.vegetation)
        else {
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
        let height = overlay_height(index, texture.height()) as f32;
        if (row + 1) as f32 * height > texture.height() as f32 {
            row = row.saturating_sub(1);
        }
        #[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
        crate::client::island::showcase::record(center, || {
            format!("{} {} {}", OVERLAYS[index].0, row, col)
        });
        // CivCraft has a 4×4 block of ordinary hill shapes per shoreline.
        // Legacy sheets use the original 4×4 layout.
        if matches!(OVERLAYS[index].0, "hills" | "hills-plains")
            && texture.width() == 2048
            && texture.height() == 1152
        {
            let water = usize::from(context.water_edges);
            col += 4 * (water % 4);
            row += 4 * (water / 4);
        }
        let col = col as f32;
        let dest = vec2(size.x, size.y * height / HEIGHT as f32);
        let (texture, source) = texture.source(Rect::new(
            col * WIDTH as f32,
            row as f32 * height,
            WIDTH as f32,
            height,
        ));
        draw_texture_ex(
            texture,
            center.x - size.x * 0.5,
            center.y + size.y * 0.5 - dest.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(dest),
                source: Some(source),
                ..Default::default()
            },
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
        #[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
        crate::client::island::showcase::record(center, || {
            format!("{} {}", IRRIGATION[terrain_index].0, index)
        });
        texture.draw(center, size, irrigation_source(index));
        true
    }
}

impl ArtTileset {
    pub(in crate::client) fn draw_overlay(
        &self,
        terrain: Terrain,
        context: TerrainOverlayContext,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        self.overlays.draw_overlay(terrain, context, center, size)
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
        river: Option<RiverArt>,
        center: Vec2,
        size: Vec2,
        pass: RiverSheet,
    ) {
        if let Some(river) = river {
            self.overlays.draw_river(river, center, size, pass)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::WIDTH;
    use super::{
        OVERLAYS, RiverSheet, TerrainOverlayContext, channel_sheet, detail_row, irrigation_source,
        overlay_cell, overlay_fallback,
    };
    use crate::client::{Rect, Terrain};
    use crate::world::TerrainBase;

    #[test]
    fn only_extended_peak_sheets_use_taller_cells() {
        for (index, &(key, _, _, height, cell)) in OVERLAYS.iter().enumerate() {
            assert_eq!(super::overlay_height(index, height.into()), cell);
            let expected = match key.split('-').next() {
                Some("mountains" | "volcano") => 104,
                _ => cell,
            };
            assert_eq!(super::overlay_height(index, 416), expected);
        }
    }

    #[test]
    fn genesis_maps_use_native_feature_cells_and_one_delta_per_outlet() {
        use crate::mapgen::{
            Climate, Landform, MapSize, OceanCoverage, Temperature, WorldAge, WorldSettings,
        };
        let wet = WorldSettings {
            landform: Landform::Pangaea,
            ocean_coverage: OceanCoverage::Percent60,
            climate: Climate::Wet,
            temperature: Temperature::Warm,
            age: WorldAge::Billion3,
        };
        let dry = WorldSettings {
            landform: Landform::Archipelago,
            ocean_coverage: OceanCoverage::Percent80,
            climate: Climate::Arid,
            temperature: Temperature::Cool,
            age: WorldAge::Billion5,
        };
        for (seed, size, settings) in [
            (42, MapSize::Tiny, Default::default()),
            (42, MapSize::Standard, Default::default()),
            (6, MapSize::Tiny, Default::default()),
            (99, MapSize::Small, wet),
            (7, MapSize::Small, dry),
            (42, MapSize::Huge, Default::default()),
        ] {
            check_outlets(seed, size, settings);
        }
    }

    fn check_outlets(
        seed: u64,
        size: crate::mapgen::MapSize,
        settings: crate::mapgen::WorldSettings,
    ) {
        use crate::client::rivers::{RiverSheet, river_cell, river_junction_index, river_sprite};
        use crate::mapgen::generate_with_settings;
        let map = generate_with_settings(seed, size, settings);
        let wrap = map.map_wrap;
        let (mut banks, mut outlets, mut arms, mut deltas) = (0, 0, 0, 0);
        let vegetation = super::Vegetation::default();
        for (i, west) in map.tiles.iter().enumerate() {
            let (x, y) = wrap.position(i);
            if TerrainBase::is_feature_terrain(west.terrain) {
                let context = TerrainOverlayContext {
                    base_terrain: west.base_terrain,
                    wrap,
                    index: i,
                    seed,
                    ..Default::default()
                };
                let (sheet, row, col) = overlay_cell(west.terrain, context, &vegetation).unwrap();
                let (_, _, width, height, cell_height) = OVERLAYS[sheet];
                assert!((col + 1) * WIDTH <= width as usize);
                assert!((row + 1) * cell_height <= height as usize);
            }
            banks += west.river_edges.count_ones();
            if west.terrain.is_water() {
                outlets += west.river_edges.count_ones();
            }
            let at = |d| {
                wrap.eight_way_neighbor(x, y, d)
                    .map(|(a, b)| &map.tiles[wrap.index(a, b)])
            };
            let [Some(n), Some(e), Some(s)] = [1, 2, 3].map(at) else {
                continue;
            };
            let neighbors = [n, e, s, west];
            let [n, e, s, w] = neighbors.map(|t| t.river_edges);
            if let Some(index) = river_junction_index(n, e, s, w) {
                let water = neighbors.map(|t| Some(t.terrain.is_water()));
                let fan = river_cell(index, water, RiverSheet::Delta);
                if let Some(arm) = fan {
                    assert!(arm.is_power_of_two() && index & arm != 0);
                    let (a, b) = match arm {
                        1 => (0, 3),
                        2 => (0, 1),
                        4 => (2, 3),
                        8 => (2, 1),
                        _ => unreachable!(),
                    };
                    assert_eq!((water[a], water[b]), (Some(false), Some(false)));
                }
                let rect = river_sprite(index);
                assert!(index > 0 && rect.right() <= 512.0 && rect.bottom() <= 256.0);
                arms += index.count_ones();
                deltas += u32::from(fan.is_some());
            }
        }
        // Each segment has two banks and two ends. Each mouth touches
        // one water tile, with a single delta at its landward junction.
        assert!(outlets > 0);
        assert_eq!((arms, deltas), (banks, outlets));
    }

    #[test]
    fn inland_river_variants_preserve_endpoints_and_floodplains() {
        use RiverSheet::*;
        for cell in 1usize..16 {
            let mut variants = [false; 2];
            for index in 0..2 {
                let sheet = channel_sheet(Mountain, cell, 0, index);
                variants[usize::from(sheet == Delta)] = true;
                assert_eq!(channel_sheet(Delta, cell, 0, index), Delta);
                assert_eq!(
                    channel_sheet(Mountain, cell, cell, index),
                    if cell.is_power_of_two() {
                        Mountain
                    } else {
                        Delta
                    }
                );
            }
            assert_eq!(variants, [true, !cell.is_power_of_two()]);
        }
    }
    #[test]
    fn terrain_details_are_opt_in_except_the_bonus_marker() {
        for (row, t) in [
            Terrain::Grassland,
            Terrain::GrasslandShield,
            Terrain::Plains,
            Terrain::Desert,
            Terrain::Tundra,
            Terrain::FloodPlains,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(detail_row(t, true), Some(row));
            assert_eq!(detail_row(t, false), (row == 1).then_some(3));
        }
    }

    #[test]
    fn vegetation_groups_cover_only_populated_cells() {
        let vegetation = super::Vegetation::default();
        for (terrain, small_count) in [
            (Terrain::Marsh, 10),
            (Terrain::Jungle, 12),
            (Terrain::Forest, 10),
        ] {
            for small in [false, true] {
                let cells: std::collections::BTreeSet<_> = (0..512)
                    .map(|index| {
                        let (_, r, c) = overlay_cell(
                            terrain,
                            TerrainOverlayContext {
                                small,
                                index,
                                base_terrain: TerrainBase::Grassland,
                                ..Default::default()
                            },
                            &vegetation,
                        )
                        .unwrap();
                        let first =
                            if terrain == Terrain::Forest { 4 } else { 0 } + 2 * usize::from(small);
                        assert!((first..first + 2).contains(&r));
                        assert!(c < if small { small_count / 2 } else { 4 });
                        (r, c)
                    })
                    .collect();
                assert_eq!(cells.len(), if small { small_count } else { 8 });
            }
        }
    }

    #[test]
    fn plains_hills_keep_links_and_fall_back_to_ordinary_hills() {
        let vegetation = super::Vegetation::default();
        for mask in 0..16 {
            let mut context = TerrainOverlayContext {
                hilly_neighbors: mask,
                plains_hill: true,
                ..Default::default()
            };
            let (index, row, col) = overlay_cell(Terrain::Hills, context, &vegetation).unwrap();
            assert_eq!(OVERLAYS[index].0, "hills-plains");
            context.plains_hill = false;
            assert_eq!(
                overlay_fallback(index, row, col),
                overlay_cell(Terrain::Hills, context, &vegetation)
            );
            context.plains_hill = true;
            context.dominant_vegetation = Some(Terrain::Forest);
            assert_eq!(
                overlay_cell(Terrain::Hills, context, &vegetation),
                Some((6, row, col))
            );
        }
    }

    #[test]
    fn biome_overlay_selection_keeps_native_cells_and_safe_fallbacks() {
        for base in [
            TerrainBase::Grassland,
            TerrainBase::Plains,
            TerrainBase::Tundra,
            TerrainBase::Ice,
        ] {
            let vegetation = super::Vegetation::default();
            for x in 0..32 {
                let context = TerrainOverlayContext {
                    base_terrain: base,
                    hilly_neighbors: x as u8,
                    dominant_vegetation: Some(Terrain::Forest),
                    small: x % 2 == 0,
                    snow: matches!(base, TerrainBase::Tundra | TerrainBase::Ice),
                    index: x as usize,
                    ..Default::default()
                };
                for terrain in [
                    Terrain::Forest,
                    Terrain::Jungle,
                    Terrain::Mountains,
                    Terrain::Volcano,
                ] {
                    let (sheet, row, col) = overlay_cell(terrain, context, &vegetation).unwrap();
                    let (_, _, width, height, cell_height) = OVERLAYS[sheet];
                    assert!((col + 1) * WIDTH <= width as usize);
                    assert!((row + 1) * cell_height <= height as usize);
                    if terrain == Terrain::Jungle {
                        assert_eq!((sheet, row / 2), (0, usize::from(context.small)));
                    }
                    if terrain == Terrain::Forest && base == TerrainBase::Plains {
                        assert_eq!((sheet, row / 2), (13, 2 + usize::from(context.small)));
                    }
                    if terrain == Terrain::Forest && base == TerrainBase::Tundra {
                        assert_eq!(sheet, 14);
                        let trees = 2 + usize::from(context.small);
                        assert!(row / 2 == 4 || row / 2 == trees);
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
    fn optional_vegetation_rejects_blank_short_and_stray_pixel_cells() {
        use super::forest_cells_present;
        use crate::client::{BLANK, Image, WHITE};
        let mut sheet = Image::gen_image_color(768, 880, BLANK);
        sheet.set_pixel(512, 440, WHITE);
        assert!(!forest_cells_present(&sheet, 4..6, 4..5));
        let short = Image::gen_image_color(768, 704, WHITE);
        assert!(forest_cells_present(&short, 4..6, 4..5));
        assert!(!forest_cells_present(&short, 8..10, 0..6));
        let mut veg = super::Vegetation::default();
        veg.extra_plains = true;
        veg.pines = [true; 2];
        let wrap = crate::world::topology::MapWrap::with_dimensions(100, 100).unwrap();
        for base_terrain in [TerrainBase::Grassland, TerrainBase::Plains] {
            let mut seen = std::collections::BTreeSet::new();
            for index in 0..wrap.tile_count() {
                let context = TerrainOverlayContext {
                    base_terrain,
                    wrap,
                    index,
                    ..Default::default()
                };
                let (_, row, col) = overlay_cell(Terrain::Forest, context, &veg).unwrap();
                if (3000..7000).contains(&index) {
                    assert!(row < 6);
                }
                seen.insert((row, col));
            }
            assert_eq!(
                seen.len(),
                if base_terrain == TerrainBase::Plains {
                    22
                } else {
                    20
                }
            );
        }
    }

    #[test]
    fn tundra_is_three_quarters_pines_and_uses_every_other_tree_group() {
        let vegetation = super::Vegetation::default();
        let wrap = crate::world::topology::MapWrap::with_dimensions(100, 100).unwrap();
        for small in [false, true] {
            let mut seen = std::collections::BTreeSet::new();
            let (mut pines, mut total) = (0, 0);
            for index in 0..wrap.tile_count() {
                let context = TerrainOverlayContext {
                    base_terrain: TerrainBase::Tundra,
                    small,
                    wrap,
                    index,
                    ..Default::default()
                };
                let (sheet, row, col) =
                    overlay_cell(Terrain::Forest, context, &vegetation).unwrap();
                assert_eq!(sheet, 14);
                total += 1;
                pines += usize::from(row >= 8);
                seen.insert((row, col));
            }
            // 12 pines plus 10 small or 8 large groups of other trees.
            assert_eq!(seen.len(), if small { 22 } else { 20 });
            assert!(
                (total * 73 / 100..total * 77 / 100).contains(&pines),
                "{pines}/{total}"
            );
        }
    }

    #[test]
    fn irrigation_mask_selects_the_expected_cell_in_the_four_by_four_sheet() {
        assert_eq!(irrigation_source(0), Rect::new(0.0, 0.0, 128.0, 64.0));
        assert_eq!(irrigation_source(3), Rect::new(384.0, 0.0, 128.0, 64.0));
        assert_eq!(irrigation_source(4), Rect::new(0.0, 64.0, 128.0, 64.0));
        assert_eq!(irrigation_source(15), Rect::new(384.0, 192.0, 128.0, 64.0));
    }
}
