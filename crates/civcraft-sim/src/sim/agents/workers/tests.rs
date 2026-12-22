//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::HUMAN;
use crate::sim::Terrain;
use crate::sim::{Contamination, MOVE_FRAGMENTS, Pact, Resource, Tech, offset_native_by_map};

mod rules;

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
        tile.mine = false;
        tile.pollution = false;
        tile.fallout = false;
        tile.hut = false;
        tile.base = None;
    }
    game
}

#[test]
fn only_the_imported_worker_has_worker_action_flags() {
    assert!(UnitKind::Worker.stats().can_work);
    assert!(!UnitKind::Transport.stats().can_work);
    assert!(!UnitKind::Crusader.stats().can_work);
}

#[test]
fn sea_worker_routes_reject_known_land_and_estimate_one_unseen_step() {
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
    assert_eq!(routes.costs[Simulation::idx(sea.0, sea.1)], MOVE_FRAGMENTS);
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
            let closed_roads = game.closed_road_mask(worker.owner);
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
                        closed_roads,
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

/// An unbridged crossing costs the destination terrain in both paths.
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
    // A fast unit can keep moving after crossing.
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

    assert_eq!(route_cost(&game), MOVE_FRAGMENTS);
    assert_matches_live(&game, "unbridged crossing");

    game.tile_mut(start.0, start.1).road = true;
    game.tile_mut(dest.0, dest.1).road = true;
    assert_eq!(route_cost(&game), MOVE_FRAGMENTS);
    assert_matches_live(&game, "roads without Engineering");

    game.players[1].known.push(Tech::ENGINEERING);
    assert!(route_cost(&game) < unit.moves_left);
    assert_matches_live(&game, "roads bridged by Engineering");

    game.tile_mut(dest.0, dest.1).owner = Some(HUMAN);
    game.sign_pact(HUMAN, 1, Pact::War);
    assert_eq!(route_cost(&game), MOVE_FRAGMENTS);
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
fn an_idle_computer_worker_goes_home_and_joins_its_city() {
    let mut game = game();
    // The remote-plan/reservation/human-shelter scenario is covered above.
    // Build just its job-free end state for this distinct AI fallback check.
    for tile in &mut game.tiles {
        tile.road = true;
        tile.irrigation = true;
        tile.mine = true;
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
    assert!(game.unit_by_id(id).is_none());
    assert_eq!(game.cities[0].size, 2);
}

#[test]
fn workers_ignore_embarked_attackers_until_they_land() {
    let mut game = game();
    game.sign_pact(1, HUMAN, Pact::War);
    let from = (10, 20);
    let at = offset_native_by_map(from.0, from.1, 1, 0);
    let id = game.spawn_unit(1, UnitKind::Worker, from.0, from.1);
    let worker = game.unit_by_id(id).unwrap().clone();
    let carrier = game.spawn_unit(HUMAN, UnitKind::Helicopter, at.0, at.1);
    game.spawn_unit(HUMAN, UnitKind::Warrior, at.0, at.1);
    game.units.last_mut().unwrap().transport = Some(carrier);
    assert!(!game.worker_in_danger(1, from));
    game.units.last_mut().unwrap().transport = None;
    assert!(game.worker_in_danger(1, from));
    assert!(game.worker_routes(&worker).path(at).is_none());
}

#[test]
fn worker_routes_with_planning_membership_match_global_occupancy() {
    let mut game = game();
    let from = (10, 20);
    let at = offset_native_by_map(from.0, from.1, 1, 0);
    let id = game.spawn_unit(1, UnitKind::Worker, from.0, from.1);
    let worker = game.unit_by_id(id).unwrap().clone();
    let carrier = game.spawn_unit(HUMAN, UnitKind::Helicopter, at.0, at.1);
    game.spawn_unit(HUMAN, UnitKind::Warrior, at.0, at.1);
    for transport in [Some(carrier), None] {
        game.units.last_mut().unwrap().transport = transport;
        let expected = game.worker_routes(&worker);
        game.begin_list_order_planning();
        let indexed = game.worker_routes(&worker);
        game.end_list_order_planning();
        assert_eq!(indexed.costs, expected.costs);
        assert_eq!(indexed.previous, expected.previous);
        assert!(indexed.path(at).is_none());
    }
}
