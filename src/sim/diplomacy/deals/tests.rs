use super::*;
use crate::sim::diplomacy::war_planning_game;

/// Players 0 and 1 at peace, capitals (with Palace) joined by road; player 0
/// owns `copies` connected Wine tiles west of its capital.
fn trading_game(copies: i32) -> Simulation {
    let mut game = war_planning_game();
    for tile in &mut game.tiles {
        tile.resource = None;
        tile.road = false;
        tile.railroad = false;
    }
    for player in &mut game.players {
        player.ai = false;
    }
    for (x, y) in route_between_capitals(&game) {
        road(&mut game, x, y, None);
    }
    for step in 1..=copies {
        road(&mut game, 8 - step, 20, Some(HUMAN));
        game.tile_mut(8 - step, 20).resource = Some(Resource::Wine);
    }
    game
}

/// Neighbouring tiles from player 0's capital to player 1's, ends excluded.
fn route_between_capitals(game: &Simulation) -> Vec<(i32, i32)> {
    let (mut at, to) = ((8, 20), (12, 24));
    let mut route = Vec::new();
    loop {
        at = game
            .map_wrap
            .eight_way_neighbors(at.0, at.1)
            .min_by_key(|&(x, y)| game.map_wrap.step_distance(x, y, to.0, to.1))
            .unwrap();
        if at == to {
            return route;
        }
        route.push(at);
    }
}

fn road(game: &mut Simulation, x: i32, y: i32, owner: Option<usize>) {
    let tile = game.tile_mut(x, y);
    tile.terrain = Terrain::Grassland;
    tile.road = true;
    tile.owner = owner;
}

#[test]
fn copies_counts_each_connected_tile() {
    let game = trading_game(3);
    assert_eq!(game.resource_copies(HUMAN, Resource::Wine), 3);
    assert_eq!(game.resource_copies(1, Resource::Wine), 0);
}

#[test]
fn unroaded_tile_is_not_a_copy() {
    let mut game = trading_game(3);
    game.tile_mut(5, 20).road = false;
    assert_eq!(game.resource_copies(HUMAN, Resource::Wine), 2);
}

#[test]
fn capitals_need_a_network() {
    let mut game = trading_game(1);
    assert!(game.capitals_connected(HUMAN, 1));
    for (x, y) in route_between_capitals(&game) {
        game.tile_mut(x, y).road = false;
    }
    assert!(!game.capitals_connected(HUMAN, 1));
}
