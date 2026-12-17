//! Shared map geometry and coordinate transforms for generation, rules, and rendering.
//!
//! Map coordinates are adapted to Civ III's staggered square grid. Conversion,
//! neighbor offsets, distance, and [`MapWrap`] live here so callers use one
//! definition of adjacency and seam behavior. Campaign maps wrap east/west and
//! treat polar rows as bounded edges.
//!
//! Normalize coordinates through the selected topology before indexing map
//! arrays. The topology is part of the generated campaign and must be chosen
//! before generation rather than changed after tiles and features are built.

use super::{DEFAULT_CIVILIZATION_COUNT, PERCENT_SCALE, TILES_PER_PLAYER};
use std::collections::{HashSet, VecDeque};

pub const LAND_PERCENT: i32 = 30;
pub const MAP_TARGET_TILES: i32 =
    DEFAULT_CIVILIZATION_COUNT as i32 * TILES_PER_PLAYER * PERCENT_SCALE / LAND_PERCENT;
const MAP_X_RATIO: i32 = 3;
const MAP_Y_RATIO: i32 = 2;
const MAP_EVEN_FACTOR: i32 = 2;
const MAP_ISO_FACTOR: i32 = 2;

// Native _set_sizes at 0x100031f5c truncates
// sqrt(size / (xratio * yratio * iso * even^2)) + 0.49.  This integer
// comparison expresses the same 0.49 threshold at compile time, so the
// dimensions remain derived from the ruleset inputs instead of copied out.
const fn source_map_linear_scale(requested_tiles: i32, x_ratio: i32, y_ratio: i32) -> i32 {
    let denominator =
        (x_ratio * y_ratio * MAP_ISO_FACTOR * MAP_EVEN_FACTOR * MAP_EVEN_FACTOR) as i64;
    let requested_scaled = requested_tiles as i64 * 10_000;
    let mut scale = 1_i64;
    loop {
        let next = scale + 1;
        let threshold = next * 100 - 49;
        if denominator * threshold * threshold > requested_scaled {
            return scale as i32;
        }
        scale = next;
    }
}

pub const MAP_LINEAR_SCALE: i32 =
    source_map_linear_scale(MAP_TARGET_TILES, MAP_X_RATIO, MAP_Y_RATIO);
pub const MAP_W: i32 = MAP_X_RATIO * MAP_LINEAR_SCALE * MAP_EVEN_FACTOR;
pub const MAP_H: i32 = MAP_Y_RATIO * MAP_LINEAR_SCALE * MAP_EVEN_FACTOR * MAP_ISO_FACTOR;

// Freeciv's six-way map-space basis remains useful for its radius metric.
/// Freeciv's iso-hex neighbor offsets.
pub const ISOHEX_DIRS: [(i32, i32); 6] = [(0, -1), (1, 0), (1, 1), (0, 1), (-1, 0), (-1, -1)];

/// Eight Civ III directions in staggered-grid coordinates, clockwise from N.
///
/// Civ III's eight-direction neighbor offsets.
pub const EIGHT_WAY_DIRS: [(i32, i32); 8] = [
    (0, -2),
    (1, -1),
    (2, 0),
    (1, 1),
    (0, 2),
    (-1, 1),
    (-2, 0),
    (-1, -1),
];

/// A checked index into the staggered grid, clockwise from north.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EightWayDirection(usize);

impl EightWayDirection {
    pub fn new(index: usize) -> Option<Self> {
        (index < EIGHT_WAY_DIRS.len()).then_some(Self(index))
    }

    pub fn index(self) -> usize {
        self.0
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (0..EIGHT_WAY_DIRS.len()).map(Self)
    }

    /// Civ III FLIC rows in N, NE, E, SE, S, SW, W, NW order.
    pub fn flic_row(self) -> u8 {
        [5, 4, 3, 2, 1, 0, 7, 6][self.0]
    }
}

pub fn isohex_vector_distance(dx: i32, dy: i32) -> i32 {
    let abs_dx = dx.abs();
    let abs_dy = dy.abs();
    if dx.signum() != dy.signum() && dx != 0 && dy != 0 {
        abs_dx + abs_dy
    } else {
        abs_dx.max(abs_dy)
    }
}

/// Civ III rank distance on staggered map coordinates. OpenCiv3's Tile_Math
/// uses this formula; rank two selects the manual's 21-square city radius.
///
/// Civ III rank distance; OpenCiv3's Tile_Math uses this formula.
pub fn rank_distance(dx: i32, dy: i32) -> i32 {
    let dx = dx.abs();
    let dy = dy.abs();
    (dx + dy) / 2 + (dx - dy).abs() / 4
}

/// The 21 Civ III city-radius `(dx, dy)` offsets in row-major `(dy, dx)` order.
const CITY_RADIUS_OFFSETS: [(i32, i32); 21] = [
    (-1, -3),
    (1, -3),
    (-2, -2),
    (0, -2),
    (2, -2),
    (-3, -1),
    (-1, -1),
    (1, -1),
    (3, -1),
    (-2, 0),
    (0, 0),
    (2, 0),
    (-3, 1),
    (-1, 1),
    (1, 1),
    (3, 1),
    (-2, 2),
    (0, 2),
    (2, 2),
    (-1, 3),
    (1, 3),
];

/// The 21 Civ III city-radius `(dx, dy)` offsets pre-sorted by [`city_radius_order_key`].
const CITY_RADIUS_ORDERED_OFFSETS: [(i32, i32); 21] = [
    (0, 0),
    (-2, 0),
    (-1, -1),
    (-1, 1),
    (0, -2),
    (0, 2),
    (1, -1),
    (1, 1),
    (2, 0),
    (-3, -1),
    (-3, 1),
    (-2, -2),
    (-2, 2),
    (-1, -3),
    (-1, 3),
    (1, -3),
    (1, 3),
    (2, -2),
    (2, 2),
    (3, -1),
    (3, 1),
];

pub fn city_radius_order_key(dx: i32, dy: i32) -> (i32, i32, i32) {
    (rank_distance(dx, dy), dx, dy)
}

// The fixed map-space origin cancels in coordinate differences and inverse
// transforms. It is independent of a campaign's width and height.
pub fn native_to_map(native_x: i32, native_y: i32) -> (i32, i32) {
    let map_x = (native_y + native_y.rem_euclid(2)) / 2 + native_x;
    let map_y = native_y - map_x + MAP_W;
    (map_x, map_y)
}

