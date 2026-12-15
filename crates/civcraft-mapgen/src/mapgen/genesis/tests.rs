use super::*;
use crate::{
    Climate, Landform, MapSize, OceanCoverage, Temperature, WorldAge, generate_for_map_size_with,
};
use std::collections::HashSet;

fn world(seed: u64, size: MapSize, settings: WorldSettings) -> GeneratedMap {
    generate_for_map_size_with(&GenesisMapGenerator, seed, size, settings)
}

fn validate(map: &GeneratedMap, size: MapSize, settings: WorldSettings) {
    let wrap = size.topology().unwrap();
    assert_eq!(map.map_wrap, wrap);
    assert_eq!(map.tiles.len(), wrap.tile_count());
    assert_eq!(map.civilization_count, size.civilization_count());
    assert_eq!(map.starts.len(), map.civilization_count);
    assert_eq!(
        map.starts.iter().collect::<HashSet<_>>().len(),
        map.starts.len()
    );
    for &(x, y) in &map.starts {
        let t = &map.tiles[wrap.index(x, y)];
        assert!(
            t.terrain.allows_city() && !t.hut && !t.terrain.is_water(),
            "{:?} at {x} {y}",
            t.terrain
        );
    }
    let g = Generator {
        wrap,
        civilization_count: map.civilization_count,
    };
    let land = map.tiles.iter().filter(|t| !t.terrain.is_water()).count();
    assert_eq!(
        land,
        (wrap.tile_count() * settings.land_percent() as usize + 50) / 100
    );
    for (i, t) in map.tiles.iter().enumerate() {
        assert!((0..=1000).contains(&t.altitude));
        assert_eq!(t.altitude < settings.shore(), t.terrain.is_water());
        if g.is_polar_cap_tile(i) {
            assert_eq!(t.terrain, Terrain::Ocean);
            assert!(t.resource.is_none() && !t.hut && !t.river && t.river_edges == 0);
        }
        if let Some(resource) = t.resource {
            assert!(t.terrain.resource_options().contains(&resource));
            assert!(
                g.within(i, 1)
                    .all(|j| i == j || map.tiles[j].resource.is_none())
            );
        }
        assert!(!t.hut || !t.terrain.is_water());
        // Genesis keeps tundra open or pine-covered.
        use Terrain as T;
        use TerrainBase as B;
        assert!(
            match t.terrain {
                T::Ocean => t.base_terrain == B::Ocean,
                T::Coast => t.base_terrain == B::Coast,
                T::Sea => t.base_terrain == B::Sea,
                T::Tundra => t.base_terrain == B::Tundra,
                T::Grassland | T::GrasslandShield | T::Jungle | T::Marsh =>
                    t.base_terrain == B::Grassland,
                T::Plains => t.base_terrain == B::Plains,
                T::Desert => t.base_terrain == B::Desert && !t.river,
                T::FloodPlains => t.base_terrain == B::Desert && t.river,
                T::Forest => matches!(t.base_terrain, B::Plains | B::Tundra | B::Grassland),
                T::Mountains | T::Hills | T::Volcano =>
                    matches!(t.base_terrain, B::Plains | B::Grassland | B::Desert),
                T::Glacier | T::Lake => false,
            },
            "{:?} on {:?}, seed {}, tile {i}",
            t.terrain,
            t.base_terrain,
            map.seed
        );
    }
    rivers::tests::validate(wrap, &map.tiles).unwrap();
}

fn miss(map: &GeneratedMap, settings: WorldSettings) -> usize {
    let g = Generator {
        wrap: map.map_wrap,
        civilization_count: map.civilization_count,
    };
    let land: Vec<_> = map.tiles.iter().map(|t| !t.terrain.is_water()).collect();
    geology::shape_error(&g, settings, &land)
}

