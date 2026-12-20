use super::*;
use crate::{
    Climate, Landform, MapSize, OceanCoverage, Temperature, WorldAge, generate_with_settings,
};
use std::collections::HashSet;

fn world(seed: u64, size: MapSize, settings: WorldSettings) -> GeneratedMap {
    generate_with_settings(seed, size, settings)
}

fn validate(map: &GeneratedMap, size: MapSize, settings: WorldSettings) {
    let wrap = size.topology().unwrap();
    assert_eq!(map.map_wrap, wrap);
    assert_eq!(map.tiles.len(), wrap.tile_count());
    assert_eq!(map.starts.len(), map.civilization_count);
    assert!((1..=size.civilization_count()).contains(&map.civilization_count));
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
        // Genesis keeps tundra flat, open or forested.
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
    hydrology::validate(wrap, &map.tiles).unwrap();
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
                    &Default::default(),
                );
                let now = std::time::Instant::now();
                let map = generate(request, scale);
                let elapsed = now.elapsed();
                validate(&map, size, Default::default());
                let mouths = hydrology::validate(map.map_wrap, &map.tiles).unwrap();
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
#[ignore = "500 Genesis campaign maps"]
fn campaign_sweep() {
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
            let now = std::time::Instant::now();
            let map = world(seed, size, settings);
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
                "campaign,genesis,{size},{seed},{elapsed},{error},{land},{rivers},{mouths},{fresh},{spacing},{},{}",
                food.iter().min().unwrap(),
                food.iter().max().unwrap()
            );
            validate(&map, size, settings);
            assert_eq!(error, 0);
            assert!(mouths > 0);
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
    assert_eq!(counts, [9, 9, 6, 6, 6, 6, 6, 6]);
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

#[test]
fn local_habitat_changes_keep_unrelated_placement_rolls() {
    use crate::mapgen::tests::tile;
    let g = Generator {
        wrap: MapSize::Tiny.topology().unwrap(),
        civilization_count: 4,
    };
    // Remove a grassland candidate without affecting the land mask.
    let mut plain = vec![tile(Terrain::Grassland, None, false); g.wrap.tile_count()];
    let mut edited = plain.clone();
    populate(&g, &mut plain, 42);
    let changed = plain
        .iter()
        .position(|t| t.terrain == Terrain::GrasslandShield)
        .unwrap();
    edited[changed].terrain = Terrain::Volcano;
    populate(&g, &mut edited, 42);
    assert!(plain.iter().any(|t| t.hut));
    assert!(
        plain
            .iter()
            .any(|t| t.resource == Some(crate::world::Resource::Horses))
    );
    for (i, (a, b)) in plain.iter().zip(&edited).enumerate() {
        assert_eq!(a.hut, b.hut);
        assert_eq!(a.resource, b.resource);
        if i != changed {
            assert_eq!(a.terrain, b.terrain);
        }
    }
}

mod quality;
