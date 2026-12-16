use super::super::UnitKind;
use super::*;
use crate::sim::{Base, Government, HUMAN, Pact, Terrain};

fn city_fixture(size: i32) -> (Simulation, CityId) {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.ai.memory.ground_targets.clear();
    game.ai.memory.settlement_targets.clear();
    game.ai.memory.guard_targets.clear();
    game.ai.memory.unit_guards.clear();
    game.ai.hunter_targets.clear();
    game.ai.memory.ferries = Default::default();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.resource = None;
        tile.hut = false;
        tile.road = false;
        tile.railroad = false;
        tile.river = false;
        tile.known_by.set(1, true);
    }
    game.players[1].government = Government::DESPOTISM;
    game.create_city(1, 10, 24);
    game.cities[0].size = size;
    let city_id = game.cities[0].id;
    (game, city_id)
}

fn set_moves(game: &mut Simulation, id: UnitId) {
    game.units
        .iter_mut()
        .find(|unit| unit.id == id)
        .unwrap()
        .moves_left = 10;
}

fn add_danger(game: &mut Simulation, x: i32, y: i32) {
    game.sign_pact(1, HUMAN, Pact::War);
    let (enemy_x, enemy_y) = game.map_wrap.eight_way_offset(x, y, 2, 0).unwrap();
    let enemy = game.spawn_unit(HUMAN, UnitKind::Warrior, enemy_x, enemy_y);
    set_moves(game, enemy);
}

#[test]
fn city_defender_prepass_selects_a_garrison_against_nearby_danger() {
    let (mut game, _) = city_fixture(1);
    let (x, y) = (10, 24);
    let defender = game.spawn_unit(1, UnitKind::Warrior, x, y);
    set_moves(&mut game, defender);
    let second = game.spawn_unit(1, UnitKind::Warrior, x, y);
    add_danger(&mut game, x, y);
    let marine = game.spawn_unit(HUMAN, UnitKind::Marine, 14, 24);
    set_moves(&mut game, marine);

    let selected = game.assign_ai_city_defenders(1);

    assert!(game.advisor_guard_city_assessment(&game.cities[0]).danger > 0);
    assert!(selected.contains(&defender));
    assert!(selected.contains(&second));
}

#[test]
fn city_defender_prepass_selects_a_unit_for_martial_law() {
    let (mut game, _) = city_fixture(3);
    let (x, y) = (10, 24);
    game.cities[0].specialists[2] = 2;
    let defender = game.spawn_unit(1, UnitKind::Warrior, x, y);
    let second = game.spawn_unit(1, UnitKind::Warrior, x, y);

    let selected = game.assign_ai_city_defenders(1);

    assert!(
        game.city_rule_effect(
            &game.cities[0],
            EffectKind::MartialLawMax,
            None,
            None,
            None,
            false,
            game.players[1].government,
            None,
        ) > 0
    );
    assert!(selected.contains(&defender));
    assert!(selected.contains(&second));
}

#[test]
fn city_defender_emergency_can_take_over_an_existing_guard_role() {
    let (mut game, _) = city_fixture(1);
    let (x, y) = (10, 24);
    game.create_city(1, 18, 24);
    let other_city = game.cities[1].id;
    let defender = game.spawn_unit(1, UnitKind::Warrior, x, y);
    game.ai
        .memory
        .guard_targets
        .insert(defender, crate::sim::guards::GuardTarget::City(other_city));
    add_danger(&mut game, x, y);

    let selected = game.assign_ai_city_defenders(1);

    assert!(selected.contains(&defender));
    assert!(!game.ai.memory.guard_targets.contains_key(&defender));
}

#[test]
fn reserved_city_defenders_are_not_sent_on_counterattacks() {
    let (mut game, _) = city_fixture(1);
    let (x, y) = (10, 24);
    let first = game.spawn_unit(1, UnitKind::Warrior, x, y);
    let second = game.spawn_unit(1, UnitKind::Warrior, x, y);
    for id in [first, second] {
        set_moves(&mut game, id);
    }
    add_danger(&mut game, x, y);

    let reserved = game.assign_ai_city_defenders(1);
    assert!(!reserved.is_empty());
    let counterattacks = game.counterattack_from_ai_cities(1, &reserved);

    assert!(reserved.is_disjoint(&counterattacks));
    assert!(reserved.iter().all(|id| {
        game.unit_by_id(*id)
            .is_some_and(|unit| (unit.x, unit.y) == (x, y))
    }));
}

#[test]
fn assigned_city_defender_holds_city_instead_of_an_occupying_attack() {
    // daiunit.c raises the adjacent rampage threshold toward the movement
    // threshold by occupychance. The campaign's occupychance is 100, so a
    // won adjacent attack would walk the defender out of its city: even a
    // one-hit-point Cannon next door is not worth leaving the post for.
    assert_eq!(crate::sim::combat_rules::selected().occupychance, 100);
    let (mut game, _) = city_fixture(1);
    let (x, y) = (10, 24);
    let (enemy_x, enemy_y) = crate::world::topology::offset_native_by_map(x, y, 1, 0);
    game.sign_pact(1, HUMAN, Pact::War);
    let defender = game.spawn_unit(1, UnitKind::Marine, x, y);
    let cannon = game.spawn_unit(HUMAN, UnitKind::Cannon, enemy_x, enemy_y);
    game.units
        .iter_mut()
        .find(|unit| unit.id == cannon)
        .unwrap()
        .hp = 1;

    game.run_ai_player(1);

    assert!(game.unit_by_id(cannon).is_some());
    assert!(
        game.unit_by_id(defender)
            .is_some_and(|unit| (unit.x, unit.y) == (x, y))
    );
}

