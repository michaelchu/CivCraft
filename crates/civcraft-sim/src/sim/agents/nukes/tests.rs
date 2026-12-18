//! What makes a city worth a nuclear weapon.

use super::*;
use crate::sim::state::deeds::Deed;
use crate::sim::{HUMAN, Pact, Resource, Terrain, UnitKind};

const CITY: (i32, i32) = (20, 24);

/// Nation 1 at war with the human, who has one city it would nuke.
fn war() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.hut = false;
        tile.resource = None;
    }
    enemy_city(&mut game, CITY);
    game.sign_pact(1, HUMAN, Pact::War);
    game.make_diplomatic_contact(1, HUMAN);
    game.diplomacy.remember(1, HUMAN, Deed::NukedOthers);
    game
}

fn enemy_city(game: &mut Simulation, at: (i32, i32)) {
    game.create_city(HUMAN, at.0, at.1);
    game.cities.last_mut().unwrap().size = 6;
}

fn value(game: &Simulation, provoked: bool) -> i32 {
    game.nuke_value(1, &game.cities[0], provoked)
}

#[test]
fn a_city_is_worth_its_people_its_output_and_what_stands_there() {
    let mut game = war();
    let city = &game.cities[0];
    let forecast = game.city_forecast(city);
    let bare = 13 + forecast.trade + forecast.shields + 2 * game.city_culture_per_turn(city) as i32;
    assert_eq!(value(&game, true), bare);
    let beside = game.east_by(CITY, 1);
    for _ in 0..3 {
        game.spawn_unit(HUMAN, UnitKind::Spearman, beside.0, beside.1);
    }
    assert_eq!(value(&game, true), bare + 3);
    // One of its own people there halves it, and so does SDI Defense.
    game.cities[0].buildings.push(Building::SDI_DEFENSE);
    let with = game.city_culture_per_turn(&game.cities[0]) as i32;
    let without = game.city_culture_per_turn(&{
        let mut city = game.cities[0].clone();
        city.buildings.pop();
        city
    }) as i32;
    assert_eq!(value(&game, true), (bare + 3 + 2 * (with - without)) / 2);
    game.cities[0].buildings.pop();
    game.cities[0].foreign_citizens = vec![(1, 1)];
    assert_eq!(value(&game, true), (bare + 3 - 2) / 2);
}

#[test]
fn a_resource_on_a_road_beside_it_counts_for_the_other_side() {
    let mut game = war();
    game.players[HUMAN].known = crate::sim::Tech::all().collect();
    let bare = value(&game, true);
    let (x, y) = game.east_by(CITY, 1);
    game.tile_mut(x, y).terrain = Terrain::Hills;
    game.tile_mut(x, y).resource = Some(Resource::Iron);
    let off_road = value(&game, true);
    game.tile_mut(x, y).road = true;
    let worth = game.resource_worth(HUMAN, Resource::Iron);
    assert!(worth > 0);
    assert!(value(&game, true) >= off_road + (worth / 40) as i32);
    assert!(value(&game, true) > bare);
}

#[test]
fn nobody_else_may_be_hit() {
    let mut game = war();
    assert!(value(&game, true) > 0);
    let beside = game.east_by(CITY, 1);
    // Its own soldier and a third nation's land both spare the city.
    let own = game.spawn_unit(1, UnitKind::Warrior, beside.0, beside.1);
    assert_eq!(value(&game, true), 0);
    game.remove_units_with_cargo(vec![own]);
    game.tile_mut(beside.0, beside.1).owner = Some(2);
    assert_eq!(value(&game, true), 0);
    game.tile_mut(beside.0, beside.1).owner = None;
    assert!(value(&game, true) > 0);
    // One that gave no cause is a target for a ship only.
    let mut game = war();
    game.diplomacy.records = Default::default();
    game.hold_scenario_attitude(1, HUMAN, 0);
    assert_eq!(value(&game, true), 0);
    assert!(value(&game, false) > 0);
    game.sign_pact(1, HUMAN, Pact::Peace);
    assert_eq!(value(&game, false), 0);
}

#[test]
fn an_icbm_takes_the_best_city_even_unexplored_and_a_nuke_one_in_range() {
    let mut game = war();
    let near = (30, 24);
    let far = (50, 24);
    enemy_city(&mut game, near);
    enemy_city(&mut game, far);
    game.cities[2].size = 12;
    for tile in &mut game.tiles {
        tile.known_by.set(1, false);
    }
    let city = |game: &Simulation, kind| {
        let nuke = game.make_unit(UnitId::VIRTUAL, 1, kind, 33, 24);
        game.nuke_target(&nuke)
    };
    assert_eq!(city(&game, UnitKind::ICBM), Some(far));
    assert_eq!(city(&game, UnitKind::TacticalNuke), Some(near));
    let icbm = game.spawn_unit(1, UnitKind::ICBM, 33, 30);
    game.run_ai_nuclear_strike(icbm);
    assert!(game.unit_by_id(icbm).is_none());
    assert!(game.cities[2].size < 12);
}

/// A strike opens a planned war as the first attack on land does (`0x50bbb0`).
#[test]
fn a_nuclear_strike_opens_the_planned_war() {
    let mut game = war();
    game.spawn_unit(1, UnitKind::Settler, 2, 2);
    let target = (30, 24);
    enemy_city(&mut game, target);
    game.sign_pact(1, HUMAN, Pact::Peace);
    let icbm = game.spawn_unit(1, UnitKind::ICBM, 33, 30);
    game.run_ai_nuclear_strike(icbm);
    assert!(game.unit_by_id(icbm).is_some(), "nobody is struck in peace");
    assert!(!game.at_war(1, HUMAN));
    game.plan_war_on(1, HUMAN);
    game.run_ai_nuclear_strike(icbm);
    assert!(game.unit_by_id(icbm).is_none());
    assert!(game.at_war(1, HUMAN));
}