#[test]
fn replay_preserves_terrain_starts_and_gameplay_stream() {
    let size = MapSize::Tiny;
    let a = world(42, size, WorldSettings::default());
    let b = world(42, size, WorldSettings::default());
    validate(&a, size, Default::default());
    assert_eq!(a.starts, b.starts);
    assert_eq!(a.game_random, b.game_random);
    assert_eq!(a.map_seed, b.map_seed);
    assert_eq!(a.map_seed, super::super::campaign_randomness(42).0);
    assert_eq!(
        bincode::serialize(&a.tiles).unwrap(),
        bincode::serialize(&b.tiles).unwrap()
    );
    assert!(a.tiles.iter().any(|t| t.river));
    assert!(a.tiles.iter().any(|t| t.hut));
    assert!(a.tiles.iter().any(|t| t.resource.is_some()));
}

#[test]
fn legal_starts_and_native_ground_on_extreme_worlds() {
    for size in [
        MapSize::Custom(16, 16),
        MapSize::Custom(36, 48),
        MapSize::Tiny,
    ] {
        for settings in [
            WorldSettings {
                climate: Climate::Arid,
                age: WorldAge::Billion3,
                temperature: Temperature::Cool,
                landform: Landform::Archipelago,
                ocean_coverage: OceanCoverage::Percent80,
            },
            WorldSettings {
                climate: Climate::Wet,
                age: WorldAge::Billion5,
                temperature: Temperature::Warm,
                landform: Landform::Pangaea,
                ocean_coverage: OceanCoverage::Percent60,
            },
        ] {
            validate(&world(1, size, settings), size, settings);
        }
    }
}

#[test]
fn exhausted_start_quotas_repair_dispersed_sites_and_preserve_gameplay_rng() {
    let g = Generator {
        wrap: MapSize::Custom(16, 16).topology().unwrap(),
        civilization_count: 8,
    };
    let n = g.wrap.tile_count();
    let mut tiles: Vec<_> = (0..n)
        .map(|i| {
            let polar = g.is_polar_cap_tile(i);
            GeneratedTile {
                terrain: if polar {
                    Terrain::Ocean
                } else {
                    Terrain::Desert
                },
                base_terrain: if polar {
                    TerrainBase::Ocean
                } else {
                    TerrainBase::Desert
                },
                altitude: if polar { 0 } else { 750 },
                river: false,
                river_edges: 0,
                resource: None,
                hut: false,
            }
        })
        .collect();
    // No starter terrain and no warm locations, even after the repair.
    let original = GameRng::new(123);
    let mut gameplay = original.clone();
    let starts = populate(
        &g,
        &mut tiles,
        &vec![0; n],
        &mut MapRng::new(99),
        &mut gameplay,
    );
    assert_eq!(gameplay, original);
    assert_eq!(starts.len(), g.civilization_count);
    for (i, &(x, y)) in starts.iter().enumerate() {
        let t = &tiles[g.wrap.index(x, y)];
        assert_eq!(
            (t.terrain, t.base_terrain),
            (Terrain::Plains, TerrainBase::Plains)
        );
        assert!(!t.hut);
        assert!(
            starts[..i]
                .iter()
                .all(|&(a, b)| g.wrap.step_distance(x, y, a, b) >= 3)
        );
    }
}

#[test]
#[ignore = "exercise the limits of custom map dimensions in release mode"]
fn custom_size_limits() {
    for size in [
        MapSize::Custom(16, 512),
        MapSize::Custom(512, 16),
        MapSize::Custom(512, 512),
    ] {
        let settings = WorldSettings {
            landform: Landform::Archipelago,
            ocean_coverage: OceanCoverage::Percent60,
            ..Default::default()
        };
        let map = world(7, size, settings);
        validate(&map, size, settings);
        assert_eq!(miss(&map, settings), 0);
    }
}