pub fn map_to_native(map_x: i32, map_y: i32) -> (i32, i32) {
    let native_y = map_x + map_y - MAP_W;
    let native_x = (2 * map_x - native_y - native_y.rem_euclid(2)) / 2;
    (native_x, native_y)
}

pub fn wrap_native(native_x: i32, native_y: i32) -> (i32, i32) {
    (native_x.rem_euclid(MAP_W), native_y)
}

pub fn map_pos_to_native(map_x: i32, map_y: i32) -> (i32, i32) {
    let (native_x, native_y) = map_to_native(map_x, map_y);
    wrap_native(native_x, native_y)
}

pub fn offset_native_by_map(native_x: i32, native_y: i32, dx: i32, dy: i32) -> (i32, i32) {
    let (map_x, map_y) = native_to_map(native_x, native_y);
    map_pos_to_native(map_x + dx, map_y + dy)
}

fn wrapped_native_delta(delta: i32, size: i32) -> i32 {
    (delta + size / 2).rem_euclid(size) - size / 2
}

pub fn wrapped_map_vector(from_x: i32, from_y: i32, to_x: i32, to_y: i32) -> (i32, i32) {
    // Freeciv wraps in native coordinates first, then converts the resulting
    // virtual endpoint back to map coordinates before measuring distance.
    let native_dx = wrapped_native_delta(to_x - from_x, MAP_W);
    let native_dy = wrapped_native_delta(to_y - from_y, MAP_H);
    let (from_map_x, from_map_y) = native_to_map(from_x, from_y);
    let (to_map_x, to_map_y) = native_to_map(from_x + native_dx, from_y + native_dy);
    (to_map_x - from_map_x, to_map_y - from_map_y)
}

/// Native staggered-grid coordinates. The receiving map determines bounds and wrap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TilePos {
    pub x: i32,
    pub y: i32,
}

impl TilePos {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// A displacement along the transformed map axes, not a native tile position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapOffset {
    pub dx: i32,
    pub dy: i32,
}

impl MapOffset {
    pub const fn new(dx: i32, dy: i32) -> Self {
        Self { dx, dy }
    }
}

/// Shift a native staggered-grid position by `(dx, dy)` along the map's two
/// diagonals without wrapping columns or clipping rows.
///
/// Uses widened `i64` intermediate arithmetic so opposing large offsets whose
/// mathematical result fits in `i32` succeed. Returns `None` when the resulting
/// native column or row is outside `i32::MIN..=i32::MAX`.
pub fn staggered_offset(origin: TilePos, offset: MapOffset) -> Option<TilePos> {
    let ox = i64::from(origin.x);
    let oy = i64::from(origin.y);
    let dx = i64::from(offset.dx);
    let dy = i64::from(offset.dy);
    let row = oy + dx + dy;
    let doubled = 2 * ox + oy.rem_euclid(2) + dx - dy;
    let col = (doubled - row.rem_euclid(2)).div_euclid(2);
    Some(TilePos::new(
        i32::try_from(col).ok()?,
        i32::try_from(row).ok()?,
    ))
}

/// Shortest step count between two native staggered-grid positions on the
/// eight-direction neighbor graph without horizontal wrapping.
///
/// Uses widened `i64` intermediate arithmetic and returns `None` if the true
/// step count exceeds `i32::MAX`.
pub fn unwrapped_step_distance(a: TilePos, b: TilePos) -> Option<i32> {
    let ax = 2 * i64::from(a.x) + i64::from(a.y).rem_euclid(2);
    let bx = 2 * i64::from(b.x) + i64::from(b.y).rem_euclid(2);
    let du = bx - ax;
    let dv = i64::from(b.y) - i64::from(a.y);
    let dx = (du + dv) / 2;
    let dy = (dv - du) / 2;
    i32::try_from(dx.abs().max(dy.abs())).ok()
}

/// Shortest step count between two native staggered-grid positions on a
/// horizontally wrapping map of `width` columns.
///
/// Returns `None` when `width <= 0` or if the resulting step count exceeds
/// `i32::MAX`.
pub fn wrapped_step_distance(width: i32, a: TilePos, b: TilePos) -> Option<i32> {
    if width <= 0 {
        return None;
    }
    let w = i64::from(width);
    let ax = 2 * i64::from(a.x) + i64::from(a.y).rem_euclid(2);
    let bx = 2 * i64::from(b.x) + i64::from(b.y).rem_euclid(2);
    let period = 2 * w;
    let dy = (i64::from(b.y) - i64::from(a.y)).abs();
    let du = (bx - ax).rem_euclid(period);
    let dx = du.min(period - du);
    i32::try_from((dx + dy) / 2).ok()
}

/// The native positions at exact step distance `radius` from `centre`, in
/// deterministic `(dy, dx)` order without wrapping or bounds clipping.
///
/// Negative radii (including `i32::MIN`) yield an empty iterator. Any ring
/// position whose coordinates would overflow `i32` is omitted rather than
/// clamped or wrapped.
pub fn staggered_ring(centre: TilePos, radius: i32) -> impl Iterator<Item = TilePos> {
    let r = i64::from(radius);
    let range = if radius < 0 { 0_i64..0_i64 } else { -r..r + 1 };
    range.clone().flat_map(move |dy| {
        range.clone().filter_map(move |dx| {
            if dx.abs().max(dy.abs()) != r {
                return None;
            }
            let offset = MapOffset::new(i32::try_from(dx).ok()?, i32::try_from(dy).ok()?);
            staggered_offset(centre, offset)
        })
    })
}

/// The 21 native tiles of Civ III's city working radius around `centre`,
/// centre first, then in deterministic `(dy, dx)` order without wrapping or
/// bounds clipping.
///
/// Any tile whose coordinates would overflow `i32` is omitted rather than
/// clamped or wrapped.
pub fn staggered_fat_cross(centre: TilePos) -> Vec<TilePos> {
    let mut tiles = vec![centre];
    for dy in -2..=2_i32 {
        for dx in -2..=2_i32 {
            if (dx, dy) != (0, 0)
                && !(dx.abs() == 2 && dy.abs() == 2)
                && let Some(pos) = staggered_offset(centre, MapOffset::new(dx, dy))
            {
                tiles.push(pos);
            }
        }
    }
    tiles
}

