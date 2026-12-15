//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::HUMAN;
use crate::sim::{Contamination, MOVE_FRAGMENTS, Pact, Resource, Tech, offset_native_by_map};

mod helpers;

fn game() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.diplomacy.relations.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.owner = None;
        tile.river = false;
        tile.resource = None;
        tile.road = false;
        tile.railroad = false;
        tile.irrigation = false;
        tile.farmland = false;
        tile.mine = false;
        tile.pollution = false;
        tile.fallout = false;
        tile.hut = false;
        tile.base = None;
    }
    game
}

fn plan(old: f32, new: f32, worked: bool, delay: i32) -> WorkerPlan {
    WorkerPlan {
        destination: (10, 20),
        activity: WorkKind::Irrigation,
        path: vec![],
        arrival: 0,
        delay,
        old,
        new,
        extra: 0.0,
        worked,
        request: None,
    }
}

#[test]
fn worker_road_bonus_rewards_network_connectors_not_isolated_spurs() {
    let mut game = game();
    let center = (10, 20);
    assert_eq!(game.worker_road_extra(center, false), 0.0);

    // A road to the north can connect through the candidate tile to the
    // ordinary, fast-build terrain on the far side.
    let north = offset_native_by_map(center.0, center.1, 0, -1);
    game.tile_mut(north.0, north.1).road = true;
    assert!(game.worker_road_extra(center, false) > 0.0);
}

#[test]
fn road_bonus_cache_tracks_new_work_and_founder_terrain_changes() {
    let mut game = game();
    let center = (10, 20);
    let north = offset_native_by_map(center.0, center.1, 0, -1);
    let id = game.spawn_unit(1, UnitKind::Worker, north.0, north.1);
    let index = game.map_wrap.index(north.0, north.1);
    let mut roads = vec![false; game.tiles.len()];
    let rails = vec![false; game.tiles.len()];
    let mut cache = WorkMap::default();
    cache.prepare_road_bonuses(&roads, &rails);
    for _ in 0..2 {
        assert_eq!(
            game.cached_worker_road_extra(&mut cache.road_bonuses, center, false, &roads, &rails),
            0.0
        );
    }

    // A worker starting a road changes the bonus before the road completes.
    let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
    unit.work_kind = Some(WorkKind::Road);
    roads[index] = true;
    cache.prepare_road_bonuses(&roads, &rails);
    let connected = game.worker_road_extra(center, false);
    assert!(connected > 0.0);
    assert_eq!(
        game.cached_worker_road_extra(&mut cache.road_bonuses, center, false, &roads, &rails),
        connected
    );

    game.units
        .iter_mut()
        .find(|unit| unit.id == id)
        .unwrap()
        .work_kind = None;
    roads[index] = false;
    cache.prepare_road_bonuses(&roads, &rails);
    assert_eq!(
        game.cached_worker_road_extra(&mut cache.road_bonuses, center, false, &roads, &rails),
        0.0
    );

    // Founding can change tile infrastructure with no activity-map change.
    game.tile_mut(north.0, north.1).road = true;
    cache.clear_projections();
    cache.prepare_road_bonuses(&roads, &rails);
    assert_eq!(
        game.cached_worker_road_extra(&mut cache.road_bonuses, center, false, &roads, &rails),
        connected
    );
}

#[test]
fn non_worker_units_skip_worker_routes_and_scoring() {
    let mut game = game();
    game.create_city(1, 10, 20);
    let scout = game.make_unit(UnitId::new(999), 1, UnitKind::Scout, 10, 20);
    assert!(!scout.kind.is_worker());
    game.trace.enable_profiling();
    game.trace
        .begin_turn_profile(game.turn, game.cities.len(), game.units.len());
    assert_eq!(game.worker_improvement_want(&scout), 0.0);
    game.trace.finish_turn_profile();
    let profiles = game.trace.drain_profiles();
    assert!(
        !profiles[0]
            .operations
            .contains_key("worker.route_maps_built")
    );
    assert!(
        !profiles[0]
            .operations
            .contains_key("worker.worksite_candidates")
    );
}

