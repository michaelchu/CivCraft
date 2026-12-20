use super::*;
use crate::mapgen::grid::step;
use crate::mapgen::tests::{map_checksum, tile};
use crate::mapgen::{Climate, Landform, MapGenerator, MapSize, OceanCoverage, Temperature};
use crate::mapgen::{WorldAge, generate_from_request, request_for_roster};
use crate::random::GameRng;
use crate::world::{Resource, topology::MapWrap};

const LANDFORMS: [Landform; 3] = [
    Landform::Archipelago,
    Landform::Continents,
    Landform::Pangaea,
];

fn request(seed: u64, size: MapSize, settings: WorldSettings) -> MapGenerationRequest {
    let mut request = request_for_roster(seed, size, settings, &Default::default());
    request.generator = MapGenerator::Civ3;
    request
}

/// A map from the number that Civ III's own setup screen shows.
fn numbered(map_seed: u32, size: MapSize, settings: WorldSettings) -> GeneratedMap {
    generate(MapGenerationRequest {
        map_seed,
        gameplay_rng: GameRng::new(1),
        ..request(1, size, settings)
    })
}

fn small() -> Generator {
    Generator {
        wrap: MapWrap::with_dimensions(16, 32).unwrap(),
        civilization_count: 4,
    }
}

/// A map with one terrain everywhere but where `other` puts another.
fn painted<'a>(
    g: &'a Generator,
    terrain: Terrain,
    other: impl Fn(i32, i32) -> Option<Terrain>,
) -> Land<'a> {
    let mut tiles = vec![tile(terrain, None, false); g.wrap.tile_count()];
    for (at, tile) in tiles.iter_mut().enumerate() {
        let (x, y) = g.wrap.position(at);
        set(tile, other(x, y).unwrap_or(terrain));
    }
    Land {
        masses: Masses::new(g.wrap, &tiles),
        g,
        seed: 42,
        settings: WorldSettings::default(),
        tiles,
    }
}

/// Land from row 8 to row 23, in the middle of the sea.
fn belt(g: &Generator) -> Land<'_> {
    painted(g, Terrain::Sea, |_, y| {
        (8..24).contains(&y).then_some(Terrain::Grassland)
    })
}

fn count(tiles: &[GeneratedTile], terrain: Terrain) -> usize {
    tiles.iter().filter(|tile| tile.terrain == terrain).count()
}

/// Counts from a second port of the program, which agrees tile for tile.
#[test]
fn two_maps_match_the_reference() {
    let wet = WorldSettings {
        ocean_coverage: OceanCoverage::Percent60,
        landform: Landform::Archipelago,
        climate: Climate::Wet,
        temperature: Temperature::Cool,
        age: WorldAge::Billion3,
    };
    for (seed, size, settings, counts, [villages, resources, rivers]) in [
        (
            7,
            MapSize::Standard,
            WorldSettings::default(),
            [
                598, 577, 2495, 131, 36, 197, 189, 79, 87, 221, 119, 6, 205, 37, 23,
            ],
            [25, 189, 218],
        ),
        (
            11,
            MapSize::Tiny,
            wet,
            [
                516, 330, 298, 8, 0, 82, 65, 28, 85, 127, 95, 12, 106, 28, 20,
            ],
            [13, 74, 0],
        ),
    ] {
        let tiles = numbered(seed, size, settings).tiles;
        let found = [
            Terrain::Coast,
            Terrain::Sea,
            Terrain::Ocean,
            Terrain::Desert,
            Terrain::FloodPlains,
            Terrain::Plains,
            Terrain::Grassland,
            Terrain::GrasslandShield,
            Terrain::Tundra,
            Terrain::Hills,
            Terrain::Mountains,
            Terrain::Volcano,
            Terrain::Forest,
            Terrain::Jungle,
            Terrain::Marsh,
        ]
        .map(|terrain| count(&tiles, terrain));
        assert_eq!(found, counts, "{size}");
        let total = |has: fn(&GeneratedTile) -> bool| tiles.iter().filter(|t| has(t)).count();
        assert_eq!(total(|tile| tile.hut), villages);
        assert_eq!(total(|tile| tile.resource.is_some()), resources);
        assert_eq!(total(|tile| tile.river), rivers);
    }
}

