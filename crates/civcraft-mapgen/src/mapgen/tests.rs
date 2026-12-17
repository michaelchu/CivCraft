//! Regression tests for the behavior of the parent module.

use super::*;
use crate::world::Resource;

pub(super) fn tile(terrain: Terrain, resource: Option<Resource>, river: bool) -> GeneratedTile {
    GeneratedTile {
        terrain,
        base_terrain: TerrainBase::default(),
        altitude: 0,
        hut: false,
        river,
        river_edges: 0,
        resource,
    }
}

/// The named presets are the conquests.biq WSIZ records.
#[test]
fn named_map_sizes_match_the_civ3_world_size_records() {
    let named = [
        MapSize::Tiny,
        MapSize::Small,
        MapSize::Standard,
        MapSize::Large,
        MapSize::Huge,
    ];
    for (size, record) in named
        .into_iter()
        .zip(civcraft_rules::rules::game_rules::CIV3_WORLD_SIZES)
    {
        assert!(size.to_string().eq_ignore_ascii_case(record.name));
        let topology = size.topology().unwrap();
        assert_eq!(
            (2 * topology.width(), topology.height()),
            (record.width, record.height),
            "{size}"
        );
        assert_eq!(
            civcraft_rules::rules::game_rules::Civ3WorldSize::closest_to_area(
                topology.tile_count()
            ),
            &record
        );
        assert_eq!(size.civilization_count(), record.civilizations, "{size}");
    }
}

/// Mirrors Civ III behavior.
#[test]
fn native_map_sizes_select_their_rosters_and_generate_matching_starts() {
    for (size, expected) in [
        (MapSize::Tiny, 4),
        (MapSize::Small, 6),
        (MapSize::Standard, 8),
        (MapSize::Large, 12),
        (MapSize::Huge, 16),
    ] {
        assert_eq!(size.civilization_count(), expected);
    }

    for (size, expected) in [
        (MapSize::Tiny, 4),
        (MapSize::Small, 6),
        (MapSize::Standard, 8),
        (MapSize::Large, 12),
        (MapSize::Huge, 16),
    ] {
        let map = generate_for_map_size(42, size);
        assert_eq!(map.civilization_count, expected, "{size}");
        assert_eq!(map.starts.len(), expected, "{size}");
        assert_eq!(
            map.tiles.len(),
            size.topology().unwrap().tile_count(),
            "{size}"
        );
    }
}

/// Mirrors Freeciv behavior.
#[test]
fn map_rng_uses_the_shared_reference_primitive() {
    for seed in [0, 42, u64::MAX] {
        let mut map = MapRng::new(seed);
        let folded_seed = seed as u32 ^ (seed >> 32) as u32;
        let mut game = crate::random::GameRng::new(folded_seed);
        // Cross many ring boundaries and rejection-heavy ranges.
        for _ in 0..137 {
            assert_eq!(map.draw(2_147_483_649), game.draw(2_147_483_649));
        }
        for limit in [0, 1, 2, 3, 100, 2_147_483_649, u32::MAX].repeat(23) {
            assert_eq!(game.draw(limit), map.draw(limit));
        }
    }
}

#[test]
fn campaign_seed_draws_a_distinct_map_seed_and_preserves_game_rng_state() {
    for seed in [1, 42, 12345, u64::MAX] {
        let (map_seed, gameplay_rng) = campaign_randomness(seed);
        let mut expected_rng = crate::random::GameRng::new(seed as u32);
        let mut expected_seed = expected_rng.draw(u32::MAX) & (u32::MAX >> 1);
        while expected_seed == 0 {
            expected_seed = expected_rng.draw(u32::MAX) & (u32::MAX >> 1);
        }
        assert_eq!(map_seed, expected_seed);
        assert_eq!(gameplay_rng, expected_rng);
        assert_ne!(u64::from(map_seed), seed);
    }
}

#[test]
fn starts_draw_nothing_from_the_campaign_stream() {
    let seed = 42;
    let (map_seed, initial_gameplay_rng) = campaign_randomness(seed);
    let map = generate(seed);
    assert_eq!(map.seed, seed);
    assert_eq!(map.map_seed, map_seed);
    assert_eq!(map.game_random, initial_gameplay_rng);
}

