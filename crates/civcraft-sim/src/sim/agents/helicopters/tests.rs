//! Where computer nations fly their Helicopters, and who rides in them.

use super::*;
use crate::sim::{Building, CityId, HUMAN, Pact, Terrain, UnitKind, UnitOrder};

const HOME: At = (4, 24);
const FORWARD: At = (14, 24);
const TARGET: At = (18, 24);

/// Two guarded cities of nation 1, the forward one near the city it marches on.
fn front() -> (Simulation, CityId) {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.hut = false;
        tile.resource = None;
        tile.known_by.fill(true);
    }
    game.create_city(1, HOME.0, HOME.1);
    game.create_city(1, FORWARD.0, FORWARD.1);
    game.create_city(HUMAN, TARGET.0, TARGET.1);
    let target = game.cities[2].id;
    game.sign_pact(1, HUMAN, Pact::War);
    game.ai.memory.land_targets.insert((1, target));
    for at in [HOME, FORWARD] {
        for _ in 0..4 {
            game.spawn_unit(1, UnitKind::Infantry, at.0, at.1);
        }
    }
    (game, target)
}

fn unit(game: &Simulation, id: UnitId) -> Unit {
    game.unit_by_id(id).unwrap().clone()
}

fn board(game: &mut Simulation, kind: UnitKind, helicopter: UnitId) -> UnitId {
    let at = unit(game, helicopter);
    let id = game.spawn_unit(1, kind, at.x, at.y);
    assert!(game.board_specific_ship(id, helicopter));
    id
}

#[test]
fn troops_board_the_fullest_undamaged_helicopter_in_their_city() {
    let (mut game, _) = front();
    let empty = game.spawn_unit(1, UnitKind::Helicopter, FORWARD.0, FORWARD.1);
    let started = game.spawn_unit(1, UnitKind::Helicopter, FORWARD.0, FORWARD.1);
    let damaged = game.spawn_unit(1, UnitKind::Helicopter, FORWARD.0, FORWARD.1);
    board(&mut game, UnitKind::Infantry, started);
    for _ in 0..2 {
        board(&mut game, UnitKind::Infantry, damaged);
    }
    let index = game.unit_index_by_id(damaged).unwrap();
    game.units[index].hp -= 1;
    let troop = game.spawn_unit(1, UnitKind::Marine, FORWARD.0, FORWARD.1);
    let marine = unit(&game, troop);
    assert!(game.boards_helicopter(&marine));
    assert_eq!(unit(&game, troop).transport, Some(started));
    assert_eq!(game.cargo_count(empty), 0);
    // It carries foot soldiers only.
    let tank = game.spawn_unit(1, UnitKind::Tank, FORWARD.0, FORWARD.1);
    let tank = unit(&game, tank);
    assert!(!game.boards_helicopter(&tank));
}

#[test]
fn it_flies_to_the_city_near_the_front_and_lets_its_passengers_off() {
    let (mut game, _) = front();
    let helicopter = game.spawn_unit(1, UnitKind::Helicopter, HOME.0, HOME.1);
    let troop = board(&mut game, UnitKind::Infantry, helicopter);
    // Nothing in range of home is worth a landing.
    for tile in &mut game.tiles {
        tile.road = false;
    }
    for at in (0..game.tiles.len())
        .map(|index| game.map_wrap.position(index))
        .collect::<Vec<_>>()
    {
        if game.map_wrap.step_distance(HOME.0, HOME.1, at.0, at.1) <= 6
            && game.city_at(at.0, at.1).is_none()
        {
            game.spawn_unit(HUMAN, UnitKind::Worker, at.0, at.1);
        }
    }
    assert_eq!(game.run_ai_aircraft(helicopter), "rebase");
    for id in [helicopter, troop] {
        assert_eq!((unit(&game, id).x, unit(&game, id).y), FORWARD);
    }
    assert_eq!(unit(&game, troop).transport, None);
    // There it waits for troops.
    let index = game.unit_index_by_id(helicopter).unwrap();
    game.units[index].moves_left = 3;
    assert_eq!(game.run_ai_aircraft(helicopter), "idle_on_base");
}

#[test]
fn it_drops_its_passengers_beside_the_city_marched_on() {
    let (mut game, _) = front();
    let helicopter = game.spawn_unit(1, UnitKind::Helicopter, FORWARD.0, FORWARD.1);
    let troops = [
        board(&mut game, UnitKind::Infantry, helicopter),
        board(&mut game, UnitKind::Marine, helicopter),
    ];
    assert_eq!(game.run_ai_aircraft(helicopter), "airdrop");
    for id in troops {
        let troop = unit(&game, id);
        assert_eq!(troop.transport, None);
        assert_eq!(troop.moves_left, 0);
        assert_eq!(game.map_distance(troop.x, troop.y, TARGET.0, TARGET.1), 1);
    }
    let flown = unit(&game, helicopter);
    assert_eq!((flown.x, flown.y), FORWARD);
    assert_eq!(flown.moves_left, 0);
}

#[test]
fn it_never_drops_where_fighters_patrol_and_a_damaged_one_rests() {
    let (mut game, _) = front();
    let fighter = game.spawn_unit(HUMAN, UnitKind::Fighter, TARGET.0, TARGET.1);
    let index = game.unit_index_by_id(fighter).unwrap();
    game.units[index].order = Some(UnitOrder::AirSuperiority {
        x: TARGET.0,
        y: TARGET.1,
    });
    let helicopter = game.spawn_unit(1, UnitKind::Helicopter, FORWARD.0, FORWARD.1);
    board(&mut game, UnitKind::Infantry, helicopter);
    let pilot = unit(&game, helicopter);
    let (x, y) = game.landing_zone(&pilot).unwrap();
    assert!(
        game.map_wrap.step_distance(x, y, TARGET.0, TARGET.1) > UnitKind::Fighter.patrol_range()
    );
    let index = game.unit_index_by_id(helicopter).unwrap();
    game.units[index].hp -= 1;
    assert_eq!(game.run_ai_aircraft(helicopter), "heals");
    assert_eq!(game.cargo_count(helicopter), 0);
}

#[test]
fn a_battery_may_shoot_it_down_with_everyone_aboard() {
    let (mut game, target) = front();
    let index = game.cities.iter().position(|c| c.id == target).unwrap();
    game.cities[index].buildings.push(Building::SAM_BATTERY);
    let mut lost = 0;
    for _ in 0..40 {
        let helicopter = game.spawn_unit(1, UnitKind::Helicopter, FORWARD.0, FORWARD.1);
        let troop = board(&mut game, UnitKind::Infantry, helicopter);
        assert!(game.paradrop(helicopter, TARGET.0, TARGET.1));
        if game.unit_by_id(helicopter).is_none() {
            assert!(game.unit_by_id(troop).is_none());
            lost += 1;
        }
    }
    assert!(lost > 0);
}
