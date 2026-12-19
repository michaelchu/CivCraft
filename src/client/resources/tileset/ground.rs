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
use std::{cell::RefCell, collections::HashMap};

mod repeats;
pub(in crate::client) use repeats::Pattern as GroundPattern;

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
struct Junction {
    ground: [Ground; 4],
    variant: u8,
}

// Native variant indices stop at 80. Layouts with only one source
// can also borrow a reflected interior without moving the shared rim.
const REFLECT_X: u8 = 1;
const REFLECT_Y: u8 = 2;
const REFLECTED: u8 = 0x80;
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

/// The corners whose variant bit marks a wide beach.
fn wide_corners(tiles: [Ground; 4], variant: u8) -> u8 {
    if variant >= 16 || !tiles.iter().all(|t| matches!(t, Grass | Coast)) {
        return 0;
    }
    (0..4)
        .filter(|&i| tiles[i] == Grass && touches_coast(tiles, i))
        .fold(0, |mask, i| mask | variant & 1 << i)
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

    fn interior(&self, key: Junction) -> Option<SheetCell<'_>> {
        // Preserve the canonical diamond rim when borrowing an interior.
        // The first 16 grass variants use the two native XGGC codes.
        let borrowed = match (key.ground, key.variant) {
            ([Coast, Coast, Coast, Coast], v @ 1..=5) => {
                Some(([1, 2, 3, 4, 5][usize::from(v - 1)], 2))
            }
            ([Plains, Plains, Plains, Plains], 1) => Some((2, 1)),
            ([Plains, Plains, Plains, Plains], 2) => Some((3, 0)),
            ([Desert, Desert, Desert, Desert], v @ 1..=2) => Some((usize::from(v), 0)),
            ([Grass, Grass, Grass, Grass], v @ 16..=19) => {
                Some(([0, 1, 3, 4][usize::from(v - 16)], 1))
            }
            _ => None,
        };
        let (sheet, code) = borrowed?;
        Some(SheetCell::lookup(&self.land[sheet], [code; 4]))
    }

    // Sample the same interior for atlas baking and the repeat detector.
    // Mirror the source corner codes first so the two depths never swap.
    fn ridge_interior(&self, key: Junction) -> impl Fn(usize, usize) -> [u8; 4] + '_ {
        let codes = key.ground.map(water_depth);
        let native = SheetCell::lookup(&self.water, codes);
        let mut other = codes;
        let flip_x = key.variant & REFLECT_X != 0;
        let flip_y = key.variant & REFLECT_Y != 0;
        if flip_x {
            other.swap(1, 3);
        }
        if flip_y {
            other.swap(0, 2);
        }
        let alternate = SheetCell::lookup(&self.water, other);
        let low = *codes.iter().min().unwrap();
        let shallow = SheetCell::lookup(&self.water, [low; 4]);
        let deep = SheetCell::lookup(&self.water, [low + 1; 4]);
        let [n, e, s, w] = codes.map(|c| (c - low) as f32);
        let phase = f32::from(key.variant) * 2.4;
        // Offshore transitions already have much less contrast than
        // the coastal drop-off. Preserve that detail when mixing.
        let fades = if low == 0 {
            [0., -0.22, 0.35, 0.12, 0.52, -0.14, 0.04, 0.39]
        } else {
            [0., -0.42, 0.18, -0.10, 0.32, -0.30, -0.18, 0.06]
        };
        let fade = fades[usize::from(key.variant)];
        move |x, y| {
            if key.variant == 0 {
                return native.pixel(x, y);
            }
            let u = (x as f32 + 0.5) / 64. - 1.;
            let v = (y as f32 + 0.5) / 32. - 1.;
            // Taper the displacement before the diamond rim. Limit the sum
            // of both offsets to less than the remaining distance to it.
            let strength = (1. - u.abs() - v.abs()).clamp(0., 0.5);
            let px = x as f32 + 17. * strength * (phase + 5. * v + 2. * u).sin();
            let py = y as f32 + 9. * strength * (phase + 5. * u - 2. * v).cos();
            let (ix, iy) = (px as usize, py as usize);
            let sample = |a, b| {
                let ax = if flip_x { WIDTH - 1 - a } else { a };
                let ay = if flip_y { HEIGHT - 1 - b } else { b };
                mix(native.pixel(a, b), alternate.pixel(ax, ay), 0.92)
            };
            let row = |j| mix(sample(ix, j), sample(ix + 1, j), px.fract());
            let ridge = mix(row(iy), row(iy + 1), py.fract());
            // Soften some sections with water from the same tileset.
            // Interpolate depths in diamond coordinates, keeping both sides.
            let a = (1. + u + v) * 0.5;
            let b = (1. - u + v) * 0.5;
            let depth = (n * (1. - a) + e * a) * (1. - b) + (w * (1. - a) + s * a) * b;
            let water = mix(
                shallow.pixel(x, y),
                deep.pixel(x, y),
                smooth((depth - 0.25) * 2.),
            );
            // Negative weights deepen only the painted relief, avoiding
            // a tile-shaped change in brightness across clear water.
            mix(ridge, water, fade)
        }
    }

    fn rasterize_base(&self, key: Junction) -> Image {
        if key.variant & REFLECTED != 0 {
            let mut image = self.rasterize_base(Junction { variant: 0, ..key });
            let mut ground = key.ground;
            let flip_x = key.variant & REFLECT_X != 0;
            let flip_y = key.variant & REFLECT_Y != 0;
            if flip_x {
                ground.swap(1, 3);
            }
            if flip_y {
                ground.swap(0, 2);
            }
            let other = self.rasterize_cell(Junction { ground, variant: 0 });
            Self::blend_interior(&mut image, |x, y| {
                let x = if flip_x { WIDTH - 1 - x } else { x };
                let y = if flip_y { HEIGHT - 1 - y } else { y };
                other.get_image_data()[(y + 1) * CELL_W + x + 1]
            });
            return image;
        }
        let mut image = self.rasterize_cell(key);
        if key.variant != 0 && water_ridge(key.ground) {
            Self::blend_interior(&mut image, self.ridge_interior(key));
            return image;
        }
        if let Some(interior) = self.interior(key) {
            Self::blend_interior(&mut image, |x, y| interior.pixel(x, y));
            return image;
        }
        if key.ground.iter().all(|&ground| ground == key.ground[0])
            || key.ground.iter().all(|&ground| is_water(ground))
        {
            return image;
        }
        // A junction's remote corners may require another atlas. Along a
        // shared edge, however, both junctions must use only its two endpoints.
        // Blend a narrow rim from that canonical two-terrain cell so changing
        // either remote corner cannot cut a different biome into the edge.
        // Soften the interior of dry-land transitions with the native
        // corner textures. Keep the painted shoreline and all four rims.
        let soil = key
            .ground
            .iter()
            .all(|t| matches!(t, Grass | Plains | Desert))
            .then(|| self.rasterize_land_blend(key.ground));
        // The rim keeps the beach style of the edge's grass tile.
        let wide = wide_corners(key.ground, key.variant);
        let edges = [[0, 1, 1, 0], [1, 1, 2, 2], [3, 2, 2, 3], [0, 0, 3, 3]];
        let rims = edges.map(|corners: [usize; 4]| {
            let ground = corners.map(|i| key.ground[i]);
            let variant = (0..4)
                .filter(|&i| wide >> corners[i] & 1 != 0 && touches_coast(ground, i))
                .fold(0, |mask, i| mask | 1 << i);
            self.rasterize_cell(Junction { ground, variant })
        });
        for (index, pixel) in image.get_image_data_mut().iter_mut().enumerate() {
            let y = (index / CELL_W).saturating_sub(1).clamp(1, HEIGHT - 2);
            let half = (2 * y.min(HEIGHT - 1 - y)).saturating_sub(1).max(1);
            let x = (index % CELL_W)
                .saturating_sub(1)
                .clamp(64 - half, 63 + half);
            let dx = (x as f32 + 0.5) / 64.0 - 1.0;
            let dy = (y as f32 + 0.5) / 32.0 - 1.0;
            if let Some(soil) = &soil {
                let weight = 0.36 * smooth((0.95 - dx.abs() - dy.abs()) / 0.25);
                *pixel = mix(*pixel, soil.get_image_data()[index], weight);
            }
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

    fn blend_interior(image: &mut Image, sample: impl Fn(usize, usize) -> [u8; 4]) {
        for y in 1..HEIGHT - 1 {
            for x in 1..WIDTH - 1 {
                let dx = ((x as f32 + 0.5) / 64.0 - 1.0).abs();
                let dy = ((y as f32 + 0.5) / 32.0 - 1.0).abs();
                let weight = smooth((0.90 - dx - dy) / 0.25);
                if weight > 0.0 {
                    let pixel = &mut image.get_image_data_mut()[(y + 1) * CELL_W + x + 1];
                    *pixel = mix(*pixel, sample(x, y), weight);
                }
            }
        }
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
                if !pure_water && matches!(ground[i], Sea | Ocean) {
                    // The land sheet already paints shallow water and the entire
                    // beach. Only introduce deeper water beyond the shoreline.
                    color = mix(
                        color,
                        land_water_transition.pixel(x, y),
                        smooth((distance - 0.25) / 0.45),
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

/// The native polarICEcaps-final sheet has eight 128×64 variants per row.
/// The straight fronts use paired rows, mirrored north/south. Beyond the
/// map, mirror the solid half of the north cap over the decorative ocean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum PolarCap {
    Front(usize),
    Solid,
}

impl PolarCap {
    fn at(y: i32, height: i32) -> Option<Self> {
        match y {
            0 => Some(Self::Front(0)),
            1 => Some(Self::Front(1)),
            y if y == height - 1 => Some(Self::Front(2)),
            y if y == height - 2 => Some(Self::Front(3)),
            y if !(0..height).contains(&y) => Some(Self::Solid),
            _ => None,
        }
    }

    // Any of the row's eight cells, fixed by the seed and junction. Civ III
    // Conquests also draws one of eight at random for each polar tile, and
    // the ice in every cell meets every possible neighbor.
    fn variant(seed: u64, index: usize) -> u8 {
        super::art_variant(seed, index, 0x706f6c6172, 8) as u8
    }

    fn paint(self, sheet: &Image, variant: usize, ocean: &mut Image) {
        let (row, col) = match self {
            Self::Front(row) => (row, variant),
            // A pool in the first cell reaches the line it is mirrored on,
            // which left a green dash in the solid ice.
            Self::Solid => (0, variant.max(1)),
        };
        let cell = SheetCell::new(sheet, row, col);
        for (index, pixel) in ocean.get_image_data_mut().iter_mut().enumerate() {
            let y = (index / CELL_W).saturating_sub(1).clamp(1, HEIGHT - 2);
            let half = (2 * y.min(HEIGHT - 1 - y)).saturating_sub(1).max(1);
            let x = (index % CELL_W)
                .saturating_sub(1)
                .clamp(64 - half, 63 + half);
            let sy = if self == Self::Solid {
                y.min(HEIGHT - 1 - y)
            } else {
                y
            };
            let ice = cell.pixel(x, sy);
            *pixel = mix(*pixel, ice, f32::from(ice[3]) / 255.);
            pixel[3] = 255;
        }
    }
}

#[derive(Default)]
struct Atlas {
    cells: HashMap<(Junction, Option<PolarCap>), usize>,
    pages: Vec<Mesh>,
}

/// The ground tiles and the atlas of the corner junctions drawn from them.
pub(super) struct BaseTerrain {
    art: GroundArt,
    biome_hills: bool,
    polar: Option<Image>,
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
        Ok(Self {
            art,
            biome_hills: theme.paths.contains_key("hills-plains"),
            polar,
            atlas: RefCell::default(),
        })
    }

    fn queue_corner(
        &self,
        key: Junction,
        cap: Option<PolarCap>,
        side: usize,
        center: Vec2,
        size: Vec2,
    ) {
        let mut atlas = self.atlas.borrow_mut();
        let next = atlas.cells.len();
        let index = *atlas.cells.entry((key, cap)).or_insert(next);
        let page = index / (PAGE * PAGE);
        let cell = index % (PAGE * PAGE);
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
        if index == next {
            let mut image = self.art.rasterize_base(key);
            if let (Some(cap), Some(sheet)) = (cap, self.polar.as_ref()) {
                cap.paint(sheet, usize::from(key.variant), &mut image);
            }
            mesh.texture.as_ref().unwrap().update_part(
                &image,
                left as i32,
                top as i32,
                CELL_W as i32,
                CELL_H as i32,
            );
        }
        if mesh_is_full(mesh) {
            draw_mesh(mesh);
            mesh.vertices.clear();
            mesh.indices.clear();
        }
        let base = mesh.vertices.len() as u16;
        let (sx, sy) = SIDES[side];
        for (mut x, mut y) in [(0.0, 0.0), (0.25, -0.25), (0.0, -0.5), (-0.25, -0.25)] {
            for _ in 0..side {
                (x, y) = (-y, x);
            }
            let u = (left as f32 + 1.0 + (0.5 + x - sx as f32 * 0.5) * WIDTH as f32)
                / (PAGE * CELL_W) as f32;
            let v = (top as f32 + 1.0 + (0.5 + y - sy as f32 * 0.5) * HEIGHT as f32)
                / (PAGE * CELL_H) as f32;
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

    fn junctions(&self, game: &Game, x: i32, y: i32) -> [(Junction, Option<PolarCap>); 4] {
        let wrap = game.sim.map_wrap();
        let px = 2 * x + y.rem_euclid(2);
        let mut pattern = game.presentation.ground_pattern.borrow_mut();
        pattern.prepare(game, &self.art, self.biome_hills);
        let ground = |gx: i32, gy: i32| {
            wrap.normalize(gx.div_euclid(2), gy)
                .map_or(Ocean, |(nx, ny)| pattern.ground[wrap.index(nx, ny)])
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
        std::array::from_fn(|side| {
            let tiles = corner_tiles[side];
            let (dx, dy) = SIDES[side];
            let jx = (px + dx).rem_euclid(2 * wrap.width());
            let jy = y + dy;
            // Bake the cap into water before fog and units. The southern
            // tip of a northern junction can already be shelf water, and
            // vice versa. Never cover an adjacent land tile.
            let cap = PolarCap::at(jy, wrap.height())
                .filter(|_| self.polar.is_some() && tiles.into_iter().all(is_water));
            // The southern tile stores the native junction texture.
            let index = (jy + 1) * wrap.width() + jx.div_euclid(2);
            let variant = if cap.is_some() {
                PolarCap::variant(game.world_seed(), index as usize)
            } else {
                if (2..wrap.height()).contains(&(jy + 1)) {
                    pattern.variants[index as usize]
                } else {
                    ground_variant(game.world_seed(), index as usize, tiles)
                }
            };
            (
                Junction {
                    ground: tiles,
                    variant,
                },
                cap,
            )
        })
    }

    fn queue_base(&self, game: &Game, x: i32, y: i32, center: Vec2, size: Vec2) {
        for (side, (key, cap)) in self.junctions(game, x, y).into_iter().enumerate() {
            #[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
            if side == 1 {
                crate::client::island::showcase::record(
                    center + Vec2::new(size.x * 0.5, 0.),
                    || match cap {
                        Some(PolarCap::Front(row)) => format!("polar {row} {}", key.variant),
                        _ => format!("ground {:?} {}", key.ground, key.variant),
                    },
                );
            }
            self.queue_corner(key, cap, side, center, size);
        }
    }

    fn draw_base(&self, game: &Game, x: i32, y: i32, center: Vec2, size: Vec2) {
        self.queue_base(game, x, y, center, size);
        self.flush_batch();
    }
}

impl ArtTileset {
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
    use super::{CELL_W, GroundArt, Junction, LAND_SHEETS};
    use crate::client::{BLACK, BLUE, Color, DARKBLUE, GREEN, Image, WHITE};

    #[test]
    fn alternate_transitions_keep_the_same_four_edges() {
        let sheet = |color| Image::gen_image_color(1152, 576, color);
        let art = GroundArt {
            land: (0..6)
                .map(|i| sheet(Color::from_rgba(20 + i * 35, 90, 40, 255)))
                .collect(),
            water: sheet(BLUE),
            sea: sheet(DARKBLUE),
            ocean: sheet(BLACK),
        };
        for (a, b) in [
            (Grass, Plains),
            (Grass, Desert),
            (Plains, Desert),
            (Desert, Coast),
            (Plains, Coast),
        ] {
            for bits in 1..15 {
                let ground = std::array::from_fn(|i| if bits & (1 << i) == 0 { a } else { b });
                let alt = super::alternate_sheet(ground).unwrap();
                assert_ne!(art.land_sheet(ground, None), alt);
                assert!(ground.iter().all(|t| LAND_SHEETS[alt].2.contains(t)));
            }
            let ground = [a, b, b, a];
            let images = [0, 1].map(|variant| art.rasterize_base(Junction { ground, variant }));
            let first = images[0].get_image_data();
            let other = images[1].get_image_data();
            assert_ne!(first, other);
            for (i, pixel) in first.iter().enumerate() {
                let x = (i % CELL_W) as i32;
                let y = (i / CELL_W) as i32;
                if (2 * x - 129).abs() + 2 * (2 * y - 65).abs() >= 124 {
                    assert_eq!(*pixel, other[i], "{ground:?} at {x},{y}");
                }
            }
        }
        assert_eq!(super::alternate_sheet([Tundra, Plains, Grass, Grass]), None);
        assert_eq!(super::alternate_sheet([Grass, Coast, Grass, Coast]), None);
    }

    #[test]
    fn plains_interiors_vary_without_changing_the_diamond_rim() {
        let sheet = |color| Image::gen_image_color(1152, 576, color);
        let art = GroundArt {
            land: vec![sheet(WHITE), sheet(BLACK), sheet(BLUE), sheet(GREEN)],
            water: sheet(BLUE),
            sea: sheet(BLUE),
            ocean: sheet(BLUE),
        };
        let mut used = [false; 3];
        let mut mixed = [false; 2];
        for index in 0..256 {
            used[super::ground_variant(42, index, [Plains; 4]) as usize] = true;
            mixed[super::ground_variant(42, index, [Plains, Grass, Plains, Grass]) as usize] = true;
            assert_eq!(
                super::ground_variant(42, index, [Desert, Plains, Grass, Grass]),
                0
            );
        }
        assert_eq!(used, [true; 3]);
        assert_eq!(mixed, [true; 2]);
        let images = [0, 1, 2].map(|variant| {
            art.rasterize_base(Junction {
                ground: [Plains; 4],
                variant,
            })
        });
        let center = 33 * CELL_W + 65;
        for image in &images[1..] {
            assert_ne!(
                images[0].get_image_data()[center],
                image.get_image_data()[center]
            );
            for (i, pixel) in image.get_image_data().iter().enumerate() {
                let x = (i % CELL_W) as i32;
                let y = (i / CELL_W) as i32;
                if (2 * x - 129).abs() + 2 * (2 * y - 65).abs() >= 116 {
                    assert_eq!(*pixel, images[0].get_image_data()[i]);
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
    fn all_shoreline_and_interior_choices_are_reachable_and_preserve_rims() {
        let sheet = |color| Image::gen_image_color(1152, 576, color);
        let art = GroundArt {
            land: (0..6)
                .map(|i| sheet(Color::from_rgba(20 + i * 35, 90, 40, 255)))
                .collect(),
            water: sheet(BLUE),
            sea: sheet(DARKBLUE),
            ocean: sheet(BLACK),
        };
        let mut shores = 0;
        for bits in 0u8..=16 {
            let ground = if bits == 16 {
                [Desert; 4]
            } else {
                std::array::from_fn(|i| if bits & (1 << i) != 0 { Grass } else { Coast })
            };
            let choices: std::collections::BTreeSet<_> = (0..1024)
                .map(|i| super::ground_variant(42, i, ground))
                .collect();
            let expected = match bits {
                0 => 6,
                15 => 20,
                16 => 3,
                _ => {
                    shores += choices.len();
                    assert!(
                        choices
                            .iter()
                            .all(|&v| (16..=18).contains(&v) || v & !bits == 0)
                    );
                    if bits.count_ones() == 3 { 5 } else { 4 }
                }
            };
            assert_eq!(choices.len(), expected);
            let reference = art.rasterize_base(Junction { ground, variant: 0 });
            let mut centers = std::collections::BTreeSet::new();
            for variant in choices {
                let image = art.rasterize_base(Junction { ground, variant });
                centers.insert(image.get_image_data()[33 * CELL_W + 65]);
                for (i, pixel) in image.get_image_data().iter().enumerate() {
                    let x = (i % CELL_W) as i32;
                    let y = (i / CELL_W) as i32;
                    if (2 * x - 129).abs() + 2 * (2 * y - 65).abs() >= 124 {
                        assert_eq!(*pixel, reference.get_image_data()[i], "{bits} {variant}");
                    }
                }
            }
            assert_eq!(
                centers.len(),
                match bits {
                    0 => 6,
                    15 => 5,
                    16 => 3,
                    _ => 4,
                }
            );
        }
        assert_eq!(shores, 60);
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
    fn wide_beach_rims_match_across_both_junctions_of_an_edge() {
        // Give every cell its own color so a rim reveals which cell drew it.
        let mut sheet = Image::gen_image_color(1152, 576, BLACK);
        for (i, pixel) in sheet.get_image_data_mut().iter_mut().enumerate() {
            let (x, y) = (i % 1152 / WIDTH, i / 1152 / HEIGHT);
            *pixel = [20 + 25 * x as u8, 20 + 25 * y as u8, 60, 255];
        }
        let art = GroundArt {
            land: vec![sheet.clone(); 6],
            water: sheet.clone(),
            sea: sheet.clone(),
            ocean: sheet,
        };
        // The north-east edge of one junction is the south-west edge of the
        // next. Its grass tile is the first's north and the second's west.
        let edge = |ground, variant, x: usize, y: usize| {
            let image = art.rasterize_base(Junction { ground, variant });
            image.get_image_data()[(y + 1) * CELL_W + x + 1]
        };
        for far in [Grass, Coast] {
            let lower = [Grass, Coast, Coast, far];
            let upper = [far, Coast, Coast, Grass];
            let wide = edge(lower, 1, 95, 16);
            assert_eq!(wide, edge(upper, 8, 31, 48));
            assert_ne!(wide, edge(lower, 0, 95, 16));
            assert_eq!(edge(lower, 0, 95, 16), edge(upper, 0, 31, 48));
        }
    }

    #[test]
    fn reflected_single_source_preserves_rims_and_depth_order() {
        let sheet = |color| Image::gen_image_color(1152, 576, color);
        let mut art = GroundArt {
            land: vec![sheet(BLACK); 6],
            water: sheet(BLACK),
            sea: sheet(BLUE),
            ocean: sheet(DARKBLUE),
        };
        // Swap the east and west water depths, then mirror the texture back.
        let [n, e, s, w] = [0, 1, 1, 2];
        art.water.set_pixel(
            ((n + 3 * e) * WIDTH + 63) as u32,
            ((w + 3 * s) * HEIGHT + 32) as u32,
            WHITE,
        );
        let ground = [Coast, Sea, Sea, Ocean];
        let old = art.rasterize_base(Junction { ground, variant: 0 });
        let new = art.rasterize_base(Junction {
            ground,
            variant: super::REFLECTED | super::REFLECT_X,
        });
        assert_ne!(
            new.get_image_data()[33 * CELL_W + 65],
            old.get_image_data()[33 * CELL_W + 65]
        );
        for (i, pixel) in old.get_image_data().iter().enumerate() {
            let x = (i % CELL_W) as i32;
            let y = (i / CELL_W) as i32;
            if (2 * x - 129).abs() + 2 * (2 * y - 65).abs() >= 124 {
                assert_eq!(new.get_image_data()[i], *pixel);
            }
        }
    }

    #[test]
    fn ridge_variants_change_interiors_but_preserve_every_shared_edge() {
        let sheet = || Image::gen_image_color(1152, 576, BLUE);
        let mut art = GroundArt {
            land: vec![],
            water: sheet(),
            sea: sheet(),
            ocean: sheet(),
        };
        for (i, p) in art.water.get_image_data_mut().iter_mut().enumerate() {
            *p = [(i % 251) as u8, (i / 1152 % 241) as u8, 100, 255];
        }
        for (a, b) in [(Coast, Sea), (Sea, Ocean)] {
            for bits in 1..15 {
                let ground = std::array::from_fn(|i| if bits & (1 << i) == 0 { a } else { b });
                let original = art.rasterize_base(Junction { ground, variant: 0 });
                for variant in 1..super::variant_count(ground) {
                    let image = art.rasterize_base(Junction { ground, variant });
                    assert!(original.get_image_data() != image.get_image_data());
                    for (i, p) in image.get_image_data().iter().enumerate() {
                        let x = (i % CELL_W) as i32;
                        let y = (i / CELL_W) as i32;
                        if (2 * x - 129).abs() + 2 * (2 * y - 65).abs() >= 116 {
                            assert_eq!(*p, original.get_image_data()[i]);
                        }
                    }
                }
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
                PolarCap::at(y, 60).unwrap().paint(&sheet, col, &mut water);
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
        assert!((2..58).all(|y| PolarCap::at(y, 60).is_none()));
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
}
