//! Regression tests for ai behavior, including edge cases and interactions with the simulation.

use super::super::{
    Command, HUMAN, MOVE_FRAGMENTS, Pact, Resource, Tech, Terrain, ferries, offset_native_by_map,
};
use super::*;

#[test]
fn native_hunter_roles_and_combat_values_match_imported_conquests_rules() {
    use crate::sim::unit_catalog::UnitAiStrategy;

    assert!(super::super::action_rules::unit_has_role(
        UnitKind::Horseman,
        "Hunter"
    ));
    assert!(!super::super::action_rules::unit_has_role(
        UnitKind::Warrior,
        "Hunter"
    ));
    assert!(UnitKind::CruiseMissile.has_ai_strategy(UnitAiStrategy::CruiseMissile));
    assert!(UnitKind::ICBM.has_ai_strategy(UnitAiStrategy::Icbm));
    assert!(!UnitKind::Horseman.has_ai_strategy(UnitAiStrategy::CruiseMissile));
    assert!(!UnitKind::Horseman.has_ai_strategy(UnitAiStrategy::Icbm));
    let cruise = UnitKind::CruiseMissile.stats();
    let icbm = UnitKind::ICBM.stats();
    assert_eq!((cruise.attack, cruise.defense, cruise.moves), (0, 0, 1));
    assert_eq!((icbm.attack, icbm.defense, icbm.moves), (0, 0, 1));
    // Full-roster stat wiring is checked by unit_catalog::tests::
    // active_catalog_is_the_source_order_and_upgrades_use_conquests_links.
}

#[test]
fn hunter_assigns_same_tile_missiles_only_when_a_real_hunt_begins() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (hunter, missile, target) = sim.ai_submarine_fixture();
    {
        let hunter_unit = sim.units.iter_mut().find(|u| u.id == hunter).unwrap();
        hunter_unit.kind = UnitKind::NuclearSubmarine;
        hunter_unit.hp = hunter_unit.max_hit_points();
    }
    {
        let cargo = sim
            .units
            .iter_mut()
            .find(|unit| unit.id == missile)
            .unwrap();
        cargo.kind = UnitKind::TacticalNuke;
        cargo.hp = cargo.max_hit_points();
    }
    let hunter_clone = sim.unit_by_id(hunter).unwrap().clone();
    let hunter_rate = sim.unit_move_rate(&hunter_clone);
    sim.units
        .iter_mut()
        .find(|u| u.id == hunter)
        .unwrap()
        .moves_left = hunter_rate;
    let hunter_position = (
        sim.unit_by_id(hunter).unwrap().x,
        sim.unit_by_id(hunter).unwrap().y,
    );
    let intercept = offset_native_by_map(hunter_position.0, hunter_position.1, 2, 0);
    sim.ai.previous_naval_positions.insert(target, intercept);
    sim.cities.clear();
    sim.units
        .iter_mut()
        .find(|u| u.id == missile)
        .unwrap()
        .transport = None;
    sim.record_transport_change(missile, None);
    sim.units
        .iter_mut()
        .find(|u| u.id == missile)
        .unwrap()
        .moves_left = 0;
    let actor = sim.unit_by_id(hunter).unwrap().clone();
    let mut no_target = sim.clone();
    no_target.remove_units_with_cargo(vec![target]);
    assert_eq!(no_target.manage_hunter(&actor, &mut Default::default()), 0);
    assert_eq!(
        no_target
            .units
            .iter()
            .find(|u| u.id == missile)
            .unwrap()
            .transport,
        None
    );
    assert_ne!(sim.manage_hunter(&actor, &mut Default::default()), 0);
    assert_eq!(
        sim.units
            .iter()
            .find(|u| u.id == missile)
            .unwrap()
            .transport,
        Some(hunter)
    );
}

