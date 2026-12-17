//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::HUMAN;
use crate::sim::UnitId;
use crate::sim::{Command, Pact, offset_native_by_map};

fn world() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
    }
    game
}

#[test]
fn human_warriors_and_ships_explore_but_fuelled_and_losing_hp_types_cannot_activate_it() {
    world().ai_exploration_legality_test();
}

#[test]
fn manual_goto_replaces_exploration_even_when_movement_is_spent() {
    let mut game = world();
    let home = (10, 20);
    game.create_city(HUMAN, home.0, home.1);
    game.create_city(1, 25, 35);
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, home.0, home.1);
    game.refresh_visibility();
    assert!(game.apply(Command::Automate(id)));
    game.run_automated_unit(id);
    let scout = game.unit_by_id(id).unwrap();
    let (scout_x, scout_y) = (scout.x, scout.y);
    assert_ne!((scout_x, scout_y), home);
    assert_eq!(scout.moves_left, 0);

    assert!(!game.apply(Command::GoTo(id, home.0, -1)));
    assert!(game.unit_by_id(id).unwrap().automated);
    assert!(game.apply(Command::GoTo(id, home.0, home.1)));
    assert!(!game.unit_by_id(id).unwrap().automated);
    assert_eq!(game.goto_orders.get(id), Some(home));

    // Its movement is spent, so it waits out this turn and goes home as the
    // next one ends.
    let away = (scout_x, scout_y);
    let start_turn = game.turn();
    for (turn, place) in [(1, away), (2, home), (3, home)] {
        assert!(game.apply(Command::EndTurn));
        assert_eq!(game.turn(), start_turn + turn);
        let scout = game.unit_by_id(id).unwrap();
        assert_eq!((scout.x, scout.y), place);
        assert!(!scout.automated);
        assert_eq!(game.goto_orders.has(id), place == away);
    }
}

#[test]
fn group_goto_ends_automation_only_for_units_given_the_order() {
    let mut game = world();
    let first = game.spawn_unit(HUMAN, UnitKind::Horseman, 10, 20);
    let second = game.spawn_unit(HUMAN, UnitKind::Horseman, 10, 20);
    let other = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
    game.refresh_visibility();
    for id in [first, second, other] {
        game.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .unwrap()
            .automated = true;
    }
    let (x, y) = game.map_wrap.eight_way_neighbor(10, 20, 2).unwrap();
    assert!(game.apply(Command::GoToGroup(vec![first, second], x, y)));
    for id in [first, second] {
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!((unit.x, unit.y), (x, y));
        assert!(unit.moves_left > 0);
        assert!(!unit.automated);
    }
    assert!(game.unit_by_id(other).unwrap().automated);
}

#[test]
fn automate_command_acts_immediately_when_unit_has_moves_left() {
    let mut game = world();
    let home = (10, 20);
    game.create_city(HUMAN, home.0, home.1);
    let explorer = game.spawn_unit(HUMAN, UnitKind::Warrior, home.0, home.1);
    let worker = game.spawn_unit(HUMAN, UnitKind::Worker, home.0, home.1);
    game.refresh_visibility();

    assert!(game.apply(Command::Automate(explorer)));
    let explorer_unit = game.unit_by_id(explorer).unwrap();
    assert!(explorer_unit.automated);
    assert_ne!((explorer_unit.x, explorer_unit.y), home);
    assert_eq!(explorer_unit.moves_left, 0);

    assert!(game.apply(Command::Automate(worker)));
    let worker_unit = game.unit_by_id(worker).unwrap();
    assert!(worker_unit.automated);
    assert!(
        (worker_unit.x, worker_unit.y) != home || worker_unit.work_left > 0,
        "automated worker should move or begin work immediately"
    );
}

#[test]
fn idle_ai_military_uses_frontier_exploration() {
    world().ai_idle_exploration_test();
}

