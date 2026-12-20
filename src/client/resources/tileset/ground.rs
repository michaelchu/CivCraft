//! Base terrain: ground junction art, water depth and the corner mesh atlas.
use super::sprite::prepare_keyed_overlay;
use super::theme::Theme;
use super::{ArtTileset, HEIGHT, WIDTH};
use crate::client::asset_error::AssetResult;
use crate::client::{
    BLANK, FilterMode, Game, Image, Mesh, Terrain, Texture2D, Vec2, Vertex, WHITE, draw_mesh,
    mesh_is_full,
};
use crate::{sim::RenderTileView, world::TerrainBase};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use crate::client::performance::render::{CacheEvent, cache_event};
mod repeats;

const CELL_W: usize = WIDTH + 2;
const CELL_H: usize = HEIGHT + 2;
const PAGE: usize = 12;
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Ground {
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

pub(super) const LAND_SHEETS: [(&str, &str, [Ground; 3]); 6] = [
    ("desert-grass-plains", "XDGP", [Desert, Grass, Plains]),
    ("desert-grass-coast", "XDGC", [Desert, Grass, Coast]),
    ("desert-plains-coast", "XDPC", [Desert, Plains, Coast]),
    ("plains-grass-coast", "XPGC", [Plains, Grass, Coast]),
    ("tundra-grass-coast", "XTGC", [Tundra, Grass, Coast]),
    ("grass-coast", "XGGC", [Grass, Grass, Coast]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::client) struct Junction {
    ground: [Ground; 4],
    variant: u8,
}

// Use a second native atlas only if it contains every corner. Grass/coast
// has its own XGGC bit mask, and water depth and polar art have separate keys.
fn alternate_sheet(tiles: [Ground; 4]) -> Option<usize> {
    if tiles.iter().all(|t| *t == tiles[0]) || tiles.iter().all(|t| matches!(t, Grass | Coast)) {
        return None;
    }
    LAND_SHEETS
        .iter()
        .enumerate()
        .filter(|(_, (_, _, codes))| tiles.iter().all(|t| codes.contains(t)))
        .nth(1)
        .map(|(index, _)| index)
}

/// Terrain texture choices are attached to the junction, so
/// all four corner meshes see the same cell even across horizontal wrap.
fn ground_variant(seed: u64, index: usize, tiles: [Ground; 4]) -> u8 {
    let count = variant_count(tiles);
    variant_at(tiles, initial_rank(seed, index, count) as u8)
}

fn initial_rank(seed: u64, index: usize, count: u8) -> usize {
    super::art_variant(seed, index, 0x1d9d3, usize::from(count))
}

fn variant_count(tiles: [Ground; 4]) -> u8 {
    if tiles.iter().all(|&tile| tile == tiles[0]) {
        return match tiles[0] {
            Plains | Desert => 3,
            Grass => 20,
            Sea | Ocean => 81,
            Coast => 6,
            Tundra | Ice => 1,
        };
    }
    if water_ridge(tiles) {
        return 1;
    }
    if tiles.iter().all(|tile| matches!(tile, Grass | Coast)) {
        return grass_codes(tiles) + 3;
    }
    if alternate_sheet(tiles).is_some() {
        2
    } else {
        1
    }
}

// XGGC grass 0 paints water much farther inland than grass 1, a wide beach.
// Only grass 1 meets the grass beaches in XDGC, XPGC and XTGC, so it is the
// default. `repeats` gives a whole grass tile wide beaches at every corner
// where it meets the coast, so the two styles never share an edge.
fn touches_coast(tiles: [Ground; 4], i: usize) -> bool {
    tiles[(i + 1) % 4] == Coast || tiles[(i + 3) % 4] == Coast
}

fn grass_codes(tiles: [Ground; 4]) -> u8 {
    1 << tiles
        .iter()
        .enumerate()
        .filter(|&(i, &t)| t == Grass && !touches_coast(tiles, i))
        .count()
}

fn variant_at(tiles: [Ground; 4], mut rank: u8) -> u8 {
    if tiles.contains(&Grass)
        && tiles.contains(&Coast)
        && tiles.iter().all(|tile| matches!(tile, Grass | Coast))
    {
        // Only inland corners can vary independently. Three other sheets
        // encode the same shoreline with one grass code each.
        let combinations = grass_codes(tiles);
        if rank >= combinations {
            return 16 + rank - combinations;
        }
        let mut mask = 0;
        for (i, tile) in tiles.into_iter().enumerate() {
            if tile == Grass && !touches_coast(tiles, i) {
                mask |= (rank & 1) << i;
                rank >>= 1;
            }
        }
        return mask;
    }
    rank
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
    ground_of(tile.terrain, tile.base_terrain)
}

fn ground_of(terrain: Terrain, base: TerrainBase) -> Ground {
    use Terrain::*;
    if TerrainBase::is_feature_terrain(terrain) {
        return match base {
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
    match terrain {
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

// Only the two adjacent-depth shelves. Leave unusual three-depth
// junctions, open water, beaches and the polar cap on their native paths.
fn water_ridge(ground: [Ground; 4]) -> bool {
    ground.into_iter().all(is_water)
        && ground.contains(&Sea)
        && (ground.contains(&Coast) ^ ground.contains(&Ocean))
}

impl GroundArt {
    fn land_sheet(&self, ground: [Ground; 4], tip: Option<Ground>) -> usize {
        if tip.is_none()
            && ground.contains(&Grass)
            && ground.iter().all(|&tile| tile == Grass || tile == Coast)
        {
            return 5;
        }
        let mut best = (0, 0);
        for (index, (_, _, codes)) in LAND_SHEETS.iter().enumerate() {
            // Neither the main cell nor a missing biome patch can use
            // inland XDGP at a four-biome shore, even when scores tie.
            if ground.contains(&Coast) && !codes.contains(&Coast) {
                continue;
            }
            let score = ground.iter().filter(|tile| codes.contains(tile)).count()
                + 5 * usize::from(tip.is_some_and(|tile| codes.contains(&tile)));
            if score > best.1 {
                best = (index, score);
            }
        }
        best.0
    }

    fn rasterize_base(&self, key: Junction) -> Image {
        self.rasterize_cell(key)
    }

    fn land_index(&self, key: Junction, land: [Ground; 4]) -> usize {
        let variant = usize::from(key.variant);
        let ground = key.ground;
        if (16..=18).contains(&variant)
            && ground.contains(&Coast)
            && ground.iter().all(|t| matches!(t, Grass | Coast))
        {
            [1, 3, 4][variant - 16]
        } else if variant == 1
            && let Some(other) = alternate_sheet(key.ground)
        {
            other
        } else {
            self.land_sheet(land, None)
        }
    }

    fn land_cell(
        &self,
        index: usize,
        land: [Ground; 4],
        variant: usize,
        tundra_blend: bool,
    ) -> SheetCell<'_> {
        let codes = LAND_SHEETS[index].2;
        SheetCell::lookup(
            &self.land[index],
            std::array::from_fn(|i| {
                let tile = land[i];
                if index == 5 && tile == Grass {
                    let bit = (variant >> i) & 1;
                    return if touches_coast(land, i) { 1 - bit } else { bit };
                }
                codes
                    .iter()
                    .position(|&code| code == tile)
                    .unwrap_or(usize::from(tundra_blend))
            }),
        )
    }

    fn rasterize_cell(&self, key: Junction) -> Image {
        // Ice is a legacy land marker, not a water depth. Bounded off-map
        // water is supplied by junctions rather than masquerading as Ice.
        let ground = key
            .ground
            .map(|tile| if tile == Ice { Tundra } else { tile });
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

        let main = if pure_water && depths == [1; 4] {
            SheetCell::new(&self.sea, variant / 9, variant % 9)
        } else if pure_water && depths == [2; 4] {
            SheetCell::new(&self.ocean, variant / 9, variant % 9)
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
                self.land_index(key, land)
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
            self.land_cell(index, land, variant, tundra_blend)
        };
        let solid = |cell: SheetCell<'_>, mut sx: usize, mut sy: usize| {
            let mut c = cell.pixel(sx, sy);
            for _ in 0..4 {
                if c[3] != 0 {
                    break;
                }
                sx = if sx < WIDTH / 2 {
                    (sx + 1).min(WIDTH - 1)
                } else {
                    sx.saturating_sub(1)
                };
                sy = if sy < HEIGHT / 2 {
                    (sy + 1).min(HEIGHT - 1)
                } else {
                    sy.saturating_sub(1)
                };
                c = cell.pixel(sx, sy);
            }
            c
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
            let mut color = solid(main, x, y);
            let signed_tip = [-dy - dx.abs(), dx - dy.abs(), dy - dx.abs(), -dx - dy.abs()];
            for (i, distance) in signed_tip.into_iter().enumerate() {
                if !pure_water && matches!(ground[i], Sea | Ocean) {
                    // The land sheet already paints shallow water and the entire
                    // beach. Only introduce deeper water beyond the shoreline.
                    let water_px = solid(land_water_transition, x, y);
                    if water_px[3] != 0 {
                        color = mix(color, water_px, smooth((distance - 0.25) / 0.45));
                    }
                } else if let Some(other) = &patch[i] {
                    let other_px = solid(*other, x, y);
                    if other_px[3] != 0 {
                        let width = if tundra_blend { 0.28 } else { 0.08 };
                        color = mix(color, other_px, smooth(0.5 + distance / width));
                    }
                }
            }
            *pixel = [color[0], color[1], color[2], 255];
        }
        image
    }
}

/// The native polarICEcaps-final sheet has eight 128×64 variants per row.
/// The straight fronts use paired rows, mirrored north/south. Beyond the
/// map, mirror the solid half of the north cap over the decorative ocean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::client) enum PolarCap {
    Front(usize, u8),
    Solid(u8),
}

impl PolarCap {
    fn at(y: i32, height: i32, variant: u8) -> Option<Self> {
        match y {
            0 => Some(Self::Front(0, variant)),
            1 => Some(Self::Front(1, variant)),
            y if y == height - 1 => Some(Self::Front(2, variant)),
            y if y == height - 2 => Some(Self::Front(3, variant)),
            y if !(0..height).contains(&y) => Some(Self::Solid(variant)),
            _ => None,
        }
    }

    // Any of the row's eight cells, fixed by the seed and junction. Civ III
    // Conquests also draws one of eight at random for each polar tile, and
    // the ice in every cell meets every possible neighbor.
    fn variant(seed: u64, index: usize) -> u8 {
        super::art_variant(seed, index, 0x706f6c6172, 8) as u8
    }

    fn paint(self, sheet: &Image, ocean: &mut Image) {
        let (row, col) = match self {
            Self::Front(row, variant) => (row, usize::from(variant)),
            // A pool in the first cell reaches the line it is mirrored on,
            // which left a green dash in the solid ice.
            Self::Solid(variant) => (0, usize::from(variant).max(1)),
        };
        let cell = SheetCell::new(sheet, row, col);
        for (index, pixel) in ocean.get_image_data_mut().iter_mut().enumerate() {
            let y = (index / CELL_W).saturating_sub(1).clamp(1, HEIGHT - 2);
            let half = (2 * y.min(HEIGHT - 1 - y)).saturating_sub(1).max(1);
            let x = (index % CELL_W)
                .saturating_sub(1)
                .clamp(64 - half, 63 + half);
            let sy = if matches!(self, Self::Solid(_)) {
                y.min(HEIGHT - 1 - y)
            } else {
                y
            };
            let ice = cell.pixel(x, sy);
            // polarICEcaps-final.pcx bakes an opaque water tint (e.g. green-teal
            // in Civ3, dark blue in Snoopy) around the front rows, which creates a
            // hard diamond seam against the real wCSO/wSSS/wOOO water below. Keep
            // bright ice pixels opaque, and fade water-tinted pixels near the edge.
            let mut alpha = f32::from(ice[3]) / 255.;
            if matches!(self, Self::Front(1 | 3, _)) {
                let ice_factor = smooth((f32::from(ice[0]) - 80.0) / 80.0);
                let rim = 1.0
                    - ((2.0 * x as f32 - 127.0).abs() / 128.0
                        + (2.0 * y as f32 - 63.0).abs() / 64.0);
                let edge_fade = smooth(rim / 0.35);
                alpha *= ice_factor.max(edge_fade);
            }
            *pixel = mix(*pixel, ice, alpha);
            pixel[3] = 255;
        }
    }
}

type CornerKey = (Junction, Option<PolarCap>);

// Slots never move within an atlas. Even counting every combination of four
// ground types, all variants and water-only cap keys fits in u16 pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    page: u16,
    cell: u8,
}

impl Slot {
    fn new(index: usize) -> Self {
        Self {
            page: u16::try_from(index / (PAGE * PAGE)).expect("ground atlas page"),
            cell: u8::try_from(index % (PAGE * PAGE)).expect("ground atlas cell"),
        }
    }
}

/// A chunk can outlive a tileset or be drawn with different review assets.
/// Cache only the most recent atlas's slots and retain the original keys.
#[derive(Debug)]
pub(in crate::client) struct GroundCorners {
    keys: [CornerKey; 4],
    resolved: Cell<Option<(usize, [Slot; 4])>>,
}

impl PartialEq for GroundCorners {
    fn eq(&self, other: &Self) -> bool {
        self.keys == other.keys
    }
}

impl GroundCorners {
    fn slots(&self, atlas_id: usize, resolve: impl FnMut(CornerKey) -> Slot) -> [Slot; 4] {
        if let Some((id, slots)) = self.resolved.get()
            && id == atlas_id
        {
            return slots;
        }
        let slots = self.keys.map(resolve);
        self.resolved.set(Some((atlas_id, slots)));
        slots
    }
}

// Every atlas page shares the same UVs. Keep one template per cell and
// orientation, independent of camera, zoom, map size and atlas lifetime.
#[derive(Clone, Copy)]
struct CornerVertex {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
}

type CellGeometry = [[CornerVertex; 4]; 4];
static GEOMETRY: LazyLock<[CellGeometry; PAGE * PAGE]> = LazyLock::new(|| {
    std::array::from_fn(|cell| {
        let (left, top) = (cell % PAGE * CELL_W, cell / PAGE * CELL_H);
        std::array::from_fn(|side| {
            let (sx, sy) = SIDES[side];
            [(0., 0.), (0.25, -0.25), (0., -0.5), (-0.25, -0.25)].map(|(mut x, mut y)| {
                for _ in 0..side {
                    (x, y) = (-y, x);
                }
                let u = (left as f32 + 1.0 + (0.5 + x - sx as f32 * 0.5) * WIDTH as f32)
                    / (PAGE * CELL_W) as f32;
                let v = (top as f32 + 1.0 + (0.5 + y - sy as f32 * 0.5) * HEIGHT as f32)
                    / (PAGE * CELL_H) as f32;
                CornerVertex { x, y, u, v }
            })
        })
    })
});

#[derive(Default)]
struct Atlas {
    cells: HashMap<CornerKey, usize>,
    pages: Vec<Mesh>,
    warmed: usize,
}

impl Atlas {
    // Never allocate a page speculatively. Across this atlas's lifetime, limit
    // all speculative insertions together to at most one page worth of cells.
    fn can_warm(&self) -> bool {
        self.warmed < PAGE * PAGE && !self.cells.len().is_multiple_of(PAGE * PAGE)
    }
}

/// The ground tiles and the atlas of the corner junctions drawn from them.
pub(super) struct BaseTerrain {
    art: GroundArt,
    pub(super) biome_hills: bool,
    polar: Option<Image>,
    atlas_id: usize,
    atlas: RefCell<Atlas>,
}

impl BaseTerrain {
    pub(super) fn load(theme: &Theme) -> AssetResult<Self> {
        let required = |key: &str, file: &str, size| theme.required_terrain_sheet(key, file, size);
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
        let mut polar = theme.image(
            "polar",
            "Terrain/polarICEcaps-final.png",
            (1024, 256),
            false,
        )?;
        if let Some(sheet) = &mut polar {
            prepare_keyed_overlay(sheet);
        }
        static NEXT_ATLAS: AtomicUsize = AtomicUsize::new(0);
        Ok(Self {
            art,
            atlas_id: NEXT_ATLAS.fetch_add(1, Ordering::Relaxed),
            biome_hills: theme.paths.contains_key("hills-plains"),
            polar,
            atlas: RefCell::default(),
        })
    }

    fn resolve(&self, atlas: &mut Atlas, (key, cap): CornerKey, event: CacheEvent) -> Slot {
        let cap = cap.filter(|_| self.polar.is_some());
        let next = atlas.cells.len();
        let index = *atlas.cells.entry((key, cap)).or_insert(next);
        let slot = Slot::new(index);
        if index != next {
            return slot;
        }
        let page = usize::from(slot.page);
        let cell = usize::from(slot.cell);
        let (left, top) = (cell % PAGE * CELL_W, cell / PAGE * CELL_H);
        if page == atlas.pages.len() {
            let image =
                Image::gen_image_color((PAGE * CELL_W) as u16, (PAGE * CELL_H) as u16, BLANK);
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Nearest);
            atlas.pages.push(Mesh {
                vertices: Vec::new(),
                indices: Vec::new(),
                texture: Some(texture),
            });
        }
        let mesh = &mut atlas.pages[page];
        cache_event(event);
        let mut image = self.art.rasterize_base(key);
        if let (Some(cap), Some(sheet)) = (cap, self.polar.as_ref()) {
            cap.paint(sheet, &mut image);
        }
        mesh.texture.as_ref().unwrap().update_part(
            &image,
            left as i32,
            top as i32,
            CELL_W as i32,
            CELL_H as i32,
        );
        slot
    }

    fn queue_corner(mesh: &mut Mesh, geometry: &[CornerVertex; 4], center: Vec2, size: Vec2) {
        if mesh_is_full(mesh) {
            draw_mesh(mesh);
            mesh.vertices.clear();
            mesh.indices.clear();
        }
        let base = mesh.vertices.len() as u16;
        for &CornerVertex { x, y, u, v } in geometry {
            mesh.vertices.push(Vertex::new(
                center.x + x * size.x,
                center.y + y * size.y,
                0.0,
                u,
                v,
                WHITE,
            ));
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn flush_batch(&self) {
        let mut atlas = self.atlas.borrow_mut();
        for mesh in &mut atlas.pages {
            if !mesh.indices.is_empty() {
                draw_mesh(mesh);
                mesh.vertices.clear();
                mesh.indices.clear();
            }
        }
    }

    fn junctions(game: &Game, x: i32, y: i32, biome_hills: bool) -> GroundCorners {
        let wrap = game.sim.map_wrap();
        let px = 2 * x + y.rem_euclid(2);

        let ground = |gx: i32, gy: i32| {
            wrap.normalize(gx.div_euclid(2), gy)
                .map_or(Ocean, |(nx, ny)| repeats::ground(game, nx, ny, biome_hills))
        };
        // A tile's four corner junctions share the center and four diagonal
        // neighbors; sample the 9 distinct tiles once instead of 16 lookups.
        let c = ground(px, y);
        let nn = ground(px, y - 2);
        let ne = ground(px + 1, y - 1);
        let ee = ground(px + 2, y);
        let se = ground(px + 1, y + 1);
        let ss = ground(px, y + 2);
        let sw = ground(px - 1, y + 1);
        let ww = ground(px - 2, y);
        let nw = ground(px - 1, y - 1);
        let corner_tiles = [
            [nn, ne, c, nw],
            [ne, ee, se, c],
            [c, se, ss, sw],
            [nw, c, sw, ww],
        ];
        let keys = std::array::from_fn(|side| {
            let tiles = corner_tiles[side];
            let (dx, dy) = SIDES[side];
            let jx = (px + dx).rem_euclid(2 * wrap.width());
            let jy = y + dy;
            // The southern tile stores the native junction texture.
            let index = (jy + 1) * wrap.width() + jx.div_euclid(2);
            // Bake the cap into water before fog and units. Keep the water's
            // own variant separate from the polar ice cell variant so row 1
            // never gets clamped to row 0 of wSSS/wOOO.
            let cap = if tiles.into_iter().all(is_water) {
                PolarCap::at(
                    jy,
                    wrap.height(),
                    PolarCap::variant(game.world_seed(), index as usize),
                )
            } else {
                None
            };
            let variant =
                repeats::variant(game.world_seed(), index as usize, jy, wrap.height(), tiles);
            (
                Junction {
                    ground: tiles,
                    variant,
                },
                cap,
            )
        });
        GroundCorners {
            keys,
            resolved: Cell::default(),
        }
    }

    fn queue_base(&self, game: &Game, x: i32, y: i32, center: Vec2, size: Vec2) {
        self.queue_junctions(&Self::junctions(game, x, y, self.biome_hills), center, size);
    }
    fn queue_junctions(&self, corners: &GroundCorners, center: Vec2, size: Vec2) {
        #[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
        {
            let (key, cap) = corners.keys[1];
            let cap = cap.filter(|_| self.polar.is_some());
            crate::client::island::showcase::record(center + Vec2::new(size.x * 0.5, 0.), || {
                match cap {
                    Some(PolarCap::Front(row, variant)) => format!("polar {row} {variant}"),
                    _ => format!("ground {:?} {}", key.ground, key.variant),
                }
            });
        }
        let mut atlas = self.atlas.borrow_mut();
        let slots = corners.slots(self.atlas_id, |key| {
            self.resolve(&mut atlas, key, CacheEvent::Ground)
        });
        let geometry = &*GEOMETRY;
        for (side, slot) in slots.into_iter().enumerate() {
            Self::queue_corner(
                &mut atlas.pages[usize::from(slot.page)],
                &geometry[usize::from(slot.cell)][side],
                center,
                size,
            );
        }
    }

    fn draw_base(&self, game: &Game, x: i32, y: i32, center: Vec2, size: Vec2) {
        self.queue_base(game, x, y, center, size);
        self.flush_batch();
    }
}

impl ArtTileset {
    pub(in crate::client) fn junctions(
        game: &Game,
        x: i32,
        y: i32,
        biome_hills: bool,
    ) -> GroundCorners {
        BaseTerrain::junctions(game, x, y, biome_hills)
    }

    pub(in crate::client) fn prewarm_ground(&self, game: &Game, x: i32, y: i32) {
        let mut atlas = self.ground.atlas.borrow_mut();
        if !atlas.can_warm() {
            return;
        }
        let corners = BaseTerrain::junctions(game, x, y, self.ground.biome_hills);
        for (key, cap) in corners.keys {
            let key = (key, cap.filter(|_| self.ground.polar.is_some()));
            if !atlas.cells.contains_key(&key) {
                self.ground
                    .resolve(&mut atlas, key, CacheEvent::PrefetchedGround);
                atlas.warmed += 1;
                break;
            }
        }
    }

    pub(in crate::client) fn queue_junctions(
        &self,
        corners: &GroundCorners,
        center: Vec2,
        size: Vec2,
    ) {
        self.ground.queue_junctions(corners, center, size);
    }

    pub(in crate::client) fn queue_base(
        &self,
        game: &Game,
        x: i32,
        y: i32,
        center: Vec2,
        size: Vec2,
    ) {
        self.ground.queue_base(game, x, y, center, size)
    }

    pub(in crate::client) fn flush_base_batch(&self) {
        self.ground.flush_batch()
    }

    pub(in crate::client) fn draw_base(
        &self,
        game: &Game,
        x: i32,
        y: i32,
        center: Vec2,
        size: Vec2,
    ) {
        self.ground.draw_base(game, x, y, center, size)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HEIGHT, WIDTH};
    use super::Ground::{Coast, Desert, Grass, Ice, Ocean, Plains, Sea, Tundra};
    use super::{CELL_W, GroundArt, Junction};
    use crate::client::{BLACK, BLUE, Color, DARKBLUE, GREEN, Image};

    #[test]
    fn speculative_uploads_require_an_open_page_and_budget() {
        use super::{Atlas, PAGE};
        let mut atlas = Atlas::default();
        assert!(!atlas.can_warm());
        for i in 0..PAGE * PAGE {
            let key = Junction {
                ground: [Grass; 4],
                variant: i as u8,
            };
            atlas.cells.insert((key, None), i);
            assert_eq!(atlas.can_warm(), i + 1 < PAGE * PAGE);
        }
        atlas.cells.retain(|_, i| *i == 0);
        atlas.warmed = PAGE * PAGE;
        assert!(!atlas.can_warm());
    }

    #[test]
    fn resolved_corners_belong_to_the_atlas_that_assigned_them() {
        use super::{GroundCorners, Slot};
        let corners = GroundCorners {
            keys: std::array::from_fn(|i| {
                (
                    Junction {
                        ground: [Sea; 4],
                        variant: i as u8,
                    },
                    None,
                )
            }),
            resolved: Default::default(),
        };
        let first = corners.slots(1, |(key, _)| Slot::new(key.variant.into()));
        assert_eq!(corners.slots(1, |_| panic!("warm atlas lookup")), first);
        let second = corners.slots(2, |(key, _)| {
            Slot::new(super::PAGE * super::PAGE + usize::from(key.variant))
        });
        assert_ne!(first, second);
        assert_eq!(second[3], Slot { page: 1, cell: 3 });
        assert_eq!(corners.slots(2, |_| panic!("warm atlas lookup")), second);
    }

    #[test]
    fn atlas_template_positions_and_uvs_match_each_rotated_diamond() {
        use super::{CELL_H, GEOMETRY, PAGE, SIDES};
        for (cell, sides) in GEOMETRY.iter().enumerate() {
            for (side, vertices) in sides.iter().enumerate() {
                let (sx, sy) = SIDES[side];
                let (dx, dy) = (sx as f32 * 0.25, sy as f32 * 0.25);
                let points = [
                    (0., 0.),
                    (dx - dy, dy + dx),
                    (2. * dx, 2. * dy),
                    (dx + dy, dy - dx),
                ];
                for (vertex, (x, y)) in vertices.iter().zip(points) {
                    assert_eq!((vertex.x, vertex.y), (x, y));
                    let px = (cell % PAGE * CELL_W + 1) as f32 + (0.5 + x - 2. * dx) * WIDTH as f32;
                    let py =
                        (cell / PAGE * CELL_H + 1) as f32 + (0.5 + y - 2. * dy) * HEIGHT as f32;
                    assert_eq!(vertex.u, px / (PAGE * CELL_W) as f32);
                    assert_eq!(vertex.v, py / (PAGE * CELL_H) as f32);
                }
            }
        }
    }

    #[test]
    fn neighboring_junctions_do_not_lock_into_alternating_sequences() {
        for (ground, count) in [([Grass, Plains, Grass, Plains], 2), ([Plains; 4], 3)] {
            let pick = |i| super::ground_variant(17, i, ground);
            for step in [1, 2, 60, 80, 100, 130, 160, 320] {
                let matches = (0..8192).filter(|&i| pick(i) == pick(i + step)).count();
                assert!(
                    (matches * count).abs_diff(8192) < 700,
                    "{ground:?} step {step}"
                );
            }
            assert!((0..64).any(|i| pick(i) != super::ground_variant(17 + (1 << 32), i, ground)));
        }
    }

    #[test]
    fn mixed_shores_keep_the_painted_beach_instead_of_a_water_diamond() {
        let sheet = |color| Image::gen_image_color(1152, 576, color);
        let mut art = GroundArt {
            land: vec![sheet(GREEN); 6],
            water: sheet(BLUE),
            sea: sheet(DARKBLUE),
            ocean: sheet(BLACK),
        };
        art.land[0] = sheet(BLACK); // inland XDGP
        for mut ground in [
            [Coast, Grass, Grass, Grass],
            [Coast, Desert, Grass, Plains],
            [Coast, Tundra, Plains, Grass],
        ] {
            for _ in 0..4 {
                // The final rim may legitimately use inland art between two dry corners.
                let image = art.rasterize_cell(Junction { ground, variant: 0 });
                assert!(
                    image
                        .get_image_data()
                        .iter()
                        .all(|p| *p == art.land[1].get_image_data()[0]),
                    "{ground:?}"
                );
                ground.rotate_right(1);
            }
        }
        for depth in [Sea, Ocean] {
            let image = art.rasterize_base(Junction {
                ground: [depth, Grass, Grass, Grass],
                variant: 0,
            });
            assert_eq!(
                image.get_image_data()[33 * CELL_W + 65],
                art.land[1].get_image_data()[0]
            );
            assert_eq!(
                image.get_image_data()[6 * CELL_W + 65],
                art.water.get_image_data()[0]
            );
        }
    }

    #[test]
    fn coastal_grass_uses_the_matching_xggc_beach_code() {
        let sheet = || Image::gen_image_color(1152, 576, BLACK);
        let art = GroundArt {
            land: vec![sheet(); 6],
            water: sheet(),
            sea: sheet(),
            ocean: sheet(),
        };
        for bits in 1..15 {
            let ground = std::array::from_fn(|i| if bits & (1 << i) == 0 { Grass } else { Coast });
            for rank in 0..super::grass_codes(ground) {
                let variant = super::variant_at(ground, rank);
                let cell = art.land_cell(5, ground, variant.into(), false);
                let codes = std::array::from_fn(|i| {
                    if ground[i] == Coast {
                        2
                    } else if ground[(i + 1) % 4] == Coast || ground[(i + 3) % 4] == Coast {
                        1
                    } else {
                        usize::from(rank)
                    }
                });
                assert_eq!(
                    cell.offset,
                    super::SheetCell::lookup(&art.land[5], codes).offset
                );
            }
        }
    }

    #[test]
    fn water_uses_all_native_cells_and_varies_only_compatible_ridges() {
        use super::ground_variant;
        for depth in [Sea, Ocean] {
            let mut used = [false; 81];
            for index in 0..4096 {
                used[usize::from(ground_variant(42, index, [depth; 4]))] = true;
            }
            assert!(used.into_iter().all(|present| present));
            assert!(
                (0..128).any(|i| ground_variant(42, i, [depth; 4])
                    != ground_variant(42, 65536 + i, [depth; 4]))
            );
        }
        assert_eq!(super::variant_count([Sea, Ocean, Sea, Sea]), 1);
        assert_eq!(super::variant_count([Coast, Ocean, Sea, Sea]), 1);
    }

    #[test]
    fn grass_variants_use_both_codes_and_preserve_coast() {
        use super::ground_variant;
        let mut used = [false; 20];
        for index in 0..1024 {
            let variant = ground_variant(42, index, [Grass; 4]);
            used[usize::from(variant)] = true;
            let shore = ground_variant(42, index, [Grass, Coast, Grass, Coast]);
            assert!(matches!(shore, 0 | 16..=18));
        }
        assert!(used.into_iter().all(|present| present));
    }

    #[test]
    fn polar_fronts_are_mirrored_and_transparency_preserves_ocean() {
        use super::{CELL_H, PolarCap};
        let mut sheet = Image::gen_image_color(1024, 256, Color::from_rgba(255, 0, 255, 255));
        for row in 0..4 {
            for col in 0..8 {
                sheet.get_image_data_mut()[(row * HEIGHT + 12) * 1024 + col * WIDTH + 64] =
                    [200 + row as u8, 224, 248 + col as u8, 255];
            }
        }
        super::prepare_keyed_overlay(&mut sheet);
        for (y, row) in [(0, 0), (1, 1), (59, 2), (58, 3), (-1, 0), (60, 0)] {
            for col in 0..8 {
                let mut water = Image::gen_image_color(CELL_W as u16, CELL_H as u16, BLUE);
                let original = water.get_image_data()[0];
                PolarCap::at(y, 60, col as u8)
                    .unwrap()
                    .paint(&sheet, &mut water);
                // Solid ice skips the first cell, whose pool meets the fold.
                let cell = if (0..60).contains(&y) {
                    col
                } else {
                    col.max(1)
                };
                assert_eq!(
                    water.get_image_data()[13 * CELL_W + 65],
                    [200 + row, 224, 248 + cell as u8, 255]
                );
                assert_eq!(water.get_image_data()[0], original);
            }
        }
        assert!((2..58).all(|y| PolarCap::at(y, 60, 0).is_none()));
        // Even one row of a Tiny map varies, on odd and even rows alike.
        for row in 0..62 {
            let variants: std::collections::BTreeSet<_> = (0..30)
                .map(|x| PolarCap::variant(42, row * 30 + x))
                .collect();
            assert!(variants.iter().all(|&v| v < 8));
            assert!(variants.len() >= 6);
        }
        let used: std::collections::BTreeSet<_> =
            (0..60).map(|index| PolarCap::variant(42, index)).collect();
        assert_eq!(used.len(), 8);
        assert!((0..60).any(|i| PolarCap::variant(42, i) != PolarCap::variant(43, i)));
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
}
