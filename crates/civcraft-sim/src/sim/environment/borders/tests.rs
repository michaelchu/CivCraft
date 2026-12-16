use super::*;
use crate::sim::HUMAN;
use crate::sim::Terrain;

/// AD-7 regression: the ownership rebuild drops religion state keyed by a
/// city that no longer exists, like the governor and rapture tables.
#[test]
fn ownership_rebuild_prunes_religion_state_of_missing_cities() {
    let mut game = flat_game(Terrain::Grassland);
    game.create_city(HUMAN, 12, 24);
    let live = game.cities.last().unwrap().id;
    let gone = CityId::new(live.get() + 1_000);
    game.religion.cities.insert(live, Default::default());
    game.religion.cities.insert(gone, Default::default());

    game.rebuild_city_ownership();

    assert!(game.religion.cities.contains_key(&live));
    assert!(!game.religion.cities.contains_key(&gone));
}

fn flat_game(terrain: Terrain) -> Simulation {
    let mut game = Simulation::flat_world(terrain);
    for tile in &mut game.tiles {
        tile.border_city = None;
        tile.known_by.fill(false);
    }
    game
}

fn reveal_all(game: &mut Simulation) {
    for tile in &mut game.tiles {
        tile.known_by.fill(true);
    }
}

fn straight_path(
    game: &Simulation,
    start: (i32, i32),
    direction: usize,
    steps: usize,
) -> Vec<(i32, i32)> {
    let mut path = vec![start];
    while path.len() <= steps {
        let previous = *path.last().unwrap();
        path.push(
            game.map_wrap
                .eight_way_neighbor(previous.0, previous.1, direction)
                .expect("test path stays inside the map"),
        );
    }
    path
}

fn owned_tile_count(game: &Simulation) -> usize {
    game.tiles
        .iter()
        .filter(|tile| tile.owner == Some(HUMAN))
        .count()
}

#[test]
fn culture_levels_grow_the_border_to_the_originals_sizes() {
    let mut game = flat_game(Terrain::Grassland);
    let origin = (20, 24);
    game.create_city(HUMAN, origin.0, origin.1);
    reveal_all(&mut game);

    for (history, tiles) in [
        (0, 9),
        (10, 21),
        (100, 37),
        (1_000, 61),
        (10_000, 89),
        (20_000, 137),
    ] {
        game.cities[0].history = history;
        game.rebuild_city_ownership();
        assert_eq!(owned_tile_count(&game), tiles, "culture {history}");
    }
}

#[test]
fn city_size_does_not_expand_the_border() {
    let mut game = flat_game(Terrain::Grassland);
    game.create_city(HUMAN, 20, 24);
    reveal_all(&mut game);
    game.rebuild_city_ownership();
    let square = owned_tile_count(&game);
    assert_eq!(square, 9);

    game.cities[0].size = 12;
    game.rebuild_city_ownership();
    assert_eq!(owned_tile_count(&game), square);
}

#[test]
fn fat_x_extends_one_tile_along_each_diagonal_edge_not_the_screen_axes() {
    let mut game = flat_game(Terrain::Grassland);
    let origin = (20, 24);
    game.create_city(HUMAN, origin.0, origin.1);
    reveal_all(&mut game);
    game.cities[0].history = 10; // Radius 2: the 21-tile fat X.
    game.rebuild_city_ownership();

    // Two steps along a screen axis stay inside the square's reach only for
    // one tile; the X's arms run along the diagonals (3,1) and (2,2).
    let east = straight_path(&game, origin, 2, 2);
    assert_eq!(game.tile(east[1].0, east[1].1).owner, Some(HUMAN));
    assert_eq!(game.tile(east[2].0, east[2].1).owner, None);
    let diagonal = straight_path(&game, origin, 3, 2);
    assert_eq!(game.tile(diagonal[2].0, diagonal[2].1).owner, Some(HUMAN));
}