#[test]
#[ignore = "exercise all 243 world settings combinations"]
fn world_matrix() {
    let mut misses = 0;
    for landform in [
        Landform::Pangaea,
        Landform::Continents,
        Landform::Archipelago,
    ] {
        for ocean_coverage in [
            OceanCoverage::Percent60,
            OceanCoverage::Percent70,
            OceanCoverage::Percent80,
        ] {
            for climate in [Climate::Arid, Climate::Normal, Climate::Wet] {
                for temperature in [Temperature::Cool, Temperature::Temperate, Temperature::Warm] {
                    for age in [WorldAge::Billion3, WorldAge::Billion4, WorldAge::Billion5] {
                        let settings = WorldSettings {
                            landform,
                            ocean_coverage,
                            climate,
                            temperature,
                            age,
                        };
                        let map = world(42, MapSize::Standard, settings);
                        validate(&map, MapSize::Standard, settings);
                        let error = miss(&map, settings);
                        if error > 0 {
                            eprintln!("shape error {error} {settings:?}");
                            misses += 1;
                        }
                        let mut counts = [0usize; Terrain::ALL.len()];
                        for t in &map.tiles {
                            counts[t.terrain as usize] += 1;
                        }
                        eprintln!(
                            "world {landform:?} {} {climate:?} {temperature:?} {} {} {counts:?}",
                            ocean_coverage.percent(),
                            age.billions(),
                            map.tiles.iter().filter(|t| t.river).count()
                        );
                    }
                }
            }
        }
    }
    assert_eq!(misses, 0);
}

#[test]
#[ignore = "compare candidate resolutions with the same seed and settings"]
fn compare_resolutions() {
    for size in [MapSize::Tiny, MapSize::Standard, MapSize::Huge] {
        for scale in [4, 8] {
            for seed in [1, 42, 12345] {
                let request = super::super::map_generation_request(
                    seed,
                    size.topology().unwrap(),
                    Default::default(),
                    size.civilization_count(),
                );
                let now = std::time::Instant::now();
                let map = generate(request, scale);
                let elapsed = now.elapsed();
                validate(&map, size, Default::default());
                let mouths = rivers::tests::validate(map.map_wrap, &map.tiles).unwrap();
                eprintln!(
                    "{size:?} {seed} {scale}x {elapsed:?} {mouths} mouths {} river tiles",
                    map.tiles.iter().filter(|t| t.river).count()
                );
            }
        }
    }
}

#[test]
#[ignore = "measure landform selection before allocating the fine grid"]
fn shape_sweep() {
    let mut errors = 0;
    for size in [
        MapSize::Custom(16, 16),
        MapSize::Tiny,
        MapSize::Standard,
        MapSize::Huge,
    ] {
        let g = Generator {
            wrap: size.topology().unwrap(),
            civilization_count: size.civilization_count(),
        };
        for landform in [
            Landform::Pangaea,
            Landform::Continents,
            Landform::Archipelago,
        ] {
            for ocean_coverage in [
                OceanCoverage::Percent60,
                OceanCoverage::Percent70,
                OceanCoverage::Percent80,
            ] {
                let settings = WorldSettings {
                    landform,
                    ocean_coverage,
                    ..Default::default()
                };
                for seed in 1..=40 {
                    let layout = geology::layout(
                        &g,
                        settings,
                        super::super::campaign_randomness(seed).0,
                        true,
                    );
                    let miss = geology::shape_error(&g, settings, &layout.land);
                    if miss > 0 {
                        eprintln!("miss {size} {landform:?} {ocean_coverage:?} {seed} {miss}");
                        errors += 1;
                    }
                }
            }
        }
    }
    assert_eq!(errors, 0);
}