/// Mirrors the civ2civ3 ruleset behavior.
#[test]
fn selected_ruleset_hunter_role_dispatches_existing_hunter_management() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.units.clear();
    sim.cities.clear();
    sim.ai.hunter_targets.clear();
    sim.ai.previous_naval_positions.clear();
    for player in &mut sim.players {
        player.ai = false;
    }
    sim.players[1].ai = true;
    sim.sign_pact(1, HUMAN, Pact::War);
    sim.flatten_terrain(Terrain::Grassland);
    let start = (20, 30);
    let far = offset_native_by_map(start.0, start.1, 5, 0);
    let hunter = sim.spawn_unit(1, UnitKind::Horseman, start.0, start.1);
    let target = sim.spawn_unit(HUMAN, UnitKind::Cavalry, far.0, far.1);
    sim.ai
        .previous_naval_positions
        .insert(target, offset_native_by_map(start.0, start.1, 10, 0));
    assert!(sim.apply(Command::EndTurn));
    let position = sim.unit_by_id(hunter).map(|unit| (unit.x, unit.y));
    assert!(
        sim.ai.hunter_targets.contains_key(&hunter)
            || position.is_some_and(|position| position != start),
        "a ruleset Hunter-role unit should enter hunter planning"
    );
    assert_eq!(sim.ai.previous_naval_positions.get(&target), Some(&far));
}

#[test]
fn hunter_stack_uses_native_prepend_order_and_keeps_raw_original_threat() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (hunter_id, _, carrier) = sim.ai_submarine_fixture();
    let hunter = sim
        .units
        .iter()
        .find(|u| u.id == hunter_id)
        .unwrap()
        .clone();
    let target = sim.unit_by_id(carrier).unwrap().clone();
    let intercept = offset_native_by_map(hunter.x, hunter.y, 2, 0);
    sim.ai.previous_naval_positions.insert(carrier, intercept);
    let second = sim.spawn_unit(HUMAN, UnitKind::Carrier, target.x, target.y);
    sim.units.iter_mut().find(|u| u.id == second).unwrap().hp = target.hp;
    sim.ai.previous_naval_positions.insert(second, intercept);
    assert_eq!(
        sim.hunter_target(&hunter, &Default::default()).map(|v| v.0),
        Some(second)
    );
    // Original is compared without distance discount. The first unit in
    // the same stack therefore cannot displace the previous target.
    sim.ai.hunter_targets.insert(hunter_id, carrier);
    assert_eq!(
        sim.hunter_target(&hunter, &Default::default()).map(|v| v.0),
        Some(carrier)
    );
    sim.sign_pact(1, HUMAN, Pact::Peace);
    assert_eq!(sim.hunter_target(&hunter, &Default::default()), None);
}

#[test]
fn imported_naval_speeds_and_sea_legality_are_used_without_asserting_ai_ranking() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let destroyer = UnitKind::Destroyer.stats();
    let nuclear_sub = UnitKind::NuclearSubmarine.stats();
    assert_eq!(
        (destroyer.attack, destroyer.defense, destroyer.moves),
        (12, 8, 8)
    );
    assert_eq!(
        (nuclear_sub.attack, nuclear_sub.defense, nuclear_sub.moves),
        (8, 4, 5)
    );
    assert!(destroyer.moves > nuclear_sub.moves);

    let start = (10, 24);
    let next = offset_native_by_map(start.0, start.1, 1, 0);
    game.tile_mut(start.0, start.1).terrain = Terrain::Sea;
    game.tile_mut(next.0, next.1).terrain = Terrain::Sea;
    let id = game.spawn_unit(HUMAN, UnitKind::Destroyer, start.0, start.1);
    let ship = game.unit_by_id(id).unwrap().clone();
    assert!(game.movement_cost_for(&ship, next.0, next.1).is_some());
}

#[test]
fn active_hunter_passes_over_a_cheap_ship_for_a_carrier() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (hunter, _, carrier) = game.ai_submarine_fixture();
    let sub = game
        .units
        .iter()
        .find(|unit| unit.id == hunter)
        .unwrap()
        .clone();
    let (x, y) = offset_native_by_map(sub.x, sub.y, 0, 1);
    game.tile_mut(x, y).terrain = Terrain::Sea;
    let transport = game.spawn_unit(HUMAN, UnitKind::Transport, x, y);
    game.units.last_mut().unwrap().hp = 1;
    game.ai
        .previous_naval_positions
        .insert(carrier, offset_native_by_map(sub.x, sub.y, 2, 0));
    assert_eq!(
        game.hunter_target(&sub, &Default::default())
            .map(|target| target.0),
        Some(carrier)
    );
    game.remove_units_with_cargo(vec![carrier]);
    assert!(game.units.iter().any(|unit| unit.id == transport));
    assert_eq!(game.hunter_target(&sub, &Default::default()), None);
}

#[test]
fn normal_targets_handicap_suppresses_hunter_and_ammunition_production() {
    let game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(game.normal_hunter_production_test(), (true, true, true));
}