#[test]
fn hunter_role_runs_before_assigned_city_defense() {
    let (mut game, _) = city_fixture(1);
    let start = (10, 24);
    game.sign_pact(1, HUMAN, Pact::War);
    let hunter = game.spawn_unit(1, UnitKind::Horseman, start.0, start.1);
    let target = crate::world::topology::offset_native_by_map(start.0, start.1, 2, 0);
    for _ in 0..5 {
        game.spawn_unit(HUMAN, UnitKind::Warrior, target.0, target.1);
    }

    game.run_ai_player(1);

    assert!(
        game.ai.hunter_targets.contains_key(&hunter)
            || game
                .unit_by_id(hunter)
                .is_some_and(|unit| (unit.x, unit.y) != start)
    );
}

#[test]
fn city_defender_and_spare_counterattack_fixtures_use_expected_thresholds() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (held, spare_attacked, _) = game.ai_counterattack_test();
    assert!(held && spare_attacked);
}

#[test]
fn future_defender_forecast_scores_a_buildable_trained_counter_unit() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_defender_forecast_test();
}

#[test]
fn city_defender_wall_scaling_uses_selected_ruleset_defend_effects() {
    let (mut game, _) = city_fixture(1);
    let (x, y) = (10, 24);
    game.tile_mut(x, y).base = Some(Base::Fortress);
    game.spawn_unit(1, UnitKind::Warrior, x, y);

    assert!(game.advisor_city_has_defense_effect(&game.cities[0]));
    let assessment = game.advisor_guard_city_assessment(&game.cities[0]);
    // Native applies a 0.8 multiplier here because no threat sets wallvalue
    // to 5; the no-wall score remains the unmodified quadratic assessment.
    assert!(assessment.defense < assessment.defense_igwall);
}

/// Owner decision (AGENTS.md "AI Armies"): an Army stays free for offense
/// unless a real threat finds no ordinary defender.
#[test]
fn armies_garrison_only_when_a_threat_finds_no_other_defender() {
    let (x, y) = (10, 24);
    let loaded_army = |game: &mut Simulation| {
        let army = game.spawn_unit(1, UnitKind::Army, x, y);
        let member = game.spawn_unit(1, UnitKind::Spearman, x, y);
        assert!(game.board_specific_ship(member, army));
        army
    };
    let (mut game, _) = city_fixture(1);
    let army = loaded_army(&mut game);
    let warrior = game.spawn_unit(1, UnitKind::Warrior, x, y);
    let selected = game.assign_ai_city_defenders(1);
    assert!(selected.contains(&warrior));
    assert!(!selected.contains(&army));

    let (mut game, _) = city_fixture(1);
    let army = loaded_army(&mut game);
    assert!(
        !game.assign_ai_city_defenders(1).contains(&army),
        "no threat"
    );
    add_danger(&mut game, x, y);
    assert!(game.advisor_guard_city_assessment(&game.cities[0]).danger > 0);
    assert!(
        game.assign_ai_city_defenders(1).contains(&army),
        "the only defender"
    );
}

/// The worked example of `0x454600`: a town of five wants two defenders.
#[test]
fn a_town_holds_the_defenders_it_wants_and_lets_the_weakest_go() {
    let (mut game, _) = city_fixture(5);
    game.players[1].known = vec![Tech::BRONZE_WORKING];
    let first = game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    assert_eq!(game.held_garrisons(1), [first].into());
    let second = game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    assert_eq!(game.held_garrisons(1), [first, second].into());
    // A third is over the number. Units answer in turn, so one goes.
    game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    assert_eq!(game.held_garrisons(1).len(), 2);
    // A Pikeman outranks the Spearmen once the town can train Pikemen.
    let pikeman = game.spawn_unit(1, UnitKind::Pikeman, 10, 24);
    game.players[1]
        .known
        .extend([Tech::IRON_WORKING, Tech::FEUDALISM]);
    let town = game.tile_mut(10, 24);
    (town.terrain, town.resource) = (Terrain::Hills, Some(Resource::Iron));
    let best = game.best_city_defender(&game.cities[0]);
    assert_eq!(best, Some(UnitKind::Pikeman));
    let held = game.held_garrisons(1);
    assert!(held.contains(&pikeman));
    assert_eq!(held.len(), 2);
}

#[test]
fn a_held_defender_stays_home_while_an_enemy_is_near() {
    let (mut game, city) = city_fixture(5);
    for _ in 0..2 {
        let guard = game.spawn_unit(1, UnitKind::Spearman, 10, 24);
        set_moves(&mut game, guard);
    }
    add_danger(&mut game, 10, 24);
    game.run_ai_player(1);
    let city = game.city_by_id(city).unwrap();
    assert_eq!(game.city_defenders(city).count(), 2);
}

#[test]
fn a_second_defender_escorts_a_settler_unless_the_land_is_invaded() {
    let (mut game, _) = city_fixture(5);
    for _ in 0..2 {
        game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    }
    game.spawn_unit(1, UnitKind::Settler, 10, 24);
    let held = game.held_garrisons(1);
    let escort = *game.ai.memory.guard_targets.keys().next().unwrap();
    assert!(held.len() == 1 && !held.contains(&escort));
    // Alone in the city, it stays there.
    let other = *held.iter().next().unwrap();
    game.remove_units_with_cargo(vec![other]);
    assert!(game.follow_settler(escort));
    assert!(!game.escorts_a_unit(escort));
    assert!(game.held_garrisons(1).contains(&escort));
    game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    game.sign_pact(1, HUMAN, Pact::War);
    game.tile_mut(11, 25).owner = Some(1);
    game.spawn_unit(HUMAN, UnitKind::Warrior, 11, 25);
    assert_eq!(game.held_garrisons(1).len(), 2);
}