#[test]
fn worker_road_bonus_ignores_connectors_whose_destinations_are_too_slow() {
    let mut game = game();
    let center = (10, 20);
    let north = offset_native_by_map(center.0, center.1, 0, -1);
    game.tile_mut(north.0, north.1).road = true;
    for offset in [(-1, 1), (0, 1), (1, 1)] {
        let (x, y) = offset_native_by_map(center.0, center.1, offset.0, offset.1);
        game.tile_mut(x, y).terrain = Terrain::Mountains;
    }

    assert_eq!(game.worker_road_extra(center, false), 0.0);
}

#[test]
fn only_the_imported_worker_has_worker_action_flags() {
    assert!(UnitKind::Worker.stats().can_work);
    assert!(!UnitKind::Transport.stats().can_work);
    assert!(!UnitKind::Crusader.stats().can_work);
}

#[test]
fn sea_worker_routes_reject_known_land_and_use_native_unknown_terrain_cost() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.owner = None;
        tile.known_by.set(HUMAN, true);
    }
    let start = (10, 24);
    let sea = offset_native_by_map(start.0, start.1, 1, 0);
    let land = offset_native_by_map(start.0, start.1, 0, 1);
    game.tile_mut(start.0, start.1).terrain = Terrain::Sea;
    game.tile_mut(sea.0, sea.1).terrain = Terrain::Sea;
    game.tile_mut(sea.0, sea.1).known_by.set(HUMAN, false);
    game.spawn_unit(HUMAN, UnitKind::Transport, start.0, start.1);
    let routes = game.worker_routes(game.units.last().unwrap());
    assert_eq!(routes.costs[Simulation::idx(land.0, land.1)], i32::MAX);
    assert_eq!(
        routes.costs[Simulation::idx(sea.0, sea.1)],
        2 * MOVE_FRAGMENTS
    );
}

#[test]
fn default_ai_plans_remote_work_displaces_reservations_and_shelters() {
    let mut game = game();
    assert_eq!(game.ai_worker_planning_test(), (true, true, true));
}

#[test]
fn worker_phase_reuses_city_tile_projection_values() {
    let mut game = game();
    game.create_city(1, 10, 20);
    let first = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let second = game.spawn_unit(1, UnitKind::Worker, 11, 20);
    let first = game.unit_by_id(first).unwrap().clone();
    let second = game.unit_by_id(second).unwrap().clone();
    let mut state = WorkMap::default();

    game.trace.enable_profiling();
    game.trace.begin_turn_profile(1, 1, 2);
    assert!(game.worker_plan(&first, &mut state, &[]).is_some());
    assert!(game.worker_plan(&second, &mut state, &[]).is_some());
    game.trace.finish_turn_profile();

    let profiles = game.trace.drain_profiles();
    let operations = &profiles[0].operations;
    assert!(operations["worker.value_cache_hits"] > 0);
    assert_eq!(
        operations["worker.value_cache_hits"],
        operations["worker.projections_avoided"]
    );
    assert!(operations["worker.safety_cache_hits"] > 0);
}

#[test]
fn unworked_candidates_compare_future_total_until_worked_tiles_compete() {
    let mut best = None;
    consider_action(&mut best, plan(20.0, 100.0, false, 1));
    consider_action(&mut best, plan(90.0, 110.0, false, 20));
    assert_eq!(best.as_ref().unwrap().new, 110.0);
    consider_action(&mut best, plan(80.0, 105.0, true, 1));
    assert!(best.as_ref().unwrap().worked);
    consider_action(&mut best, plan(50.0, 90.0, false, 1));
    assert!(
        best.as_ref().unwrap().worked,
        "unworked gain is halved against worked gain"
    );
    consider_action(&mut best, plan(50.0, 110.0, false, 1));
    assert!(!best.as_ref().unwrap().worked);
}