#[test]
fn borders_claim_every_tile_in_the_shape_seen_or_not() {
    let mut game = flat_game(Terrain::Grassland);
    let origin = (20, 24);
    game.create_city(HUMAN, origin.0, origin.1);
    game.cities[0].history = 10; // Radius 2: the 21-tile fat X.
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
    }
    game.rebuild_city_ownership();
    assert_eq!(owned_tile_count(&game), 21);
    // The claim reveals the terrain it covers to its owner.
    let neighbor = game
        .map_wrap
        .eight_way_neighbor(origin.0, origin.1, 2)
        .unwrap();
    assert_eq!(game.tile(neighbor.0, neighbor.1).owner, Some(HUMAN));
    assert!(game.tile(neighbor.0, neighbor.1).known_by[HUMAN]);
}

#[test]
fn borders_claim_coast_and_sea_like_land_and_ocean_only_nearby() {
    for (water, tiles) in [
        (Terrain::Coast, 61),
        (Terrain::Sea, 61),
        (Terrain::Lake, 61),
        (Terrain::Ocean, 21),
    ] {
        let mut game = flat_game(water);
        game.tile_mut(20, 24).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 20, 24);
        game.cities[0].history = 1_000;
        game.rebuild_city_ownership();
        assert_eq!(owned_tile_count(&game), tiles, "{water:?}");
    }
}

/// The owner of each of `gap`'s four edge neighbours, and who then owns it.
fn filled(edges: [Option<usize>; 4], terrain: Terrain, culture: [i32; 2]) -> Option<usize> {
    let mut game = flat_game(Terrain::Grassland);
    for (player, culture) in game.players.iter_mut().zip(culture) {
        player.history = culture;
    }
    let gap = (20, 24);
    game.tile_mut(gap.0, gap.1).terrain = terrain;
    let mut claims = vec![None; game.tiles.len()];
    for (direction, owner) in [7, 3, 1, 5].into_iter().zip(edges) {
        let (x, y) = game
            .map_wrap
            .eight_way_neighbor(gap.0, gap.1, direction)
            .unwrap();
        claims[game.map_wrap.index(x, y)] = owner.map(|owner| BorderClaim {
            city_id: CityId::new(owner as u32 + 1),
            owner,
            key: (1, 0, 0, 0, owner, CityId::new(owner as u32 + 1)),
        });
    }
    let national: Vec<i64> = (0..game.players.len())
        .map(|owner| game.civilization_culture(owner))
        .collect();
    game.fill_border_gaps(&mut claims, &national);
    claims[game.map_wrap.index(gap.0, gap.1)].map(|claim| claim.owner)
}

#[test]
fn a_tile_between_two_opposite_tiles_of_a_nation_joins_it() {
    let land = Terrain::Grassland;
    let (ours, theirs) = (Some(0), Some(1));
    // Edges in the order north-west, south-east, north-east, south-west.
    assert_eq!(filled([ours, ours, None, None], land, [0, 0]), ours);
    assert_eq!(filled([None, None, theirs, theirs], land, [0, 0]), theirs);
    assert_eq!(filled([ours, None, ours, None], land, [0, 0]), None);
    assert_eq!(filled([ours, theirs, None, None], land, [0, 0]), None);
    // Two nations: more culture, then the north-west pair.
    assert_eq!(filled([ours, ours, theirs, theirs], land, [5, 6]), theirs);
    assert_eq!(filled([ours, ours, theirs, theirs], land, [6, 6]), ours);
    // Water fills too, but not Ocean.
    let coast = filled([ours, ours, None, None], Terrain::Coast, [0, 0]);
    assert_eq!(coast, ours);
    let ocean = filled([ours, ours, None, None], Terrain::Ocean, [0, 0]);
    assert_eq!(ocean, None);
}

#[test]
fn two_cities_join_the_tile_their_borders_leave_between_them() {
    let mut game = flat_game(Terrain::Grassland);
    let route = straight_path(&game, (20, 20), 3, 4);
    game.create_city(HUMAN, route[0].0, route[0].1);
    game.create_city(HUMAN, route[4].0, route[4].1);
    assert_eq!(game.tile(route[2].0, route[2].1).owner, Some(HUMAN));
    // Between two nations it stays unclaimed.
    game.cities[1].owner = 1;
    game.rebuild_city_ownership();
    assert_eq!(game.tile(route[2].0, route[2].1).owner, None);
}

