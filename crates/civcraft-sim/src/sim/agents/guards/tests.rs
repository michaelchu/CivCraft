//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::{Building, HUMAN, MoveResult, Pact, Terrain, TerrainBase, offset_native_by_map};
fn game() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    // Germany does not take to others for living in Despotism as it does.
    game.players[1].civilization_id = Some("germany".into());
    game.units.clear();
    game.cities.clear();
    game.diplomacy.relations.clear();
    game.ai.memory.guard_targets.clear();
    game.ai.memory.guard_requests.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.base_terrain = TerrainBase::Grassland;
        tile.owner = None;
        tile.hut = false;
        tile.river = false;
        tile.river_edges = 0;
        tile.road = false;
        tile.railroad = false;
        tile.base = None;
    }
    game
}

#[test]
fn sane_rendezvous_retains_escort_when_omniscient_policy_cannot_pass_enemy() {
    let mut game = game();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Sea;
        tile.known_by.set(1, false);
    }
    let start = (10, 24);
    let point = |step| offset_native_by_map(start.0, start.1, step, 0);
    for step in 0..=4 {
        let p = point(step);
        game.tile_mut(p.0, p.1).terrain = Terrain::Grassland;
    }
    let finish = point(4);
    let charge = game.spawn_unit(1, UnitKind::Catapult, finish.0, finish.1);
    let guard = game.spawn_unit(1, UnitKind::Musketman, start.0, start.1);
    let barrier = point(2);
    game.spawn_unit(HUMAN, UnitKind::Warrior, barrier.0, barrier.1);
    game.tile_mut(barrier.0, barrier.1).known_by.set(1, false);
    assert!(game.assign_ai_guard(guard, GuardTarget::Unit(charge)));
    let actor = game.unit_by_id(guard).unwrap();
    assert!(game.ai_goto_is_sane(actor, finish));
    assert!(game.ai_goto_path(actor, finish, GotoTask::Escort).is_none());
    assert!(game.run_ai_guard(guard));
    assert_eq!(
        game.ai.memory.guard_targets.get(&guard),
        Some(&GuardTarget::Unit(charge))
    );
    assert_eq!(game.goto_orders.get(guard), Some(finish));
    assert!(
        game.units
            .iter()
            .any(|u| u.id == guard && (u.x, u.y) == start)
    );
}

#[test]
fn guard_targets_are_typed_and_dismissed_after_death_or_transfer() {
    let mut game = game();
    let charge = game.spawn_unit(1, UnitKind::Settler, 10, 20);
    let guard = game.spawn_unit(1, UnitKind::Spearman, 10, 20);
    game.create_city(1, 10, 20);
    let city = CityId::new(charge.get()); // local unit/city IDs overlap
    game.cities.last_mut().unwrap().id = city;
    game.request_ai_guard(charge);
    assert!(game.assign_ai_guard(guard, GuardTarget::Unit(charge)));
    assert!(game.validate_ai_guards());
    assert!(game.assign_ai_guard(guard, GuardTarget::City(city)));
    assert_eq!(game.ai_guard_state(charge), GuardState::None);
    assert!(game.validate_ai_guards());
    game.cities.last_mut().unwrap().owner = HUMAN;
    game.refresh_ai_guards();
    assert!(!game.ai.memory.guard_targets.contains_key(&guard));
    game.assign_ai_guard(guard, GuardTarget::Unit(charge));
    game.forget_ai_guard_unit(guard);
    assert_eq!(
        game.ai_guard_state(charge),
        GuardState::None,
        "native clears rather than re-requests when guard dies"
    );
    assert!(game.validate_ai_guards());
}