/// The Civ III eight-way direction from `from` to an adjacent tile `to`,
/// optionally wrapping across a map of `wrap_width` columns.
///
/// Uses widened `i64` intermediate arithmetic. Returns `None` when `wrap_width`
/// is `Some(w)` with `w <= 0`, or when `to` is not an eight-way neighbor of
/// `from`.
pub fn eight_way_direction_between(
    from: TilePos,
    to: TilePos,
    wrap_width: Option<i32>,
) -> Option<EightWayDirection> {
    let doubled = |pos: TilePos| 2 * i64::from(pos.x) + i64::from(pos.y).rem_euclid(2);
    let mut dx = doubled(to) - doubled(from);
    if let Some(width) = wrap_width {
        if width <= 0 {
            return None;
        }
        let w = i64::from(width);
        let period = 2 * w;
        dx = (dx + w).rem_euclid(period) - w;
    }
    let dy = i64::from(to.y) - i64::from(from.y);
    let dx = i32::try_from(dx).ok()?;
    let dy = i32::try_from(dy).ok()?;
    EIGHT_WAY_DIRS
        .iter()
        .position(|&candidate| candidate == (dx, dy))
        .and_then(EightWayDirection::new)
}

/// Per-campaign geometry. A value, not a global, so different saves can
/// coexist in tests. The free helpers above (`wrap_native`,
/// `offset_native_by_map`, `wrapped_map_vector`) still wrap by the fixed
/// `MAP_W`/`MAP_H`; use the methods here for a campaign's own size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MapWrap {
    width: i32,
    height: i32,
}
impl Default for MapWrap {
    fn default() -> Self {
        Self::X
    }
}
impl std::str::FromStr for MapWrap {
    type Err = String;
    fn from_str(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            "x" | "wrapx" => Ok(Self::X),
            _ => Err("map topology is horizontal wrap only".into()),
        }
    }
}
impl std::fmt::Display for MapWrap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("x")
    }
}
/// How far a border of each level reaches, as a squared distance on the doubled
/// grid (`0x68d5e4`). Level 0 is the city's own tile.
pub const BORDER_REACH: [i32; 7] = [0, 4, 10, 20, 36, 52, 82];

/// The lowest border level that reaches an offset on the doubled grid. Cities in
/// the same band are equally near for a border contest.
pub fn border_band(dx: i32, dy: i32) -> Option<i32> {
    let distance = dx * dx + dy * dy;
    BORDER_REACH
        .iter()
        .position(|&reach| distance <= reach)
        .map(|level| level as i32)
}

impl MapWrap {
    const MAX_DIMENSION: i32 = 512;
    pub const MAX_TILES: u64 = Self::MAX_DIMENSION as u64 * Self::MAX_DIMENSION as u64;

    pub const X: Self = Self {
        width: 3 * source_map_linear_scale(MAP_TARGET_TILES, 3, 2) * MAP_EVEN_FACTOR,
        height: 2
            * source_map_linear_scale(MAP_TARGET_TILES, 3, 2)
            * MAP_EVEN_FACTOR
            * MAP_ISO_FACTOR,
    };
    pub fn with_dimensions(width: i32, height: i32) -> Result<Self, String> {
        if !(16..=Self::MAX_DIMENSION).contains(&width)
            || !(16..=Self::MAX_DIMENSION).contains(&height)
            || height % 2 != 0
        {
            return Err(format!(
                "map dimensions must be between 16 and {} tiles per side with even height",
                Self::MAX_DIMENSION
            ));
        }
        Ok(Self { width, height })
    }
    pub const fn width(self) -> i32 {
        self.width
    }
    pub const fn height(self) -> i32 {
        self.height
    }
    pub const fn tile_count(self) -> usize {
        self.width() as usize * self.height() as usize
    }
    pub fn index(self, x: i32, y: i32) -> usize {
        assert!(
            (0..self.height()).contains(&y),
            "off-map polar tile ({x},{y})"
        );
        (y * self.width() + x.rem_euclid(self.width())) as usize
    }
    pub fn position(self, index: usize) -> (i32, i32) {
        (index as i32 % self.width(), index as i32 / self.width())
    }
    pub fn city_radius(self, x: i32, y: i32) -> impl Iterator<Item = (i32, i32, i32, i32)> {
        let grid_x = 2 * x + y.rem_euclid(2);
        CITY_RADIUS_OFFSETS.into_iter().filter_map(move |(dx, dy)| {
            let ny = y + dy;
            let nx = (grid_x + dx - ny.rem_euclid(2)) / 2;
            self.normalize(nx, ny).map(|(nx, ny)| (dx, dy, nx, ny))
        })
    }
    pub fn city_radius_ordered(self, x: i32, y: i32) -> impl Iterator<Item = (i32, i32, i32, i32)> {
        let grid_x = 2 * x + y.rem_euclid(2);
        CITY_RADIUS_ORDERED_OFFSETS
            .into_iter()
            .filter_map(move |(dx, dy)| {
                let ny = y + dy;
                let nx = (grid_x + dx - ny.rem_euclid(2)) / 2;
                self.normalize(nx, ny).map(|(nx, ny)| (dx, dy, nx, ny))
            })
    }
    pub fn normalize(self, x: i32, y: i32) -> Option<(i32, i32)> {
        (0..self.height())
            .contains(&y)
            .then_some((x.rem_euclid(self.width()), y))
    }
    pub fn normalize_tile(self, tile: TilePos) -> Option<TilePos> {
        self.normalize(tile.x, tile.y)
            .map(|(x, y)| TilePos::new(x, y))
    }

    /// Shift a native tile along map axes. Both ends must be on valid rows.
    ///
    /// ```
    /// use civcraft_rules::world::topology::{MapWrap, MapOffset, TilePos};
    /// let origin = TilePos::new(0, 2);
    /// assert_eq!(MapWrap::X.offset_tile(origin, MapOffset::new(1, -1)), Some(TilePos::new(1, 2)));
    /// ```
    /// ```compile_fail
    /// use civcraft_rules::world::topology::{MapWrap, TilePos};
    /// let origin = TilePos::new(0, 2);
    /// MapWrap::X.offset_tile(origin, origin);
    /// ```
    pub fn offset_tile(self, origin: TilePos, offset: MapOffset) -> Option<TilePos> {
        let origin = self.normalize_tile(origin)?;
        // Opposite map-axis shifts by one width cancel vertically and wrap
        // horizontally. Reduce them before adding even an extreme offset.
        let vertical = offset.dx.checked_add(offset.dy)?;
        let y = origin.y.checked_add(vertical)?;
        if !(0..self.height()).contains(&y) {
            return None;
        }
        let dx = offset.dx.rem_euclid(self.width());
        self.offset(origin.x, origin.y, dx, vertical - dx)
            .map(|(x, y)| TilePos::new(x, y))
    }

