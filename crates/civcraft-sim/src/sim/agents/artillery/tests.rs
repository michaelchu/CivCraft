//! Where computer nations' guns go, and what their missiles are spent on.

use super::super::escorts::Charge;
use super::*;
use crate::sim::guards::GuardTarget;
use crate::sim::{CityId, HUMAN, Pact, Terrain, UnitKind};

const HOME: (i32, i32) = (10, 24);
const TARGET: (i32, i32) = (18, 24);

/// Grassland and war: an own city, and the enemy's it marches on.
fn front() -> (Simulation, CityId) {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.hut = false;
        tile.resource = None;
        tile.known_by.fill(true);
    }
    game.create_city(1, HOME.0, HOME.1);
    game.create_city(HUMAN, TARGET.0, TARGET.1);
    let target = game.cities[1].id;
    game.sign_pact(1, HUMAN, Pact::War);
    game.ai.memory.land_targets.insert((1, target));
    (game, target)
}

fn at(game: &Simulation, id: UnitId) -> (i32, i32) {
    let unit = game.unit_by_id(id).unwrap();
    (unit.x, unit.y)
}

/// Infantry that goes with the gun.
fn escort(game: &mut Simulation, gun: UnitId) {
    let (x, y) = at(game, gun);
    let guard = game.spawn_unit(1, UnitKind::Infantry, x, y);
    assert!(game.assign_ai_guard(guard, GuardTarget::Unit(gun)));
}

fn refresh(game: &mut Simulation) {
    for unit in &mut game.units {
        unit.moves_left = unit.kind.stats().moves * 3;
    }
}

#[test]
fn escorted_guns_go_until_the_city_they_march_on_is_in_range() {
    let (mut game, _) = front();
    let gun = game.spawn_unit(1, UnitKind::Artillery, HOME.0, HOME.1);
    // Alone it waits for an escort.
    assert_eq!(game.run_ai_artillery(gun), "awaits_escort");
    assert_eq!(at(&game, gun), HOME);
    // At rest in a city it is offered none.
    let guard = game.spawn_unit(1, UnitKind::Infantry, HOME.0, HOME.1);
    let guard = game.unit_by_id(guard).unwrap().clone();
    assert!(!game.take_charge(&guard, &[Charge::Artillery]));
    escort(&mut game, gun);
    for _ in 0..12 {
        refresh(&mut game);
        game.run_ai_artillery(gun);
    }
    let (x, y) = at(&game, gun);
    let range = UnitKind::Artillery.bombard_range();
    assert_eq!(
        game.map_wrap.step_distance(x, y, TARGET.0, TARGET.1),
        range,
        "the nearest tile it can fire from"
    );
    refresh(&mut game);
    assert_eq!(game.run_ai_artillery(gun), "bombard_station");
    // With somebody in the city it fires.
    game.spawn_unit(HUMAN, UnitKind::Infantry, TARGET.0, TARGET.1);
    refresh(&mut game);
    assert_eq!(game.run_ai_artillery(gun), "bombard");
}

#[test]
fn the_last_gun_of_a_large_city_stays_and_fires() {
    let (mut game, _) = front();
    game.cities[0].size = 13;
    let gun = game.spawn_unit(1, UnitKind::Artillery, HOME.0, HOME.1);
    for _ in 0..6 {
        game.spawn_unit(1, UnitKind::Infantry, HOME.0, HOME.1);
    }
    assert_eq!(game.run_ai_artillery(gun), "city_defender");
    assert_eq!(at(&game, gun), HOME);
    game.spawn_unit(HUMAN, UnitKind::Infantry, HOME.0 + 2, HOME.1);
    refresh(&mut game);
    assert_eq!(game.run_ai_artillery(gun), "bombard");
}

#[test]
fn without_a_city_to_march_on_guns_go_nowhere_new() {
    let (mut game, _) = front();
    game.ai.memory.land_targets.clear();
    let gun = game.spawn_unit(1, UnitKind::Artillery, HOME.0, HOME.1);
    for _ in 0..3 {
        game.spawn_unit(1, UnitKind::Infantry, HOME.0, HOME.1);
    }
    escort(&mut game, gun);
    assert_eq!(game.run_ai_artillery(gun), "retreats");
    assert_eq!(at(&game, gun), HOME);
}

#[test]
fn a_cruise_missile_is_fired_only_at_what_is_worth_more() {
    let (mut game, _) = front();
    let id = game.spawn_unit(1, UnitKind::CruiseMissile, HOME.0, HOME.1);
    let missile = game.unit_by_id(id).unwrap().clone();
    let near = (HOME.0 + 2, HOME.1);
    let other = (HOME.0 + 3, HOME.1);
    let cheap = game.spawn_unit(HUMAN, UnitKind::Spearman, near.0, near.1);
    assert_eq!(game.missile_worth(&missile, near), 0);
    assert_eq!(game.run_ai_cruise_missile(&missile), "idle");
    assert_eq!(at(&game, id), HOME, "it never travels");
    // An elite counts four times, a conscript half.
    let cost = UnitKind::Spearman.conquests_rule().cost;
    let own = UnitKind::CruiseMissile.conquests_rule().cost;
    let unit = game.units.iter_mut().find(|u| u.id == cheap).unwrap();
    unit.veteran = 3;
    let elite = if 4 * cost > own { 4 * cost } else { 0 };
    assert_eq!(game.missile_worth(&missile, near), elite);
    let tank = game.spawn_unit(HUMAN, UnitKind::ModernArmor, other.0, other.1);
    let cost = UnitKind::ModernArmor.conquests_rule().cost;
    let unit = game.units.iter_mut().find(|u| u.id == tank).unwrap();
    unit.veteran = 1;
    assert_eq!(game.missile_worth(&missile, other), cost);
    assert_eq!(game.run_ai_cruise_missile(&missile), "bombard");
    assert!(game.unit_by_id(id).is_none());
    assert!(game.unit_by_id(cheap).is_some_and(|unit| unit.hp > 0));
}