/// Two cities `gap` steps apart along a map axis; returns their ids and the
/// straight path between them. Both are given enough culture to reach it.
fn contest(game: &mut Simulation, gap: usize, history: [i32; 2]) -> ([CityId; 2], Vec<(i32, i32)>) {
    let route = straight_path(game, (20, 20), 3, gap);
    game.create_city(HUMAN, route[0].0, route[0].1);
    game.create_city(1, route[gap].0, route[gap].1);
    reveal_all(game);
    for (city, culture) in game.cities.iter_mut().zip(history) {
        city.history = culture;
    }
    game.rebuild_city_ownership();
    ([game.cities[0].id, game.cities[1].id], route)
}

#[test]
fn nearest_city_owns_a_contested_tile_whatever_its_size() {
    let mut game = flat_game(Terrain::Grassland);
    let (ids, route) = contest(&mut game, 5, [1_000, 1_000]);
    game.cities[0].size = 1;
    game.cities[1].size = 12;
    game.rebuild_city_ownership();
    // Two steps from the small city, three from the big one.
    assert_eq!(game.tile(route[2].0, route[2].1).border_city, Some(ids[0]));
    assert_eq!(game.tile(route[3].0, route[3].1).border_city, Some(ids[1]));
}

use crate::sim::culture::BorderRefresh;

#[test]
fn culture_gain_inside_a_tier_refreshes_a_contested_tile() {
    let mut game = flat_game(Terrain::Grassland);
    // Each owner's first city holds the Palace and gains 1 culture per turn.
    let (ids, route) = contest(&mut game, 4, [100, 100]);
    let middle = route[2];
    assert_eq!(game.tile(middle.0, middle.1).border_city, Some(ids[0]));
    // 100 to 101 stays in its level but passes the rival's 100, which decides
    // the equidistant tile, so borders refresh before the next nation acts.
    let refresh = game.record_city_history(1);
    assert_eq!(refresh, BorderRefresh::Contest);
    assert_eq!(game.city_culture_score(&game.cities[1]), 101);
    game.refresh_borders_for_culture(ids[1], refresh);
    assert_eq!(game.tile(middle.0, middle.1).border_city, Some(ids[1]));
}

#[test]
fn culture_gain_that_cannot_reorder_a_contest_needs_no_rebuild() {
    // No border nearby.
    let mut alone = flat_game(Terrain::Grassland);
    alone.create_city(HUMAN, 20, 24);
    reveal_all(&mut alone);
    alone.cities[0].history = 100;
    assert_eq!(alone.record_city_history(0), BorderRefresh::None);
    // A tier change is an expansion.
    alone.cities[0].history = 999;
    let last = alone.last_notification_id();
    assert_eq!(alone.record_city_history(0), BorderRefresh::Expansion);
    assert_eq!(alone.script_tags_since(last), ["CULTUREBORDERVERBOSE"]);

    // A rival border overlaps, but its culture is nowhere near the gain.
    let mut far = flat_game(Terrain::Grassland);
    contest(&mut far, 4, [100, 500]);
    assert_eq!(far.record_city_history(0), BorderRefresh::None);

    // Overlapping borders of one owner never change who owns a tile.
    let mut same = flat_game(Terrain::Grassland);
    let route = straight_path(&same, (20, 20), 3, 4);
    same.create_city(HUMAN, route[0].0, route[0].1);
    same.create_city(HUMAN, route[4].0, route[4].1);
    reveal_all(&mut same);
    same.cities[0].history = 100;
    same.cities[1].history = 100;
    same.rebuild_city_ownership();
    assert_eq!(same.record_city_history(0), BorderRefresh::None);
}

#[test]
fn culture_gain_that_leaves_the_tie_break_unchanged_needs_no_rebuild() {
    let mut game = flat_game(Terrain::Grassland);
    // Equal culture: the older city already wins every equidistant tile.
    contest(&mut game, 4, [100, 100]);
    assert_eq!(game.record_city_history(0), BorderRefresh::None);
    // The younger city catching up to a tie at 101 does not overtake it.
    game.cities[0].history = 101;
    game.cities[1].history = 100;
    assert_eq!(game.record_city_history(1), BorderRefresh::None);
    assert_eq!(game.city_culture_score(&game.cities[1]), 101);
    // Passing it does.
    game.cities[1].history = 101;
    assert_eq!(game.record_city_history(1), BorderRefresh::Contest);
}