    /// Shortest geometric distance on this map, independent of movement costs.
    pub fn step_distance_between(self, from: TilePos, to: TilePos) -> Option<i32> {
        let a = self.normalize_tile(from)?;
        let b = self.normalize_tile(to)?;
        Some(self.step_distance(a.x, a.y, b.x, b.y))
    }

    pub fn offset(self, x: i32, y: i32, dx: i32, dy: i32) -> Option<(i32, i32)> {
        let (mx, my) = native_to_map(x, y);
        let (nx, ny) = map_to_native(mx + dx, my + dy);
        self.normalize(nx, ny)
    }
    /// Civ III FLIC animation row order.
    pub fn flic_direction_index(self, direction: usize) -> Option<u8> {
        EightWayDirection::new(direction).map(EightWayDirection::flic_row)
    }
    /// Neighbors in Civ III direction order, across the staggered-grid adapter.
    ///
    /// Uses Civ III's eight-direction neighbor model.
    pub fn eight_way_neighbors(self, x: i32, y: i32) -> impl Iterator<Item = (i32, i32)> + use<> {
        (0..EIGHT_WAY_DIRS.len())
            .filter_map(move |direction| self.eight_way_neighbor(x, y, direction))
    }
    /// Shortest step count on the horizontally wrapped Civ III neighbor graph.
    ///
    /// Step count on Civ III's eight-direction neighbor graph.
    pub fn step_distance(self, ax: i32, ay: i32, bx: i32, by: i32) -> i32 {
        let start_x = 2 * ax + ay.rem_euclid(2);
        let target_x = 2 * bx + by.rem_euclid(2);
        let horizontal_period = 2 * self.width();
        let mut distance = i32::MAX;
        for horizontal_wrap in -1..=1 {
            let dx = target_x + horizontal_wrap * horizontal_period - start_x;
            let dy = by - ay;
            // The eight legal generators change the doubled-grid
            // Manhattan norm by two, so this is their exact step count.
            distance = distance.min((dx.abs() + dy.abs()) / 2);
        }
        distance
    }

    /// The offset between two tiles on the doubled (staggered) grid, where an
    /// edge neighbour is one step along both axes, across the nearer seam.
    fn doubled_offset(self, source: (i32, i32), target: (i32, i32)) -> (i32, i32) {
        let source_x = 2 * source.0 + source.1.rem_euclid(2);
        let target_x = 2 * target.0 + target.1.rem_euclid(2);
        let period = 2 * self.width();
        let dx = (target_x - source_x).rem_euclid(period);
        (dx.min(period - dx), (target.1 - source.1).abs())
    }

    /// The distance band of `target` around a city at `source`: the lowest
    /// border level whose shape reaches it (see [`border_band`]).
    pub fn border_band(self, source: (i32, i32), target: (i32, i32)) -> Option<i32> {
        let (dx, dy) = self.doubled_offset(source, target);
        border_band(dx, dy)
    }

    /// Whether `target` lies in the Civ III border shape of `level` around
    /// `source`: 9, 21, 37, 61, 89 or 137 tiles for levels 1 to 6.
    pub fn border_shape_contains(self, source: (i32, i32), target: (i32, i32), level: i32) -> bool {
        self.border_band(source, target)
            .is_some_and(|band| band <= level)
    }

    /// Whether `target` is one of the 77 tiles, `source` included, that the
    /// original lists first around a city: four steps each way without the four
    /// corners.
    pub fn in_city_surroundings(self, source: (i32, i32), target: (i32, i32)) -> bool {
        let (dx, dy) = self.doubled_offset(source, target);
        dx + dy <= 8 && dx.max(dy) <= 7
    }