#[test]
fn distant_ground_missions_do_not_assume_a_one_way_air_sortie_is_recoverable() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (infantry, fighter, city) = game.ai_ground_invasion_fixture();
    assert_eq!(game.ai.memory.ground_targets.get(&infantry), Some(&city));
    let target = game.city_by_id(city).unwrap();
    let unit = game.unit_by_id(infantry).unwrap();
    assert!(
        game.map_wrap
            .step_distance(unit.x, unit.y, target.x, target.y)
            > unit.kind.stats().moves
    );
    assert!(game.invasion_support(1, target, fighter).1 > 0);
    let plane = game.unit_by_id(fighter).unwrap();
    let home = game
        .cities
        .iter()
        .find(|base| base.owner == plane.owner && (base.x, base.y) == (plane.x, plane.y))
        .unwrap();
    let outbound = game
        .map_wrap
        .step_distance(home.x, home.y, target.x, target.y);
    let return_leg = game
        .map_wrap
        .step_distance(target.x, target.y, home.x, home.y);
    assert_eq!(plane.kind.operational_range(), 6);
    assert_eq!(outbound, 6);
    assert!(outbound + return_leg > i32::from(plane.kind.fuel_capacity()));
}

#[test]
fn local_occupation_marks_only_undefended_cities_and_obeys_actual_movement_radius() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (infantry, _, city) = game.ai_ground_invasion_fixture();
    game.ai.memory.ground_targets.clear();
    let target = game.city_by_id(city).unwrap().clone();
    let adjacent = offset_native_by_map(target.x, target.y, -1, 0);
    let unit = game.units.iter_mut().find(|u| u.id == infantry).unwrap();
    (unit.x, unit.y) = adjacent;
    assert_eq!(game.invasion_support(1, &target, UnitId::new(0)).1, 0);
    game.units.retain(|u| u.owner != HUMAN);
    assert!(game.invasion_support(1, &target, UnitId::new(0)).1 > 0);
    let outside = offset_native_by_map(target.x, target.y, -2, 0);
    let unit = game.units.iter_mut().find(|u| u.id == infantry).unwrap();
    (unit.x, unit.y) = outside;
    assert_eq!(game.invasion_support(1, &target, UnitId::new(0)).1, 0);
}

#[test]
fn indexed_invasion_markers_keep_allied_cargo_and_exclude_the_live_attacker() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (_, _, city) = game.ai_ground_invasion_fixture();
    game.sign_pact(1, 2, Pact::Peace);
    game.ally_for_test(1, 2);
    let boat = game.spawn_unit(1, UnitKind::Transport, 10, 24);
    let cargo = game.spawn_unit(2, UnitKind::Marine, 10, 24);
    game.units
        .iter_mut()
        .find(|unit| unit.id == cargo)
        .unwrap()
        .transport = Some(boat);
    game.ai.memory.ground_targets.insert(boat, city);

    let support = |game: &Simulation, except| {
        game.invasion_support(1, game.city_by_id(city).unwrap(), except)
    };
    let expected = support(&game, UnitId::new(0));
    let excluding_boat = support(&game, boat);
    assert!(expected.1 > excluding_boat.1);
    game.sync_list_order();
    game.list_order
        .begin_planning(&game.units, &game.cities, game.map_wrap);
    assert_eq!(support(&game, UnitId::new(0)), expected);
    assert_eq!(support(&game, boat), excluding_boat);

    game.begin_ai_advisor_cache();
    let production = game.offensive_invasion_support(1);
    assert_eq!(production[&city], expected);
    assert!(std::sync::Arc::ptr_eq(
        &production,
        &game.offensive_invasion_support(1)
    ));
    assert_eq!(support(&game, boat), excluding_boat);
    game.end_ai_advisor_cache();
    game.list_order.end_planning();
    game.ai.memory.ground_targets.remove(&boat);
    assert_eq!(game.offensive_invasion_support(1)[&city], excluding_boat);
}