#[test]
fn nonworker_autoexploration_does_not_start_unsolicited_cleanup() {
    let mut game = world();
    game.flatten_terrain(Terrain::Sea);
    let ship = game.spawn_unit(HUMAN, UnitKind::Caravel, 10, 20);
    game.tile_mut(10, 20).pollution = true;
    game.refresh_visibility();
    assert!(game.apply(Command::Automate(ship)));
    game.run_automated_unit(ship);
    let unit = game.unit_by_id(ship).unwrap();
    assert!(unit.work_kind.is_none());
    assert_ne!((unit.x, unit.y), (10, 20));
    assert!(game.tile(10, 20).pollution);
}

#[test]
fn explorer_stack_risk_uses_current_damaged_unit_speed() {
    let mut game = world();
    let id = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 20);
    let mut actor = game
        .units
        .iter()
        .find(|unit| unit.id == id)
        .unwrap()
        .clone();
    let target = offset_native_by_map(10, 20, 1, 0);
    let healthy = game.explorer_stack_risk(&actor, target.0, target.1);
    let healthy_rate = game.unit_move_rate(&actor);
    actor.hp = actor.kind.stats().hp / 2;
    let damaged_rate = game.unit_move_rate(&actor);
    assert!(damaged_rate > 0 && damaged_rate <= healthy_rate);
    let damaged = game.explorer_stack_risk(&actor, target.0, target.1);
    // Risk scales with the imported current move rate; damage need not
    // halve every unit's speed.
    assert_eq!(
        damaged * i64::from(damaged_rate),
        healthy * i64::from(healthy_rate)
    );
}

#[test]
fn native_start_ignore_can_leave_a_forbidden_start_without_entering_forbidden_destinations() {
    let mut game = world();
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.diplomacy_test_tick(16);
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    game.tile_mut(10, 20).owner = Some(1);
    let next = offset_native_by_map(10, 20, 1, 0);
    game.tile_mut(10, 20).known_by.set(HUMAN, true);
    game.tile_mut(next.0, next.1).known_by.set(HUMAN, true);
    let unit = game.unit_by_id(id).unwrap();
    assert!(!game.explorer_may_visit(unit, 10, 20));
    let unit = unit.clone();
    assert_eq!(game.explorer_target(&unit), Some(next));
    assert_eq!(game.run_auto_explorer(id), ExploreResult::Okay);
    let unit = game.unit_by_id(id).unwrap();
    assert_eq!((unit.x, unit.y), next);
}

#[test]
fn explorer_rechecks_entry_when_a_foreign_unit_occupies_the_goal() {
    let mut game = world();
    let start = (10, 20);
    let goal = offset_native_by_map(start.0, start.1, 1, 0);
    let explorer = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Explorer, start.0, start.1);
    for (x, y) in [start, goal] {
        game.tile_mut(x, y).known_by.set(HUMAN, true);
    }
    game.tile_mut(goal.0, goal.1).hut = true;
    assert_eq!(game.explorer_target(&explorer), Some(goal));
    game.spawn_unit(1, UnitKind::Warrior, goal.0, goal.1);
    assert_eq!(game.explorer_target(&explorer), None);
    let routes = game.explorer_routes(&explorer, Some(goal), i32::MAX);
    assert!(routes.previous[game.map_wrap.index(goal.0, goal.1)].is_none());
}

#[test]
fn explorer_and_ferries_cross_peace_borders_but_warriors_and_carriers_do_not() {
    let mut game = world();
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.diplomacy_test_tick(16);
    game.tile_mut(10, 20).owner = Some(1);
    for kind in [
        UnitKind::Explorer,
        UnitKind::Caravel,
        UnitKind::Warrior,
        UnitKind::Carrier,
    ] {
        let id = game.spawn_unit(HUMAN, kind, 8, 18);
        let actor = game.unit_by_id(id).unwrap();
        assert_eq!(game.explorer_may_visit(actor, 10, 20), kind.is_civilian());
    }
}

