//! Where Carriers and missile ships go.

use super::*;
use crate::sim::state::deeds::Deed;
use crate::sim::{HUMAN, Pact, Terrain, UnitKind};

const START: (i32, i32) = (20, 24);

/// Shallow water, war, and an enemy port a long way east of the start.
fn sea() -> (Simulation, (i32, i32)) {
    let mut game = Simulation::flat_world(Terrain::Coast);
    for tile in &mut game.tiles {
        tile.hut = false;
        tile.resource = None;
        tile.known_by.fill(true);
    }
    let port = game.east_by(START, 14);
    game.tile_mut(port.0, port.1).terrain = Terrain::Grassland;
    game.create_city(HUMAN, port.0, port.1);
    game.sign_pact(1, HUMAN, Pact::War);
    game.make_diplomatic_contact(1, HUMAN);
    (game, port)
}

fn put(game: &mut Simulation, kind: UnitKind, at: (i32, i32)) -> UnitId {
    game.spawn_unit(1, kind, at.0, at.1)
}

fn unit(game: &Simulation, id: UnitId) -> Unit {
    game.unit_by_id(id).unwrap().clone()
}

fn refill(game: &mut Simulation) {
    let rates: Vec<i32> = game
        .units
        .iter()
        .map(|unit| game.unit_move_rate(unit))
        .collect();
    for (unit, rate) in game.units.iter_mut().zip(rates) {
        unit.moves_left = rate;
    }
}

#[test]
fn a_carrier_takes_its_bombers_within_reach_of_an_enemy_port() {
    let (mut game, port) = sea();
    game.tile_mut(START.0, START.1).terrain = Terrain::Grassland;
    game.create_city(1, START.0, START.1);
    let carrier = put(&mut game, UnitKind::Carrier, START);
    let run = |game: &mut Simulation, id| {
        let ship = unit(game, id);
        game.run_ai_carrier(&ship, &mut FleetTurn::default())
    };
    // It needs an escort, and a bomber somewhere.
    assert_eq!(run(&mut game, carrier), "awaits_escort");
    let escort = put(&mut game, UnitKind::Destroyer, START);
    let guard = unit(&game, escort);
    assert!(game.escorts_a_ship(&guard));
    assert_eq!(run(&mut game, carrier), "retreats");
    put(&mut game, UnitKind::Bomber, START);
    let range = UnitKind::Bomber.operational_range();
    for _ in 0..4 {
        run(&mut game, carrier);
        game.call_escorts(carrier);
        refill(&mut game);
    }
    let ship = unit(&game, carrier);
    let away = |x: i32, y: i32| game.map_wrap.step_distance(x, y, port.0, port.1);
    assert_eq!(away(ship.x, ship.y), range);
    let guard = unit(&game, escort);
    assert_eq!((guard.x, guard.y), (ship.x, ship.y));
}

#[test]
fn missile_ships_fetch_warheads_and_fire_them() {
    let (mut game, port) = sea();
    let home = game.east_by(START, 4);
    game.tile_mut(home.0, home.1).terrain = Terrain::Grassland;
    game.create_city(1, home.0, home.1);
    let ship = put(&mut game, UnitKind::NuclearSubmarine, START);
    // Built to carry warheads, not to fight.
    game.ai.memory.second_role_ships.insert(ship);
    let warhead = put(&mut game, UnitKind::TacticalNuke, home);
    let run = |game: &mut Simulation| {
        let ship = unit(game, ship);
        game.run_ai_missile_ship(&ship, &mut FleetTurn::default())
    };
    assert_eq!(run(&mut game), "missile_ship");
    let now = unit(&game, ship);
    assert_eq!((now.x, now.y), home);
    let icbm = put(&mut game, UnitKind::ICBM, home);
    assert!(!game.missile_boards(icbm));
    assert!(game.missile_boards(warhead));
    // Only a city that it knows of can be fired at.
    let watch = game.east_by(port, 1);
    put(&mut game, UnitKind::Curragh, watch);
    refill(&mut game);
    for _ in 0..4 {
        game.refresh_visibility();
        run(&mut game);
        refill(&mut game);
    }
    // It is in range, but fires only at a nation that used such weapons or
    // that it hates to the limit.
    assert!(game.unit_by_id(warhead).is_some());
    game.diplomacy.remember(1, HUMAN, Deed::NukedOthers);
    for _ in 0..4 {
        run(&mut game);
        refill(&mut game);
        if game.unit_by_id(warhead).is_none() {
            break;
        }
    }
    assert!(game.unit_by_id(warhead).is_none());
    let now = unit(&game, ship);
    assert_eq!(
        game.map_wrap.step_distance(now.x, now.y, port.0, port.1),
        UnitKind::TacticalNuke.bombard_range()
    );
}
