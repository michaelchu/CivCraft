//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::diplomacy::war_planning_game;
use crate::sim::{HUMAN, MoveResult, Pact, Terrain, UnitId};

#[test]
fn thin_forces_cost_up_to_three_more_rolls() {
    let short = |attackers, defenders| {
        Forces {
            cities: 10,
            attackers,
            defenders,
        }
        .shortfalls()
    };
    assert_eq!(short(10, 20), 0);
    assert_eq!(short(9, 20), 1);
    assert_eq!(short(10, 19), 2);
    assert_eq!(short(4, 20), 3);
    assert_eq!(short(10, 9), 3);
}

/// How many of 2000 turns nation 1 rolls for a war in.
fn rolls(game: &mut Simulation) -> usize {
    game.set_random_seed(7);
    (0..2000).filter(|_| game.rolls_for_war(1)).count()
}

#[test]
fn a_nation_at_war_or_planning_one_seldom_rolls_for_another() {
    let mut game = war_planning_game();
    game.players[1].gold = 5000;
    let calm = rolls(&mut game);
    assert!(calm > 0);
    let mut planning = game.clone();
    planning.make_diplomatic_contact(1, 2);
    planning.plan_war_on(1, 2);
    assert!(4 * rolls(&mut planning) < calm);
    game.sign_pact(1, HUMAN, Pact::War);
    assert!(4 * rolls(&mut game) < calm);
}

#[test]
fn no_nation_plans_a_war_without_a_capital() {
    let mut game = war_planning_game();
    for city in game.cities.iter_mut().filter(|city| city.owner == 1) {
        city.buildings.retain(|&built| built != Building::PALACE);
    }
    assert_eq!(rolls(&mut game), 0);
}

/// Nation 1 plans a war on the person; its soldier stands beside (10, 24),
/// which belongs to the person.
fn planned_war() -> (Simulation, UnitId) {
    let mut game = war_planning_game();
    for x in 9..=11 {
        game.tile_mut(x, 24).terrain = Terrain::Grassland;
        game.tile_mut(x, 24).known_by.set(1, true);
    }
    game.tile_mut(10, 24).owner = Some(HUMAN);
    let soldier = game.spawn_unit(1, UnitKind::Swordsman, 11, 24);
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.plan_war_on(1, HUMAN);
    (game, soldier)
}

/// From (11, 24) to (10, 24).
fn step(game: &mut Simulation, unit: UnitId) -> MoveResult {
    let west = crate::sim::EIGHT_WAY_DIRS
        .iter()
        .position(|&(dx, dy)| game.map_wrap.eight_way_offset(11, 24, dx, dy) == Some((10, 24)))
        .expect("the tiles touch");
    game.try_move_unit(unit, west)
}

#[test]
fn a_planned_war_stays_secret_and_never_lapses() {
    let (mut game, _) = planned_war();
    let heard = game.notifications.len();
    for _ in 0..50 {
        game.advance_ai_war_plans_for(1);
        game.turn += 1;
    }
    assert!(game.plans_war_on(1, HUMAN));
    assert!(!game.at_war(1, HUMAN));
    assert_eq!(game.notifications.len(), heard);
}

#[test]
fn the_first_attack_opens_the_planned_war() {
    let (mut game, soldier) = planned_war();
    game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
    assert!(matches!(step(&mut game, soldier), MoveResult::Fought));
    assert!(game.at_war(1, HUMAN));
    assert!(!game.plans_war_on(1, HUMAN));
}

#[test]
fn walking_into_an_empty_city_opens_the_planned_war() {
    let (mut game, soldier) = planned_war();
    game.create_city(HUMAN, 10, 24);
    game.cities.last_mut().unwrap().size = 3;
    assert!(matches!(step(&mut game, soldier), MoveResult::Moved));
    assert!(game.at_war(1, HUMAN));
    assert_eq!(game.city_at(10, 24).map(|city| city.owner), Some(1));
}

#[test]
fn crossing_the_border_opens_no_war() {
    let (mut game, soldier) = planned_war();
    assert!(matches!(step(&mut game, soldier), MoveResult::Moved));
    assert!(!game.at_war(1, HUMAN));
    assert!(game.plans_war_on(1, HUMAN));
}

#[test]
fn ships_and_unplanned_attackers_open_no_war() {
    let (game, _) = planned_war();
    assert!(game.opens_war_on(1, UnitKind::Swordsman, HUMAN));
    for kind in [UnitKind::Frigate, UnitKind::Bomber, UnitKind::Privateer] {
        assert!(!game.opens_war_on(1, kind, HUMAN));
    }
    assert!(!game.opens_war_on(HUMAN, UnitKind::Swordsman, 1));
}

#[test]
fn peace_and_war_both_end_the_plans_of_either_side() {
    let (mut game, _) = planned_war();
    game.plan_war_on(HUMAN, 1);
    game.declare_ai_war_now(1, HUMAN);
    assert!(game.ai.memory.war_plans.is_empty());
}

#[test]
fn a_democracy_declares_its_planned_war_without_a_revolution() {
    let (mut game, _) = planned_war();
    game.players[1].government = Government::DEMOCRACY;
    game.declare_ai_war_now(1, HUMAN);
    assert_eq!(game.players[1].government, Government::DEMOCRACY);
    assert!(game.at_war(1, HUMAN));
}