#[test]
fn reference_fractal_height_consumes_jitter_for_shared_and_bounded_midpoints() {
    fn subdivision_calls(xl: i32, yt: i32, xr: i32, yb: i32) -> usize {
        if xr - xl <= 0 || yb - yt <= 0 || (xr - xl == 1 && yb - yt == 1) {
            return 0;
        }
        let xmid = (xl + xr) / 2;
        let ymid = (yt + yb) / 2;
        1 + subdivision_calls(xl, yt, xmid, ymid)
            + subdivision_calls(xl, ymid, xmid, yb)
            + subdivision_calls(xmid, yt, xr, ymid)
            + subdivision_calls(xmid, ymid, xr, yb)
    }

    let wrap = MapWrap::with_dimensions(36, 48).unwrap();
    let generator = Generator {
        wrap,
        civilization_count: 8,
    };
    let divisions = 6;
    let step = wrap.width() + wrap.height();
    let mut expected = crate::random::GameRng::new(123);

    // Initial grid, five midpoint calculations per recursive call, then
    // Freeciv's final per-tile fuzz pass.
    for _ in 0..divisions * (divisions + 1) {
        expected.draw((2 * step) as u32);
    }
    let mut calls = 0;
    for x in 0..divisions {
        for y in 0..divisions {
            calls += subdivision_calls(
                x * wrap.width() / divisions,
                y * (wrap.height() - 1) / divisions,
                (x + 1) * wrap.width() / divisions,
                (y + 1) * (wrap.height() - 1) / divisions,
            );
        }
    }
    for _ in 0..calls * 5 {
        expected.draw(step as u32);
    }
    for _ in 0..wrap.tile_count() {
        expected.draw(4);
    }

    let mut map_rng = MapRng::new(123);
    generator.shelf_detail_field(&mut map_rng, divisions);
    assert_eq!(map_rng.draw(1000), expected.draw(1000));
}
pub(super) fn map_checksum(tiles: &[GeneratedTile]) -> u64 {
    let mut checksum = 0xcbf29ce484222325_u64;
    for tile in tiles {
        let terrain = match tile.terrain {
            Terrain::Sea => b' ',
            Terrain::Ocean => b':',
            Terrain::Coast => b'c',
            Terrain::Lake => b'+',
            Terrain::Glacier => b'a',
            Terrain::Desert => b'd',
            Terrain::Forest => b'f',
            Terrain::Grassland => b'g',
            Terrain::GrasslandShield => b'q',
            Terrain::Hills => b'h',
            Terrain::Jungle => b'j',
            Terrain::Mountains => b'm',
            Terrain::Plains => b'p',
            Terrain::Marsh => b's',
            Terrain::Tundra => b't',
            Terrain::FloodPlains => b'u',
            Terrain::Volcano => b'v',
        };
        let mut extras = (u64::from(tile.hut) << 5) | (u64::from(tile.river) << 17);
        if let Some(resource) = tile.resource {
            extras |= 1 << (18 + resource as u32);
        }
        for value in [u64::from(terrain), tile.altitude as u64, extras] {
            checksum = (checksum ^ value).wrapping_mul(0x100000001b3);
        }
    }
    checksum
}
#[test]
fn landform_parser_accepts_native_world_setup_choices() {
    assert_eq!("archipelago".parse(), Ok(Landform::Archipelago));
    assert_eq!("CONTINENTS".parse(), Ok(Landform::Continents));
    assert_eq!("pangaea".parse(), Ok(Landform::Pangaea));
    assert!("islands".parse::<Landform>().is_err());
}

#[test]
fn temperature_parser_accepts_native_world_setup_choices() {
    assert_eq!("cool".parse(), Ok(Temperature::Cool));
    assert_eq!("TEMPERATE".parse(), Ok(Temperature::Temperate));
    assert_eq!("warm".parse(), Ok(Temperature::Warm));
    assert!("hot".parse::<Temperature>().is_err());
}

/// Mirrors Civ III behavior.
#[test]
fn native_ocean_coverage_parser_accepts_documented_world_setup_values() {
    assert_eq!("60".parse(), Ok(OceanCoverage::Percent60));
    assert_eq!("70".parse(), Ok(OceanCoverage::Percent70));
    assert_eq!("80".parse(), Ok(OceanCoverage::Percent80));
    assert!("75".parse::<OceanCoverage>().is_err());
}

/// Mirrors Civ III behavior.
#[test]
fn native_climate_parser_accepts_documented_world_setup_values() {
    assert_eq!("arid".parse(), Ok(Climate::Arid));
    assert_eq!("normal".parse(), Ok(Climate::Normal));
    assert_eq!("wet".parse(), Ok(Climate::Wet));
    assert!("humid".parse::<Climate>().is_err());
}