#[test]
fn contest_refresh_keeps_a_cities_worker_assignments() {
    let mut game = flat_game(Terrain::Grassland);
    let (ids, _) = contest(&mut game, 4, [100, 100]);
    let owned_workable: Vec<_> = game
        .map_city_radius(&game.cities[0])
        .map(|(_, _, x, y)| (x, y))
        .filter(|&(x, y)| game.tile_can_support_worker(&game.cities[0], x, y))
        .collect();
    // A deliberate choice: the last tile the city could work.
    let chosen = *owned_workable.last().unwrap();
    game.cities[0].worked_tiles = vec![chosen];
    game.refresh_borders_for_culture(ids[0], BorderRefresh::Contest);
    assert_eq!(game.cities[0].worked_tiles, vec![chosen]);
}

#[test]
fn nearest_city_wins_even_against_much_more_culture() {
    let mut game = flat_game(Terrain::Grassland);
    let (ids, route) = contest(&mut game, 5, [1_000, 1_000]);
    game.cities[1].history = 1_000_000;
    game.rebuild_city_ownership();
    assert_eq!(game.tile(route[2].0, route[2].1).border_city, Some(ids[0]));
}

#[test]
fn equidistant_tile_goes_to_higher_culture_then_older_city() {
    let mut game = flat_game(Terrain::Grassland);
    let (ids, route) = contest(&mut game, 4, [100, 100]);
    let middle = route[2];
    // Equal culture: the older (first founded) city keeps it.
    assert_eq!(game.tile(middle.0, middle.1).border_city, Some(ids[0]));
    game.cities[1].history = 101;
    game.rebuild_city_ownership();
    assert_eq!(game.tile(middle.0, middle.1).border_city, Some(ids[1]));
    game.cities[1].history = 100;
    game.rebuild_city_ownership();
    assert_eq!(game.tile(middle.0, middle.1).border_city, Some(ids[0]));
}

#[test]
fn the_nearer_band_wins_and_ties_go_to_the_lower_nation() {
    let mut game = flat_game(Terrain::Grassland);
    let (ids, _) = contest(&mut game, 4, [1_000, 1_000]);
    game.cities[0].size = 2;
    game.cities[1].size = 9;
    game.rebuild_city_ownership();
    let centers = [
        (game.cities[0].x, game.cities[0].y),
        (game.cities[1].x, game.cities[1].y),
    ];
    let first_pass: Vec<_> = game.tiles.iter().map(|tile| tile.border_city).collect();
    let mut contested = 0;
    for (index, tile) in game.tiles.iter().enumerate() {
        let Some(owner) = tile.border_city else {
            continue;
        };
        let (x, y) = game.map_wrap.position(index);
        let bands = centers.map(|center| game.map_wrap.border_band(center, (x, y)));
        let [Some(first), Some(second)] = bands else {
            continue;
        };
        if first.max(second) <= 4 && (x, y) != centers[0] && (x, y) != centers[1] {
            let expected = if first <= second { ids[0] } else { ids[1] };
            assert_eq!(owner, expected, "tile ({x},{y}) bands {bands:?}");
            contested += 1;
        }
    }
    assert!(contested > 0);

    // Ownership is a pure function of the cities: no dependence on earlier
    // claims or on the order the cities are scanned.
    for tile in &mut game.tiles {
        tile.border_city = None;
        tile.owner = None;
    }
    game.cities.reverse();
    game.rebuild_city_ownership();
    let second_pass: Vec<_> = game.tiles.iter().map(|tile| tile.border_city).collect();
    assert_eq!(first_pass, second_pass);
}

