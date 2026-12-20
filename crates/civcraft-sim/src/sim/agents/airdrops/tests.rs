//! Where a computer nation's paratroopers come down.

use super::*;
use crate::sim::{Building, HUMAN, Pact, Terrain, UnitId, UnitKind};

const HOME: (i32, i32) = (20, 24);

fn airport() -> (Simulation, UnitId) {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.hut = false;
        tile.resource = None;
        tile.known_by.set(1, false);
    }
    game.create_city(1, HOME.0, HOME.1);
    game.cities[0].buildings.push(Building::AIRPORT);
    for tile in &mut game.tiles {
        tile.owner = None;
        tile.road = false;
    }
    game.sign_pact(1, HUMAN, Pact::War);
    game.make_diplomatic_contact(1, HUMAN);
    for _ in 0..3 {
        game.spawn_unit(1, UnitKind::Infantry, HOME.0, HOME.1);
    }
    let troop = game.spawn_unit(1, UnitKind::Paratrooper, HOME.0, HOME.1);
    (game, troop)
}

fn unit(game: &Simulation, id: UnitId) -> Unit {
    game.unit_by_id(id).unwrap().clone()
}

#[test]
fn it_drops_beside_the_city_marched_on_even_where_nobody_has_been() {
    let (mut game, troop) = airport();
    let town = game.east_by(HOME, 6);
    game.create_city(HUMAN, town.0, town.1);
    let city = game.cities[1].id;
    game.ai.memory.land_targets = [(1, city)].into();
    for tile in &mut game.tiles {
        tile.owner = None;
        tile.known_by.set(1, false);
    }
    let paratrooper = unit(&game, troop);
    assert!(game.drops_behind_lines(&paratrooper));
    let now = unit(&game, troop);
    assert!(now.paradropped);
    assert_eq!(now.moves_left, 0);
    assert_eq!(game.map_distance(now.x, now.y, town.0, town.1), 1);
    assert_eq!(game.city_by_id(city).unwrap().owner, HUMAN);
}

#[test]
fn what_stands_on_enemy_land_draws_it_and_a_foreign_unit_bars_the_tile() {
    let (mut game, troop) = airport();
    let far = game.east_by(HOME, 14);
    game.create_city(HUMAN, far.0, far.1);
    let paratrooper = unit(&game, troop);
    let at = game.east_by(HOME, 3);
    assert_eq!(game.landing_value(&paratrooper, at), 0);
    game.tile_mut(at.0, at.1).owner = Some(HUMAN);
    assert_eq!(game.landing_value(&paratrooper, at), 1);
    let tile = game.tile_mut(at.0, at.1);
    tile.mine = true;
    tile.road = true;
    assert_eq!(game.landing_value(&paratrooper, at), 73);
    // Land that is not the enemy's is worth an eighth.
    game.tile_mut(at.0, at.1).owner = None;
    assert_eq!(game.landing_value(&paratrooper, at), 9);
    game.spawn_unit(HUMAN, UnitKind::Worker, at.0, at.1);
    assert_eq!(game.landing_value(&paratrooper, at), 0);
}

#[test]
fn any_city_work_area_doubles_works_once_before_resources() {
    let (mut game, troop) = airport();
    let far = game.east_by(HOME, 14);
    game.create_city(HUMAN, far.0, far.1);
    let paratrooper = unit(&game, troop);
    let inside = game.east_by(HOME, 1);
    let outside = game.east_by(HOME, 4);
    for (x, y) in [inside, outside] {
        let tile = game.tile_mut(x, y);
        tile.owner = Some(HUMAN);
        tile.road = true;
    }
    assert_eq!(game.landing_value(&paratrooper, outside), 9);
    assert_eq!(game.landing_value(&paratrooper, inside), 18);

    let town = game.east_by(HOME, 2);
    game.create_city(HUMAN, town.0, town.1);
    let tile = game.tile_mut(inside.0, inside.1);
    tile.owner = Some(HUMAN);
    tile.resource = Some(crate::sim::Resource::Furs);
    assert_eq!(game.landing_value(&paratrooper, inside), 18 + 256);
}