#[test]
fn a_seed_always_gives_the_same_map() {
    let map = |seed| generate(request(seed, MapSize::Standard, WorldSettings::default()));
    let first = map(42);
    let again = map(42);
    assert_eq!(first.starts, again.starts);
    assert_eq!(
        bincode::serialize(&first.tiles).unwrap(),
        bincode::serialize(&again.tiles).unwrap()
    );
    assert_ne!(map_checksum(&first.tiles), map_checksum(&map(43).tiles));
    // Keep the original golden map independent of the campaign seed mapping.
    let original = numbered(1_750_943_380, MapSize::Standard, WorldSettings::default());
    assert_eq!(map_checksum(&original.tiles), 0x5a06_f5bf_ddaa_3ae4);
    assert_eq!(first.map_seed, 42);
}

/// Ranges round the means of 100 maps for each choice.
#[test]
fn maps_of_every_size_and_shape_are_sound() {
    let mut broken = 0;
    for size in [
        MapSize::Tiny,
        MapSize::Small,
        MapSize::Standard,
        MapSize::Large,
        MapSize::Huge,
    ] {
        for landform in LANDFORMS {
            let settings = WorldSettings {
                landform,
                ..Default::default()
            };
            let mut seen = Vec::new();
            for seed in 1..=20 {
                let map = generate(request(seed, size, settings));
                assert_eq!(map.starts.len(), size.civilization_count(), "{size} {seed}");
                broken += usize::from(!rivers_are_whole(&map));
                seen.extend(map.tiles);
            }
            let land = seen.iter().filter(|t| !t.terrain.is_water()).count();
            let share = land * 100 / seen.len();
            assert!((24..=28).contains(&share), "{size} {landform:?}: {share}");
            for (terrain, least, most) in [
                (Terrain::Hills, 10, 15),
                (Terrain::Mountains, 5, 11),
                (Terrain::Forest, 11, 20),
                (Terrain::Desert, 4, 12),
                (Terrain::Plains, 11, 20),
                (Terrain::Jungle, 3, 10),
            ] {
                let share = count(&seen, terrain) * 100 / land;
                assert!(
                    (least..=most).contains(&share),
                    "{size} {landform:?} {terrain:?}: {share}"
                );
            }
        }
    }
    // A mouth across the seam starts its river inland, as in Civ III.
    assert!(broken <= 5, "{broken} of 300");
}

/// Whether every river reaches water and both tiles of each edge carry it.
fn rivers_are_whole(map: &GeneratedMap) -> bool {
    let g = Generator {
        wrap: map.map_wrap,
        civilization_count: 0,
    };
    let has = |tile: usize, edge: usize| map.tiles[tile].river_edges & (1 << edge) != 0;
    let mut whole = true;
    let mut wet = vec![false; map.tiles.len()];
    let mut found = Vec::new();
    for tile in 0..map.tiles.len() {
        for edge in [1, 3, 5, 7] {
            if has(tile, edge) {
                let over = step(&g, tile, edge).unwrap();
                whole &= has(over, (edge + 4) % 8);
            }
        }
        if map.tiles[tile].river
            && g.neighbors(tile)
                .any(|near| map.tiles[near].terrain.is_water())
        {
            wet[tile] = true;
            found.push(tile);
        }
    }
    while let Some(tile) = found.pop() {
        for near in g.neighbors(tile) {
            if map.tiles[near].river && !wet[near] {
                wet[near] = true;
                found.push(near);
            }
        }
    }
    let mut tiles = map.tiles.iter().zip(wet);
    whole && tiles.all(|(tile, wet)| wet || !tile.river)
}

#[test]
fn maps_of_odd_sizes_work() {
    for size in ["16x16", "20x200", "80x60"] {
        for landform in LANDFORMS {
            let settings = WorldSettings {
                landform,
                ..Default::default()
            };
            let map = generate_from_request(request(3, size.parse().unwrap(), settings));
            assert!(!map.starts.is_empty(), "{size} {landform:?}");
        }
    }
}

