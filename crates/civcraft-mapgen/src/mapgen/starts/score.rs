//! What a tile is worth as a start: its worth as a city site, cut down where
//! the land round it is poor (`0x444a18`).
use crate::mapgen::GeneratedTile;
use crate::world::city_site::{self, CITY_AREA, NEAR, SiteTally, SiteTile, tiles_round};
use crate::world::{Regions, Terrain, has_fresh_water, topology::MapWrap};

/// A luxury or a river counts as near within these places, and a lake within
/// [`NEAR_LAKE`].
const NEARBY: usize = 45;
const NEAR_LAKE: usize = 77;

/// The land round a start.
#[derive(Clone, Copy)]
pub(super) struct Surroundings {
    pub(super) terrain: Terrain,
    /// Land among the eight neighbours.
    pub(super) land: i32,
    pub(super) luxury: bool,
    /// Jungle in the city area, the site aside.
    pub(super) jungle: i32,
    /// Neighbours with more than one food, and those with a shield as well.
    pub(super) fed: usize,
    pub(super) fed_with_shield: usize,
    pub(super) fresh_water: bool,
    /// A river or a lake close by.
    pub(super) water_near: bool,
}

impl Surroundings {
    /// The steps in Civ III's order, for each division drops a remainder.
    pub(super) fn cut(self, mut score: i32) -> i32 {
        if self.terrain.irrigation_bonus() == 0 {
            return 0;
        }
        score /= 9 - self.land;
        if !self.luxury {
            score /= 16;
        }
        score /= 32 * self.jungle / 20 + 1;
        match self.fed {
            0 => return 0,
            1 => score /= 64,
            _ => {}
        }
        if self.fed_with_shield < 2 {
            score /= 128;
        }
        if !self.fresh_water {
            score /= if self.water_near { 256 } else { 512 };
        }
        score /= match self.terrain {
            Terrain::Jungle => 1024,
            Terrain::Desert => 2048,
            Terrain::Tundra => 4096,
            _ => 1,
        };
        score.max(1)
    }
}

/// The worth of a start, or 0 where no city may stand.
pub(super) fn start_score(
    wrap: MapWrap,
    tiles: &[GeneratedTile],
    regions: &Regions,
    site: usize,
) -> i32 {
    let terrain = tiles[site].terrain;
    if !terrain.allows_city() {
        return 0;
    }
    let (x, y) = wrap.position(site);
    let fresh_water = has_fresh_water(wrap, (x, y), |x, y| Some((&tiles[wrap.index(x, y)]).into()));
    let mut tally = SiteTally::default();
    let mut round = Surroundings {
        terrain,
        land: 0,
        luxury: false,
        jungle: 0,
        fed: 0,
        fed_with_shield: 0,
        fresh_water,
        water_near: false,
    };
    for (order, at) in tiles_round(wrap, (x, y), NEAR_LAKE) {
        let tile = &tiles[at];
        round.water_near |= regions.is_lake(at) || (tile.river && order < NEARBY);
        round.luxury |= order < NEARBY && tile.resource.is_some_and(|r| r.is_luxury());
        if order < CITY_AREA {
            let seen = SiteTile {
                terrain: tile.terrain,
                resource: tile.resource,
                river: tile.river,
                large_sea: regions.is_sea(at),
            };
            tally.add(seen, order, |_| false);
            round.jungle += i32::from(order > 0 && tile.terrain == Terrain::Jungle);
        }
        if (1..NEAR).contains(&order) {
            round.land += i32::from(!tile.terrain.is_water());
            // Only resources that need no technology feed a first city.
            let known = tile.resource.filter(|r| r.visibility_tech().is_none());
            let (food, shields, _) = tile.terrain.yields_with_resource(known, false);
            if food + i32::from(regions.is_lake(at)) > 1 {
                round.fed += 1;
                round.fed_with_shield += usize::from(shields > 0);
            }
        }
    }
    let fresh = city_site::FRESH_WATER * i32::from(fresh_water);
    round.cut(city_site::BASE + tally.total() + fresh)
}
