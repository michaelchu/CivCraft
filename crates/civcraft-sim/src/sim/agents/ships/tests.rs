//! What ships are for and who boards them.

use super::*;
use crate::sim::{HUMAN, Pact, Terrain};

const PORT: (i32, i32) = (20, 24);

/// A port of nation 1 on an island in shallow water, its capital.
fn port() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Coast);
    let land: Vec<_> = game.map_wrap.tiles_within_steps(PORT.0, PORT.1, 2);
    for (x, y, _) in land {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
    }
    game.create_city(1, PORT.0, PORT.1);
    // The port itself lies on the water.
    let east = game.east_by(PORT, 1);
    for (x, y, steps) in game.map_wrap.tiles_within_steps(east.0, east.1, 1) {
        if steps == 1 && x > east.0 {
            game.tile_mut(x, y).terrain = Terrain::Coast;
        }
    }
    game.tile_mut(east.0, east.1).terrain = Terrain::Coast;
    for tile in &mut game.tiles {
        tile.hut = false;
        tile.resource = None;
    }
    // Another nation, out of the way.
    game.tile_mut(4, 24).terrain = Terrain::Grassland;
    game.create_city(HUMAN, 4, 24);
    game
}

fn put(game: &mut Simulation, kind: UnitKind) -> UnitId {
    game.spawn_unit(1, kind, PORT.0, PORT.1)
}

fn unit(game: &Simulation, id: UnitId) -> Unit {
    game.unit_by_id(id).unwrap().clone()
}

/// Whether a fresh unit of this type would board here.
fn boards(game: &Simulation, kind: UnitKind) -> bool {
    let mut game = game.clone();
    let id = put(&mut game, kind);
    let unit = unit(&game, id);
    game.boards_ship_here(&unit)
}

fn aboard(game: &mut Simulation, ship: UnitId, kind: UnitKind) -> UnitId {
    let id = put(game, kind);
    assert!(game.board_specific_ship(id, ship));
    id
}

#[test]
fn attackers_board_for_a_war_or_with_settlers() {
    let mut game = port();
    let ship = put(&mut game, UnitKind::Galleon);
    assert!(!boards(&game, UnitKind::Swordsman));
    let mut settling = game.clone();
    aboard(&mut settling, ship, UnitKind::Settler);
    assert!(boards(&settling, UnitKind::Swordsman));
    assert!(boards(&settling, UnitKind::Spearman));
    // The nation it means to attack next counts as an enemy.
    let mut planning = game.clone();
    planning.plan_war_on(1, HUMAN);
    assert!(boards(&planning, UnitKind::Swordsman));
    game.sign_pact(1, HUMAN, Pact::War);
    game.make_diplomatic_contact(1, HUMAN);
    assert!(boards(&game, UnitKind::Swordsman));
}

#[test]
fn defenders_never_outnumber_the_attackers_aboard() {
    let mut game = port();
    game.plan_war_on(1, HUMAN);
    let ship = put(&mut game, UnitKind::Galleon);
    assert!(!boards(&game, UnitKind::Spearman));
    aboard(&mut game, ship, UnitKind::Swordsman);
    assert!(boards(&game, UnitKind::Spearman));
    aboard(&mut game, ship, UnitKind::Spearman);
    assert!(!boards(&game, UnitKind::Spearman));
}

#[test]
fn settlers_leave_half_the_room_free() {
    let mut game = port();
    let ship = put(&mut game, UnitKind::Galley);
    assert_eq!(game.unit_transport_capacity(&unit(&game, ship)), 2);
    assert!(boards(&game, UnitKind::Settler));
    aboard(&mut game, ship, UnitKind::Settler);
    assert!(!boards(&game, UnitKind::Settler));
}