#[test]
fn a_game_without_barbarians_has_no_villages() {
    let mut request = request(42, MapSize::Tiny, WorldSettings::default());
    request.villages = false;
    assert!(generate(request).tiles.iter().all(|tile| !tile.hut));
}

#[test]
fn a_fractal_is_cut_at_a_share_of_its_points() {
    use fractal::{Edges, Fractal};
    let ground = Fractal::new(2, Edges::Poles, 42);
    let size = (128, 64);
    let points = || (0..128).flat_map(|x| (0..64).map(move |y| (x, y)));
    for percent in [30, 72] {
        let cut = ground.percentile(percent);
        let below = |cut| points().filter(|&at| ground.sample(at, size) < cut).count() * 100 / 8192;
        assert!(below(cut) <= percent && below(cut + 1) > percent);
    }
    assert!((0..128).all(|x| ground.sample((x, 0), size) == 0));
}

#[test]
fn each_shape_asks_for_its_own_landmasses() {
    let g = small();
    // Columns of land this wide, with water between them.
    let fits = |landform, widths: &[i32]| {
        let land = painted(&g, Terrain::Sea, |x, _| {
            let mut left = 0;
            widths.iter().find_map(|&width| {
                let on = (left..left + width).contains(&x);
                left += width + 1;
                on.then_some(Terrain::Grassland)
            })
        });
        super::land::fits(landform, &land.masses)
    };
    assert!(fits(Landform::Archipelago, &[3, 3, 2]));
    assert!(!fits(Landform::Archipelago, &[5, 3, 2]));
    assert!(fits(Landform::Continents, &[6, 5, 1]));
    assert!(!fits(Landform::Continents, &[8, 4]));
    assert!(fits(Landform::Pangaea, &[10]));
    assert!(!fits(Landform::Pangaea, &[8, 1]));
}

#[test]
fn old_worlds_are_flatter() {
    let g = small();
    let rough = |age| {
        let mut land = painted(&g, Terrain::Grassland, |_, _| None);
        land.settings.age = age;
        land.add_relief();
        land.tiles.len() - count(&land.tiles, Terrain::Grassland)
    };
    assert!(rough(WorldAge::Billion3) > rough(WorldAge::Billion5));
}

/// Lots are small, joined, and keep hills apart from flat land.
#[test]
fn lots_split_the_land() {
    let g = small();
    let land = belt(&g);
    let lots = land.lots();
    for (tile, lot) in lots.iter().enumerate() {
        assert!(!land.is_water(tile) || lot.is_none());
    }
    let most = lots.iter().flatten().max().unwrap() + 1;
    for lot in 0..most {
        let size = lots.iter().filter(|&&other| other == Some(lot)).count();
        assert!(size <= 16, "{size}");
    }
}

#[test]
fn it_is_cold_at_the_poles_and_wet_at_the_equator() {
    let g = small();
    // One lot takes one biome, so part the land by rows.
    let mut land = painted(&g, Terrain::Grassland, |_, _| None);
    let rows: Vec<_> = (0..g.wrap.tile_count())
        .map(|tile| Some(g.wrap.position(tile).1 as usize))
        .collect();
    land.add_climate(&rows);
    for (tile, &row) in rows.iter().enumerate() {
        let soil = land.tiles[tile].base_terrain;
        match row.unwrap() {
            0 | 31 => assert_eq!(soil, TerrainBase::Tundra),
            8..24 => assert_ne!(soil, TerrainBase::Tundra),
            _ => {}
        }
    }
}

#[test]
fn dry_land_gets_one_tile_of_fresh_water() {
    let g = small();
    let mut land = belt(&g);
    land.add_lakes();
    assert_eq!(count(&land.tiles, Terrain::Coast), 1);
    land.add_lakes();
    assert_eq!(count(&land.tiles, Terrain::Coast), 1);
}

#[test]
fn four_soils_do_not_meet() {
    let g = small();
    let south = g.index(5, 12);
    let [north, east, west] = [0, 1, 7].map(|way| step(&g, south, way).unwrap());
    let mut land = belt(&g);
    land.set(north, Terrain::Plains);
    land.set(east, Terrain::Desert);
    land.set(west, Terrain::Tundra);
    land.part_soils();
    // On an even row the tile to the northwest comes first.
    assert_eq!(land.tiles[south].terrain, Terrain::Tundra);
}

