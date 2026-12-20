use super::score::{Surroundings, start_score};
use super::*;
use crate::mapgen::{MapWrap, tests::tile};
use crate::world::{Terrain, city_site::tiles_round};

const SITE: (i32, i32) = (15, 30);

fn tiny() -> Generator {
    Generator {
        wrap: MapWrap::with_dimensions(30, 60).unwrap(),
        civilization_count: 4,
    }
}

/// Grassland everywhere, and a river on the site.
fn meadow(g: &Generator) -> Vec<GeneratedTile> {
    let mut tiles = vec![tile(Terrain::Grassland, None, false); g.wrap.tile_count()];
    tiles[g.index(SITE.0, SITE.1)].river = true;
    tiles
}

/// The tile at place `order` round the site.
fn near(g: &Generator, order: usize) -> usize {
    tiles_round(g.wrap, SITE, 81).nth(order).unwrap().1
}

fn worth(g: &Generator, tiles: &[GeneratedTile]) -> i32 {
    let regions = Regions::new(g.wrap, |at| tiles[at].terrain.is_water());
    start_score(g.wrap, tiles, &regions, g.index(SITE.0, SITE.1))
}

/// The worked example of the report (section 2), read off a map.
#[test]
fn a_start_on_open_grassland_is_scored_as_in_civ_iii() {
    let g = tiny();
    let mut tiles = meadow(&g);
    assert_eq!(worth(&g, &tiles), 488);
    for order in [1, 2] {
        tiles[near(&g, order)].terrain = Terrain::GrasslandShield;
    }
    tiles[near(&g, 44)].resource = Some(Resource::Wine);
    assert_eq!(worth(&g, &tiles), 1_000_045);
    tiles[near(&g, 44)].resource = None;
    tiles[near(&g, 45)].resource = Some(Resource::Wine);
    assert_eq!(worth(&g, &tiles), 62_502);
}

/// The steps of 1.3, each alone.
#[test]
fn poor_land_cuts_a_start_down() {
    let good = Surroundings {
        terrain: Terrain::Grassland,
        land: 8,
        luxury: true,
        jungle: 0,
        fed: 8,
        fed_with_shield: 2,
        fresh_water: true,
        water_near: true,
    };
    let score = 1_000_045;
    let cut = |change: fn(&mut Surroundings)| {
        let mut land = good;
        change(&mut land);
        land.cut(score)
    };
    assert_eq!(cut(|_| {}), score);
    // Forest and Tundra take no irrigation.
    assert_eq!(cut(|land| land.terrain = Terrain::Forest), 0);
    assert_eq!(cut(|land| land.terrain = Terrain::Tundra), 0);
    assert_eq!(cut(|land| land.land = 4), 200_009);
    assert_eq!(cut(|land| land.luxury = false), score / 16);
    assert_eq!(cut(|land| land.jungle = 1), score / 2);
    assert_eq!(cut(|land| land.jungle = 20), score / 33);
    assert_eq!(cut(|land| land.fed = 0), 0);
    assert_eq!(cut(|land| land.fed = 1), score / 64);
    assert_eq!(cut(|land| land.fed_with_shield = 1), score / 128);
    assert_eq!(cut(|land| land.fresh_water = false), score / 256);
    assert_eq!(
        cut(|land| (land.fresh_water, land.water_near) = (false, false)),
        score / 512
    );
    assert_eq!(cut(|land| land.terrain = Terrain::Desert), score / 2048);
    // Never below 1.
    assert_eq!(
        cut(|land| (land.terrain, land.luxury, land.fed_with_shield) = (Terrain::Desert, false, 0)),
        1
    );
}

#[test]
fn water_and_hidden_resources_feed_a_start_as_in_civ_iii() {
    let g = tiny();
    // Plains and Coast have one food; a lake has one more.
    let mut tiles = vec![tile(Terrain::Plains, None, false); g.wrap.tile_count()];
    tiles[g.index(SITE.0, SITE.1)].river = true;
    tiles[near(&g, 44)].resource = Some(Resource::Wine);
    assert_eq!(worth(&g, &tiles), 0);
    for order in [1, 3] {
        tiles[near(&g, order)].terrain = Terrain::Coast;
    }
    let lake = worth(&g, &tiles);
    assert!(lake > 0);
    // Horses are not yet known. Wheat feeds, and Plains give the shield.
    tiles[near(&g, 5)].resource = Some(Resource::Horses);
    tiles[near(&g, 7)].resource = Some(Resource::Horses);
    assert!((lake..lake + 2).contains(&worth(&g, &tiles)));
    for order in [5, 7] {
        tiles[near(&g, order)].resource = Some(Resource::Wheat);
    }
    assert!(worth(&g, &tiles) > 100 * lake);
    tiles[g.index(SITE.0, SITE.1)].terrain = Terrain::Mountains;
    assert_eq!(worth(&g, &tiles), 0);
}