#[test]
fn only_a_sound_transport_with_room_takes_units_and_the_last_one_first() {
    let mut game = port();
    game.plan_war_on(1, HUMAN);
    put(&mut game, UnitKind::Frigate);
    assert!(!boards(&game, UnitKind::Swordsman));
    let ships = [0; 2].map(|_| put(&mut game, UnitKind::Galley));
    let soldier = put(&mut game, UnitKind::Swordsman);
    let city = game.cities[0].clone();
    let last = game
        .tile_units_ordered(PORT.0, PORT.1)
        .filter(|unit| ships.contains(&unit.id))
        .last()
        .unwrap()
        .id;
    assert_eq!(game.ship_to_board(&unit(&game, soldier), &city), Some(last));
    for ship in &mut game.units {
        if ship.id == last {
            ship.hp -= 1;
        }
    }
    let other = ships.into_iter().find(|&ship| ship != last).unwrap();
    assert_eq!(
        game.ship_to_board(&unit(&game, soldier), &city),
        Some(other)
    );
    for _ in 0..2 {
        aboard(&mut game, other, UnitKind::Swordsman);
    }
    assert_eq!(game.ship_to_board(&unit(&game, soldier), &city), None);
}

#[test]
fn units_walk_to_the_port_with_a_ship() {
    let mut game = port();
    game.plan_war_on(1, HUMAN);
    put(&mut game, UnitKind::Galleon);
    let inland = game
        .map_wrap
        .tiles_within_steps(PORT.0, PORT.1, 2)
        .into_iter()
        .map(|(x, y, _)| (x, y))
        .find(|&(x, y)| {
            game.map_distance(x, y, PORT.0, PORT.1) == 2 && !game.tile(x, y).terrain.is_water()
        })
        .unwrap();
    for (kind, within, goes) in [
        (UnitKind::Swordsman, Some(1), false),
        (UnitKind::Swordsman, Some(2), true),
        (UnitKind::Settler, None, true),
    ] {
        let mut game = game.clone();
        let id = game.spawn_unit(1, kind, inland.0, inland.1);
        let walker = unit(&game, id);
        assert_eq!(game.walks_to_ship(&walker, within), goes, "{kind:?}");
        let now = unit(&game, id);
        let left = game.map_distance(now.x, now.y, PORT.0, PORT.1);
        assert_eq!(left, if goes { 1 } else { 2 });
    }
}

#[test]
fn a_rifleman_has_one_role_on_order_and_after_completion() {
    let mut game = port();
    let city = game.cities[0].id;
    let kind = UnitKind::Rifleman;
    for role in [Role::Defense, Role::Offense] {
        game.order_for_role(city, Production::Unit(kind), Some(role));
        assert_eq!(game.ordered_roles(city, kind), 1 << role as u8);
        let id = game.spawn_unit(1, kind, PORT.0, PORT.1);
        game.note_built_role(city, id, kind);
        assert_eq!(
            game.unit_roles(game.unit_by_id(id).unwrap()),
            1 << role as u8
        );
    }
    let human = game.spawn_unit(HUMAN, kind, 30, 24);
    assert_eq!(
        game.unit_roles(game.unit_by_id(human).unwrap()),
        1 << Role::Defense as u8
    );
}

#[test]
fn a_type_with_two_naval_roles_is_built_for_one_of_them() {
    let mut game = port();
    let city = game.cities[0].id;
    let kind = UnitKind::NuclearSubmarine;
    for (role, as_built) in [
        (Role::NavalPower, Role::NavalPower),
        (Role::NavalMissileTransport, Role::NavalMissileTransport),
    ] {
        game.order_for_role(city, crate::sim::Production::Unit(kind), Some(role));
        assert_ne!(game.ordered_roles(city, kind) >> as_built as u8 & 1, 0);
        let id = put(&mut game, kind);
        game.note_built_role(city, id, kind);
        let ship = unit(&game, id);
        assert_eq!(game.ship_role(&ship), Some(as_built));
        let both = [Role::NavalPower, Role::NavalMissileTransport];
        let held = both.map(|role| game.unit_has_role(&ship, role));
        assert_eq!(held.iter().filter(|&&held| held).count(), 1);
    }
    // Any other ship is what its type is first.
    let ship = put(&mut game, kind);
    assert_eq!(game.ship_role(&unit(&game, ship)), Some(Role::NavalPower));
    let galley = put(&mut game, UnitKind::Galley);
    assert_eq!(
        game.ship_role(&unit(&game, galley)),
        Some(Role::NavalTransport)
    );
}