#[test]
fn charge_selection_obeys_role_speed_native_classes_and_defense_delta() {
    let mut game = game();
    let charge = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let guard = game.spawn_unit(1, UnitKind::Musketman, 10, 20);
    game.request_ai_guard(charge);
    let actor = game.units.last().unwrap().clone();
    assert_eq!(
        game.look_for_ai_charge(&actor),
        Some((GuardTarget::Unit(charge), 100.0))
    );
    assert!(game.run_ai_guard(guard));
    assert_eq!(game.ai_guard_state(charge), GuardState::Assigned(guard));
    assert!(!Simulation::guard_can_follow(
        UnitKind::Cannon,
        UnitKind::Settler
    ));
    assert!(
        Simulation::guard_can_follow(UnitKind::AegisCruiser, UnitKind::Galley),
        "no ship class is River-native, so Sea covers Trireme"
    );
    assert!(Simulation::guard_can_follow(
        UnitKind::AegisCruiser,
        UnitKind::Transport
    ));
    assert!(
        !Simulation::guard_can_follow(UnitKind::StealthFighter, UnitKind::Settler),
        "aircraft cannot escort surface routes"
    );
    game.clear_ai_charge(guard);
    game.request_ai_guard(charge);
    game.units.iter_mut().find(|u| u.id == charge).unwrap().kind = UnitKind::Explorer;
    assert!(
        game.look_for_ai_charge(&actor).is_none(),
        "a one-move guard cannot follow a two-move charge"
    );
}

#[test]
fn stored_generic_goal_wins_and_guard_intercepts_ahead_of_naval_charge() {
    let mut game = game();
    game.flatten_terrain(Terrain::Sea);
    let point = |step| offset_native_by_map(10, 20, step, 0);
    let charge_at = point(5);
    let goal = point(1);
    let charge = game.spawn_unit(1, UnitKind::Transport, charge_at.0, charge_at.1);
    let guard = game.spawn_unit(1, UnitKind::AegisCruiser, 10, 20);
    game.assign_ai_guard(guard, GuardTarget::Unit(charge));
    let old_mission = point(9);
    game.tile_mut(old_mission.0, old_mission.1).terrain = Terrain::Grassland;
    game.create_city(HUMAN, old_mission.0, old_mission.1);
    game.ai
        .memory
        .ground_targets
        .insert(charge, game.cities.last().unwrap().id);
    game.goto_orders.set(charge, goal);
    let actor = game.unit_by_id(guard).unwrap().clone();
    assert_eq!(
        game.ai_guard_rendezvous(&actor, GuardTarget::Unit(charge)),
        Some(goal)
    );
    assert!(game.run_ai_guard(guard));
    assert!(
        game.units
            .iter()
            .any(|u| u.id == guard && (u.x, u.y) == goal)
    );
    assert_eq!(game.goto_orders.get(guard), Some(goal));
}

#[test]
fn city_rescue_competes_by_danger_deficit_and_dismisses_when_defended() {
    let mut game = game();
    game.create_city(1, 10, 20);
    let city = game.cities.last().unwrap().id;
    let charge = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let guard = game.spawn_unit(1, UnitKind::Musketman, 10, 20);
    let near = offset_native_by_map(10, 20, 1, 0);
    for _ in 0..2 {
        game.spawn_unit(HUMAN, UnitKind::Marine, near.0, near.1);
    }
    game.request_ai_guard(charge);
    let actor = game.unit_by_id(guard).unwrap().clone();
    assert_eq!(
        game.look_for_ai_charge(&actor).map(|(target, _)| target),
        Some(GuardTarget::City(city))
    );
    assert!(game.run_ai_guard(guard));
    assert_eq!(
        game.ai.memory.guard_targets.get(&guard),
        Some(&GuardTarget::City(city))
    );
    // Reinforcements add their individual defense ratings.
    let need = game.advisor_guard_city_assessment(&game.cities[0]);
    assert!(need.defense < need.danger);
    for _ in 0..12 {
        game.spawn_unit(1, UnitKind::Musketman, 10, 20);
    }
    let covered = game.advisor_guard_city_assessment(&game.cities[0]);
    assert!(covered.defense >= covered.danger);
    assert!(game.run_ai_guard(guard));
    assert_eq!(
        game.ai.memory.guard_targets.get(&guard),
        Some(&GuardTarget::Unit(charge)),
        "enough individual defenders releases rescue guard to wanted charge"
    );
}