/// Mirrors Civ III behavior.
#[test]
fn worker_safety_uses_hostile_actions_native_terrain_and_native_radius() {
    let mut game = game();
    game.sign_pact(HUMAN, 1, Pact::War);
    let position = (10, 20);
    let wrap = game.map_wrap;
    let step = |from: (i32, i32)| wrap.eight_way_offset(from.0, from.1, 2, 0).unwrap();
    let far = step(step(step(position)));
    let enemy = game.spawn_unit(HUMAN, UnitKind::Warrior, far.0, far.1);
    assert!(
        game.worker_safe_tile(1, 10, 20),
        "a hostile three Civ III steps away is outside the safety radius"
    );
    let near = step(position);
    let actor = game.units.iter_mut().find(|u| u.id == enemy).unwrap();
    (actor.x, actor.y) = near;
    actor.kind = UnitKind::Tank;
    game.tile_mut(position.0, position.1).terrain = Terrain::Mountains;
    assert!(
        !game.worker_safe_tile(1, 10, 20),
        "nearby imported Tank can threaten the worksite"
    );
    game.tile_mut(10, 20).road = true;
    assert!(!game.worker_safe_tile(1, 10, 20));
    let guard = game.spawn_unit(1, UnitKind::Settler, 10, 20);
    assert!(
        !game.worker_safe_tile(1, 10, 20),
        "nonmilitary Settler is not a guard"
    );
    game.units.iter_mut().find(|u| u.id == guard).unwrap().kind = UnitKind::Carrier;
    assert!(
        game.worker_safe_tile(1, 10, 20),
        "positive-attack Carrier is a guard"
    );
}

#[test]
fn worker_routes_do_not_cross_foreign_territory_and_clip_last_move() {
    let mut game = game();
    let id = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let actor = game.unit_by_id(id).unwrap().clone();
    let neighbor = offset_native_by_map(10, 20, 1, 0);
    game.tile_mut(neighbor.0, neighbor.1).terrain = Terrain::Mountains;
    let routes = game.worker_routes(&actor);
    assert_eq!(
        routes.costs[Simulation::idx(neighbor.0, neighbor.1)],
        actor.moves_left
    );
    game.tile_mut(neighbor.0, neighbor.1).owner = Some(HUMAN);
    assert!(game.worker_routes(&actor).path(neighbor).is_none());
}

#[test]
fn space_program_assigns_a_worker_to_connect_uranium_outside_city_radius() {
    let mut game = game();
    let owner = 1;
    let home = (10, 20);
    game.create_city(owner, home.0, home.1);
    game.players[owner].known = Tech::all().collect();
    game.space_race.complete_apollo();
    game.space_race.add_part(owner, 0);
    let mut deposit = home;
    for _ in 0..3 {
        deposit = game
            .map_wrap
            .eight_way_neighbor(deposit.0, deposit.1, 2)
            .unwrap();
        let tile = game.tile_mut(deposit.0, deposit.1);
        tile.owner = Some(owner);
        tile.known_by.set(owner, true);
        tile.road = true;
    }
    let tile = game.tile_mut(deposit.0, deposit.1);
    tile.terrain = Terrain::Mountains;
    tile.resource = Some(Resource::Uranium);
    tile.road = false;
    let id = game.spawn_unit(owner, UnitKind::Worker, deposit.0, deposit.1);
    let city = game.cities[0].clone();
    assert!(
        !game
            .map_city_radius(&city)
            .any(|(_, _, x, y)| (x, y) == deposit)
    );
    assert!(!game.resource_connected_to_city(&city, Resource::Uranium));

    game.run_ai_worker_phase(owner);
    assert_eq!(game.unit_by_id(id).unwrap().work_kind, Some(WorkKind::Road));
}

#[test]
fn indexed_worker_step_cost_matches_movement_across_wrapped_edges() {
    let mut game = game();
    for tile in &mut game.tiles {
        tile.road = true;
        tile.railroad = true;
        tile.river = true;
    }
    for y in [0, 1, 20, 21] {
        let id = game.spawn_unit(1, UnitKind::Worker, 0, y);
        let worker = game.unit_by_id(id).unwrap().clone();
        let from = game.map_wrap.index(worker.x, worker.y);
        game.tiles[from].owner = Some(HUMAN);
        let profile = game.worker_route_movement_profile(worker.kind);
        for pact in [Pact::Peace, Pact::War] {
            game.sign_pact(HUMAN, worker.owner, pact);
            assert_eq!(game.at_war(HUMAN, worker.owner), pact == Pact::War);
            let (_, war_mask, _) = game.pact_masks(worker.owner);
            for direction in 0..EIGHT_WAY_DIRS.len() {
                let Some((x, y)) = game
                    .map_wrap
                    .eight_way_neighbor(worker.x, worker.y, direction)
                else {
                    continue;
                };
                let to = game.map_wrap.index(x, y);
                assert_eq!(
                    game.worker_route_step_cost(
                        &worker,
                        from,
                        to,
                        direction,
                        war_mask,
                        worker.moves_left,
                        &profile
                    ),
                    game.raw_move_cost_for(&worker, x, y),
                    "direction {direction}, pact {pact:?}, from row {}",
                    worker.y,
                );
            }
        }
    }
}