/// Mirrors Civ III behavior.
#[test]
fn native_world_age_parser_accepts_documented_world_setup_values() {
    assert_eq!("3".parse(), Ok(WorldAge::Billion3));
    assert_eq!("4".parse(), Ok(WorldAge::Billion4));
    assert_eq!("5".parse(), Ok(WorldAge::Billion5));
    assert!("6".parse::<WorldAge>().is_err());
}

#[cfg(test)]
mod wrap_generation_tests {
    use super::*;

    /// Mirrors Civ III behavior.
    #[test]
    fn generated_terrain_neighbors_use_reciprocal_native_eight_way_topology() {
        for wrap in [MapWrap::X] {
            let generator = Generator {
                wrap,
                civilization_count: crate::world::DEFAULT_CIVILIZATION_COUNT,
            };
            let y = wrap.height() / 2;
            for x in [0, wrap.width() / 2, wrap.width() - 1] {
                let center = generator.index(x, y);
                let neighbors: Vec<_> = generator.neighbors(center).collect();
                assert_eq!(neighbors.len(), 8, "{wrap} neighbor count at {x},{y}");
                let unique: std::collections::HashSet<_> = neighbors.iter().copied().collect();
                assert_eq!(unique.len(), 8, "duplicate neighbor at {wrap} {x},{y}");
                for &neighbor in &neighbors {
                    assert!(generator.neighbors(neighbor).any(|tile| tile == center));
                    assert_eq!(generator.distance(center, neighbor), 1);
                }
                assert_eq!(
                    generator
                        .within(center, 1)
                        .collect::<std::collections::HashSet<_>>(),
                    unique.into_iter().chain([center]).collect()
                );
            }
        }
    }

