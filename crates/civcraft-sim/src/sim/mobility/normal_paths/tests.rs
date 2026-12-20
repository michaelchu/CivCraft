//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::{Base, HUMAN, MOVE_FRAGMENTS, Terrain, UnitKind, offset_native_by_map};

#[test]
fn goto_fixture_exercises_direct_sailing_and_final_attack() {
    Simulation::empty_grassland_world().ai_source_goto_test();
}

fn unit(sim: &mut Simulation, owner: usize, kind: UnitKind) -> Unit {
    let id = sim.spawn_unit(owner, kind, 10, 20);
    sim.unit_by_id(id).unwrap().clone()
}

#[test]
fn source_goto_profiles_distinguish_ferry_worker_and_action_endpoints() {
    let mut sim = Simulation::empty_grassland_world();
    let carrier = unit(&mut sim, 1, UnitKind::Carrier);
    let normal = sim.source_goto_profile(&carrier, GotoTask::Escort);
    assert!(normal.0 == Style::Overlap && normal.1 == TilePolicy::NoFights && normal.2);
    assert!(carrier.kind.stats().attack > 0);
    let worker = unit(&mut sim, 1, UnitKind::Worker);
    assert!(sim.source_goto_profile(&worker, GotoTask::Attack).1 == TilePolicy::NoFights);
    let explorer = unit(&mut sim, 1, UnitKind::Explorer);
    let target = offset_native_by_map(10, 20, 1, 0);
    sim.spawn_unit(HUMAN, UnitKind::Warrior, target.0, target.1);
    assert!(
        sim.ai_goto_path(&explorer, target, GotoTask::None)
            .is_some()
    );
    assert!(
        NormalPaths::new(
            &sim,
            &explorer,
            Style::Default,
            TilePolicy::NoFights,
            true,
            false
        )
        .movement_cost(&sim, target.0, target.1)
        .is_none()
    );
}

#[test]
fn unrelated_ships_do_not_force_a_longer_route() {
    let mut sim = Simulation::empty_grassland_world();
    sim.flatten_terrain(Terrain::Sea);
    let actor = unit(&mut sim, 1, UnitKind::Caravel);
    let stack = sim.east_by((10, 20), 1);
    let target = sim.east_by((10, 20), 2);
    for _ in 0..6 {
        sim.spawn_unit(1, UnitKind::Battleship, stack.0, stack.1);
    }
    let plain = NormalPaths::new(
        &sim,
        &actor,
        Style::Overlap,
        TilePolicy::NoFights,
        true,
        false,
    )
    .movement_cost(&sim, target.0, target.1);
    assert_eq!(plain, Some(2 * MOVE_FRAGMENTS));
    let (path, cost) = sim.ai_goto_path(&actor, target, GotoTask::None).unwrap();
    assert_eq!(cost, 2 * MOVE_FRAGMENTS);
    let mut position = (10, 20);
    for step in path {
        position = sim
            .map_wrap
            .eight_way_offset(position.0, position.1, step.0, step.1)
            .unwrap();
    }
    assert_eq!(position, target);
    let mut barbarian = actor.clone();
    barbarian.owner = BARBARIANS;
    for unit in &mut sim.units {
        unit.owner = BARBARIANS;
    }
    assert_eq!(
        sim.ai_goto_path(&barbarian, target, GotoTask::None)
            .unwrap()
            .1,
        2 * MOVE_FRAGMENTS
    );
}

#[test]
fn overlap_stops_after_one_nonnative_tile_and_sanity_still_checks_known_map() {
    let mut sim = Simulation::empty_grassland_world();
    sim.flatten_terrain(Terrain::Sea);
    let actor = unit(&mut sim, 1, UnitKind::Caravel);
    let center = sim.east_by((10, 20), 2);
    for point in sim
        .map_wrap
        .eight_way_neighbors(center.0, center.1)
        .chain(std::iter::once(center))
    {
        sim.tile_mut(point.0, point.1).terrain = Terrain::Grassland;
    }
    let outer = sim.east_by((10, 20), 1);
    let mut map = NormalPaths::new(
        &sim,
        &actor,
        Style::Overlap,
        TilePolicy::NoFights,
        true,
        false,
    );
    assert_eq!(
        map.movement_cost(&sim, outer.0, outer.1),
        Some(sim.unit_move_rate(&actor))
    );
    assert_eq!(map.movement_cost(&sim, center.0, center.1), None);
    assert!(sim.ai_goto_path(&actor, outer, GotoTask::None).is_none());
}