/// Route plans and live moves share one river-crossing rule: an edge crossing
/// spends the moves left, unless a road on both banks is bridged by
/// Engineering (Conquests Civilopedia `TECH_Engineering`: "Roads now bridge
/// rivers") outside an enemy's territory. The old route copy had no Engineering
/// exemption and spent one move point instead of the moves left.
#[test]
fn worker_route_river_crossing_matches_live_moves() {
    let mut game = game();
    for tile in &mut game.tiles {
        tile.river_edges = 0;
    }
    let start = (10, 20);
    let direction = 1;
    let dest = game
        .map_wrap
        .eight_way_neighbor(start.0, start.1, direction)
        .unwrap();
    game.tile_mut(start.0, start.1).river_edges |= 1 << direction;
    game.tile_mut(dest.0, dest.1).river_edges |= 1 << 5;
    let from = game.map_wrap.index(start.0, start.1);
    let to = game.map_wrap.index(dest.0, dest.1);
    // A two-move unit shows the clamp is the moves left, not one move point.
    let id = game.spawn_unit(1, UnitKind::Cavalry, start.0, start.1);
    let unit = game.unit_by_id(id).unwrap().clone();
    assert!(unit.moves_left > MOVE_FRAGMENTS);
    let profile = game.worker_route_movement_profile(unit.kind);
    let route_cost = |game: &Simulation| {
        let (_, war_mask, _) = game.pact_masks(unit.owner);
        game.worker_route_step_cost(
            &unit,
            from,
            to,
            direction,
            war_mask,
            unit.moves_left,
            &profile,
        )
    };
    let assert_matches_live = |game: &Simulation, case: &str| {
        assert_eq!(
            route_cost(game),
            game.raw_move_cost_for(&unit, dest.0, dest.1),
            "{case}"
        );
    };

    assert_eq!(route_cost(&game), unit.moves_left);
    assert_matches_live(&game, "unbridged crossing");

    game.tile_mut(start.0, start.1).road = true;
    game.tile_mut(dest.0, dest.1).road = true;
    assert_eq!(route_cost(&game), unit.moves_left);
    assert_matches_live(&game, "roads without Engineering");

    game.players[1].known.push(Tech::ENGINEERING);
    assert!(route_cost(&game) < unit.moves_left);
    assert_matches_live(&game, "roads bridged by Engineering");

    game.tile_mut(dest.0, dest.1).owner = Some(HUMAN);
    game.sign_pact(HUMAN, 1, Pact::War);
    assert_eq!(route_cost(&game), unit.moves_left);
    assert_matches_live(&game, "enemy territory restricts the bridge");
}

#[test]
fn target_limited_worker_routes_match_full_search_for_costs_and_paths() {
    let mut game = game();
    let id = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let actor = game.unit_by_id(id).unwrap().clone();
    let targets: HashSet<_> = [(10, 20), (11, 20), (14, 21)]
        .into_iter()
        .map(|(x, y)| game.map_wrap.index(x, y))
        .collect();

    let full = game.worker_routes(&actor);
    let limited = game.worker_routes_to(&actor, Some(targets.clone()));

    for target in targets {
        let position = game.map_wrap.position(target);
        assert_eq!(limited.costs[target], full.costs[target]);
        assert_eq!(limited.path(position), full.path(position));
    }
    assert!(limited.expanded_nodes < full.expanded_nodes);
}