    #[test]
    fn ivory_can_spawn_on_plains_in_default_wrap_x_campaigns() {
        assert!((1..=24).any(|seed| {
            generate_with_wrap(seed, MapWrap::X)
                .tiles
                .iter()
                .any(|tile| {
                    tile.terrain == Terrain::Plains && tile.resource == Some(Resource::Ivory)
                })
        }));
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_cylinder_keeps_polar_edges_ocean_and_has_valid_starts() {
        for seed in [0, 1, 42, 1337, 12345, 700001, 2147483647] {
            let a = generate_with_wrap(seed, MapWrap::X);
            let b = generate_with_wrap(seed, MapWrap::X);
            assert_eq!(a.map_wrap, MapWrap::X);
            assert_eq!(a.starts, b.starts);
            assert_eq!(
                bincode::serialize(&a.tiles).unwrap(),
                bincode::serialize(&b.tiles).unwrap()
            );
            for y in [0, 1, a.map_wrap.height() - 2, a.map_wrap.height() - 1] {
                for x in 0..a.map_wrap.width() {
                    let edge = &a.tiles[a.map_wrap.index(x, y)];
                    assert_eq!(edge.terrain, Terrain::Ocean);
                    assert_eq!(edge.base_terrain, TerrainBase::Ocean);
                    assert!(edge.resource.is_none() && !edge.river && !edge.hut);
                }
            }
            assert!(
                a.starts
                    .iter()
                    .all(|&(x, y)| !a.tiles[a.map_wrap.index(x, y)].terrain.is_water())
            );
            let g = Generator {
                wrap: MapWrap::X,
                civilization_count: crate::world::DEFAULT_CIVILIZATION_COUNT,
            };
            assert!(
                g.neighbors(g.index(10, 0))
                    .all(|i| g.wrap.position(i).1 < g.wrap.height() / 2)
            );
            assert_eq!(
                bincode::serialize(&a.tiles).unwrap(),
                bincode::serialize(&generate(seed).tiles).unwrap()
            );
        }
    }
    /// Mirrors Civ III behavior.
    #[test]
    fn native_shelf_rules_put_coast_by_land_and_sea_by_coast() {
        for wrap in [MapWrap::X] {
            let generator = Generator {
                wrap,
                civilization_count: crate::world::DEFAULT_CIVILIZATION_COUNT,
            };
            let land = generator.index(wrap.width() / 2, wrap.height() / 2);
            let mut terrain = vec![Terrain::Ocean; wrap.tile_count()];
            terrain[land] = Terrain::Grassland;
            generator.finish_water(&mut terrain);

            for (tile, &water) in terrain.iter().enumerate() {
                let adjacent: Vec<_> = generator.neighbors(tile).collect();
                if water.is_water() && adjacent.iter().any(|&next| !terrain[next].is_water()) {
                    assert_eq!(
                        water,
                        Terrain::Coast,
                        "shoreline at {:?}",
                        wrap.position(tile)
                    );
                }
                if water == Terrain::Ocean {
                    assert!(
                        adjacent.iter().all(|&next| terrain[next] != Terrain::Coast),
                        "ocean directly borders coast at {:?} on {wrap}",
                        wrap.position(tile)
                    );
                }
            }
            assert!(terrain.contains(&Terrain::Coast));
            assert!(terrain.contains(&Terrain::Sea));
            assert!(terrain.contains(&Terrain::Ocean));
        }
    }
}
#[test]
fn default_world_uses_genesis() {
    let fixed = generate_from_request(map_generation_request(
        42,
        MapWrap::X,
        WorldSettings::default(),
        crate::world::DEFAULT_CIVILIZATION_COUNT,
        &RosterChoice::default(),
    ));
    let actual = generate(42);
    assert_eq!(map_checksum(&fixed.tiles), map_checksum(&actual.tiles));
    assert_eq!(fixed.starts, actual.starts);
    assert_eq!(fixed.game_random, actual.game_random);

    let expected = generate_with_settings(42, MapSize::Tiny, WorldSettings::default());
    assert_eq!(
        map_checksum(&expected.tiles),
        map_checksum(&generate_for_map_size(42, MapSize::Tiny).tiles)
    );
}

#[test]
fn generated_maps_match_the_chosen_landform() {
    let mut misses = Vec::new();
    for landform in [
        Landform::Pangaea,
        Landform::Continents,
        Landform::Archipelago,
    ] {
        for seed in 1..=8 {
            let settings = WorldSettings {
                landform,
                ..Default::default()
            };
            let map = generate_with_settings(seed, MapSize::Tiny, settings);
            let sizes = land_mass_sizes(&map);
            let land: usize = sizes.iter().sum();
            let scaled = |index: usize| sizes.get(index).map_or(0, |size| size * 100);
            let fits = match landform {
                Landform::Pangaea => scaled(0) >= 80 * land,
                Landform::Continents => scaled(0) <= 70 * land && scaled(1) >= 15 * land,
                Landform::Archipelago => scaled(0) <= 35 * land,
            };
            if !fits {
                misses.push((landform, seed, sizes));
            }
        }
    }
    assert!(misses.is_empty(), "{misses:?}");
}

/// Land mass sizes of a finished map, largest first.
fn land_mass_sizes(map: &GeneratedMap) -> Vec<usize> {
    let generator = Generator {
        wrap: map.map_wrap,
        civilization_count: map.civilization_count,
    };
    let terrain: Vec<_> = map.tiles.iter().map(|tile| tile.terrain).collect();
    let mut sizes: Vec<_> = generator
        .components(&terrain, false)
        .iter()
        .map(Vec::len)
        .collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes
}

/// Mirrors Civ III behavior.
#[test]
fn generated_river_markers_become_reciprocal_native_edges() {
    let wrap = MapWrap::X;
    let mut map = generate_with_wrap(42, wrap);
    let (x, y) = (10, 20);
    let (nx, ny) = wrap.eight_way_neighbor(x, y, 1).unwrap();
    map.tiles[wrap.index(x, y)].terrain = Terrain::Grassland;
    map.tiles[wrap.index(nx, ny)].terrain = Terrain::Grassland;
    map.tiles[wrap.index(x, y)].river = true;
    map.tiles[wrap.index(nx, ny)].river = true;
    crate::world::topology::rebuild_river_edges(wrap, &mut map.tiles);
    assert_ne!(map.tiles[wrap.index(x, y)].river_edges & (1 << 1), 0);
    assert_ne!(map.tiles[wrap.index(nx, ny)].river_edges & (1 << 5), 0);
}

#[test]
fn generated_river_courses_have_only_reciprocal_edges() {
    let wrap = MapWrap::X;
    let map = generate_with_wrap(42, wrap);
    let mut edge_count = 0;
    for (index, tile) in map.tiles.iter().enumerate() {
        let (x, y) = wrap.position(index);
        for direction in 0..crate::world::topology::EIGHT_WAY_DIRS.len() {
            if tile.river_edges & (1 << direction) == 0 {
                continue;
            }
            edge_count += 1;
            let (nx, ny) = wrap.eight_way_neighbor(x, y, direction).unwrap();
            assert_ne!(
                map.tiles[wrap.index(nx, ny)].river_edges & (1 << ((direction + 4) % 8)),
                0
            );
        }
    }
    assert!(edge_count > 0);
}