/// Two landmasses and a shuffled order of scores, as in `example.py`.
struct Toy {
    g: Generator,
    regions: Regions,
    score: Vec<i32>,
    west: usize,
    east: usize,
}

impl Toy {
    fn new() -> Self {
        let g = tiny();
        let land = |tile| {
            let (x, y) = g.wrap.position(tile);
            let x = 2 * x + y % 2;
            ((5..=54).contains(&y) && (4..=27).contains(&x))
                || ((10..=40).contains(&y) && (36..=50).contains(&x))
        };
        let regions = Regions::new(g.wrap, |tile| !land(tile));
        let mut rng = Civ3Rng::new(99);
        let score = (0..g.wrap.tile_count())
            .map(|tile| {
                if land(tile) {
                    1 + rng.below(5000) as i32
                } else {
                    0
                }
            })
            .collect();
        let west = regions.id(g.index(5, 20));
        let east = regions.id(g.index(20, 20));
        Self {
            g,
            regions,
            score,
            west,
            east,
        }
    }

    fn land(&self) -> Land<'_> {
        Land {
            g: &self.g,
            regions: &self.regions,
            score: self.score.clone(),
            village: vec![false; self.score.len()],
            luxuries: vec![self.west, self.west, self.west, self.east],
            sea_quota: 1,
            distance: 11,
        }
    }
}

/// The toy map of the report: the choice (1.2, 1.4) and the seats (1.5).
#[test]
fn the_toy_map_gets_the_starts_of_the_report() {
    let toy = Toy::new();
    assert_eq!(toy.regions.size(toy.g.index(5, 20)), 600);
    assert_eq!(toy.regions.size(toy.g.index(20, 20)), 233);
    let mut rng = Civ3Rng::new(7 + 0x16062);
    let placed = toy.land().place(4, &mut rng);
    assert!(placed.iter().all(|start| start.pass == 0));
    let mut starts: Vec<_> = placed.iter().map(|start| start.tile).collect();
    assert_eq!(starts, [1008, 186, 728, 1263]);
    assert_eq!(
        starts.iter().map(|&at| toy.score[at]).collect::<Vec<_>>(),
        [4991, 4985, 4973, 4971]
    );
    deal(&mut starts, &toy.regions, &mut rng);
    assert_eq!(starts, [728, 186, 1263, 1008]);
    // 32 draws, one a tile, and one for each seat but the person's.
    let mut same = Civ3Rng::new(7 + 0x16062);
    for _ in 0..1835 {
        same.draw();
    }
    assert_eq!(rng.draw(), same.draw());
}

#[test]
fn the_person_gets_a_start_from_the_middle() {
    let toy = Toy::new();
    for (count, place) in [(1, 1), (4, 3), (6, 5), (8, 6), (12, 9), (16, 11)] {
        let mut starts: Vec<_> = (0..count).map(|i| toy.g.index(4, 10 + i)).collect();
        let expected = starts[place - 1];
        deal(&mut starts, &toy.regions, &mut Civ3Rng::new(1));
        assert_eq!(starts[0], expected, "{count} starts");
    }
}

#[test]
fn seats_on_one_landmass_follow_each_other() {
    let toy = Toy::new();
    for seed in 0..20 {
        let mut starts: Vec<_> = (0..8)
            .map(|i| toy.g.index(if i % 2 == 0 { 5 } else { 20 }, 12 + i))
            .collect();
        deal(&mut starts, &toy.regions, &mut Civ3Rng::new(seed));
        let landmasses: Vec<_> = starts.iter().map(|&at| toy.regions.id(at)).collect();
        assert_eq!(landmasses[..4], [landmasses[0]; 4]);
        assert_eq!(landmasses[4..], [landmasses[4]; 4]);
    }
}