    /// CivWiki's reverse-engineered culture-flip capital distance: max of the
    /// two diagonal-axis spans plus half the shorter span. Horizontal map
    /// wrapping shifts both axes, so compare the target's adjacent wrap images.
    ///
    /// Civ III culture-flip capital distance.
    #[cfg(test)]
    pub fn culture_flip_distance(self, ax: i32, ay: i32, bx: i32, by: i32) -> f64 {
        let (ax, ay) = native_to_map(ax, ay);
        let (bx, by) = native_to_map(bx, by);
        (-1..=1)
            .map(|wrap| {
                let dx = (bx + wrap * self.width() - ax).abs();
                let dy = (by - wrap * self.width() - ay).abs();
                f64::from(dx.max(dy)) + f64::from(dx.min(dy)) * 0.5
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Twice the culture distance between two tiles, as an integer: twice the
    /// longer diagonal-axis span plus the shorter span. Halved, it is the
    /// original's own distance (`Simulation::civ3_distance`). Horizontal
    /// wrapping is handled as in `culture_flip_distance`.
    pub fn culture_rank_distance(self, ax: i32, ay: i32, bx: i32, by: i32) -> i32 {
        let (ax, ay) = native_to_map(ax, ay);
        let (bx, by) = native_to_map(bx, by);
        (-1..=1)
            .map(|wrap| {
                let dx = (bx + wrap * self.width() - ax).abs();
                let dy = (by - wrap * self.width() - ay).abs();
                2 * dx.max(dy) + dx.min(dy)
            })
            .min()
            .unwrap_or(i32::MAX)
    }

    /// Step distances on Civ III's eight-direction neighbor graph.
    pub fn step_distances_from(self, x: i32, y: i32) -> Vec<i32> {
        let mut distances = vec![i32::MAX; (self.width() * self.height()) as usize];
        let origin = self.index(x, y);
        distances[origin] = 0;
        let mut pending = VecDeque::from([(x, y)]);
        while let Some((cx, cy)) = pending.pop_front() {
            let next_distance = distances[self.index(cx, cy)] + 1;
            for (nx, ny) in self.eight_way_neighbors(cx, cy) {
                let index = self.index(nx, ny);
                if distances[index] == i32::MAX {
                    distances[index] = next_distance;
                    pending.push_back((nx, ny));
                }
            }
        }
        distances
    }
    /// Radius over Civ III's eight-direction neighbor graph.
    pub fn tiles_within_steps(self, x: i32, y: i32, max_distance: i32) -> Vec<(i32, i32, i32)> {
        // Most calls cover unit or city sight. In three steps a tile moves at
        // most three columns and six rows, so one word can track visits.
        const SMALL_RADIUS: i32 = 3;
        if max_distance <= SMALL_RADIUS && self.width() > 2 * SMALL_RADIUS {
            let center_x = x.rem_euclid(self.width());
            let mut visited = 0_u128;
            let mut mark = |nx: i32, ny: i32| {
                let mut dx = nx - center_x;
                if dx < -SMALL_RADIUS {
                    dx += self.width();
                } else if dx > SMALL_RADIUS {
                    dx -= self.width();
                }
                let dy = ny - y;
                let bit = (dy + 2 * SMALL_RADIUS) * (2 * SMALL_RADIUS + 1) + dx + SMALL_RADIUS;
                let mask = 1_u128 << bit;
                let first = visited & mask == 0;
                visited |= mask;
                first
            };
            self.index(x, y);
            mark(center_x, y);
            return self.tiles_within_steps_with_visited(x, y, max_distance, mark);
        }

        // One bit per tile is cheaper than hashing every visited index.
        let mut visited = vec![0_u64; self.tile_count().div_ceil(64)];
        let mut mark = |index: usize| {
            let (word, bit) = (index / 64, 1_u64 << (index % 64));
            let first = visited[word] & bit == 0;
            visited[word] |= bit;
            first
        };
        mark(self.index(x, y));
        self.tiles_within_steps_with_visited(x, y, max_distance, |nx, ny| mark(self.index(nx, ny)))
    }

    /// Radius over Civ III's eight-direction neighbor graph.
    /// `tiles_within_steps` for callers that only read the result. Sight
    /// footprints are asked for again and again from the same few thousand
    /// tiles, and depend only on the map's shape, so small ones are kept.
    pub fn tiles_within_steps_shared(
        self,
        x: i32,
        y: i32,
        max_distance: i32,
    ) -> std::rc::Rc<[(i32, i32, i32)]> {
        type Footprints =
            std::collections::HashMap<(i32, i32, i32, i32, i32), std::rc::Rc<[(i32, i32, i32)]>>;
        thread_local! {
            static FOOTPRINTS: std::cell::RefCell<Footprints> = Default::default();
        }
        if !(0..=3).contains(&max_distance) {
            return self.tiles_within_steps(x, y, max_distance).into();
        }
        let key = (self.width, self.height, x, y, max_distance);
        FOOTPRINTS.with(|footprints| {
            footprints
                .borrow_mut()
                .entry(key)
                .or_insert_with(|| self.tiles_within_steps(x, y, max_distance).into())
                .clone()
        })
    }

    fn tiles_within_steps_with_visited(
        self,
        x: i32,
        y: i32,
        max_distance: i32,
        mut mark: impl FnMut(i32, i32) -> bool,
    ) -> Vec<(i32, i32, i32)> {
        let span = 2 * max_distance.clamp(0, 3) + 1;
        let mut tiles = Vec::with_capacity((span * span) as usize);
        tiles.push((x, y, 0));
        let mut next = 0;
        while let Some(&(cx, cy, distance)) = tiles.get(next) {
            next += 1;
            if distance >= max_distance {
                continue;
            }
            for (nx, ny) in self.eight_way_neighbors(cx, cy) {
                if mark(nx, ny) {
                    tiles.push((nx, ny, distance + 1));
                }
            }
        }
        tiles
    }

    /// Return the selected Freeciv map's `square_iterate` neighborhood in its
    /// deterministic order, adapted to CivCraft's X-wrapped, bounded-Y map.
    /// Freeciv sorts the map-space offsets by real topology distance, then
    /// `dx`, then `dy`; preserving that order keeps bounce RNG outcomes stable.
    ///
    /// Follows Freeciv's square_iterate ordering.
    pub fn square_radius_in_source_order(self, x: i32, y: i32, radius: i32) -> Vec<(i32, i32)> {
        let (center_map_x, center_map_y) = native_to_map(x, y);
        let mut offsets = Vec::new();
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                let distance = isohex_vector_distance(dx, dy);
                if distance <= radius {
                    offsets.push((distance, dx, dy));
                }
            }
        }
        offsets.sort_unstable();

        let mut seen = HashSet::new();
        offsets
            .into_iter()
            .filter_map(|(_, dx, dy)| {
                let (native_x, native_y) = map_to_native(center_map_x + dx, center_map_y + dy);
                if !(0..self.height()).contains(&native_y) {
                    return None;
                }
                let native_x = native_x.rem_euclid(self.width());
                let index = self.index(native_x, native_y);
                seen.insert(index).then_some((native_x, native_y))
            })
            .collect()
    }

    /// Neighbor in Civ III's eight-direction grid, adapting the current
    /// rectangular tile storage to occupied staggered coordinates.
    ///
    /// Civ III's eight-direction grid.
    pub fn eight_way_neighbor(self, x: i32, y: i32, direction: usize) -> Option<(i32, i32)> {
        self.neighbor_in_direction(x, y, EightWayDirection::new(direction)?)
    }

    /// Step from a native tile, wrapping horizontally and rejecting a step past a pole.
    pub fn neighbor_in_direction(
        self,
        x: i32,
        y: i32,
        direction: EightWayDirection,
    ) -> Option<(i32, i32)> {
        let (dx, dy) = EIGHT_WAY_DIRS[direction.index()];
        let grid_x = 2 * x + y.rem_euclid(2) + dx;
        let neighbor_y = y + dy;
        let neighbor_y = if (0..self.height()).contains(&neighbor_y) {
            neighbor_y
        } else {
            return None;
        };
        let grid_x = grid_x.rem_euclid(2 * self.width());
        if grid_x.rem_euclid(2) != neighbor_y.rem_euclid(2) {
            return None;
        }
        Some(((grid_x - neighbor_y.rem_euclid(2)) / 2, neighbor_y))
    }
    /// Civ III's eight-direction grid.
    pub fn eight_way_offset(self, x: i32, y: i32, dx: i32, dy: i32) -> Option<(i32, i32)> {
        let direction = EIGHT_WAY_DIRS.iter().position(|&step| step == (dx, dy))?;
        self.eight_way_neighbor(x, y, direction)
    }
}

#[cfg(test)]
mod flic_direction_tests {
    use super::*;

