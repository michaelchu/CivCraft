//! Escorts for computer nations' Settlers, and Settlers in danger.

use super::*;
use crate::sim::settler_danger::{Barbarians, DANGER};
use crate::sim::{HUMAN, Pact, Terrain, UnitKind, offset_native_by_map};

const HOME: (i32, i32) = (20, 24);

/// Open grassland with one city of nation 1.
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

fn put(game: &mut Simulation, owner: usize, kind: UnitKind, at: (i32, i32)) -> UnitId {
    game.spawn_unit(owner, kind, at.0, at.1)
}

fn at(game: &Simulation, id: UnitId) -> (i32, i32) {
    let unit = game.unit_by_id(id).unwrap();
    (unit.x, unit.y)
}

fn takes(game: &mut Simulation, id: UnitId) -> bool {
    let unit = game.unit_by_id(id).unwrap().clone();
    game.take_settler(&unit)
}

fn moves(game: &mut Simulation, id: UnitId) {
    let founder = game.unit_by_id(id).unwrap().clone();
    game.run_ai_founder(&founder);
}

fn charge(game: &Simulation, id: UnitId) -> Option<UnitId> {
    game.escorted_settler(id).map(|unit| unit.id)
}

#[test]
fn a_unit_takes_the_settler_beside_it_or_the_nearest_within_four_turns() {
    let mut game = homeland();
    let guard = put(&mut game, 1, UnitKind::Spearman, away(8, 0));
    let far = put(&mut game, 1, UnitKind::Settler, away(13, 0));
    assert!(!takes(&mut game, guard));
    let near = put(&mut game, 1, UnitKind::Settler, away(11, 0));
    assert!(takes(&mut game, guard));
    assert_eq!(charge(&game, guard), Some(near));
    let beside = put(&mut game, 1, UnitKind::Settler, away(8, 0));
    assert!(takes(&mut game, guard));
    assert_eq!(charge(&game, guard), Some(beside));
    assert_eq!(game.ai_guard_state(near), GuardState::None);
    assert_eq!(game.ai_guard_state(far), GuardState::None);
}

#[test]
fn a_damaged_unit_escorts_no_one() {
    let mut game = homeland();
    let guard = put(&mut game, 1, UnitKind::Spearman, away(8, 0));
    put(&mut game, 1, UnitKind::Settler, away(8, 0));
    game.units.iter_mut().find(|u| u.id == guard).unwrap().hp -= 1;
    assert!(!takes(&mut game, guard));
}

#[test]
fn only_a_nearer_unit_takes_an_escorts_place() {
    let mut game = homeland();
    let settler = put(&mut game, 1, UnitKind::Settler, away(8, 0));
    let first = put(&mut game, 1, UnitKind::Spearman, away(10, 0));
    let level = put(&mut game, 1, UnitKind::Spearman, away(6, 0));
    let nearer = put(&mut game, 1, UnitKind::Spearman, away(9, 0));
    assert!(takes(&mut game, first));
    assert!(!takes(&mut game, level));
    assert!(takes(&mut game, nearer));
    assert_eq!(charge(&game, nearer), Some(settler));
    assert_eq!(charge(&game, first), None);
}

#[test]
fn attackers_answer_first_abroad_then_in_peace_and_last_in_war() {
    let mut game = homeland();
    let id = put(&mut game, 1, UnitKind::Swordsman, away(5, 0));
    let unit = game.unit_by_id(id).unwrap().clone();
    game.diplomacy.relations.clear();
    assert!(!game.answers_settlers(&unit, EscortCall::First));
    assert!(game.answers_settlers(&unit, EscortCall::Peace));
    game.create_city(HUMAN, away(-12, 0).0, away(-12, 0).1);
    game.sign_pact(1, HUMAN, Pact::War);
    assert!(!game.answers_settlers(&unit, EscortCall::Peace));
    assert!(game.answers_settlers(&unit, EscortCall::Last));
    game.cities.retain(|city| city.owner != 1);
    assert!(game.answers_settlers(&unit, EscortCall::First));
}

#[test]
fn an_escort_steps_first_and_the_settler_follows() {
    let mut game = homeland();
    let start = away(1, 0);
    let settler = put(&mut game, 1, UnitKind::Settler, start);
    let guard = put(&mut game, 1, UnitKind::Spearman, start);
    assert!(takes(&mut game, guard));
    moves(&mut game, settler);
    assert_ne!(at(&game, settler), start);
    assert_eq!(at(&game, settler), at(&game, guard));
    assert_eq!(charge(&game, guard), Some(settler));
}

#[test]
fn a_settler_leaves_alone_when_nothing_threatens() {
    let mut game = homeland();
    let settler = put(&mut game, 1, UnitKind::Settler, HOME);
    moves(&mut game, settler);
    assert_ne!(at(&game, settler), HOME);
}