#[test]
fn destination_danger_requests_a_guard_and_safe_destination_releases_it() {
    let mut game = game();
    game.sign_pact(HUMAN, 1, Pact::War);
    let charge = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let enemy = game.spawn_unit(HUMAN, UnitKind::Swordsman, 11, 20);
    assert!(game.ai_guard_for_destination(charge, 11, 20));
    assert_eq!(game.ai_guard_state(charge), GuardState::Wanted);
    game.units.retain(|u| u.id != enemy);
    assert!(!game.ai_guard_for_destination(charge, 11, 20));
    assert_eq!(game.ai_guard_state(charge), GuardState::None);
    let guard = game.spawn_unit(1, UnitKind::Spearman, 10, 20);
    game.assign_ai_guard(guard, GuardTarget::Unit(charge));
    assert!(
        game.ai_guard_for_destination(charge, 11, 20),
        "colocated guard remains wanted even when destination becomes safe"
    );
}

#[test]
fn guard_city_assessment_counts_each_defender_once_and_applies_walls_to_attackers() {
    let mut game = game();
    game.create_city(1, 10, 20);
    let near = offset_native_by_map(10, 20, 1, 0);
    game.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
    let city = game.cities.last().unwrap().clone();
    let data = game.advisor_guard_city_assessment(&city);
    assert_eq!(
        (data.danger, data.urgency, data.grave, data.defense),
        (300, 11, 1, 0),
        "the imported Conquests Warrior is attack 1 with regular strength"
    );
    game.spawn_unit(1, UnitKind::Spearman, 10, 20);
    let data = game.advisor_guard_city_assessment(&city);
    assert_eq!(data.defense, 2 * 3 * (100 + 10 + 25));
    game.units.retain(|u| u.owner == HUMAN);
    game.cities
        .last_mut()
        .unwrap()
        .buildings
        .push(Building::CITY_WALLS);
    let city = game.cities.last().unwrap();
    assert_eq!(
        game.advisor_guard_city_assessment(city).danger,
        300 * 100 / 150
    );
}

#[test]
fn movement_waits_for_guard_follows_it_and_attacks_before_waiting() {
    let mut game = game();
    game.sign_pact(HUMAN, 1, Pact::War);
    // Attackers have escorts by the rules of Conquests; a defender does not.
    let charge = game.spawn_unit(1, UnitKind::Spearman, 10, 20);
    let guard = game.spawn_unit(1, UnitKind::Musketman, 10, 20);
    game.assign_ai_guard(guard, GuardTarget::Unit(charge));
    game.units
        .iter_mut()
        .find(|u| u.id == guard)
        .unwrap()
        .moves_left = 0;
    assert_eq!(
        game.try_move_unit_by_offset(charge, 1, 0),
        MoveResult::Blocked
    );
    game.units
        .iter_mut()
        .find(|u| u.id == guard)
        .unwrap()
        .moves_left = 6;
    assert_eq!(
        game.try_move_unit_by_offset(charge, 1, 0),
        MoveResult::Moved
    );
    let actor = game.unit_by_id(charge).unwrap().clone();
    assert!(
        game.units
            .iter()
            .any(|u| u.id == guard && (u.x, u.y) == (actor.x, actor.y))
    );
    game.units
        .iter_mut()
        .find(|u| u.id == charge)
        .unwrap()
        .moves_left = 6;
    let target = offset_native_by_map(actor.x, actor.y, 1, 0);
    let enemy = game.spawn_unit(HUMAN, UnitKind::Warrior, target.0, target.1);
    game.units.last_mut().unwrap().hp = 1;
    game.set_random_seed(2);
    assert_eq!(
        game.try_move_unit_by_offset(charge, 1, 0),
        MoveResult::Fought
    );
    assert!(
        game.units.iter().all(|u| u.id != enemy),
        "stationary exhausted guard does not block legal attack"
    );
}

#[test]
fn escorts_need_the_same_surface_and_access_to_unroaded_ground() {
    assert!(Simulation::guard_can_follow(
        UnitKind::Warrior,
        UnitKind::Chariot
    ));
    assert!(!Simulation::guard_can_follow(
        UnitKind::Chariot,
        UnitKind::Worker
    ));
    assert!(!Simulation::guard_can_follow(
        UnitKind::Fighter,
        UnitKind::Bomber
    ));
    assert!(!Simulation::guard_can_follow(
        UnitKind::Galley,
        UnitKind::Warrior
    ));
    assert!(Simulation::guard_can_follow(
        UnitKind::Warrior,
        UnitKind::CruiseMissile
    ));
}

