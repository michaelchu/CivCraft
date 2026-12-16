//! Where computer nations send their Settlers.

use super::*;
use crate::sim::{HUMAN, Terrain, UnitKind, offset_native_by_map};

const HOME: (i32, i32) = (20, 24);

/// Open grassland with one city of nation 1, whose borders hold its area.
fn homeland() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, HOME.0, HOME.1);
    for tile in &mut game.tiles {
        tile.owner = None;
        tile.river_edges = 0;
    }
    game
}

fn away(dx: i32, dy: i32) -> (i32, i32) {
    offset_native_by_map(HOME.0, HOME.1, dx, dy)
}

fn settler(game: &mut Simulation, (x, y): (i32, i32)) -> Unit {
    let id = game.spawn_unit(1, UnitKind::Settler, x, y);
    game.unit_by_id(id).unwrap().clone()
}

fn fresh(game: &mut Simulation, id: UnitId) -> Unit {
    let moves = game.unit_move_rate(game.unit_by_id(id).unwrap());
    let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
    unit.moves_left = moves;
    unit.clone()
}

#[test]
fn the_first_settler_founds_where_it_stands() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    // Better land next door makes no difference.
    game.tile_mut(HOME.0, HOME.1).terrain = Terrain::Desert;
    let founder = settler(&mut game, HOME);
    game.run_ai_founder(&founder);
    assert_eq!((game.cities[0].x, game.cities[0].y), HOME);
    assert!(game.unit_by_id(founder.id).is_none());
}

#[test]
fn the_settlers_own_tile_wins_among_equals() {
    let mut game = homeland();
    let founder = settler(&mut game, away(5, 0));
    let site = game.best_city_site(&founder).unwrap();
    assert_eq!((site.at, site.score), (away(5, 0), 1_000_040));
    game.run_ai_founder(&founder);
    assert_eq!(game.cities.len(), 2);
}

#[test]
fn a_settler_looks_four_tiles_round_at_home_and_three_elsewhere() {
    let mut game = homeland();
    for tile in &mut game.tiles {
        tile.road = true;
    }
    // At four steps from the Settler, and best of all for its river.
    let start = away(6, 0);
    let prize = away(10, 0);
    game.tile_mut(prize.0, prize.1).river = true;
    let founder = settler(&mut game, start);
    let abroad = game.best_city_site(&founder).unwrap().at;
    assert_ne!(abroad, prize);
    game.tile_mut(start.0, start.1).owner = Some(1);
    // Distance from home costs a site eight a step, so make up for it.
    for (_, at) in game.tiles_round(prize, 9).collect::<Vec<_>>() {
        game.tiles[at].resource = Some(crate::sim::Resource::Gems);
    }
    let founder = fresh(&mut game, founder.id);
    assert_eq!(game.best_city_site(&founder).unwrap().at, prize);
}

#[test]
fn with_nothing_close_the_nearest_site_on_the_landmass_will_do() {
    let mut game = homeland();
    // Nothing within reach takes a city.
    let start = away(1, 0);
    for index in 0..game.tiles.len() {
        let (x, y) = game.map_wrap.position(index);
        if game.map_distance(start.0, start.1, x, y) <= 5 {
            game.tiles[index].terrain = Terrain::Marsh;
        }
    }
    let founder = settler(&mut game, start);
    assert!(!game.has_city_site_nearby(&founder));
    let site = game.best_city_site(&founder).unwrap();
    assert_eq!(game.map_distance(start.0, start.1, site.at.0, site.at.1), 6);
}

#[test]
fn settlers_keep_five_tiles_from_each_others_sites() {
    let mut game = homeland();
    let first = settler(&mut game, away(6, 0));
    let second = settler(&mut game, away(6, 0));
    game.reserve_settlement_site(&first, away(5, 0), 1);
    let site = game.best_city_site(&second).unwrap().at;
    let target = away(5, 0);
    assert!(game.civ3_distance(site.0, site.1, target.0, target.1) >= 5);
    // A Settler's own claim does not stand in its way.
    let own = game.best_city_site(&first).unwrap().at;
    assert!(game.civ3_distance(own.0, own.1, target.0, target.1) < 5);
}

#[test]
fn a_settler_follows_its_errand_until_the_site_is_lost() {
    let mut game = homeland();
    let founder = settler(&mut game, away(1, 0));
    let target = away(6, 0);
    game.reserve_settlement_site(&founder, target, 1);
    game.run_ai_founder(&founder);
    assert_eq!(
        game.ai.memory.settlement_targets[&founder.id].destination,
        target
    );
    game.tile_mut(target.0, target.1).terrain = Terrain::Mountains;
    let founder = fresh(&mut game, founder.id);
    game.run_ai_founder(&founder);
    assert_ne!(
        game.ai.memory.settlement_targets[&founder.id].destination,
        target
    );
}

#[test]
fn a_settler_that_arrives_tired_founds_next_turn() {
    let mut game = homeland();
    let target = away(5, 0);
    let founder = settler(&mut game, away(4, 0));
    game.reserve_settlement_site(&founder, target, 1);
    game.run_ai_founder(&founder);
    let arrived = game.unit_by_id(founder.id).unwrap();
    assert_eq!(((arrived.x, arrived.y), arrived.moves_left), (target, 0));
    let founder = fresh(&mut game, founder.id);
    game.run_ai_founder(&founder);
    assert_eq!(game.cities.len(), 2);
    assert!(game.ai.memory.settlement_targets.is_empty());
}

#[test]
fn a_claim_ends_when_the_settler_changes_hands() {
    let mut game = homeland();
    let founder = settler(&mut game, away(1, 0));
    game.reserve_settlement_site(&founder, away(6, 0), 1);
    game.units.last_mut().unwrap().owner = HUMAN;
    game.prune_settlement_reservations();
    assert!(game.ai.memory.settlement_targets.is_empty());
}

#[test]
fn a_settler_with_nowhere_to_go_joins_a_city_or_disbands() {
    for size in [2, 6] {
        let mut game = homeland();
        for tile in &mut game.tiles {
            tile.owner = Some(HUMAN);
        }
        game.cities[0].size = size;
        for (_, at) in game.tiles_round(HOME, 21).collect::<Vec<_>>() {
            game.tiles[at].owner = Some(1);
            game.tiles[at].irrigation = true;
        }
        game.reconcile_city_workers();
        assert!(!game.free_city_sites(1, None).1);
        let founder = settler(&mut game, HOME);
        let joins = game.can_join_city(&founder, &game.cities[0]);
        assert_eq!(joins, size == 2);
        game.run_ai_founder(&founder);
        assert!(game.unit_by_id(founder.id).is_none());
        assert_eq!(game.cities[0].size > size, joins);
    }
}

#[test]
fn settling_stops_at_twice_the_optimal_number_of_cities() {
    let mut game = homeland();
    assert!(!game.enough_cities(1));
    let most = 2 * game.optimal_cities(1);
    let (width, height) = (game.map_wrap.width(), game.map_wrap.height());
    let spots = (0..height)
        .step_by(4)
        .flat_map(|y| (0..width).step_by(2).map(move |x| (x, y)));
    for (x, y) in spots.filter(|&at| at != HOME).take(most as usize - 1) {
        game.create_city(1, x, y);
    }
    assert!(game.enough_cities(1));
}