#[test]
fn attack_route_spends_one_point_or_the_remaining_fraction() {
    let mut sim = Simulation::empty_grassland_world();
    sim.sign_pact(1, HUMAN, crate::sim::Pact::War);
    let mut actor = unit(&mut sim, 1, UnitKind::Cavalry);
    let target = offset_native_by_map(actor.x, actor.y, 1, 0);
    sim.spawn_unit(HUMAN, UnitKind::Warrior, target.0, target.1);
    for budget in [1, 3 * MOVE_FRAGMENTS] {
        actor.moves_left = budget;
        let mut map = NormalPaths::new(
            &sim,
            &actor,
            Style::Attack,
            TilePolicy::Default,
            true,
            false,
        );
        assert_eq!(
            map.movement_cost(&sim, target.0, target.1),
            Some(budget.min(MOVE_FRAGMENTS))
        );
    }
}

#[test]
fn embark_path_requires_a_ship_with_free_slots() {
    let mut sim = Simulation::empty_grassland_world();
    let actor = unit(&mut sim, 1, UnitKind::Marine);
    let sea = offset_native_by_map(10, 20, 1, 0);
    sim.tile_mut(sea.0, sea.1).terrain = Terrain::Sea;
    let carrier = sim.spawn_unit(1, UnitKind::Transport, sea.0, sea.1);
    let cargo = sim.spawn_unit(1, UnitKind::Marine, sea.0, sea.1);
    assert!(sim.board_specific_ship(cargo, carrier));
    for _ in 1..UnitKind::Transport.transport_capacity() {
        let passenger = sim.spawn_unit(1, UnitKind::Marine, sea.0, sea.1);
        assert!(sim.board_specific_ship(passenger, carrier));
    }
    assert!(!sim.has_room_for(sim.unit_by_id(carrier).unwrap(), &actor));
    assert!(sim.can_embark_in_field(UnitKind::Marine, UnitKind::Transport));
    assert!(sim.can_leave_transport(sim.unit_by_id(cargo).unwrap()));

    let mut map = NormalPaths::new(
        &sim,
        &actor,
        Style::Default,
        TilePolicy::Default,
        true,
        false,
    );
    assert_eq!(map.entry(&sim, sea.0, sea.1), Entry::Blocked);
    assert_eq!(map.movement_cost(&sim, sea.0, sea.1), None);
    sim.spawn_unit(1, UnitKind::Galley, sea.0, sea.1);
    let mut reopened = NormalPaths::new(
        &sim,
        &actor,
        Style::Default,
        TilePolicy::Default,
        true,
        false,
    );
    assert_eq!(
        reopened.movement_cost(&sim, sea.0, sea.1),
        Some(MOVE_FRAGMENTS)
    );
}

#[test]
fn warrior_can_board_a_galley_in_the_field() {
    let mut sim = Simulation::empty_grassland_world();
    let actor = unit(&mut sim, 1, UnitKind::Warrior);
    let sea = offset_native_by_map(10, 20, 1, 0);
    sim.tile_mut(sea.0, sea.1).terrain = Terrain::Sea;
    sim.spawn_unit(1, UnitKind::Galley, sea.0, sea.1);

    assert!(sim.can_embark_in_field(UnitKind::Warrior, UnitKind::Galley));
    let mut map = NormalPaths::new(
        &sim,
        &actor,
        Style::Default,
        TilePolicy::Default,
        true,
        false,
    );
    assert_eq!(map.entry(&sim, sea.0, sea.1), Entry::Board);
    assert_eq!(map.movement_cost(&sim, sea.0, sea.1), Some(MOVE_FRAGMENTS));
}

#[test]
fn only_passenger_and_aircraft_carriers_plan_ferry_routes() {
    for kind in [
        UnitKind::Transport,
        UnitKind::Galley,
        UnitKind::Carrier,
        UnitKind::Helicopter,
    ] {
        assert!(Simulation::is_ai_ferry(kind), "{kind:?}");
    }
    for kind in [
        UnitKind::NuclearSubmarine,
        UnitKind::Army,
        UnitKind::Warrior,
    ] {
        assert!(!Simulation::is_ai_ferry(kind), "{kind:?}");
    }
}