#[test]
fn a_lone_settler_flees_even_a_neighbour_at_peace() {
    let mut game = homeland();
    put(&mut game, 1, UnitKind::Spearman, HOME);
    let settler = put(&mut game, 1, UnitKind::Settler, away(3, 0));
    put(&mut game, HUMAN, UnitKind::Warrior, away(6, 0));
    moves(&mut game, settler);
    let (x, y) = at(&game, settler);
    assert!(game.civ3_distance(x, y, HOME.0, HOME.1) < 3);
    assert_eq!(game.goto_orders.get(settler), Some(HOME));
}

#[test]
fn a_lone_settler_halts_at_danger_four_tiles_off() {
    let mut game = homeland();
    let settler = put(&mut game, 1, UnitKind::Settler, away(2, 0));
    put(&mut game, HUMAN, UnitKind::Warrior, away(6, 0));
    moves(&mut game, settler);
    assert_eq!(at(&game, settler), away(2, 0));
}

#[test]
fn a_settler_waits_in_a_guarded_city_and_goes_with_a_ready_escort() {
    let mut game = homeland();
    put(&mut game, 1, UnitKind::Spearman, HOME);
    let settler = put(&mut game, 1, UnitKind::Settler, HOME);
    put(&mut game, HUMAN, UnitKind::Warrior, away(-3, 0));
    moves(&mut game, settler);
    assert_eq!(at(&game, settler), HOME);
    let guard = put(&mut game, 1, UnitKind::Spearman, HOME);
    assert!(takes(&mut game, guard));
    moves(&mut game, settler);
    assert_ne!(at(&game, settler), HOME);
}

#[test]
fn a_settler_waits_for_a_wounded_escort() {
    let mut game = homeland();
    let start = away(1, 0);
    let settler = put(&mut game, 1, UnitKind::Settler, start);
    let guard = put(&mut game, 1, UnitKind::Spearman, start);
    assert!(takes(&mut game, guard));
    game.units.iter_mut().find(|u| u.id == guard).unwrap().hp -= 1;
    moves(&mut game, settler);
    assert_eq!(at(&game, settler), start);
}

#[test]
fn unarmed_foreigners_and_quiet_camps_are_no_danger() {
    let mut game = homeland();
    let id = put(&mut game, 1, UnitKind::Settler, away(3, 0));
    let settler = game.unit_by_id(id).unwrap().clone();
    let camp = away(5, 0);
    put(&mut game, HUMAN, UnitKind::Worker, away(4, 0));
    put(&mut game, BARBARIANS, UnitKind::Warrior, camp);
    assert!(!game.settler_in_danger(&settler, DANGER, Barbarians::None));
    assert!(game.settler_in_danger(&settler, DANGER, Barbarians::NotQuietCamps));
    game.camps.push(crate::sim::environment::camps::Camp {
        tribe: "Huns".into(),
        at: camp,
    });
    assert!(!game.settler_in_danger(&settler, DANGER, Barbarians::NotQuietCamps));
    assert!(game.settler_in_danger(&settler, DANGER, Barbarians::All));
    put(&mut game, BARBARIANS, UnitKind::Warrior, camp);
    assert!(game.settler_in_danger(&settler, DANGER, Barbarians::NotQuietCamps));
}

#[test]
fn a_fleeing_settler_prefers_a_guarded_city_to_a_nearer_empty_one() {
    let mut game = homeland();
    let (x, y) = away(8, 0);
    game.create_city(1, x, y);
    put(&mut game, 1, UnitKind::Spearman, HOME);
    let settler = put(&mut game, 1, UnitKind::Settler, away(6, 0));
    put(&mut game, HUMAN, UnitKind::Warrior, away(6, 3));
    moves(&mut game, settler);
    assert_eq!(game.goto_orders.get(settler), Some(HOME));
}

#[test]
fn an_escort_boards_the_ship_its_settler_is_on() {
    let mut game = homeland();
    for dx in 1..=2 {
        let (x, y) = away(dx, 0);
        game.tile_mut(x, y).terrain = Terrain::Coast;
    }
    put(&mut game, 1, UnitKind::Spearman, HOME);
    let guard = put(&mut game, 1, UnitKind::Spearman, HOME);
    let settler = put(&mut game, 1, UnitKind::Settler, HOME);
    let ship = put(&mut game, 1, UnitKind::Galley, HOME);
    assert!(takes(&mut game, guard));
    assert!(game.board_specific_ship(settler, ship));
    game.call_escort(settler);
    assert_eq!(game.unit_by_id(guard).unwrap().transport, Some(ship));
    assert_eq!(charge(&game, guard), Some(settler));
}
