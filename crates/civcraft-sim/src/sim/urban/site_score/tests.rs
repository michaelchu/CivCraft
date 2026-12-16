use super::*;
use crate::sim::{Base, HUMAN, Terrain, UnitKind, offset_native_by_map};

const SITE: (i32, i32) = (20, 24);

fn game() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.river_edges = 0;
    }
    game
}

fn score(game: &Simulation) -> Option<i32> {
    SiteScores::new(game, 1).score(game, SITE)
}

/// The tiles of the site's city area in Civ III's order, without its centre.
fn area(game: &Simulation) -> Vec<(i32, i32)> {
    game.tiles_round(SITE, CITY_AREA)
        .skip(1)
        .map(|(_, at)| game.map_wrap.position(at))
        .collect()
}

/// A city of `owner` at `distance` from the site, in a straight line.
fn city_at(game: &mut Simulation, owner: usize, distance: i32) {
    let (x, y) = offset_native_by_map(SITE.0, SITE.1, distance, 0);
    assert_eq!(game.civ3_distance(SITE.0, SITE.1, x, y), distance);
    game.create_city(owner, x, y);
    // Only the score's own tests give land an owner.
    for tile in &mut game.tiles {
        tile.owner = None;
    }
}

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
        assert!(
            places
                .iter()
                .all(|&(dx, dy)| ((dx + dy) / 2).abs() <= ring && ((dx - dy) / 2).abs() <= ring)
        );
    }
    let game = game();
    let mut ours: Vec<_> = game
        .map_city_radius_at(SITE.0, SITE.1)
        .map(|(_, _, x, y)| (x, y))
        .collect();
    let mut theirs = area(&game);
    theirs.push(SITE);
    ours.sort_unstable();
    theirs.sort_unstable();
    assert_eq!(ours, theirs);
}

/// The report's first worked example.
#[test]
fn a_site_on_open_grassland_is_best_five_tiles_from_the_nearest_city() {
    for (distance, worth) in [(5, 1_000_040), (6, 1_000_032), (7, 1_000_024)] {
        let mut game = game();
        city_at(&mut game, 1, distance);
        assert_eq!(score(&game), Some(worth), "distance {distance}");
    }
    // With no city on the map the distance costs nothing.
    assert_eq!(score(&game()), Some(1_000_040));
}

/// The report's second worked example.
#[test]
fn a_mixed_coastal_site_adds_up_as_in_civ_iii() {
    for (owner, worth) in [(1, 1_000_031), (HUMAN, 1_000_027)] {
        let mut game = game();
        city_at(&mut game, owner, 6);
        let tiles = area(&game);
        game.tile_mut(SITE.0, SITE.1).terrain = Terrain::Plains;
        game.tile_mut(SITE.0, SITE.1).river = true;
        for (index, &(x, y)) in tiles.iter().enumerate() {
            let tile = game.tile_mut(x, y);
            match index {
                0..8 => tile.terrain = Terrain::Coast,
                8..11 => tile.terrain = Terrain::Hills,
                11 => {
                    tile.terrain = Terrain::Plains;
                    tile.resource = Some(Resource::Wheat);
                }
                12 | 13 => tile.river = true,
                _ => {}
            }
        }
        // The coast belongs to a sea of more than twenty tiles.
        for x in 0..game.map_wrap.width() {
            game.tile_mut(x, 0).terrain = Terrain::Coast;
        }
        let (x, _) = SITE;
        for y in 0..SITE.1 - 1 {
            if !tiles.contains(&(x, y)) {
                game.tile_mut(x, y).terrain = Terrain::Coast;
            }
        }
        assert_eq!(score(&game), Some(worth), "nearest city of {owner}");
    }
}

#[test]
fn resources_the_capital_lacks_draw_a_city_whatever_is_known() {
    let mut game = game();
    let plain = score(&game).unwrap();
    let tiles = area(&game);
    let worth = |game: &mut Simulation, at: (i32, i32), resource| {
        // Hills, where a resource changes no tile's class.
        for tile in [tiles[0], tiles[19]] {
            game.tile_mut(tile.0, tile.1).terrain = Terrain::Hills;
            game.tile_mut(tile.0, tile.1).resource = None;
        }
        let before = score(game).unwrap();
        game.tile_mut(at.0, at.1).resource = Some(resource);
        score(game).unwrap() - before
    };
    assert!(plain > BASE);
    // No capital yet: half the worth.
    assert_eq!(worth(&mut game, tiles[0], Resource::Iron), 4);
    assert_eq!(worth(&mut game, tiles[19], Resource::Iron), 2);
    game.create_city(1, 5, 8);
    assert!(!game.resource_visible_to(1, Resource::Iron));
    assert_eq!(worth(&mut game, tiles[0], Resource::Iron), 8);
    assert_eq!(worth(&mut game, tiles[19], Resource::Iron), 4);
    assert_eq!(worth(&mut game, tiles[19], Resource::Gems), 5);
}

#[test]
fn refused_sites() {
    let far = |game: &Simulation| area(game)[8..12].to_vec();
    let mut mountain = game();
    mountain.tile_mut(SITE.0, SITE.1).terrain = Terrain::Mountains;
    assert_eq!(score(&mountain), None);

    let mut foreign = game();
    foreign.tile_mut(SITE.0, SITE.1).owner = Some(HUMAN);
    assert_eq!(score(&foreign), None);

    // Four tiles of the outer ring in other hands are too many.
    let mut hemmed = game();
    for (count, (x, y)) in far(&hemmed).into_iter().enumerate() {
        assert!(score(&hemmed).is_some(), "{count} foreign tiles");
        hemmed.tile_mut(x, y).owner = Some(HUMAN);
    }
    assert_eq!(score(&hemmed), None);

    let mut outpost = game();
    outpost.tile_mut(SITE.0, SITE.1).base = Some(Base::Outpost);
    outpost.structures.insert(SITE, HUMAN);
    assert_eq!(score(&outpost), None);
    outpost.structures.insert(SITE, 1);
    assert!(score(&outpost).is_some());

    let mut camp = game();
    camp.camps.push(crate::sim::environment::camps::Camp {
        tribe: "Goths".into(),
        at: SITE,
    });
    assert_eq!(score(&camp), None);

    // Two tiles off, corner or side, is too close; three is not.
    for (dx, dy, allowed) in [(2, 0, false), (2, 2, false), (3, 0, true)] {
        let mut close = game();
        let (x, y) = offset_native_by_map(SITE.0, SITE.1, dx, dy);
        close.create_city(1, x, y);
        assert_eq!(score(&close).is_some(), allowed, "({dx}, {dy})");
    }
}

#[test]
fn foreign_soldiers_in_sight_lower_a_site() {
    let mut game = game();
    let (x, y) = area(&game)[3];
    game.spawn_unit(1, UnitKind::Warrior, SITE.0, SITE.1);
    game.refresh_visibility();
    let before = score(&game).unwrap();
    game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
    assert_eq!(score(&game), Some(before));
    game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
    assert_eq!(score(&game), Some(before - 1));
}