/// Run explicitly in release mode. Each record can be replayed with
/// --map-generator NAME --map-size SIZE --seed SEED and default world flags.
#[test]
#[ignore = "1,500 matched campaign maps"]
fn campaign_sweep() {
    use super::super::{FractalMapGenerator, OpenSimplexMapGenerator};
    let fractal = FractalMapGenerator::default();
    let generators: [(&str, &dyn MapGenerator); 3] = [
        ("genesis", &GenesisMapGenerator),
        ("fractal", &fractal),
        ("opensimplex", &OpenSimplexMapGenerator),
    ];
    let settings = WorldSettings::default();
    eprintln!(
        "campaign,generator,size,seed,ms,shape_miss,land,river_tiles,mouths,starts_on_rivers,minimum_spacing,minimum_local_food,maximum_local_food"
    );
    for size in [
        MapSize::Tiny,
        MapSize::Small,
        MapSize::Standard,
        MapSize::Large,
        MapSize::Huge,
    ] {
        for seed in 1..=100 {
            for (name, generator) in generators {
                let now = std::time::Instant::now();
                let map = generate_for_map_size_with(generator, seed, size, settings);
                let elapsed = now.elapsed().as_millis();
                let wrap = map.map_wrap;
                let land = map.tiles.iter().filter(|t| !t.terrain.is_water()).count();
                let rivers = map.tiles.iter().filter(|t| t.river).count();
                let mouths: u32 = map
                    .tiles
                    .iter()
                    .filter(|t| t.terrain.is_water())
                    .map(|t| t.river_edges.count_ones())
                    .sum();
                let mut spacing = i32::MAX;
                let mut fresh = 0;
                let mut food = Vec::new();
                for &(x, y) in &map.starts {
                    fresh += usize::from(map.tiles[wrap.index(x, y)].river);
                    for &(a, b) in &map.starts {
                        if (x, y) != (a, b) {
                            spacing = spacing.min(wrap.step_distance(x, y, a, b));
                        }
                    }
                    food.push(
                        wrap.city_radius(x, y)
                            .map(|(_, _, a, b)| map.tiles[wrap.index(a, b)].yields().0)
                            .sum::<i32>(),
                    );
                }
                let error = miss(&map, settings);
                eprintln!(
                    "campaign,{name},{size},{seed},{elapsed},{error},{land},{rivers},{mouths},{fresh},{spacing},{},{}",
                    food.iter().min().unwrap(),
                    food.iter().max().unwrap()
                );
                if name == "genesis" {
                    validate(&map, size, settings);
                    assert_eq!(error, 0);
                    assert!(mouths > 0);
                }
            }
        }
    }
}

#[test]
fn world_controls_change_biomes_runoff_and_relief() {
    // A matched sample avoids depending on one coastline or one continent.
    let mut deserts = [0; 3];
    let mut river = [0; 3];
    let mut cold = [0; 3];
    let mut relief = [0; 3];
    let mut catalog = HashSet::new();
    for seed in 1..=24 {
        for i in 0..3 {
            let climate = [Climate::Arid, Climate::Normal, Climate::Wet][i];
            let temperature = [Temperature::Cool, Temperature::Temperate, Temperature::Warm][i];
            let age = [WorldAge::Billion3, WorldAge::Billion4, WorldAge::Billion5][i];
            for (choice, settings) in [
                WorldSettings {
                    climate,
                    ..Default::default()
                },
                WorldSettings {
                    temperature,
                    ..Default::default()
                },
                WorldSettings {
                    age,
                    ..Default::default()
                },
            ]
            .into_iter()
            .enumerate()
            {
                let map = world(seed, MapSize::Tiny, settings);
                validate(&map, MapSize::Tiny, settings);
                for t in map.tiles {
                    catalog.insert(t.terrain);
                    match choice {
                        0 => {
                            deserts[i] += usize::from(t.base_terrain == TerrainBase::Desert);
                            river[i] += usize::from(t.river);
                        }
                        1 => cold[i] += usize::from(t.base_terrain == TerrainBase::Tundra),
                        _ => {
                            relief[i] += usize::from(matches!(
                                t.terrain,
                                Terrain::Hills | Terrain::Mountains | Terrain::Volcano
                            ))
                        }
                    }
                }
            }
        }
    }
    assert!(
        deserts[0] > deserts[1] && deserts[1] > deserts[2],
        "{deserts:?}"
    );
    assert!(river[0] < river[1] && river[1] < river[2], "{river:?}");
    assert!(cold[0] > cold[1] && cold[1] > cold[2], "{cold:?}");
    assert!(relief[0] > relief[1] && relief[1] > relief[2], "{relief:?}");
    for t in Terrain::ALL {
        assert_eq!(
            catalog.contains(&t),
            !matches!(t, Terrain::Glacier | Terrain::Lake),
            "{t:?}"
        );
    }
}

#[test]
fn small_crowded_archipelago_has_a_strait_between_islands() {
    let size = MapSize::Custom(16, 16);
    let settings = WorldSettings {
        landform: Landform::Archipelago,
        ocean_coverage: OceanCoverage::Percent60,
        ..Default::default()
    };
    let map = world(1, size, settings);
    validate(&map, size, settings);
    assert_eq!(miss(&map, settings), 0);
}

