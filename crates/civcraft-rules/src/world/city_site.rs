//! What the land round a tile is worth to a city (`0x444250`). Computer
//! nations and the choice of starting places share these parts.

use super::{Resource, Terrain, topology::MapWrap};

/// Every site starts from this, so only a refused tile scores nothing.
pub const BASE: i32 = 1_000_000;
/// The tiles a city may work, its own among them.
pub const CITY_AREA: usize = 21;
/// The tile itself and its neighbours.
pub const NEAR: usize = 9;
/// What fresh water at the site adds.
pub const FRESH_WATER: i32 = 4;

/// Civ III's numbering of the tiles round a place (`0x5f66a0`): the place
/// itself, then ring after ring. Steps are along the rows of the map, where
/// a tile's corners lie two apart.
pub fn nearby_offset(index: i32) -> (i32, i32) {
    if index == 0 {
        return (0, 0);
    }
    let mut ring = 1;
    while index >= (2 * ring + 1) * (2 * ring + 1) {
        ring += 1;
    }
    // The place on its ring, counted from one.
    let mut place = index - (2 * ring - 1) * (2 * ring - 1) + 1;
    if ring > 1 {
        // The corners of the larger rings come last.
        match 8 * ring - place {
            3 => return (0, -2 * ring),
            2 => return (2 * ring, 0),
            1 => return (0, 2 * ring),
            0 => return (-2 * ring, 0),
            _ => {}
        }
        for side in 1..4 {
            place += i32::from(place >= 2 * ring * side);
        }
    }
    if place <= 2 * ring {
        (place, place - 2 * ring)
    } else if place <= 4 * ring {
        (4 * ring - place, place - 2 * ring)
    } else if place <= 6 * ring {
        (4 * ring - place, 6 * ring - place)
    } else {
        (place - 8 * ring, 6 * ring - place)
    }
}

/// The places listed round a tile: as far as any aircraft flies.
const PLACES: usize = 33 * 33;

/// The first `count` places, [`PLACES`] at most, round a tile in Civ III's order,
/// with the tile index of each that is on the map.
pub fn tiles_round(
    wrap: MapWrap,
    (x, y): (i32, i32),
    count: usize,
) -> impl Iterator<Item = (usize, usize)> {
    static OFFSETS: std::sync::LazyLock<[(i32, i32); PLACES]> =
        std::sync::LazyLock::new(|| std::array::from_fn(|order| nearby_offset(order as i32)));
    let offsets = &OFFSETS[..count];
    let column = 2 * x + y.rem_euclid(2);
    offsets
        .iter()
        .enumerate()
        .filter_map(move |(order, (dx, dy))| {
            let row = y + dy;
            let (x, y) = wrap.normalize((column + dx - row.rem_euclid(2)).div_euclid(2), row)?;
            Some((order, wrap.index(x, y)))
        })
}

/// What the score reads of one tile.
#[derive(Clone, Copy)]
pub struct SiteTile {
    pub terrain: Terrain,
    pub resource: Option<Resource>,
    pub river: bool,
    /// Water in a body of more than [`super::LAKE_TILES`] tiles, which gives
    /// a shield.
    pub large_sea: bool,
}

impl SiteTile {
    /// Food, shields and commerce with every improvement the terrain takes,
    /// whatever the nation has learned.
    fn improved_yields(self, centre: bool) -> (i32, i32, i32) {
        let terrain = self.terrain;
        let (food, shields, commerce) = terrain.yields_with_resource(self.resource, false);
        let food = if centre {
            2
        } else {
            food + terrain.irrigation_bonus() + i32::from(terrain.is_water())
        };
        (
            food,
            shields + terrain.mine_bonus() + i32::from(self.large_sea),
            commerce + terrain.road_trade_bonus(),
        )
    }

    /// Technology makes no difference: a nation is drawn to Iron it cannot
    /// yet see. `lacking` tells whether its capital is without a resource.
    fn resource_worth(self, near: bool, lacking: impl Fn(Resource) -> bool) -> i32 {
        let Some(resource) = self.resource else {
            return 0;
        };
        if !resource.is_luxury() && !resource.is_strategic() {
            return 1;
        }
        let worth = match (lacking(resource), near) {
            (true, true) => 8,
            (true, false) | (false, true) => 4,
            (false, false) => 2,
        };
        worth + i32::from(resource.is_luxury())
    }
}

/// The tiles of a city area, sorted into classes by what they can yield.
#[derive(Default)]
pub struct SiteTally {
    score: i32,
    rich: i32,
    fair: i32,
    poor: i32,
    taken: i32,
}

impl SiteTally {
    /// Counts the tile at place `order` of the area.
    pub fn add(&mut self, tile: SiteTile, order: usize, lacking: impl Fn(Resource) -> bool) {
        self.score += tile.resource_worth(order < NEAR, lacking) + i32::from(tile.river);
        let (food, shields, commerce) = tile.improved_yields(order == 0);
        match (food, shields > 0, commerce > 0) {
            (3.., true, _) => self.rich += 1,
            (3.., false, true) => self.score += 1,
            (2.., true, _) | (2.., _, true) => self.fair += 1,
            (1.., true, _) | (1.., _, true) => self.poor += 1,
            (0, _, _) => self.score -= 1,
            _ => {}
        }
    }

    /// Counts a tile that another city already works.
    pub fn add_taken(&mut self) {
        self.taken += 1;
    }

    pub fn total(&self) -> i32 {
        self.score + self.poor / 3 + 2 * (self.rich - self.taken) + self.fair / 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_round_a_tile_are_numbered_as_in_civ_iii() {
        let first: Vec<_> = (0..9).map(nearby_offset).collect();
        assert_eq!(
            first,
            [
                (0, 0),
                (1, -1),
                (2, 0),
                (1, 1),
                (0, 2),
                (-1, 1),
                (-2, 0),
                (-1, -1),
                (0, -2)
            ]
        );
        assert_eq!(
            (21..25).map(nearby_offset).collect::<Vec<_>>(),
            [(0, -4), (4, 0), (0, 4), (-4, 0)]
        );
        // Each ring is complete, and the city area comes before the corners.
        for ring in 1..=4 {
            let count = (2 * ring + 1) * (2 * ring + 1);
            let places: std::collections::BTreeSet<_> = (0..count).map(nearby_offset).collect();
            assert_eq!(places.len(), count as usize);
            assert!(places.iter().all(
                |&(dx, dy)| ((dx + dy) / 2).abs() <= ring && ((dx - dy) / 2).abs() <= ring
            ));
        }
        let site = (20, 24);
        let mut ours: Vec<_> = MapWrap::X
            .city_radius(site.0, site.1)
            .map(|(_, _, x, y)| MapWrap::X.index(x, y))
            .collect();
        let mut theirs: Vec<_> = tiles_round(MapWrap::X, site, CITY_AREA)
            .map(|(_, at)| at)
            .collect();
        ours.sort_unstable();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);
    }
}