#[test]
fn tundra_keeps_off_desert_and_deep_water_off_land() {
    let g = small();
    let mut land = belt(&g);
    let tundra = g.index(5, 12);
    land.set(tundra, Terrain::Tundra);
    land.set(step(&g, tundra, 3).unwrap(), Terrain::Desert);
    land.smooth();
    assert_eq!(land.tiles[tundra].terrain, Terrain::Grassland);
    assert_eq!(land.tiles[g.index(5, 7)].terrain, Terrain::Coast);
}

/// A river starts at the shore, floods desert and ends in a mountain.
#[test]
fn a_river_runs_from_a_mountain_through_flood_plains() {
    let g = Generator {
        wrap: MapWrap::with_dimensions(40, 60).unwrap(),
        civilization_count: 4,
    };
    let mut land = painted(&g, Terrain::Sea, |_, y| {
        (8..52).contains(&y).then_some(Terrain::Desert)
    });
    // A straight shore has no mouth, so cut bays into it.
    for x in (0..40).step_by(3) {
        land.set(g.index(x, 51), Terrain::Sea);
    }
    land.masses = Masses::new(g.wrap, &land.tiles);
    land.add_rivers();
    let edged = |tile: &&GeneratedTile| tile.river_edges != 0;
    assert!(land.tiles.iter().filter(edged).count() > 5);
    assert!(
        land.tiles
            .iter()
            .filter(edged)
            .all(|tile| tile.terrain != Terrain::Desert)
    );
    assert!(count(&land.tiles, Terrain::Mountains) > 0);
    assert!(count(&land.tiles, Terrain::FloodPlains) > 5);
}

#[test]
fn resources_keep_their_distance() {
    let map = generate(request(42, MapSize::Standard, WorldSettings::default()));
    let g = Generator {
        wrap: map.map_wrap,
        civilization_count: 8,
    };
    let masses = Masses::new(g.wrap, &map.tiles);
    let mut homes = std::collections::BTreeMap::new();
    for (tile, resource) in map
        .tiles
        .iter()
        .enumerate()
        .filter_map(|(tile, at)| Some((tile, at.resource?)))
    {
        let mass = |tile| masses.of(tile);
        let far = |steps| {
            g.within(tile, steps)
                .filter(|&near| near != tile && mass(near) == mass(tile))
                .filter_map(|near| map.tiles[near].resource)
                .collect::<Vec<_>>()
        };
        let options = map.tiles[tile].terrain.resource_options();
        assert!(options.contains(&resource), "{resource:?}");
        if resource.is_strategic() {
            assert_eq!(far(1), []);
            assert!(far(3).iter().all(|&other| other != resource));
        } else if resource.is_luxury() {
            assert!(far(1).iter().all(|&other| other == resource));
            assert!(
                far(3)
                    .iter()
                    .all(|&other| other == resource || !other.is_luxury())
            );
            let home = *homes.entry(resource as usize).or_insert(masses.of(tile));
            assert_eq!(home, masses.of(tile), "one landmass has all {resource:?}");
        }
    }
    assert_eq!(homes.len(), 8);
    assert!(map.tiles.iter().any(|t| t.resource == Some(Resource::Iron)));
}

#[test]
fn villages_and_bonus_grassland_lie_on_open_land() {
    let g = small();
    let mut land = belt(&g);
    land.place_villages();
    land.place_bonus_grassland();
    let villages: Vec<_> = (0..land.tiles.len())
        .filter(|&tile| land.tiles[tile].hut)
        .collect();
    assert!(!villages.is_empty());
    for &village in &villages {
        assert!(!land.is_water(village));
        let near = g.within(village, 3).filter(|near| villages.contains(near));
        assert_eq!(near.count(), 1);
    }
    let bonus = count(&land.tiles, Terrain::GrasslandShield);
    assert!((60..110).contains(&bonus), "a third of 256: {bonus}");
}