/// The table of 1.4, one condition at a time.
#[test]
fn each_pass_asks_for_less() {
    let toy = Toy::new();
    let first = |land: &Land, tile: usize, starts: &[Start]| {
        passes(land.distance)
            .iter()
            .position(|pass| land.allows(tile, pass, starts))
    };
    let start = |x, y| Start {
        tile: toy.g.index(x, y),
        pass: 0,
    };
    let at = |x, y| toy.g.index(x, y);
    let mut land = toy.land();
    let inland = at(8, 30);
    let coast = toy
        .g
        .within(inland, 8)
        .find(|&tile| toy.regions.id(tile) == toy.west && toy.regions.by_sea(tile));
    let coast = coast.unwrap();
    assert!(!toy.regions.by_sea(inland));
    // The sea quota holds until pass 4, and only until it is met.
    assert_eq!(first(&land, coast, &[]), Some(0));
    assert_eq!(first(&land, inland, &[]), Some(4));
    assert_eq!(first(&land, inland, &[start(20, 20)]), Some(0));
    // East has one luxury, so one start in pass 0 while luxuries are left.
    assert_eq!(first(&land, at(22, 35), &[start(20, 15)]), Some(1));
    let mut four = vec![start(20, 15)];
    four.extend([(3, 8), (12, 8), (3, 50)].map(|(x, y)| start(x, y)));
    assert_eq!(first(&land, at(22, 35), &four), Some(0));
    // More than 11 apart, then more than 5, on one landmass only.
    let from = |steps: i32| {
        let (x, y) = crate::world::topology::offset_native_by_map(8, 30, -steps, 0);
        [Start {
            tile: at(x, y),
            pass: 0,
        }]
    };
    for (steps, pass) in [(12, 0), (11, 3), (6, 3), (5, 6), (1, 6), (0, usize::MAX)] {
        let starts = from(steps);
        assert_eq!(toy.regions.id(starts[0].tile), toy.west, "{steps}");
        let expected = Some(pass).filter(|&pass| pass < 8);
        assert_eq!(first(&land, inland, &starts), expected, "{steps} apart");
    }
    // Only the last pass takes a tile without a score, and none a village,
    // water or an outer row.
    land.score[coast] = 0;
    assert_eq!(first(&land, coast, &[]), Some(7));
    land.village[coast] = true;
    assert_eq!(first(&land, coast, &[]), None);
    assert_eq!(first(&land, at(15, 2), &[]), None);
}

#[test]
fn small_landmasses_outer_rows_and_villages() {
    let g = tiny();
    // Islands of 75, 74, 37 and 36 tiles, and land on both outer rows.
    let mut land = vec![false; g.wrap.tile_count()];
    let mut islands = Vec::new();
    for (y, count) in [(5, 75), (20, 74), (35, 37), (50, 36)] {
        let first = g.index(2, y);
        islands.push(first);
        for tile in first..first + count {
            let (x, row) = ((tile - first) % 15, (tile - first) / 15);
            land[g.index(2 + x as i32, y + row as i32)] = true;
        }
    }
    let rows = [g.index(5, 0), g.index(5, 59)];
    for row in rows {
        land[row] = true;
    }
    let regions = Regions::new(g.wrap, |tile| !land[tile]);
    let mut all = Land {
        g: &g,
        regions: &regions,
        score: vec![1; land.len()],
        village: vec![false; land.len()],
        luxuries: Vec::new(),
        sea_quota: 0,
        distance: 11,
    };
    let passes = passes(11);
    let first = |tile| passes.iter().position(|pass| all.allows(tile, pass, &[]));
    assert_eq!(
        islands.iter().map(|&at| first(at)).collect::<Vec<_>>(),
        [Some(0), Some(2), Some(2), Some(5)]
    );
    assert_eq!(rows.map(first), [None, None]);
    // With only two tiles left, two of the four nations get no place.
    for (tile, village) in all.village.iter_mut().enumerate() {
        *village = tile != islands[0] && tile != islands[3];
    }
    let mut placed: Vec<_> = all
        .place(4, &mut Civ3Rng::new(1))
        .into_iter()
        .map(|start| start.tile)
        .collect();
    placed.sort_unstable();
    assert_eq!(placed, [islands[0], islands[3]]);
}

/// The exchange sort swaps each low score to the back. Even a change
/// below the winning score can reverse two otherwise identical leaders.
#[test]
fn lower_scores_can_reverse_tied_starts() {
    let toy = Toy::new();
    let mut land = toy.land();
    land.score[..4].copy_from_slice(&[1, 2, 10, 10]);
    let mut order = [0, 1, 2, 3];
    land.sort(&mut order);
    assert_eq!(order, [2, 3, 1, 0]);
    land.score[0] = 3;
    let mut order = [0, 1, 2, 3];
    land.sort(&mut order);
    assert_eq!(order, [3, 2, 0, 1]);
}