#[test]
fn unsigned_short_extra_cost_is_preserved() {
    let mut game = world();
    let id = game.spawn_unit(HUMAN, UnitKind::Explorer, 10, 20);
    let actor = game
        .units
        .iter()
        .find(|unit| unit.id == id)
        .unwrap()
        .clone();
    let tile = offset_native_by_map(10, 20, 1, 0);
    let baseline = game.explorer_stack_risk(&actor, tile.0, tile.1);
    let adjacent = offset_native_by_map(tile.0, tile.1, 1, 0);
    game.spawn_unit(1, UnitKind::Cavalry, adjacent.0, adjacent.1);
    game.sign_pact(HUMAN, 1, Pact::War);
    let controlled = game.explorer_stack_risk(&actor, tile.0, tile.1);
    assert_eq!(controlled - baseline, PF_TURN_FACTOR * 20);
    assert_eq!(controlled as u16, baseline as u16);
}

#[test]
fn first_search_never_targets_unknown_even_for_omniscient_ai() {
    let mut game = world();
    let id = game.spawn_unit(1, UnitKind::Explorer, 10, 20);
    let unit = game.unit_by_id(id).unwrap().clone();
    for tile in &mut game.tiles {
        tile.known_by.set(1, false);
    }
    game.tile_mut(10, 20).known_by.set(1, true);
    assert!(game.explorer_target(&unit).is_none());
    let next = offset_native_by_map(10, 20, 1, 0);
    game.tile_mut(next.0, next.1).known_by.set(1, true);
    assert_eq!(game.explorer_target(&unit), Some(next));
}

#[test]
fn exploration_never_attacks_or_enters_nonallied_cities_or_peace_borders() {
    let mut game = world();
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
    let next = offset_native_by_map(10, 20, 1, 0);
    let enemy = game.spawn_unit(1, UnitKind::Warrior, next.0, next.1);
    let unit = game.unit_by_id(id).unwrap().clone();
    assert!(!game.explorer_may_visit(&unit, next.0, next.1));
    game.units.retain(|u| u.id != enemy);
    game.create_city(1, next.0, next.1);
    assert!(!game.explorer_may_visit(&unit, next.0, next.1));
    game.cities.clear();
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.diplomacy_test_tick(16);
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    game.tile_mut(next.0, next.1).owner = Some(1);
    assert!(!game.explorer_may_visit(&unit, next.0, next.1));
}

#[test]
fn second_search_avoids_an_expensive_vulnerable_stack() {
    let mut game = world();
    let id = game.spawn_unit(HUMAN, UnitKind::Explorer, 10, 20);
    let unit = game.unit_by_id(id).unwrap().clone();
    for tile in &mut game.tiles {
        tile.known_by.set(HUMAN, true);
    }
    let stacked = offset_native_by_map(10, 20, 1, 0);
    let goal = offset_native_by_map(10, 20, 2, 0);
    game.spawn_unit(HUMAN, UnitKind::Battleship, stacked.0, stacked.1);
    let routes = game.explorer_routes(&unit, Some(goal), i32::MAX);
    let mut cursor = Simulation::idx(goal.0, goal.1);
    while cursor != Simulation::idx(10, 20) {
        assert_ne!(cursor, Simulation::idx(stacked.0, stacked.1));
        cursor = routes.previous[cursor].unwrap().0;
    }
    assert!(
        game.explorer_stack_risk(&unit, stacked.0, stacked.1)
            > game.explorer_stack_risk(&unit, goal.0, goal.1)
    );
}

#[test]
fn paused_exploration_clears_human_automation_without_a_dangerous_last_step() {
    let mut game = world();
    let id = game.spawn_unit(HUMAN, UnitKind::Explorer, 10, 20);
    let next = offset_native_by_map(10, 20, 1, 0);
    let enemy = offset_native_by_map(10, 20, 2, 0);
    game.spawn_unit(1, UnitKind::Warrior, enemy.0, enemy.1);
    game.tile_mut(10, 20).known_by.set(HUMAN, true);
    game.tile_mut(next.0, next.1).known_by.set(HUMAN, true);
    game.set_viewer_visible_at(enemy.0, enemy.1, true);
    let actor = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
    actor.moves_left = 2;
    actor.automated = true;
    game.run_automated_unit(id);
    let actor = game.unit_by_id(id).unwrap();
    assert_eq!((actor.x, actor.y), (10, 20));
    assert_eq!(actor.moves_left, 2);
    assert!(!actor.automated);
    assert!(game.ai.memory.exhausted_land.is_empty());
}