#[test]
fn target_limited_worker_routes_skip_blocked_destinations() {
    let mut game = game();
    let id = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let actor = game.unit_by_id(id).unwrap().clone();
    let start = (10, 20);
    let blocked = offset_native_by_map(start.0, start.1, 1, 0);
    game.tile_mut(blocked.0, blocked.1).owner = Some(HUMAN);
    let reachable = offset_native_by_map(start.0, start.1, -1, 0);
    let blocked_index = game.map_wrap.index(blocked.0, blocked.1);
    let reachable_index = game.map_wrap.index(reachable.0, reachable.1);

    let full = game.worker_routes(&actor);
    let limited = game.worker_routes_to(
        &actor,
        Some(HashSet::from([blocked_index, reachable_index])),
    );
    let only_blocked = game.worker_routes_to(&actor, Some(HashSet::from([blocked_index])));

    assert_eq!(limited.path(blocked), None);
    assert_eq!(only_blocked.expanded_nodes, 0);
    assert_eq!(limited.costs[reachable_index], full.costs[reachable_index]);
    assert_eq!(limited.path(reachable), full.path(reachable));
    assert!(limited.path(reachable).is_some());
    assert!(limited.expanded_nodes < full.expanded_nodes);
}

#[test]
fn same_worker_task_preserves_goal_and_displaced_null_goal_is_not_recreated() {
    let mut game = game();
    game.create_city(1, 10, 20);
    game.tile_mut(10, 20).road = false;
    let city = game.cities.last().unwrap().id;
    let id = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let mut requests = vec![WorkerRequest {
        city,
        destination: (10, 20),
        activity: WorkKind::Road,
        want: 1,
    }];
    game.run_worker_phase_with_requests(1, &mut requests);
    assert!(game.ai.memory.worker_tasks.contains(&id));
    assert_eq!(game.goto_orders.get(id), Some((10, 20)));
    game.units
        .iter_mut()
        .find(|u| u.id == id)
        .unwrap()
        .clear_work();
    let near = offset_native_by_map(10, 20, 1, 0);
    game.tile_mut(10, 20).road = true;
    requests.push(WorkerRequest {
        city,
        destination: near,
        activity: WorkKind::Road,
        want: 1,
    });
    game.run_worker_phase_with_requests(1, &mut requests);
    assert_eq!(
        game.goto_orders.get(id),
        Some((10, 20)),
        "same AUT_AUTO_WORKER role does not rewrite its goto"
    );
    game.goto_orders.cancel(id); // native displacement clears goto, not role
    game.units
        .iter_mut()
        .find(|u| u.id == id)
        .unwrap()
        .clear_work();
    game.units
        .iter_mut()
        .find(|u| u.id == id)
        .unwrap()
        .moves_left = 6;
    game.tile_mut(near.0, near.1).road = false;
    requests.clear();
    requests.push(WorkerRequest {
        city,
        destination: near,
        activity: WorkKind::Road,
        want: 1,
    });
    game.run_worker_phase_with_requests(1, &mut requests);
    assert!(!game.goto_orders.has(id));
}

#[test]
fn ai_controlled_viewer_slot_takes_request_goto_like_other_ai() {
    // AD-6: headless runs make slot 0 AI-controlled. Its request-driven
    // workers must follow the default-AI path (goto the request tile), not
    // the interactive player's NULL-target autoworker path.
    let request_goto = |game: &mut Simulation, owner: usize, x: i32| {
        game.create_city(owner, x, 20);
        game.tile_mut(x, 20).road = false;
        let city = game.cities.last().unwrap().id;
        let id = game.spawn_unit(owner, UnitKind::Worker, x, 20);
        let mut requests = vec![WorkerRequest {
            city,
            destination: (x, 20),
            activity: WorkKind::Road,
            want: 1,
        }];
        game.run_worker_phase_with_requests(owner, &mut requests);
        assert!(game.ai.memory.worker_tasks.contains(&id));
        game.goto_orders.get(id)
    };

    let mut all_ai = game();
    all_ai.enable_all_civilizations_as_ai();
    assert_eq!(request_goto(&mut all_ai, HUMAN, 10), Some((10, 20)));
    assert_eq!(request_goto(&mut all_ai, 1, 30), Some((30, 20)));

    // The interactive viewer keeps native's human autoworker NULL target.
    let mut interactive = game();
    interactive.create_city(HUMAN, 10, 20);
    interactive.tile_mut(10, 20).road = false;
    let city = interactive.cities.last().unwrap().id;
    let id = interactive.spawn_unit(HUMAN, UnitKind::Worker, 10, 20);
    interactive
        .units
        .iter_mut()
        .find(|u| u.id == id)
        .unwrap()
        .automated = true;
    let mut requests = vec![WorkerRequest {
        city,
        destination: (10, 20),
        activity: WorkKind::Road,
        want: 1,
    }];
    interactive.run_worker_phase_with_requests(HUMAN, &mut requests);
    assert!(interactive.ai.memory.worker_tasks.contains(&id));
    assert!(!interactive.goto_orders.has(id));
}