#[test]
fn dry_start_can_move_to_a_river_but_cannot_crowd_a_neighbor() {
    let wrap = super::super::MapWrap::with_dimensions(24, 24).unwrap();
    let g = Generator {
        wrap,
        civilization_count: 2,
    };
    let mut tiles = vec![
        GeneratedTile {
            terrain: Terrain::Grassland,
            base_terrain: TerrainBase::Grassland,
            river: false,
            river_edges: 0,
            hut: false,
            resource: None,
            altitude: 710,
        };
        wrap.tile_count()
    ];
    let mut starts = [(10, 12), (16, 12)];
    let temperature = vec![500; tiles.len()];
    let starters = [Terrain::Grassland];
    tiles[wrap.index(13, 12)].river = true;
    improve_dry_starts(&g, &tiles, &temperature, &starters, &mut starts);
    assert_eq!(starts, [(10, 12), (16, 12)]);
    tiles[wrap.index(7, 12)].river = true;
    improve_dry_starts(&g, &tiles, &temperature, &starters, &mut starts);
    // Moving the first start frees the second to move while keeping six steps.
    assert_eq!(starts, [(7, 12), (13, 12)]);
}

#[test]
fn strategic_targets_scale_with_players_and_share_scarce_habitat() {
    use crate::world::Resource::*;
    let resources = [
        Horses, Iron, Saltpeter, Coal, Oil, Rubber, Aluminum, Uranium,
    ];
    let map = world(
        81,
        MapSize::Standard,
        WorldSettings {
            landform: Landform::Pangaea,
            ocean_coverage: OceanCoverage::Percent60,
            climate: Climate::Normal,
            temperature: Temperature::Warm,
            age: WorldAge::Billion3,
        },
    );
    let counts = resources.map(|r| map.tiles.iter().filter(|t| t.resource == Some(r)).count());
    assert_eq!(counts, [16, 16, 12, 12, 12, 12, 12, 10]);
    let map = world(
        7,
        MapSize::Tiny,
        WorldSettings {
            landform: Landform::Pangaea,
            ocean_coverage: OceanCoverage::Percent80,
            climate: Climate::Arid,
            temperature: Temperature::Cool,
            age: WorldAge::Billion5,
        },
    );
    for resource in resources {
        assert!(
            map.tiles.iter().any(|t| t.resource == Some(resource)),
            "{resource:?}"
        );
    }
}

#[test]
fn crowded_tiny_world_keeps_oil_and_resource_spacing() {
    let settings = WorldSettings {
        landform: Landform::Continents,
        ocean_coverage: OceanCoverage::Percent80,
        climate: Climate::Normal,
        temperature: Temperature::Cool,
        age: WorldAge::Billion5,
    };
    let map = world(514_203_144, MapSize::Tiny, settings);
    validate(&map, MapSize::Tiny, settings);
    assert!(
        map.tiles
            .iter()
            .any(|t| t.resource == Some(crate::world::Resource::Oil))
    );
}

#[test]
fn peninsula_start_keeps_seafood_and_finds_room_for_settlers() {
    let mut map = world(
        123,
        MapSize::Custom(100, 100),
        WorldSettings {
            ocean_coverage: OceanCoverage::Percent80,
            climate: Climate::Wet,
            age: WorldAge::Billion3,
            ..WorldSettings::default()
        },
    );
    let wrap = map.map_wrap;
    // Pin the original peninsula and competing capitals so changes to
    // resource placement cannot move the start away from this test case.
    map.starts = vec![
        (73, 40),
        (27, 38),
        (59, 33),
        (15, 48),
        (29, 85),
        (89, 42),
        (80, 16),
        (27, 66),
    ];
    let g = Generator {
        wrap,
        civilization_count: map.civilization_count,
    };
    // Fix the peninsula itself as well. A generated coastline may move
    // away from both pinned sites when the continental layout changes.
    for i in g.within(wrap.index(80, 16), 15) {
        let (x, y) = wrap.position(i);
        let land = x < 76 || (x <= 80 && (15..=16).contains(&y));
        let t = &mut map.tiles[i];
        (t.terrain, t.base_terrain) = if land {
            (Terrain::GrasslandShield, TerrainBase::Grassland)
        } else {
            (Terrain::Coast, TerrainBase::Coast)
        };
        t.river = false;
        t.river_edges = 0;
        t.resource = None;
        t.hut = false;
    }
    for x in [77, 79] {
        map.tiles[wrap.index(x, 14)].resource = Some(crate::world::Resource::Fish);
    }
    starts::refine(
        &g,
        &mut map.tiles,
        &vec![500; wrap.tile_count()],
        &[
            Terrain::Grassland,
            Terrain::GrasslandShield,
            Terrain::Plains,
        ],
        &mut map.starts,
    );
    let (x, y) = map.starts[6];
    assert!(
        wrap.eight_way_neighbors(x, y)
            .any(|(a, b)| map.tiles[wrap.index(a, b)].terrain.is_water())
    );
    assert!(wrap.city_radius(x, y).any(|(_, _, a, b)| {
        let t = &map.tiles[wrap.index(a, b)];
        t.terrain.is_water() && t.resource.is_some()
    }));
    let room = starts::expansion_room(&map, (x, y), (x, y));
    let tip = starts::expansion_room(&map, (x, y), (80, 16));
    assert!(room > tip && room == 6);
}