#[test]
fn peace_and_defensive_reservations_cancel_ground_missions() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (infantry, _, city) = game.ai_ground_invasion_fixture();
    game.refresh_ground_invasions(1, &[infantry].into_iter().collect());
    assert!(!game.ai.memory.ground_targets.contains_key(&infantry));
    game.ai.memory.ground_targets.insert(infantry, city);
    game.sign_pact(1, HUMAN, Pact::Peace);
    game.refresh_ground_invasions(1, &Default::default());
    assert!(!game.ai.memory.ground_targets.contains_key(&infantry));
    let target = game.city_by_id(city).unwrap();
    assert_eq!(game.invasion_support(1, target, UnitId::new(0)), (0, 0));
}
#[test]
fn defended_overseas_force_keeps_its_invasion_until_capture() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.sign_pact(1, HUMAN, Pact::War);
    game.units.clear();
    game.flatten_terrain(Terrain::Sea);
    let home = (10, 24);
    let point = |step| offset_native_by_map(home.0, home.1, step, 0);
    let target = point(9);
    for (x, y) in [home, point(8), target] {
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.known_by.set(1, true);
    }
    game.create_city(1, home.0, home.1);
    game.create_city(HUMAN, target.0, target.1);
    game.cities.last_mut().unwrap().size = 2;
    game.spawn_unit(1, UnitKind::Marine, home.0, home.1);
    game.spawn_unit(1, UnitKind::Warrior, home.0, home.1);
    game.spawn_unit(1, UnitKind::Warrior, home.0, home.1);
    let (x, y) = point(-1);
    let boat = game.spawn_unit(1, UnitKind::Galleon, x, y);
    for _ in 0..2 {
        game.spawn_unit(HUMAN, UnitKind::Spearman, target.0, target.1);
    }
    let rejected = !game.assault_transport_test_has_orders(1);
    game.set_random_seed(1);
    for _ in 0..3 {
        game.spawn_unit(1, UnitKind::Marine, home.0, home.1);
    }
    game.run_ai_player(1);
    let embarked = game
        .units
        .iter()
        .any(|unit| unit.owner == 1 && unit.transport == Some(boat));
    for _ in 0..7 {
        game.update_activities_and_restore();
        game.run_ai_player(1);
        if game
            .cities
            .iter()
            .any(|city| city.owner == 1 && (city.x, city.y) == target)
        {
            break;
        }
    }
    let guarded = game.units.iter().any(|unit| {
        unit.owner == 1
            && unit.kind == UnitKind::Marine
            && unit.transport.is_none()
            && (unit.x, unit.y) == home
    });
    let captured = game
        .cities
        .iter()
        .any(|city| city.owner == 1 && (city.x, city.y) == target);
    let result = (embarked && rejected, guarded, captured);
    assert_eq!(
        result,
        (true, true, true),
        "plans{:?} units{:?} cities{:?}",
        game.ai.memory.ground_targets,
        game.units
            .iter()
            .map(|u| (u.id, u.owner, u.kind, u.x, u.y, u.hp, u.transport))
            .collect::<Vec<_>>(),
        game.cities
            .iter()
            .map(|c| (c.id, c.owner, c.x, c.y))
            .collect::<Vec<_>>()
    );
}
#[test]
fn defender_buildability_uses_imported_technology_and_connected_resources() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 24);
    game.players[HUMAN].known = vec![Tech::GUNPOWDER];
    let saltpeter = offset_native_by_map(10, 24, 1, 0);
    {
        let tile = game.tile_mut(saltpeter.0, saltpeter.1);
        tile.terrain = Terrain::Hills;
        tile.owner = Some(HUMAN);
        tile.resource = Some(Resource::Saltpeter);
        tile.road = true;
    }
    assert!(game.unit_buildable(&game.cities[0], UnitKind::Musketman));
    game.tile_mut(saltpeter.0, saltpeter.1).road = false;
    assert!(!game.unit_buildable(&game.cities[0], UnitKind::Musketman));
    game.tile_mut(saltpeter.0, saltpeter.1).road = true;
    game.players[HUMAN].known.clear();
    assert!(!game.unit_buildable(&game.cities[0], UnitKind::Musketman));
    let musket = UnitKind::Musketman.stats();
    assert_eq!(
        (musket.cost, musket.attack, musket.defense, musket.moves),
        (60, 2, 4, 1)
    );
}
#[test]
fn military_pickup_preserves_a_civilian_boss_until_released() {
    let mut game = Simulation::flat_world(Terrain::Sea);
    let home = (10, 24);
    let target = offset_native_by_map(home.0, home.1, 9, 0);
    let shore = offset_native_by_map(home.0, home.1, 8, 0);
    for (x, y) in [home, shore, target] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(x, y).known_by.set(1, true);
    }
    game.create_city(1, home.0, home.1);
    game.create_city(HUMAN, target.0, target.1);
    let guard = game.spawn_unit(1, UnitKind::Marine, home.0, home.1);
    let soldier = game.spawn_unit(1, UnitKind::Warrior, home.0, home.1);
    game.spawn_unit(1, UnitKind::Warrior, home.0, home.1);
    let reserved_passenger = game.spawn_unit(1, UnitKind::Settler, home.0, home.1);
    let sea = offset_native_by_map(home.0, home.1, -1, 0);
    let boat = game.spawn_unit(1, UnitKind::Transport, sea.0, sea.1);
    game.refresh_ai_ferries();
    assert!(game.assign_ai_ferry(boat, reserved_passenger));
    assert!(
        game.dispatch_assault_transports(1, |_| false, |id| id == guard)
            .is_empty()
    );
    assert!(
        game.units
            .iter()
            .find(|u| u.id == soldier)
            .unwrap()
            .transport
            .is_none()
    );
    assert_eq!(
        game.ai.memory.ferries.boats[&boat].state,
        ferries::FerryState::Assigned(reserved_passenger)
    );
    game.release_ai_ferry(reserved_passenger);
    assert!(
        game.dispatch_assault_transports(1, |_| false, |id| id == guard)
            .contains(&boat)
    );
    assert_eq!(
        game.ai.memory.ferries.boats[&boat].state,
        ferries::FerryState::Assigned(soldier)
    );
}