    /// Mirrors Civ III behavior.
    #[test]
    fn native_direction_indices_follow_flic_row_order() {
        let wrap = MapWrap::X;
        let expected_rows = [5, 4, 3, 2, 1, 0, 7, 6];
        for (direction, expected) in expected_rows.into_iter().enumerate() {
            assert_eq!(wrap.flic_direction_index(direction), Some(expected));
        }
        assert_eq!(wrap.flic_direction_index(EIGHT_WAY_DIRS.len()), None);
    }
}

/// Rebuild reciprocal Civ III river-edge bits from the transitional tile
/// river markers. This keeps river artwork connected on the eight-direction
/// map while the generator is migrated from its six-direction path model.
pub trait RiverEdgeTile {
    fn has_river(&self) -> bool;
    fn is_water(&self) -> bool;
    fn river_edges(&self) -> u8;
    fn set_river_edges(&mut self, edges: u8);
}

/// Civ III reciprocal river edge model.
pub fn rebuild_river_edges<T: RiverEdgeTile>(wrap: MapWrap, tiles: &mut [T]) {
    for tile in tiles.iter_mut() {
        tile.set_river_edges(0);
    }
    for index in 0..wrap.tile_count() {
        if !tiles[index].has_river() {
            continue;
        }
        let (x, y) = wrap.position(index);
        for direction in 0..EIGHT_WAY_DIRS.len() {
            let Some((nx, ny)) = wrap.eight_way_neighbor(x, y, direction) else {
                continue;
            };
            let neighbor = wrap.index(nx, ny);
            if tiles[neighbor].has_river() || tiles[neighbor].is_water() {
                tiles[index].set_river_edges(tiles[index].river_edges() | (1 << direction));
                tiles[neighbor]
                    .set_river_edges(tiles[neighbor].river_edges() | (1 << ((direction + 4) % 8)));
            }
        }
    }
}

/// Remove nonreciprocal Civ III river bits after tiles are converted or
/// removed at a map edge.
///
/// Civ III reciprocal river edge model.
pub fn prune_river_edges<T: RiverEdgeTile>(wrap: MapWrap, tiles: &mut [T]) {
    let original: Vec<_> = tiles.iter().map(RiverEdgeTile::river_edges).collect();
    for index in 0..wrap.tile_count() {
        let (x, y) = wrap.position(index);
        for direction in 0..EIGHT_WAY_DIRS.len() {
            if original[index] & (1 << direction) == 0 {
                continue;
            }
            let reciprocal = wrap
                .eight_way_neighbor(x, y, direction)
                .is_some_and(|(nx, ny)| {
                    let neighbor = wrap.index(nx, ny);
                    original[neighbor] & (1 << ((direction + 4) % 8)) != 0
                });
            if !reciprocal {
                tiles[index].set_river_edges(tiles[index].river_edges() & !(1 << direction));
            }
        }
    }
}
#[cfg(test)]
mod wrap_tests {
    use super::*;

    #[test]
    fn custom_horizontal_map_size_controls_normalization_and_storage() {
        let map = MapWrap::with_dimensions(80, 60).unwrap();
        assert_eq!(
            (map.width(), map.height(), map.tile_count()),
            (80, 60, 4800)
        );
        assert_eq!(map.normalize(81, 12), Some((1, 12)));
        assert_eq!(map.normalize(2, -1), None);
        assert!(MapWrap::with_dimensions(80, 61).is_err());
    }

    #[test]
    fn odd_compact_width_wraps_on_both_row_parities() {
        let map = MapWrap::with_dimensions(65, 130).unwrap();
        for y in [64, 65] {
            for (a, b) in map.eight_way_neighbors(0, y) {
                assert!(map.eight_way_neighbors(a, b).any(|p| p == (0, y)));
            }
            assert_eq!(map.step_distance(0, y, 64, y), 1);
            assert_eq!(map.index(-1, y), map.index(64, y));
        }
    }
    #[test]
    fn typed_offsets_match_native_geometry_at_seams_and_poles() {
        let map = MapWrap::with_dimensions(30, 20).unwrap();
        for y in [0, 1, 8, 9, 18, 19] {
            for x in [-1, 0, 12, 29, 30] {
                let origin = TilePos::new(x, y);
                for dx in -2..=2 {
                    for dy in -2..=2 {
                        let expected = map.offset(x, y, dx, dy).map(|(a, b)| TilePos::new(a, b));
                        assert_eq!(map.offset_tile(origin, MapOffset::new(dx, dy)), expected);
                    }
                }
                assert_eq!(
                    map.step_distance_between(origin, TilePos::new(x + 29, y)),
                    Some(1)
                );
            }
        }
        let origin = TilePos::new(0, 0);
        assert_eq!(map.step_distance_between(origin, TilePos::new(0, 20)), None);
        assert_eq!(map.offset_tile(origin, MapOffset::new(i32::MAX, 1)), None);
    }