#[test]
fn end_of_turn_danger_uses_native_combined_attack_and_terrain_defense() {
    let mut game = world();
    let id = game.spawn_unit(HUMAN, UnitKind::Explorer, 10, 20);
    let next = offset_native_by_map(10, 20, 1, 0);
    let enemy_tile = offset_native_by_map(10, 20, 2, 0);
    game.spawn_unit(1, UnitKind::Cavalry, enemy_tile.0, enemy_tile.1);
    game.sign_pact(HUMAN, 1, Pact::War);
    game.refresh_visibility();
    game.set_viewer_visible_at(enemy_tile.0, enemy_tile.1, true);
    let unit = game.unit_by_id(id).unwrap();
    assert!(!game.explorer_danger_at(unit, 10, 20));
    assert!(game.explorer_danger_at(unit, next.0, next.1));
    // A city is a shelter regardless of the adjacent enemy's strength.
    game.create_city(HUMAN, next.0, next.1);
    let unit = game.unit_by_id(id).unwrap();
    assert!(!game.explorer_danger_at(unit, next.0, next.1));
}

#[test]
fn exploration_fixture_uses_real_automation_and_movement() {
    let mut game = world();
    game.ai_exploration_test();
}

#[test]
fn reaching_a_frontier_recurses_and_reveals_more_without_random_wandering() {
    let mut game = world();
    let id = game.spawn_unit(HUMAN, UnitKind::Explorer, 10, 20);
    game.refresh_visibility();
    let before = game
        .tiles
        .iter()
        .filter(|tile| tile.known_by[HUMAN])
        .count();
    let result = game.run_auto_explorer(id);
    assert_eq!(result, ExploreResult::Okay);
    assert!(game.ai.memory.exhausted_land.is_empty());
    let actor = game.unit_by_id(id).unwrap();
    assert_ne!((actor.x, actor.y), (10, 20));
    assert_eq!(actor.moves_left, 0);
    assert!(
        game.tiles
            .iter()
            .filter(|tile| tile.known_by[HUMAN])
            .count()
            > before
    );
}

#[test]
fn automated_crusader_explores_and_never_takes_terrain_work() {
    let mut game = world();
    let home = (10, 20);
    game.create_city(HUMAN, home.0, home.1);
    game.create_city(1, 25, 35);
    let id = game.spawn_unit(HUMAN, UnitKind::Crusader, home.0, home.1);
    game.refresh_visibility();

    let view = game.unit_action_view(id).unwrap();
    assert!(view.automate_explores);
    assert!(view.automate);

    assert!(game.apply(Command::Automate(id)));
    let crusader = game.unit_by_id(id).unwrap();
    assert_ne!((crusader.x, crusader.y), home, "automation explores");
    assert_eq!(crusader.work_left, 0);
    assert!(crusader.automated);
}

#[test]
fn local_score_needs_a_frontier_or_hut_before_bonuses() {
    let mut game = world();
    for tile in &mut game.tiles {
        tile.known_by.set(HUMAN, true);
    }
    let scout = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Warrior, 10, 20);
    let index = game.map_wrap.index(10, 20);
    let (_, near) = game.tiles_round((10, 20), 9).nth(1).unwrap();
    game.tiles[index].terrain = Terrain::Hills;
    game.tiles[near].terrain = Terrain::Coast;
    assert_eq!(game.frontier_score(&scout, 1, index), 0);
    game.tiles[index].hut = true;
    let (_, hut) = game.tiles_round((10, 20), 9).nth(2).unwrap();
    game.tiles[hut].hut = true;
    game.tiles[near].known_by.set(HUMAN, false);
    // Current hut, nearby hut, one unknown, hill, coast, ring and draw.
    for (order, base) in [(8, 310), (9, 302), (24, 302), (25, 294)] {
        assert!((base..=base + 3).contains(&game.frontier_score(&scout, order, index)));
    }
}