#[test]
fn idle_default_ai_worker_stays_put_without_generic_shelter_fallback() {
    let mut game = game();
    // The remote-plan/reservation/human-shelter scenario is covered above.
    // Build just its job-free end state for this distinct AI fallback check.
    for tile in &mut game.tiles {
        tile.road = true;
        tile.irrigation = true;
        tile.farmland = true;
        tile.mine = true;
        tile.oil_well = false;
    }
    game.create_city(1, 20, 20);
    for tile in &mut game.tiles {
        tile.owner = None;
    }
    game.players[HUMAN].known.clear();
    let near = offset_native_by_map(20, 20, 1, 0);
    let id = game.spawn_unit(1, UnitKind::Worker, near.0, near.1);
    game.players[1].known.clear();
    game.run_ai_worker_phase(1);
    let actor = game.unit_by_id(id).unwrap();
    assert_eq!(
        (actor.x, actor.y),
        near,
        "default AI callback has no generic seek-shelter fallback"
    );
}

#[test]
fn explicit_city_request_starts_work_and_removes_only_fulfilled_request() {
    let mut game = game();
    game.create_city(1, 10, 20);
    let city = game.cities.last().unwrap().id;
    game.tile_mut(10, 20).road = false;
    let id = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let mut requests = vec![WorkerRequest {
        city,
        destination: (10, 20),
        activity: WorkKind::Road,
        want: 1,
    }];
    let processed = game.run_worker_phase_with_requests(1, &mut requests);
    assert!(
        processed.contains(&id),
        "Workers carry the Workers ruleset flag"
    );
    assert!(requests.is_empty());
    let worker = game.unit_by_id(id).unwrap();
    assert_eq!(worker.work_kind, Some(WorkKind::Road));
    assert!(worker.work_left > 0);
}

#[test]
fn closer_worker_can_displace_an_arrival_reservation_but_not_active_work() {
    let mut game = game();
    let far = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let near = game.spawn_unit(1, UnitKind::Worker, 11, 20);
    let actor = game.unit_by_id(near).unwrap().clone();
    let mut state = WorkMap::default();
    state.reservations.insert((12, 20), (far, 2));
    assert!(game.worker_can_reserve(&actor, (12, 20), 1, &state));
    assert!(!game.worker_can_reserve(&actor, (12, 20), 3, &state));
    game.tile_mut(11, 20).pollution = true;
    assert!(game.begin_work(near, WorkKind::Clean(Contamination::Pollution)));
    let before = bincode::serialize(game.unit_by_id(near).unwrap()).unwrap();
    game.run_auto_worker(near);
    assert_eq!(
        before,
        bincode::serialize(game.unit_by_id(near).unwrap()).unwrap()
    );
}

#[test]
fn virtual_evaluation_restores_tiles_and_shelter_does_not_randomly_wander() {
    let mut game = game();
    game.create_city(1, 10, 20);
    let city = game.cities.last().unwrap().clone();
    let id = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let actor = game.unit_by_id(id).unwrap().clone();
    let before = bincode::serialize(&game.tiles).unwrap();
    let mut irrigated = game.tile(10, 20).clone();
    irrigated.irrigation = true;
    game.worker_tile_value(&city, (10, 20), irrigated);
    assert_eq!(before, bincode::serialize(&game.tiles).unwrap());
    game.cities.clear();
    assert!(!game.ai.memory.worker_tasks.contains(&id));
    let before = game.encode_campaign().unwrap();
    game.run_auto_worker(id);
    // Entering Classic automation records a task even with no destination.
    // The saved task marker must be the only change to the campaign.
    assert!(game.ai.memory.worker_tasks.remove(&id));
    assert!(
        before == game.encode_campaign().unwrap(),
        "idle automation changed the campaign beyond the first task marker"
    );
    let after = game.unit_by_id(id).unwrap();
    assert_eq!((after.x, after.y), (actor.x, actor.y));
}