#[test]
fn passenger_routes_stop_at_the_ship_instead_of_crossing_water_on_foot() {
    let mut sim = Simulation::empty_grassland_world();
    sim.flatten_terrain(Terrain::Sea);
    for x in [10, 12] {
        sim.tile_mut(x, 20).terrain = Terrain::Grassland;
    }
    let id = sim.spawn_unit(1, UnitKind::Warrior, 10, 20);
    sim.spawn_unit(1, UnitKind::Galley, 11, 20);
    let actor = sim.unit_by_id(id).unwrap();
    let mut map = NormalPaths::new(
        &sim,
        actor,
        Style::Default,
        TilePolicy::Default,
        true,
        false,
    );
    assert!(map.movement_cost(&sim, 11, 20).is_some());
    assert!(map.movement_cost(&sim, 12, 20).is_none());
}

#[test]
fn distant_goto_can_cross_an_enemy_zone_of_control() {
    let mut sim = Simulation::empty_grassland_world();
    for tile in &mut sim.tiles {
        tile.terrain = Terrain::Sea;
        tile.known_by.set(1, false);
    }
    for step in 0..=8 {
        let p = offset_native_by_map(10, 20, step, 0);
        sim.tile_mut(p.0, p.1).terrain = Terrain::Grassland;
        sim.tile_mut(p.0, p.1).known_by.set(1, true);
    }
    let enemy = offset_native_by_map(10, 20, 3, 1);
    sim.tile_mut(enemy.0, enemy.1).terrain = Terrain::Grassland;
    sim.spawn_unit(HUMAN, UnitKind::Cavalry, enemy.0, enemy.1);
    let actor = unit(&mut sim, 1, UnitKind::Cavalry);
    let goal = offset_native_by_map(10, 20, 8, 0);
    assert!(
        NormalPaths::new(
            &sim,
            &actor,
            Style::Attack,
            TilePolicy::Default,
            false,
            false
        )
        .movement_cost(&sim, goal.0, goal.1)
        .is_some()
    );
    // In Civ III, enemy ZOC is non-blocking (it triggers a ZOC potshot instead
    // of blocking movement), so ai_goto_path can route through the corridor.
    assert!(sim.ai_goto_path(&actor, goal, GotoTask::Attack).is_some());
}

#[test]
fn route_score_prioritizes_movement_then_territory_and_defense() {
    let mut sim = Simulation::flat_world(Terrain::Grassland);
    let actor = unit(&mut sim, 1, UnitKind::Warrior);
    let p = (11, 20);
    let ordinary = sim.route_defense_cost(&actor, p, None);
    assert_eq!(ordinary, 18);
    assert_eq!(sim.route_territory_cost(1, None), 2);
    assert_eq!(sim.route_territory_cost(1, Some(1)), 1);
    let paths = NormalPaths::goto_map(&sim, &actor, GotoTask::None);
    assert_eq!(paths.total(1, ordinary + 2), 65556);
    sim.tile_mut(p.0, p.1).base = Some(Base::Fortress);
    assert!(sim.route_defense_cost(&actor, p, None) < ordinary);
}

#[test]
fn ai_goto_executes_final_combat_and_restores_nonferry_goal_but_sets_ferry_goal() {
    let mut sim = Simulation::empty_grassland_world();
    sim.set_random_seed(1);
    sim.spawn_unit(1, UnitKind::Settler, 2, 2);
    let actor = unit(&mut sim, 1, UnitKind::Swordsman);
    let target = offset_native_by_map(10, 20, 1, 0);
    let defender = sim.spawn_unit(BARBARIANS, UnitKind::Warrior, target.0, target.1);
    sim.goto_orders.set(actor.id, (20, 40));
    let result = sim.ai_goto_unit(actor.id, target, GotoTask::Attack);
    assert!(result.alive && result.moved);
    assert!(sim.units.iter().all(|unit| unit.id != defender));
    assert_eq!(sim.goto_orders.get(actor.id), Some((20, 40)));
    sim.units.clear();
    sim.prune_unit_ai_state();
    sim.flatten_terrain(Terrain::Sea);
    let boat = unit(&mut sim, 1, UnitKind::Caravel);
    sim.goto_orders.set(boat.id, (20, 40));
    let result = sim.ai_goto_unit(boat.id, target, GotoTask::None);
    assert!(result.alive && result.moved && result.at_goal);
    assert_eq!(sim.goto_orders.get(boat.id), Some(target));
}