#[test]
fn exploration_prefers_a_hut_but_avoids_occupied_and_foreign_destinations() {
    let mut game = world();
    let scout = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Warrior, 10, 20);
    let (_, index) = game.tiles_round((10, 20), 9).nth(1).unwrap();
    let (x, y) = game.map_wrap.position(index);
    game.tiles[index].hut = true;
    for (_, i) in game.tiles_round((10, 20), 9) {
        game.tiles[i].known_by.set(HUMAN, true);
    }
    assert_eq!(game.explorer_target(&scout), Some((x, y)));
    game.tiles[index].owner = Some(1);
    assert_ne!(game.explorer_target(&scout), Some((x, y)));
    game.tiles[index].owner = None;
    game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
    assert_ne!(game.explorer_target(&scout), Some((x, y)));
}

#[test]
fn distant_flat_frontier_uses_cheapest_route_then_map_order() {
    let mut game = world();
    for tile in &mut game.tiles {
        tile.known_by.set(HUMAN, true);
    }
    let scout = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Warrior, 10, 20);
    assert_eq!(game.explorer_target(&scout), None);
    let far = offset_native_by_map(10, 20, 5, 0);
    game.tile_mut(far.0, far.1).known_by.set(HUMAN, false);
    let routes = game.explorer_routes(&scout, None, 9999);
    let (_, index) = game
        .tiles_round(far, 9)
        .skip(1)
        .map(|(_, i)| (routes.costs[i].0, i))
        .min()
        .unwrap();
    assert_eq!(
        game.explorer_target(&scout),
        Some(game.map_wrap.position(index))
    );
}

#[test]
fn attacking_explorer_prefers_an_unguarded_city_to_a_nearer_colony() {
    let mut game = world();
    let start = (10, 20);
    let city = offset_native_by_map(10, 20, 4, 0);
    let colony = offset_native_by_map(10, 20, -2, 0);
    game.create_city(HUMAN, city.0, city.1);
    game.colonies.push(crate::sim::urban::colonies::Colony {
        x: colony.0,
        y: colony.1,
        owner: HUMAN,
    });
    game.sign_pact(1, HUMAN, Pact::War);
    let id = game.spawn_unit(1, UnitKind::Warrior, start.0, start.1);
    let unit = game.unit_by_id(id).unwrap().clone();
    let target = |game: &mut Simulation| {
        game.explorer_priority(&unit).map(|priority| {
            let targets::Priority::Attack(path) = priority else {
                panic!("expected attack")
            };
            path.into_iter().fold(start, |(x, y), (dx, dy)| {
                game.map_wrap.eight_way_offset(x, y, dx, dy).unwrap()
            })
        })
    };
    assert_eq!(target(&mut game), Some(city));
    game.spawn_unit(HUMAN, UnitKind::Spearman, city.0, city.1);
    assert_eq!(target(&mut game), Some(colony));
}

#[test]
fn exploring_defender_stays_in_a_thin_city_before_accepting_a_settler() {
    let mut game = world();
    game.create_city(1, 10, 20);
    let id = game.spawn_unit(1, UnitKind::Spearman, 10, 20);
    let guard = game.unit_by_id(id).unwrap().clone();
    let settler = game.spawn_unit(1, UnitKind::Settler, 10, 20);
    assert!(matches!(
        game.explorer_priority(&guard),
        Some(targets::Priority::Guard)
    ));
    assert!(!game.has_assigned_escort(settler));
    game.spawn_unit(1, UnitKind::Spearman, 10, 20);
    assert!(matches!(
        game.explorer_priority(&guard),
        Some(targets::Priority::Escort)
    ));
    assert!(game.has_assigned_escort(settler));
}