#[test]
fn virtual_worker_scores_match_independent_plans_without_reconstructing_walks() {
    let mut game = game();
    let sites = [(10, 20), (14, 22)];
    for (x, y) in sites {
        game.create_city(1, x, y);
    }
    let actors = sites.map(|(x, y)| game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Worker, x, y));
    let expected = actors.each_ref().map(|actor| {
        let plan = game
            .worker_plan(actor, &mut WorkMap::default(), &[])
            .unwrap();
        amortize(
            (plan.new - plan.old + plan.extra) * WORKER_FACTOR,
            plan.delay,
        ) / WORKER_FACTOR
    });
    game.trace.enable_profiling();
    game.trace.begin_turn_profile(1, 2, 0);
    let mut cache = WorkMap::default();
    for (actor, score) in actors.iter().zip(expected) {
        assert_eq!(
            game.worker_improvement_want_with_cache(actor, &mut cache),
            score
        );
    }
    game.trace.finish_turn_profile();
    let profiles = game.trace.drain_profiles();
    let operations = &profiles[0].operations;
    assert!(operations["worker.value_cache_hits"] > 0);
    assert!(!operations.contains_key("worker.paths_reconstructed"));
}

#[test]
fn automated_human_worker_ends_automation_when_no_terrain_work_remains() {
    let mut game = game();
    // Every tile already carries every terrain improvement a Worker can add,
    // so there is no plan left to automate.
    for tile in &mut game.tiles {
        tile.road = true;
        tile.irrigation = true;
        tile.farmland = true;
        tile.mine = true;
    }
    game.create_city(HUMAN, 20, 20);
    let id = game.spawn_unit(HUMAN, UnitKind::Worker, 20, 20);
    game.units
        .iter_mut()
        .find(|u| u.id == id)
        .unwrap()
        .automated = true;

    game.run_automated_unit(id);

    let worker = game.unit_by_id(id).expect("worker survives");
    assert!(
        !worker.automated,
        "automation ends once no terrain work is found"
    );
}

/// Values a Grassland tile beside player 1's capital as mined and as
/// irrigated, under the worker valuation government.
fn grassland_mine_and_irrigation_values(game: &mut Simulation) -> (f32, f32) {
    let city = game.cities[0].clone();
    let position = offset_native_by_map(city.x, city.y, 1, 0);
    let mut mined = game.tile(position.0, position.1).clone();
    mined.mine = true;
    let mut irrigated = game.tile(position.0, position.1).clone();
    irrigated.irrigation = true;
    (
        game.worker_tile_value(&city, position, mined),
        game.worker_tile_value(&city, position, irrigated),
    )
}

#[test]
fn despots_mine_grassland_until_a_better_government_is_in_sight() {
    let mut game = game();
    game.create_city(1, 10, 20);
    let monarchy = crate::sim::Government::MONARCHY.requirement().unwrap();
    assert_eq!(
        game.players[1].government,
        crate::sim::Government::DESPOTISM
    );
    assert!(!game.has_tech(1, monarchy));
    game.players[1].researching = Tech::BRONZE_WORKING;
    game.players[1].research_goal = Tech::BRONZE_WORKING;

    // Despotism caps irrigated Grassland at two food, so the mine's shield
    // wins: Civ III's "mine green, irrigate brown".
    assert_eq!(
        game.worker_valuation_government(1),
        crate::sim::Government::DESPOTISM
    );
    let (mined, irrigated) = grassland_mine_and_irrigation_values(&mut game);
    assert!(mined > irrigated, "{mined} > {irrigated}");

    // Once Monarchy is the research goal the mine would soon want replacing,
    // so the workers value Grassland as a Monarchy would and irrigate it.
    game.players[1].research_goal = monarchy;
    assert_eq!(
        game.worker_valuation_government(1),
        crate::sim::Government::MONARCHY
    );
    let (mined, irrigated) = grassland_mine_and_irrigation_values(&mut game);
    assert!(irrigated > mined, "{irrigated} > {mined}");

    // Other governments value improvements under themselves.
    game.players[1].government = crate::sim::Government::REPUBLIC;
    assert_eq!(
        game.worker_valuation_government(1),
        crate::sim::Government::REPUBLIC
    );
}