#[test]
fn worker_transport_dispatch_keeps_its_passenger_and_booking_without_ferry_management() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Sea;
        tile.pollution = false;
        tile.fallout = false;
        tile.hut = false;
    }
    let position = (10, 24);
    let boat = game.spawn_unit(1, UnitKind::Transport, position.0, position.1);
    let passenger = game.spawn_unit(1, UnitKind::Marine, position.0, position.1);
    game.units
        .iter_mut()
        .find(|u| u.id == passenger)
        .unwrap()
        .transport = Some(boat);
    game.refresh_ai_ferries();
    assert!(game.assign_ai_ferry(boat, passenger));
    game.run_ai_player(1);
    let ship = game.unit_by_id(boat).unwrap();
    assert_eq!((ship.x, ship.y), position);
    assert!(
        game.units
            .iter()
            .any(|u| u.id == passenger && u.transport == Some(boat))
    );
    assert_eq!(
        game.ai.memory.ferries.boats[&boat].state,
        ferries::FerryState::Assigned(passenger)
    );
}

#[test]
fn military_delivery_releases_the_persisted_ferry_boss() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(game.overseas_assault_test(false), (true, true, true));
    assert!(!game.ai.memory.ferries.boats.is_empty());
    assert!(
        game.ai
            .memory
            .ferries
            .boats
            .values()
            .all(|boat| boat.state == ferries::FerryState::Available)
    );
}
#[test]
fn roads_reduce_legal_reinforcement_move_cost_and_grave_danger_is_observable() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let home = (10, 24);
    let front = offset_native_by_map(home.0, home.1, 3, 0);
    game.create_city(1, home.0, home.1);
    let actor_id = game.spawn_unit(1, UnitKind::Marine, home.0, home.1);
    let enemy = offset_native_by_map(home.0, home.1, 4, 0);
    game.spawn_unit(HUMAN, UnitKind::Cavalry, enemy.0, enemy.1);
    let actor = game.unit_by_id(actor_id).unwrap().clone();
    let (x, y) = offset_native_by_map(home.0, home.1, 1, 0);
    let unroaded = game.movement_cost_for(&actor, x, y).unwrap();
    for step in 0..=3 {
        let pos = offset_native_by_map(home.0, home.1, step, 0);
        game.tile_mut(pos.0, pos.1).road = true;
    }
    let roaded = game.movement_cost_for(&actor, x, y).unwrap();
    assert!(roaded < unroaded);
    assert!(game.city_grave_danger(&game.cities[0]) > 0);
    assert!(game.movement_cost_for(&actor, front.0, front.1).is_some());
}