#[test]
fn ordinary_orders_use_the_actual_route_and_escorts_check_the_rendezvous() {
    let mut game = Simulation::empty_grassland_world();
    let soldier = unit(&mut game, 1, UnitKind::Warrior);
    let boat = unit(&mut game, 1, UnitKind::Caravel);
    assert!(!game.needs_destination_check(&soldier, GotoTask::Attack));
    assert!(game.needs_destination_check(&soldier, GotoTask::Escort));
    assert!(game.needs_destination_check(&boat, GotoTask::None));
    let at = game.east_by((soldier.x, soldier.y), 2);
    let planned = game.ai_goto_path(&soldier, at, GotoTask::Attack);
    assert!(planned.is_some());
    assert_eq!(
        planned,
        NormalPaths::goto_map(&game, &soldier, GotoTask::Attack).path(&game, at.0, at.1)
    );
}

#[test]
fn blocked_origin_and_zero_movement_prevent_departure() {
    let mut sim = Simulation::empty_grassland_world();
    sim.tile_mut(10, 20).terrain = Terrain::Ocean;
    let stranded = unit(&mut sim, 1, UnitKind::Warrior);
    let neighbor = sim.east_by((10, 20), 1);
    let mut map = NormalPaths::attack_map(&sim, &stranded);
    assert_eq!(map.movement_cost(&sim, 10, 20), Some(0));
    assert_eq!(map.movement_cost(&sim, neighbor.0, neighbor.1), None);

    // A unit with zero base movement rate and zero moves left cannot depart.
    sim.tile_mut(10, 20).terrain = Terrain::Grassland;
    let mut immobile = unit(&mut sim, 1, UnitKind::Warrior);
    immobile.moves_left = 0;
    let mut zero_rate = NormalPaths::attack_map(&sim, &immobile);
    zero_rate.rate = 0;
    zero_rate.seed_origin(&sim, &immobile, zero_rate.start);
    assert_eq!(zero_rate.movement_cost(&sim, neighbor.0, neighbor.1), None);
}

#[test]
fn peace_borders_terminal_attacks_and_wrapped_seam_routes() {
    let mut sim = Simulation::empty_grassland_world();
    sim.spawn_unit(HUMAN, UnitKind::Settler, 2, 2);
    sim.spawn_unit(1, UnitKind::Settler, 4, 2);
    sim.sign_pact(1, HUMAN, crate::sim::Pact::Peace);

    // Peace territory blocks combat units from entering, but not civilians.
    let border_tile = sim.east_by((10, 20), 1);
    sim.tile_mut(border_tile.0, border_tile.1).owner = Some(HUMAN);
    let soldier = unit(&mut sim, 1, UnitKind::Warrior);
    let worker = unit(&mut sim, 1, UnitKind::Worker);
    assert_eq!(
        NormalPaths::goto_map(&sim, &soldier, GotoTask::None).movement_cost(
            &sim,
            border_tile.0,
            border_tile.1
        ),
        None
    );
    assert!(
        NormalPaths::goto_map(&sim, &worker, GotoTask::None)
            .movement_cost(&sim, border_tile.0, border_tile.1)
            .is_some()
    );

    // Terminal attack reaches the enemy tile but does not pass through it.
    sim.tile_mut(border_tile.0, border_tile.1).owner = None;
    sim.sign_pact(1, HUMAN, crate::sim::Pact::War);
    for dy in [-1, 0, 1] {
        let wall = sim.map_wrap.offset(10, 20, 1, dy).unwrap();
        sim.spawn_unit(HUMAN, UnitKind::Warrior, wall.0, wall.1);
    }
    let behind = sim.east_by((10, 20), 2);
    let mut atk = NormalPaths::attack_map(&sim, &soldier);
    assert!(
        atk.movement_cost(&sim, border_tile.0, border_tile.1)
            .is_some()
    );
    // With a 3-tile enemy wall, direct passage through border_tile is blocked;
    // any route to `behind` must go around (cost > 2 moves).
    let behind_cost = atk.movement_cost(&sim, behind.0, behind.1).unwrap();
    assert!(behind_cost > 2 * MOVE_FRAGMENTS);

    // Wrapped seam: stepping west from x=0 reaches x=width-1 in one move.
    let width = sim.map_wrap.width();
    let edge_id = sim.spawn_unit(1, UnitKind::Warrior, 0, 20);
    let edge_unit = sim.unit_by_id(edge_id).unwrap().clone();
    let mut seam = NormalPaths::attack_map(&sim, &edge_unit);
    assert_eq!(
        seam.movement_cost(&sim, width - 1, 20),
        Some(MOVE_FRAGMENTS)
    );
}