#[test]
fn guard_can_cross_an_exposed_edge_but_not_occupy_the_enemy_tile() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.sign_pact(HUMAN, 1, Pact::War);
    let dest = game.map_wrap.eight_way_neighbor(10, 20, 2).unwrap();
    let beside = game.map_wrap.eight_way_neighbor(10, 20, 1).unwrap();
    let id = game.spawn_unit(1, UnitKind::Spearman, 10, 20);
    game.spawn_unit(HUMAN, UnitKind::Cavalry, beside.0, beside.1);
    let sites =
        game.guard_reachable_sites(game.unit_by_id(id).unwrap(), crate::sim::MOVE_FRAGMENTS);
    assert!(sites.iter().any(|&(_, x, y)| (x, y) == dest));
    assert!(!sites.iter().any(|&(_, x, y)| (x, y) == beside));
}

#[test]
fn healthy_guard_prefers_local_request_then_older_equal_arrival() {
    let mut game = game();
    game.flatten_terrain(Terrain::Grassland);
    let older = game.spawn_unit(1, UnitKind::Worker, 9, 20);
    let newer = game.spawn_unit(1, UnitKind::Worker, 11, 20);
    let guard = game.spawn_unit(1, UnitKind::Musketman, 10, 20);
    for id in [newer, older] {
        game.request_ai_guard(id);
    }
    let mut actor = game.unit_by_id(guard).unwrap().clone();
    let target =
        |game: &Simulation, actor: &Unit| game.look_for_ai_charge(actor).map(|(target, _)| target);
    assert_eq!(target(&game, &actor), Some(GuardTarget::Unit(older)));
    let local = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    game.request_ai_guard(local);
    assert_eq!(target(&game, &actor), Some(GuardTarget::Unit(local)));
    actor.hp -= 1;
    assert_eq!(target(&game, &actor), None);
}

#[test]
fn repeating_a_request_preserves_the_incoming_guard_and_replacement_is_unique() {
    let mut game = game();
    let worker = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let first = game.spawn_unit(1, UnitKind::Spearman, 12, 20);
    let next = game.spawn_unit(1, UnitKind::Spearman, 13, 20);
    game.request_ai_guard(worker);
    assert!(game.assign_ai_guard(first, GuardTarget::Unit(worker)));
    game.request_ai_guard(worker);
    assert_eq!(game.ai_guard_state(worker), GuardState::Assigned(first));
    assert!(!game.ai.memory.guard_requests.contains(&worker));
    assert!(game.assign_ai_guard(next, GuardTarget::Unit(worker)));
    assert!(!game.escorts_a_unit(first));
    assert_eq!(game.ai_guard_state(worker), GuardState::Assigned(next));
    assert!(game.validate_ai_guards());
}

#[test]
fn group_escorts_survive_reassignment_and_clear_together_on_loss() {
    let mut game = game();
    let settler = game.spawn_unit(1, UnitKind::Settler, 10, 20);
    let first = game.spawn_unit(1, UnitKind::Spearman, 10, 20);
    let second = game.spawn_unit(1, UnitKind::Spearman, 10, 20);
    for id in [first, second] {
        assert!(game.assign_ai_guard(id, GuardTarget::Unit(settler)));
    }
    game.refresh_ai_guards();
    assert_eq!(
        game.escorts_beside(game.unit_by_id(settler).unwrap())
            .count(),
        2
    );
    game.clear_ai_charge(first);
    assert!(game.escorts_a_unit(second));
    game.assign_ai_guard(first, GuardTarget::Unit(settler));
    game.forget_ai_guard_unit(settler);
    assert!(!game.escorts_a_unit(first));
    assert!(!game.escorts_a_unit(second));
}

#[test]
fn wounded_units_retain_their_remaining_strength() {
    let mut game = game();
    game.create_city(1, 10, 20);
    let city = game.cities.last().unwrap().clone();
    let at = offset_native_by_map(city.x, city.y, 1, 0);
    game.spawn_unit(HUMAN, UnitKind::Warrior, at.0, at.1);
    game.units.last_mut().unwrap().hp = 1;
    assert_eq!(game.advisor_guard_city_assessment(&city).danger, 100);
    game.spawn_unit(1, UnitKind::Warrior, city.x, city.y);
    game.units.last_mut().unwrap().hp = 1;
    assert_eq!(game.advisor_guard_city_assessment(&city).defense, 135);
}