#[test]
fn grave_home_danger_keeps_its_strong_defender_even_with_a_threatened_neighbor() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.road = true;
        tile.railroad = false;
        tile.river = false;
    }
    let home = (10, 24);
    let front = offset_native_by_map(home.0, home.1, 3, 0);
    game.create_city(1, home.0, home.1);
    game.create_city(1, front.0, front.1);
    let marine = game.spawn_unit(1, UnitKind::Marine, home.0, home.1);
    game.spawn_unit(1, UnitKind::Warrior, home.0, home.1);
    game.spawn_unit(1, UnitKind::Warrior, front.0, front.1);
    let near_home = offset_native_by_map(home.0, home.1, -1, 0);
    let near_front = offset_native_by_map(front.0, front.1, 1, 0);
    game.spawn_unit(HUMAN, UnitKind::Cavalry, near_home.0, near_home.1);
    game.spawn_unit(HUMAN, UnitKind::Cavalry, near_front.0, near_front.1);
    assert!(game.city_grave_danger(&game.cities[0]) > 0);
    assert!(
        !game
            .reinforce_ai_cities(1, &std::collections::HashSet::new(), None)
            .contains(&marine)
    );
    assert!(
        game.units
            .iter()
            .any(|u| u.id == marine && (u.x, u.y) == home)
    );
}

#[test]
fn amphibious_waypoint_keeps_the_passengers_final_land_goal() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Sea;
        tile.owner = None;
        tile.hut = false;
        tile.known_by.set(1, true);
    }
    let start = (10, 24);
    let waypoint = offset_native_by_map(start.0, start.1, 5, 0);
    let land = offset_native_by_map(waypoint.0, waypoint.1, 1, 0);
    game.tile_mut(land.0, land.1).terrain = Terrain::Grassland;
    let boat = game.spawn_unit(1, UnitKind::Transport, start.0, start.1);
    game.units.last_mut().unwrap().moves_left = MOVE_FRAGMENTS;
    game.ai_ferry_goto_waypoint(boat, waypoint, land);
    let live = game.unit_by_id(boat).unwrap();
    assert_ne!((live.x, live.y), start);
    assert_ne!((live.x, live.y), waypoint);
    assert_eq!(game.goto_orders.get(boat), Some(land));
    // Ordinary ferry pickup fills its parameter with the pickup itself.
    game.ai_goto_unit(boat, start, GotoTask::None);
    assert_eq!(game.goto_orders.get(boat), Some(start));
}

#[test]
fn damaged_military_ferry_waits_in_city_until_recovered() {
    let mut game = Simulation::flat_world(Terrain::Sea);
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.create_city(1, 10, 24);
    let boat = game.spawn_unit(1, UnitKind::Transport, 10, 24);
    game.units.last_mut().unwrap().hp = 1;
    assert!(!game.military_ferry_ready(boat));
    let unit = game.units.last_mut().unwrap();
    unit.hp = unit.kind.stats().hp;
    assert!(game.military_ferry_ready(boat));
}

#[test]
fn surplus_city_attacker_can_pursue_a_field_unit() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (attacker, _, enemy_city) = game.ai_ground_invasion_fixture();
    game.cities.retain(|city| city.id != enemy_city);
    let home = game.cities[0].clone();
    let target = offset_native_by_map(home.x, home.y, 2, 0);
    game.units.retain(|unit| unit.owner != HUMAN);
    let enemy = game.spawn_unit(HUMAN, UnitKind::Warrior, target.0, target.1);
    game.units
        .iter_mut()
        .find(|unit| unit.id == enemy)
        .unwrap()
        .hp = 1;
    let marine = game
        .units
        .iter_mut()
        .find(|unit| unit.id == attacker)
        .unwrap();
    (marine.x, marine.y) = (home.x, home.y);
    let guard = game
        .units
        .iter()
        .find(|unit| unit.kind == UnitKind::Warrior && unit.owner == 1)
        .unwrap()
        .id;
    assert!(game.city_threats(&home).next().is_some());
    let missions = game.refresh_ground_invasions(1, &[guard].into_iter().collect());
    assert!(!missions.contains_key(&guard));
    let order = &missions[&attacker];
    assert_eq!((order.city, order.x, order.y), (None, target.0, target.1));
    let marine = game.unit_by_id(attacker).unwrap().clone();
    assert!(game.run_ground_mission(&marine, order));
    assert_ne!(
        game.unit_by_id(attacker).map(|u| (u.x, u.y)),
        Some((home.x, home.y))
    );
    assert_eq!(
        game.unit_by_id(guard).map(|u| (u.x, u.y)),
        Some((home.x, home.y))
    );
}