#[test]
fn isolated_capitals_gain_productive_expansion_sites() {
    // These maps had isolated or constrained starts in the size audits.
    for (seed, size, landform, climate, temperature, age, minimum) in [
        (
            150_278_840,
            MapSize::Huge,
            Landform::Continents,
            Climate::Arid,
            Temperature::Warm,
            WorldAge::Billion4,
            3,
        ),
        (
            967_767_389,
            MapSize::Tiny,
            Landform::Pangaea,
            Climate::Normal,
            Temperature::Warm,
            WorldAge::Billion4,
            3,
        ),
        (
            207_364_609,
            MapSize::Tiny,
            Landform::Pangaea,
            Climate::Arid,
            Temperature::Cool,
            WorldAge::Billion5,
            1,
        ),
        (
            611_365_455,
            MapSize::Tiny,
            Landform::Continents,
            Climate::Wet,
            Temperature::Warm,
            WorldAge::Billion4,
            3,
        ),
        (
            1_067_842_768,
            MapSize::Small,
            Landform::Archipelago,
            Climate::Arid,
            Temperature::Temperate,
            WorldAge::Billion3,
            3,
        ),
    ] {
        let settings = WorldSettings {
            landform,
            climate,
            temperature,
            age,
            ocean_coverage: OceanCoverage::Percent80,
        };
        let map = world(seed, size, settings);
        validate(&map, size, settings);
        for &site in &map.starts {
            assert!(
                starts::expansion_room(&map, site, site) >= minimum,
                "seed {seed}, site {site:?}"
            );
        }
    }
}

#[test]
fn scarce_hills_support_all_strategic_types_without_adjacent_deposits() {
    use crate::world::Resource::*;
    for (seed, size, landform, climate, temperature) in [
        (
            839_553_918,
            MapSize::Small,
            Landform::Continents,
            Climate::Arid,
            Temperature::Cool,
        ),
        (
            959_419_358,
            MapSize::Tiny,
            Landform::Archipelago,
            Climate::Normal,
            Temperature::Temperate,
        ),
        (
            564_064_029,
            MapSize::Tiny,
            Landform::Pangaea,
            Climate::Wet,
            Temperature::Temperate,
        ),
        (
            1_624_432_170,
            MapSize::Tiny,
            Landform::Continents,
            Climate::Normal,
            Temperature::Cool,
        ),
        (
            1_087_708_674,
            MapSize::Small,
            Landform::Continents,
            Climate::Wet,
            Temperature::Warm,
        ),
    ] {
        let settings = WorldSettings {
            landform,
            climate,
            temperature,
            age: WorldAge::Billion5,
            ocean_coverage: OceanCoverage::Percent80,
        };
        let map = world(seed, size, settings);
        validate(&map, size, settings);
        for resource in [
            Horses, Iron, Saltpeter, Coal, Oil, Rubber, Aluminum, Uranium,
        ] {
            assert!(
                map.tiles.iter().any(|t| t.resource == Some(resource)),
                "seed {seed} missing {resource:?}"
            );
        }
    }
}

mod quality;