    #[test]
    fn horizontal_wrap_is_the_only_supported_topology() {
        assert_eq!(MapWrap::default(), MapWrap::X);
        assert_eq!("x".parse::<MapWrap>().unwrap(), MapWrap::X);
        assert!("xy".parse::<MapWrap>().is_err());
        assert!("y".parse::<MapWrap>().is_err());
        assert!("none".parse::<MapWrap>().is_err());
        assert_eq!(
            MapWrap::X.normalize(-1, 0),
            Some((MapWrap::X.width() - 1, 0))
        );
        assert_eq!(MapWrap::X.normalize(0, -1), None);
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_neighbors_are_reciprocal_across_rows_seams_and_bounded_poles() {
        for wrap in [MapWrap::X] {
            for y in 0..wrap.height() {
                for x in 0..wrap.width() {
                    for (direction, &(_, dy)) in EIGHT_WAY_DIRS.iter().enumerate() {
                        let Some((nx, ny)) = wrap.eight_way_neighbor(x, y, direction) else {
                            assert!(!(0..wrap.height()).contains(&(y + dy)));
                            continue;
                        };
                        assert_eq!(
                            wrap.eight_way_neighbor(nx, ny, (direction + 4) % 8),
                            Some((x, y))
                        );
                    }
                }
            }
            for y in 0..wrap.height() {
                assert_eq!(
                    wrap.eight_way_neighbor(wrap.width() - 1, y, 2),
                    Some((0, y))
                );
            }
            for y in 0..wrap.height() {
                for x in 0..wrap.width() {
                    for (dx, dy) in ISOHEX_DIRS {
                        if let Some(neighbor) = wrap.offset(x, y, dx, dy) {
                            assert!((0..EIGHT_WAY_DIRS.len()).any(|direction| {
                                wrap.eight_way_neighbor(x, y, direction) == Some(neighbor)
                            }));
                        }
                    }
                }
            }
        }
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_neighbor_iterator_exposes_all_eight_directions() {
        {
            let wrap = MapWrap::X;
            let (x, y) = (wrap.width() / 2, wrap.height() / 2);
            let neighbors: Vec<_> = wrap.eight_way_neighbors(x, y).collect();
            let expected: Vec<_> = (0..EIGHT_WAY_DIRS.len())
                .filter_map(|direction| wrap.eight_way_neighbor(x, y, direction))
                .collect();
            assert_eq!(neighbors, expected);
            assert_eq!(neighbors.len(), 8);
        }
    }

    /// Mirrors Freeciv behavior.
    #[test]
    fn reference_square_radius_keeps_source_order_and_adapts_horizontal_seams() {
        let wrap = MapWrap::X;
        let center = (wrap.width() / 2, wrap.height() / 2);
        let tiles = wrap.square_radius_in_source_order(center.0, center.1, 2);
        assert_eq!(tiles.len(), 19, "ISO|HEX radius two contains 19 tiles");
        let (map_x, map_y) = native_to_map(center.0, center.1);
        let expected_prefix =
            [(0, 0), (-1, -1), (-1, 0), (0, -1), (0, 1), (1, 0), (1, 1)].map(|(dx, dy)| {
                let (x, y) = map_to_native(map_x + dx, map_y + dy);
                (x.rem_euclid(wrap.width()), y)
            });
        assert_eq!(&tiles[..expected_prefix.len()], expected_prefix);

        let seam = wrap.square_radius_in_source_order(0, center.1, 2);
        assert!(seam.contains(&(wrap.width() - 1, center.1)));
        assert_eq!(seam, wrap.square_radius_in_source_order(0, center.1, 2));
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_distance_matches_neighbor_graph_with_horizontal_wrap() {
        for wrap in [MapWrap::X] {
            let origins = [
                (0, 0),
                (wrap.width() - 1, 1),
                (wrap.width() / 2, wrap.height() / 2),
                (wrap.width() / 3, wrap.height() - 1),
            ];
            for (x, y) in origins {
                let graph = wrap.step_distances_from(x, y);
                for (index, &distance) in graph.iter().enumerate() {
                    let (tx, ty) = wrap.position(index);
                    assert_eq!(
                        wrap.step_distance(x, y, tx, ty),
                        distance,
                        "wrap={wrap:?}, origin=({x},{y}), target=({tx},{ty})"
                    );
                }
            }
        }
    }

    #[test]
    fn culture_flip_distance_uses_diagonal_axes_and_horizontal_wrap() {
        let wrap = MapWrap::X;
        let origin = (wrap.width() / 2, wrap.height() / 2);
        let diagonal = offset_native_by_map(origin.0, origin.1, 4, 2);
        assert_eq!(
            wrap.culture_flip_distance(origin.0, origin.1, diagonal.0, diagonal.1),
            5.0
        );

        let seam_a = (0, wrap.height() / 2);
        let seam_b = (wrap.width() - 1, wrap.height() / 2);
        assert_eq!(
            wrap.culture_flip_distance(seam_a.0, seam_a.1, seam_b.0, seam_b.1),
            1.5
        );
        assert_eq!(
            wrap.culture_flip_distance(seam_a.0, seam_a.1, seam_b.0, seam_b.1),
            wrap.culture_flip_distance(seam_b.0, seam_b.1, seam_a.0, seam_a.1)
        );
    }

    /// Half the culture rank distance, rounded down, is the original's own
    /// distance (0x439480) in its doubled grid, wrapped axis by axis.
    #[test]
    fn half_the_rank_distance_is_the_original_distance() {
        let wrap = MapWrap::with_dimensions(50, 100).unwrap();
        let original = |ax: i32, ay: i32, bx: i32, by: i32| {
            let column = |x: i32, y: i32| 2 * x + y.rem_euclid(2);
            let dx = (column(ax, ay) - column(bx, by)).abs();
            let dx = if dx > 50 { 100 - dx } else { dx };
            let dy = (ay - by).abs();
            dx.max(dy) - ((dx + dy) / 2 - dx.min(dy) + 1) / 2
        };
        for (ax, ay) in [(5, 10), (25, 20), (1, 51), (49, 99)] {
            for by in 0..100 {
                for bx in 0..50 {
                    assert_eq!(
                        wrap.culture_rank_distance(ax, ay, bx, by) / 2,
                        original(ax, ay, bx, by),
                        "({ax},{ay}) to ({bx},{by})"
                    );
                }
            }
        }
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_radius_matches_full_distance_field_at_edges_and_wraps() {
        let wrap = MapWrap::with_dimensions(16, 16).unwrap();
        for origin in [(0, 0), (15, 1), (0, 8), (15, 15)] {
            let distances = wrap.step_distances_from(origin.0, origin.1);
            let wide = wrap.tiles_within_steps(origin.0, origin.1, 4);
            let radius: HashSet<_> = wide
                .iter()
                .map(|&(x, y, distance)| {
                    assert_eq!(distance, distances[wrap.index(x, y)]);
                    (x, y)
                })
                .collect();
            for (index, &distance) in distances.iter().enumerate() {
                let (x, y) = wrap.position(index);
                assert_eq!(radius.contains(&(x, y)), distance <= 4);
            }
            for small in 0..=3 {
                let count = wide.partition_point(|&(_, _, distance)| distance <= small);
                assert_eq!(
                    wrap.tiles_within_steps(origin.0, origin.1, small),
                    wide[..count]
                );
            }
        }
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_city_radius_has_twenty_one_distinct_tiles_and_wraps_at_the_seam() {
        {
            let wrap = MapWrap::X;
            let center = (wrap.width() - 1, wrap.height() / 2);
            let radius: Vec<_> = wrap.city_radius(center.0, center.1).collect();
            let unique: std::collections::HashSet<_> =
                radius.iter().map(|&(_, _, x, y)| (x, y)).collect();
            assert_eq!(radius.len(), 21);
            assert_eq!(unique.len(), 21);
            assert!(
                radius
                    .iter()
                    .any(|&(dx, dy, x, y)| { (dx, dy) == (0, 0) && (x, y) == center })
            );
            assert!(radius.iter().any(|&(_, _, x, _)| x == 0));
        }
    }

    #[test]
    fn staggered_helpers_match_map_wrap_across_parities_and_seams() {
        let wrap = MapWrap::with_dimensions(20, 20).unwrap();
        for origin in [
            TilePos::new(0, 0),
            TilePos::new(0, 1),
            TilePos::new(19, 6),
            TilePos::new(19, 7),
            TilePos::new(10, 10),
        ] {
            for dir in EightWayDirection::all() {
                if let Some((nx, ny)) = wrap.neighbor_in_direction(origin.x, origin.y, dir) {
                    let target = TilePos::new(nx, ny);
                    assert_eq!(
                        eight_way_direction_between(origin, target, Some(wrap.width())),
                        Some(dir),
                        "origin={origin:?}, target={target:?}"
                    );
                }
            }
            for dy in -3..=3 {
                for dx in -3..=3 {
                    let moved = staggered_offset(origin, MapOffset::new(dx, dy)).unwrap();
                    assert_eq!(
                        unwrapped_step_distance(origin, moved),
                        Some(dx.abs().max(dy.abs()))
                    );
                    if let Some((nx, ny)) = wrap.normalize(moved.x, moved.y) {
                        assert_eq!(
                            wrapped_step_distance(wrap.width(), origin, TilePos::new(nx, ny)),
                            Some(wrap.step_distance(origin.x, origin.y, nx, ny))
                        );
                    }
                }
            }
        }
        // Exhaustive check of staggered_fat_cross tile set against MapWrap::city_radius.
        for centre in [
            TilePos::new(10, 10),
            TilePos::new(10, 11),
            TilePos::new(0, 10),
        ] {
            let from_wrap: HashSet<_> = wrap
                .city_radius(centre.x, centre.y)
                .map(|(_, _, x, y)| (x, y))
                .collect();
            let from_staggered: HashSet<_> = staggered_fat_cross(centre)
                .into_iter()
                .filter_map(|pos| wrap.normalize(pos.x, pos.y))
                .collect();
            assert_eq!(from_staggered, from_wrap);
        }
        assert_eq!(
            staggered_ring(TilePos::new(5, 6), 0).collect::<Vec<_>>(),
            vec![TilePos::new(5, 6)]
        );
        assert_eq!(staggered_ring(TilePos::new(5, 6), 2).count(), 16);
    }

    #[test]
    fn staggered_helpers_handle_integer_boundaries_and_invalid_inputs() {
        // Independently reproduced opposing i32::MAX offsets with representable result.
        assert_eq!(
            staggered_offset(TilePos::new(0, 0), MapOffset::new(i32::MAX, -i32::MAX)),
            Some(TilePos::new(i32::MAX, 0))
        );
        assert_eq!(
            staggered_offset(TilePos::new(0, 0), MapOffset::new(-i32::MAX, i32::MAX)),
            Some(TilePos::new(-i32::MAX, 0))
        );
        // Odd-row opposing i32::MAX offsets.
        assert_eq!(
            staggered_offset(TilePos::new(0, 1), MapOffset::new(i32::MAX, -i32::MAX)),
            Some(TilePos::new(i32::MAX, 1))
        );
        // Unrepresentable results return None rather than clamping or wrapping.
        assert_eq!(
            staggered_offset(TilePos::new(i32::MAX, 0), MapOffset::new(1, -1)),
            None
        );
        assert_eq!(
            staggered_offset(TilePos::new(i32::MIN, 0), MapOffset::new(-1, 1)),
            None
        );
        assert_eq!(
            staggered_offset(TilePos::new(0, i32::MAX), MapOffset::new(1, 0)),
            None
        );
        assert_eq!(
            staggered_offset(TilePos::new(0, i32::MIN), MapOffset::new(-1, 0)),
            None
        );

        // Distances at integer boundaries.
        assert_eq!(
            unwrapped_step_distance(TilePos::new(0, 0), TilePos::new(i32::MAX, 0)),
            Some(i32::MAX)
        );
        assert_eq!(
            unwrapped_step_distance(TilePos::new(i32::MIN, 0), TilePos::new(i32::MAX, 0)),
            None
        );
        assert_eq!(
            wrapped_step_distance(0, TilePos::new(0, 0), TilePos::new(1, 0)),
            None
        );
        assert_eq!(
            wrapped_step_distance(-10, TilePos::new(0, 0), TilePos::new(1, 0)),
            None
        );
        assert_eq!(
            wrapped_step_distance(i32::MAX, TilePos::new(0, 0), TilePos::new(i32::MAX - 1, 0)),
            Some(1)
        );
        assert_eq!(
            wrapped_step_distance(20, TilePos::new(0, i32::MIN), TilePos::new(0, i32::MAX)),
            None
        );

        // Negative and extreme radii yield empty iterators without panicking.
        assert_eq!(staggered_ring(TilePos::new(5, 6), -1).count(), 0);
        assert_eq!(staggered_ring(TilePos::new(5, 6), i32::MIN).count(), 0);
        // Extreme source coordinates omit unrepresentable ring/fat-cross positions cleanly.
        assert!(!staggered_fat_cross(TilePos::new(i32::MAX, i32::MAX)).is_empty());
        assert!(staggered_fat_cross(TilePos::new(i32::MAX, i32::MAX)).len() < 21);

        // Direction lookup at extreme coordinates and invalid wrapping widths.
        assert_eq!(
            eight_way_direction_between(
                TilePos::new(i32::MAX - 1, 0),
                TilePos::new(i32::MAX, 0),
                None,
            ),
            EightWayDirection::new(2)
        );
        assert_eq!(
            eight_way_direction_between(TilePos::new(0, 0), TilePos::new(1, 0), Some(0)),
            None
        );
        assert_eq!(
            eight_way_direction_between(TilePos::new(0, 0), TilePos::new(1, 0), Some(-5)),
            None
        );
        assert_eq!(
            eight_way_direction_between(
                TilePos::new(i32::MAX - 1, 0),
                TilePos::new(0, 0),
                Some(i32::MAX),
            ),
            EightWayDirection::new(2)
        );
    }
}
