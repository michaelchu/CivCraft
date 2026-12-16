//! Regression tests for settlement ferries behavior, including edge cases and interactions with the simulation.

use super::*;
use crate::sim::{Terrain, offset_native_by_map};

mod helpers;

#[test]
fn actual_ferry_reselects_two_slots_for_guard_without_changing_city_goal() {
    let mut game = ocean_game();
    assert_eq!(game.ai_guard_ferry_capacity_test(), (true, true, true));
}

#[test]
fn founder_can_plan_with_a_partly_loaded_available_ferry_but_not_a_full_one() {
    let mut game = ocean_game();
    let home = (10, 24);
    let island = offset_native_by_map(home.0, home.1, 8, 0);
    for (x, y) in [home, island] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
    }
    game.create_city(1, home.0, home.1);
    let founder_id = game.spawn_unit(1, UnitKind::Settler, home.0, home.1);
    let ship = game.spawn_unit(1, UnitKind::Galley, home.0, home.1);
    let cargo = game.spawn_unit(1, UnitKind::Warrior, home.0, home.1);
    game.units
        .iter_mut()
        .find(|unit| unit.id == cargo)
        .unwrap()
        .transport = Some(ship);
    let founder = game
        .units
        .iter()
        .find(|unit| unit.id == founder_id)
        .unwrap()
        .clone();
    assert_eq!(
        game.best_settlement_ferry(&founder, |_| false)
            .map(|(id, _)| id),
        Some(ship)
    );
    let second = game.spawn_unit(1, UnitKind::Warrior, home.0, home.1);
    game.units
        .iter_mut()
        .find(|unit| unit.id == second)
        .unwrap()
        .transport = Some(ship);
    assert!(game.best_settlement_ferry(&founder, |_| false).is_none());
}

/// A world of Coast, so the Galleys these tests use may sail it before
/// Astronomy (see sea_hazard).
fn ocean_game() -> Simulation {
    Simulation::flat_world(Terrain::Coast)
}

/// Mirrors Civ III behavior.
#[test]
fn coastal_ports_and_embarkation_use_all_native_directions() {
    for direction in 0..EIGHT_WAY_DIRS.len() {
        let mut game = ocean_game();
        let shore = (10, 24);
        let water = game
            .map_wrap
            .eight_way_neighbor(shore.0, shore.1, direction)
            .unwrap();
        game.tile_mut(shore.0, shore.1).terrain = Terrain::Grassland;
        game.create_city(1, shore.0, shore.1);
        assert!(game.is_port(game.cities.last().unwrap()));
        let passenger = game.spawn_unit(1, UnitKind::Settler, shore.0, shore.1);
        let ship = game.spawn_unit(1, UnitKind::Galleon, water.0, water.1);

        assert!(
            game.embark_adjacent_ship(passenger, ship),
            "Civilization III direction {direction} should permit coastal embarkation"
        );
        assert_eq!(
            game.unit_by_id(passenger).unwrap().transport,
            Some(ship),
            "Civilization III direction {direction} should board the adjacent ship"
        );
    }
}

/// Two islands of one tile each, `near` and `far` steps from a home port, in
/// different directions. Its own island takes no second city. A Settler and a
/// Galley wait there.
fn voyage(near: i32, far: i32) -> (Simulation, Unit, [(i32, i32); 2]) {
    let mut game = ocean_game();
    let home = (10, 24);
    let islands =
        [(near, 0), (0, -far)].map(|(dx, dy)| offset_native_by_map(home.0, home.1, dx, dy));
    for (x, y) in [home, islands[0], islands[1]] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
    }
    // No Seafaring trait to speed the Galley.
    game.use_output_neutral_civilization(1);
    // The far island is the better site.
    let prize = game.tile_mut(islands[1].0, islands[1].1);
    prize.river = true;
    prize.resource = Some(crate::sim::Resource::Gems);
    game.create_city(1, home.0, home.1);
    game.spawn_unit(1, UnitKind::Galley, home.0, home.1);
    let founder = game.spawn_unit(1, UnitKind::Settler, home.0, home.1);
    let founder = game.unit_by_id(founder).unwrap().clone();
    (game, founder, islands)
}

#[test]
fn a_ship_prefers_the_best_site_within_a_turn_then_within_eight() {
    let landing = |near, far| {
        let (game, founder, islands) = voyage(near, far);
        let (_, plan) = game.best_settlement_ferry(&founder, |_| false).unwrap();
        (plan.landing == islands[1], plan.rank.round)
    };
    // A Galley sails three tiles a turn, and may meet its Settler a tile out.
    assert_eq!(landing(4, 6), (false, 0));
    assert_eq!(landing(6, 7), (true, 1));
    assert!(LandingRank::new(1, 1).beats(LandingRank::new(2, 9)));
    assert!(LandingRank::new(8, 1).beats(LandingRank::new(9, 9)));
    assert!(LandingRank::new(8, 2).beats(LandingRank::new(2, 1)));
    assert!(!LandingRank::new(1, 1).beats(LandingRank::new(0, 1)));
}

#[test]
fn settlers_take_up_at_most_half_an_undamaged_ship() {
    let (mut game, founder, _) = voyage(4, 6);
    let ship = game
        .units
        .iter()
        .position(|unit| unit.kind == UnitKind::Galley)
        .unwrap();
    game.units[ship].hp -= 1;
    assert!(game.best_settlement_ferry(&founder, |_| false).is_none());
    game.units[ship].hp += 1;
    let aboard = Some(game.units[ship].id);
    game.spawn_unit(1, UnitKind::Settler, founder.x, founder.y);
    game.units.last_mut().unwrap().transport = aboard;
    assert!(game.best_settlement_ferry(&founder, |_| false).is_none());
    game.units.last_mut().unwrap().kind = UnitKind::Warrior;
    assert!(game.best_settlement_ferry(&founder, |_| false).is_some());
}