/// Both cities are in the second band, though their exact distances differ: 8
/// and 10, squared on the doubled grid.
#[test]
fn cities_in_one_band_are_equally_near() {
    let mut game = flat_game(Terrain::Grassland);
    let (near, tile, far) = ((19, 18), (20, 20), (21, 21));
    assert_ne!(
        game.map_wrap
            .culture_rank_distance(near.0, near.1, tile.0, tile.1),
        game.map_wrap
            .culture_rank_distance(far.0, far.1, tile.0, tile.1)
    );
    assert_eq!(
        game.map_wrap.border_band(near, tile),
        game.map_wrap.border_band(far, tile)
    );
    for (slot, at) in [(0, near), (1, far)] {
        game.create_city(slot, at.0, at.1);
    }
    let owner = |game: &mut Simulation, culture: [i32; 2], founded: [i32; 2]| {
        for (index, city) in game.cities.iter_mut().enumerate() {
            city.history = culture[index];
            city.founded_turn = founded[index];
        }
        game.rebuild_city_ownership();
        game.tile(tile.0, tile.1).owner
    };
    assert_eq!(owner(&mut game, [10, 11], [1, 1]), Some(1), "more culture");
    assert_eq!(
        owner(&mut game, [10, 10], [5, 4]),
        Some(1),
        "the older city"
    );
    assert_eq!(
        owner(&mut game, [10, 10], [5, 5]),
        Some(0),
        "the lower number"
    );
    game.players[1].history = 1;
    let national = owner(&mut game, [10, 10], [5, 5]);
    assert_eq!(national, Some(1), "more national culture");
}

#[test]
fn cultural_claims_discover_owned_tiles_without_granting_current_sight() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.units.clear();
    sim.cities.clear();
    sim.observed_map = Default::default();
    for tile in &mut sim.tiles {
        tile.terrain = Terrain::Grassland;
        tile.known_by.fill(false);
        tile.owner = None;
        tile.border_city = None;
    }
    sim.set_viewer_view_everywhere(false, false);
    sim.create_city(HUMAN, 20, 24);
    sim.cities.last_mut().unwrap().history = 100;
    sim.rebuild_city_ownership();
    sim.refresh_visibility();
    // Outside the city's sight radius and its first two border levels.
    let mut position = (20, 24);
    for direction in [3, 3, 3] {
        position = sim
            .map_wrap
            .eight_way_neighbor(position.0, position.1, direction)
            .unwrap();
    }
    let (x, y) = position;
    assert_eq!(sim.tile(x, y).owner, Some(HUMAN));
    let rendered = sim.render_tile_view(x, y);
    assert!(rendered.seen);
    assert!(rendered.visible);
    assert_eq!(
        sim.viewer_known_tile(x, y).unwrap().terrain,
        Terrain::Grassland
    );
    assert_eq!(sim.viewer_last_seen_owner_at(x, y), Some(HUMAN));
    assert!(!sim.render_tile_view(30, 24).seen);
}

#[test]
fn border_source_bounded_scan_matches_border_shape_contains() {
    use std::collections::BTreeSet;
    for wrap in [
        MapWrap::with_dimensions(36, 48).unwrap(),
        MapWrap::with_dimensions(16, 16).unwrap(),
        MapWrap::with_dimensions(20, 24).unwrap(),
    ] {
        let samples = [
            (0, 0),
            (0, 1),
            (wrap.width() - 1, wrap.height() - 1),
            (wrap.width() / 2, wrap.height() / 2),
        ];
        for (sx, sy) in samples {
            for radius in 0..=6 {
                let source = BorderSource {
                    city_id: CityId::new(1),
                    owner: HUMAN,
                    tile_index: wrap.index(sx, sy),
                    x: sx,
                    y: sy,
                    radius,
                    culture: 0,
                    founded_turn: 0,
                };
                let mut visited = BTreeSet::new();
                source.for_each_tile(wrap, |tile_index, band| {
                    let nearest = wrap.border_band((sx, sy), wrap.position(tile_index));
                    assert!(nearest.is_some_and(|nearest| nearest <= band));
                    visited.insert(tile_index);
                });
                let expected: BTreeSet<usize> = (0..wrap.tile_count())
                    .filter(|&tile_index| {
                        wrap.border_shape_contains((sx, sy), wrap.position(tile_index), radius)
                    })
                    .collect();
                assert_eq!(
                    visited, expected,
                    "mismatch for wrap={wrap:?}, origin=({sx},{sy}), radius={radius}"
                );
            }
        }
    }
}
