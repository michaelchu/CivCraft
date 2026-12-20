//! Where computer nations base their aircraft and when they fly.

use super::*;
use crate::sim::{Base, CityId, HUMAN, Pact, Terrain, UnitKind};

const HOME: At = (6, 24);
const FORWARD: At = (14, 24);
const TARGET: At = (18, 24);

/// Grassland and war: two own cities, one near the enemy's.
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
    (game, target)
}

fn guard(game: &mut Simulation, at: At) {
    for _ in 0..6 {
        game.spawn_unit(1, UnitKind::Infantry, at.0, at.1);
    }
}

fn at(game: &Simulation, id: UnitId) -> At {
    let unit = game.unit_by_id(id).unwrap();
    (unit.x, unit.y)
}

/// The nation marches on the city, and its troops are there.
fn besiege(game: &mut Simulation, city: CityId) {
    game.ai.memory.land_targets.insert((1, city));
    game.spawn_unit(1, UnitKind::Swordsman, TARGET.0 - 1, TARGET.1);
}

fn refresh(game: &mut Simulation) {
    for unit in &mut game.units {
        unit.moves_left = unit.kind.stats().moves * 3;
    }
}

#[test]
fn bombers_move_to_a_guarded_base_at_the_front_before_they_bomb() {
    let (mut game, target) = front();
    guard(&mut game, HOME);
    besiege(&mut game, target);
    let bomber = game.spawn_unit(1, UnitKind::Bomber, HOME.0, HOME.1);
    game.spawn_unit(HUMAN, UnitKind::Infantry, TARGET.0, TARGET.1);
    // The city near the front has nobody in it, and its own is out of range.
    assert_eq!(game.run_ai_aircraft(bomber), "idle_on_base");
    guard(&mut game, FORWARD);
    refresh(&mut game);
    // A target closer by does not hold it.
    game.spawn_unit(HUMAN, UnitKind::Infantry, HOME.0 + 4, HOME.1);
    assert_eq!(game.run_ai_aircraft(bomber), "rebase");
    assert_eq!(at(&game, bomber), FORWARD);
    refresh(&mut game);
    assert_eq!(game.run_ai_aircraft(bomber), "bombard");
}

#[test]
fn without_a_siege_bombers_bomb_from_a_safe_base() {
    let (mut game, _) = front();
    guard(&mut game, HOME);
    guard(&mut game, FORWARD);
    let bomber = game.spawn_unit(1, UnitKind::Bomber, HOME.0, HOME.1);
    // With nothing to bomb it goes where the enemy is nearest.
    let mut idle = game.clone();
    assert_eq!(idle.run_ai_aircraft(bomber), "rebase");
    assert_eq!(at(&idle, bomber), FORWARD);
    // Not where there are three already.
    let mut full = game.clone();
    for _ in 0..3 {
        full.spawn_unit(1, UnitKind::Bomber, FORWARD.0, FORWARD.1);
    }
    assert_eq!(full.run_ai_aircraft(bomber), "idle_on_base");
    // A target in range is bombed from where it is.
    let near = (HOME.0 + 3, HOME.1);
    game.tile_mut(near.0, near.1).owner = Some(1);
    game.spawn_unit(HUMAN, UnitKind::Infantry, near.0, near.1);
    assert_eq!(game.run_ai_aircraft(bomber), "bombard");
    assert_eq!(at(&game, bomber), HOME);
}

#[test]
fn damaged_aircraft_rest() {
    let (mut game, _) = front();
    guard(&mut game, HOME);
    for kind in [UnitKind::Bomber, UnitKind::Fighter] {
        let plane = game.spawn_unit(1, kind, HOME.0, HOME.1);
        game.units.last_mut().unwrap().hp -= 1;
        assert_eq!(game.run_ai_aircraft(plane), "heals");
        assert_eq!(at(&game, plane), HOME);
    }
}

#[test]
fn airfields_and_cities_need_guards_to_take_aircraft() {
    let (mut game, _) = front();
    let field = (10, 24);
    game.place_structure(Base::Airfield, 1, field);
    let bomber = game.spawn_unit(1, UnitKind::Bomber, HOME.0, HOME.1);
    let bases = |game: &Simulation| game.air_bases(game.unit_by_id(bomber).unwrap());
    assert_eq!(bases(&game), [vec![], vec![], vec![]]);
    for _ in 0..2 {
        game.spawn_unit(1, UnitKind::Infantry, field.0, field.1);
    }
    guard(&mut game, HOME);
    assert_eq!(bases(&game), [vec![HOME], vec![], vec![field]]);
}

#[test]
fn enemy_fighters_and_sam_batteries_halve_what_a_target_is_worth() {
    let (mut game, target) = front();
    assert_eq!(game.air_defense_over(1, TARGET), 0);
    let at = game.city_index_by_id(target).unwrap();
    game.cities[at].buildings.push(Building::SAM_BATTERY);
    assert_eq!(game.air_defense_over(1, TARGET), 1);
    let fighter = game.spawn_unit(HUMAN, UnitKind::Fighter, TARGET.0, TARGET.1);
    assert_eq!(game.air_defense_over(1, TARGET), 1);
    assert!(game.start_air_superiority(fighter));
    assert_eq!(game.air_defense_over(1, TARGET), 2);
    let beyond = (TARGET.0 + UnitKind::Fighter.patrol_range() + 1, TARGET.1);
    assert_eq!(game.air_defense_over(1, beyond), 0);
}

#[test]
fn one_fighter_patrols_each_safe_city_and_the_rest_bomb_if_the_air_is_clear() {
    let (mut game, _) = front();
    guard(&mut game, HOME);
    let near = (HOME.0 + 3, HOME.1);
    game.tile_mut(near.0, near.1).owner = Some(1);
    game.spawn_unit(HUMAN, UnitKind::Infantry, near.0, near.1);
    let first = game.spawn_unit(1, UnitKind::Fighter, HOME.0, HOME.1);
    let second = game.spawn_unit(1, UnitKind::Fighter, HOME.0, HOME.1);
    assert_eq!(game.run_ai_aircraft(first), "air_superiority");
    // Two more enemy aircraft in reach than fighters up: the next goes up too.
    let mut threatened = game.clone();
    threatened.spawn_unit(HUMAN, UnitKind::Bomber, HOME.0 + 5, HOME.1);
    assert_eq!(threatened.run_ai_aircraft(second), "air_superiority");
    assert_eq!(game.run_ai_aircraft(second), "bombard");
}

#[test]
fn fighters_spread_to_the_bases_enemy_aircraft_can_reach() {
    let (mut game, _) = front();
    guard(&mut game, HOME);
    guard(&mut game, FORWARD);
    let first = game.spawn_unit(1, UnitKind::Fighter, HOME.0, HOME.1);
    let second = game.spawn_unit(1, UnitKind::Fighter, HOME.0, HOME.1);
    assert_eq!(game.run_ai_aircraft(first), "air_superiority");
    // In a quiet sky each base wants one.
    assert_eq!(game.run_ai_aircraft(second), "rebase");
    assert_eq!(at(&game, second), FORWARD);
}
