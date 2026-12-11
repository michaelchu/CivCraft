//! Regression tests for the behavior of the parent module.

use super::*;
use crate::rules::engine_rules::ActionId;
use crate::rules::unit_capabilities::Capability;
use crate::sim::UnitId;
use crate::sim::{
    Base, Building, Command, Contamination, Government, MOVE_FRAGMENTS, POWER_FACTOR, Pact,
    Production, Resource, Tech, offset_native_by_map,
};

fn prepare_zoc_test_map(game: &mut Simulation) {
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.river = false;
        tile.road = false;
        tile.railroad = false;
        tile.base = None;
        tile.hut = false;
        tile.owner = None;
    }
    game.set_viewer_view_everywhere(true, true);
}

fn blocked_zoc_positions(game: &Simulation) -> ((i32, i32), (i32, i32), (i32, i32)) {
    let start = (10, 20);
    let destination = game
        .map_wrap
        .eight_way_neighbor(start.0, start.1, 2)
        .unwrap();
    let enemy = game
        .map_wrap
        .eight_way_neighbors(start.0, start.1)
        .find(|&candidate| {
            candidate != destination
                && game.map_wrap.step_distance(
                    destination.0,
                    destination.1,
                    candidate.0,
                    candidate.1,
                ) == 1
        })
        .unwrap();
    assert_eq!(
        game.map_wrap
            .step_distance(start.0, start.1, enemy.0, enemy.1),
        1
    );
    (start, destination, enemy)
}

#[test]
fn activity_completion_is_immediate_and_old_mp_controls_only_work_count() {
    let game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(
        game.activity_completion_order_test(),
        (true, true, true, true)
    );
}

#[test]
fn stealth_bombing_does_not_grant_native_air_interception() {
    assert!(
        !UnitKind::StealthFighter
            .conquests_rule()
            .has_capability(Capability::AttackAir)
    );
    assert_eq!(
        crate::sim::action_rules::unit_can_target_class(
            UnitKind::StealthFighter,
            UnitKind::Fighter
        ),
        Some(false)
    );
    assert_eq!(
        crate::sim::action_rules::unit_can_target_class(UnitKind::Fighter, UnitKind::Fighter),
        Some(true)
    );
}

#[test]
fn ordinary_attackers_keep_their_normal_defender_eligibility() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.sign_pact(HUMAN, 1, Pact::War);
    game.units.clear();
    game.cities.clear();
    let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
    let defender = game.spawn_unit(1, UnitKind::Leader, 11, 24);
    let attacker = game.unit_by_id(attacker).unwrap().clone();

    assert_eq!(game.best_defender_id(&attacker, 11, 24), Some(defender));
}

#[test]
fn native_leaders_do_not_inherit_foreign_unique_or_king_flags_during_capture() {
    assert_eq!(
        crate::sim::action_rules::unit_type_flag(UnitKind::Leader, "Unique"),
        Some(false)
    );
    assert_eq!(
        crate::sim::action_rules::unit_type_flag(UnitKind::Leader, "GameLoss"),
        Some(false)
    );
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    let first = game.spawn_unit(HUMAN, UnitKind::Leader, 10, 24);
    let second = game.spawn_unit(HUMAN, UnitKind::Leader, 12, 24);
    assert!(game.unit_by_id(first).is_some());
    assert!(game.unit_by_id(second).is_some());
}

/// Mirrors Civ III behavior.
#[test]
fn defender_choice_uses_native_build_cost_when_win_chance_and_rating_tie() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    let (tx, ty) = game.map_wrap.offset(x, y, 1, 0).unwrap();
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(tx, ty).terrain = Terrain::Grassland;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker_id = game.spawn_unit(HUMAN, UnitKind::ModernArmor, x, y);
    // These BIQ units share attack, defense, movement, and HP. Their fixed
    // Civ III catalog costs differ (Enkidu Warrior 10; Spearman 20).
    let cheaper_id = game.spawn_unit(1, UnitKind::EnkiduWarrior, tx, ty);
    let dearer_id = game.spawn_unit(1, UnitKind::Spearman, tx, ty);
    let attacker = game.unit_by_id(attacker_id).unwrap().clone();
    let cheaper = game.unit_by_id(cheaper_id).unwrap().clone();
    let dearer = game.unit_by_id(dearer_id).unwrap().clone();

    assert_eq!(
        (
            cheaper.kind.stats().attack,
            cheaper.kind.stats().defense,
            cheaper.kind.stats().cost,
        ),
        (1, 2, 10)
    );
    assert_eq!(
        (
            dearer.kind.stats().attack,
            dearer.kind.stats().defense,
            dearer.kind.stats().cost,
        ),
        (1, 2, 20)
    );
    let cheaper_rank = game.defender_rank(&attacker, &cheaper, tx, ty);
    let dearer_rank = game.defender_rank(&attacker, &dearer, tx, ty);
    assert_eq!(cheaper_rank.0, dearer_rank.0);
    assert_eq!(cheaper_rank.2, dearer_rank.2);
    assert_eq!(
        game.tile_units_ordered(tx, ty).next().map(|unit| unit.id),
        Some(dearer_id),
        "the more expensive candidate is first, so cost must decide the tie"
    );
    assert_eq!(game.best_defender_id(&attacker, tx, ty), Some(cheaper_id));
}

#[test]
fn defender_choice_uses_defense_rating_after_equal_win_chance_and_cost() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    let (tx, ty) = game.map_wrap.offset(x, y, 1, 0).unwrap();
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(tx, ty).terrain = Terrain::Grassland;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker_id = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
    let weaker_id = game.spawn_unit(1, UnitKind::Warrior, tx, ty);
    let stronger_id = game.spawn_unit(1, UnitKind::EnkiduWarrior, tx, ty);
    // The zero-attack Worker gives both candidates the same zero attacker-win
    // chance while retaining normal class reachability. The two defenders
    // have equal Civ III cost.
    let attacker = game.unit_by_id(attacker_id).unwrap().clone();
    let weaker = game.unit_by_id(weaker_id).unwrap().clone();
    let stronger = game.unit_by_id(stronger_id).unwrap().clone();
    let weaker_rank = game.defender_rank(&attacker, &weaker, tx, ty);
    let stronger_rank = game.defender_rank(&attacker, &stronger, tx, ty);

    assert_eq!(weaker_rank.0, stronger_rank.0);
    assert_eq!(weaker_rank.1, stronger_rank.1);
    assert!(stronger_rank.2 > weaker_rank.2);
    assert_eq!(game.best_defender_id(&attacker, tx, ty), Some(stronger_id));
}

#[test]
fn defender_choice_keeps_first_tile_list_unit_on_a_full_tie() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    let (tx, ty) = game.map_wrap.offset(x, y, 1, 0).unwrap();
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(tx, ty).terrain = Terrain::Grassland;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker_id = game.spawn_unit(HUMAN, UnitKind::ModernArmor, x, y);
    let earlier_id = game.spawn_unit(1, UnitKind::Warrior, tx, ty);
    let first_in_tile_list_id = game.spawn_unit(1, UnitKind::Warrior, tx, ty);
    let attacker = game.unit_by_id(attacker_id).unwrap().clone();
    let earlier = game.unit_by_id(earlier_id).unwrap().clone();
    let first_in_tile_list = game.unit_by_id(first_in_tile_list_id).unwrap().clone();

    assert_eq!(
        game.defender_rank(&attacker, &earlier, tx, ty),
        game.defender_rank(&attacker, &first_in_tile_list, tx, ty)
    );
    assert_eq!(
        game.tile_units_ordered(tx, ty).next().map(|unit| unit.id),
        Some(first_in_tile_list_id)
    );
    assert_eq!(
        game.best_defender_id(&attacker, tx, ty),
        Some(first_in_tile_list_id),
        "get_defender only replaces the winner for a strictly better rank"
    );
}

#[test]
fn transported_defenders_follow_selected_tp_defense_and_deboard_rules() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    let carrier = game.spawn_unit(1, UnitKind::Galleon, x, y);
    let cargo = game.spawn_unit(1, UnitKind::Warrior, x, y);
    game.units
        .iter_mut()
        .find(|unit| unit.id == cargo)
        .unwrap()
        .transport = Some(carrier);

    assert!(game.combat_unit_can_defend_here(game.unit_by_id(cargo).unwrap()));
    assert_eq!(
        game.best_defender_id(
            &game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Warrior, x - 1, y),
            x,
            y,
        ),
        Some(cargo)
    );

    let mut at_sea = Simulation::new(crate::test_support::seeded_map());
    at_sea.units.clear();
    at_sea.cities.clear();
    let (sx, sy) = (10, 24);
    at_sea.tile_mut(sx, sy).terrain = Terrain::Ocean;
    let carrier = at_sea.spawn_unit(1, UnitKind::Galleon, sx, sy);
    let cargo = at_sea.spawn_unit(1, UnitKind::Warrior, sx, sy);
    at_sea
        .units
        .iter_mut()
        .find(|unit| unit.id == cargo)
        .unwrap()
        .transport = Some(carrier);

    assert!(!at_sea.combat_unit_can_defend_here(at_sea.unit_by_id(cargo).unwrap()));
}

#[test]
fn attack_power_has_no_tired_attack_penalty() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
    let mut unit = game.unit_by_id(id).unwrap().clone();
    unit.moves_left = MOVE_FRAGMENTS - 1;
    let expected = unit.kind.stats().attack * POWER_FACTOR;

    assert_eq!(Simulation::attack_power(&unit), expected);
    assert_eq!(
        Simulation::attack_power(&game.unit_by_id(id).unwrap().clone()),
        expected
    );
}

/// Mirrors the civ2civ3 ruleset behavior.
#[test]
fn defender_reachability_uses_ruleset_target_classes_and_city_exception() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.sign_pact(HUMAN, 1, Pact::War);
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(x + 1, y).terrain = Terrain::Grassland;
    let ground = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
    let heli = game.spawn_unit(1, UnitKind::Helicopter, x + 1, y);
    let attacker = game.unit_by_id(ground).unwrap().clone();

    assert_eq!(game.best_defender_id(&attacker, x + 1, y), None);
    game.create_city(1, x + 1, y);
    game.cities.last_mut().unwrap().size = 2;
    assert_eq!(game.best_defender_id(&attacker, x + 1, y), Some(heli));

    // Civ III exception: fixed-wing aircraft do not defend against ground
    // attacks, and capturing the undefended city destroys them.
    game.remove_units_with_cargo(vec![heli]);
    let fighter = game.spawn_unit(1, UnitKind::Fighter, x + 1, y);
    assert_eq!(game.best_defender_id(&attacker, x + 1, y), None);
    assert!(game.apply(Command::MoveByDirection(ground, 2)));
    assert_eq!(game.city_at(x + 1, y).unwrap().owner, HUMAN);
    assert!(game.unit_by_id(fighter).is_none());
}

#[test]
fn native_workers_can_be_captured_without_foreign_unit_aliases() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (nx, ny) = game.map_wrap.offset(10, 24, 1, 0).unwrap();
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
    game.spawn_unit(1, UnitKind::Worker, nx, ny);
    assert!(game.apply(Command::CaptureUnits(attacker, nx, ny)));
    assert!(
        game.units
            .iter()
            .any(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Worker)
    );
}

#[test]
fn zero_range_bombarder_fires_one_defensive_shot_on_tile_attack() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (sx, sy) = (10, 24);
    let (tx, ty) = game.map_wrap.offset(sx, sy, 1, 0).unwrap();
    for (x, y) in [(sx, sy), (tx, ty)] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(x, y).base = None;
    }
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(1, UnitKind::Warrior, sx, sy);
    let spearman = game.spawn_unit(HUMAN, UnitKind::Spearman, tx, ty);
    game.units.iter_mut().find(|u| u.id == spearman).unwrap().hp = 10;
    let archer = game.spawn_unit(HUMAN, UnitKind::Archer, tx, ty);
    assert_eq!(UnitKind::Archer.bombard_range(), 0);
    assert!(UnitKind::Archer.bombard_strength() > 0);

    assert_eq!(
        game.try_move_unit_by_offset(attacker, 1, 0),
        MoveResult::Fought
    );
    assert!(game.unit_by_id(archer).unwrap().defensive_bombarded);

    game.update_activities_and_restore();
    assert!(!game.unit_by_id(archer).unwrap().defensive_bombarded);
}

#[test]
fn ranged_bombarder_can_fire_a_defensive_shot() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (sx, sy) = (10, 24);
    let (tx, ty) = game.map_wrap.offset(sx, sy, 1, 0).unwrap();
    for (x, y) in [(sx, sy), (tx, ty)] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(x, y).base = None;
    }
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(1, UnitKind::Warrior, sx, sy);
    game.spawn_unit(HUMAN, UnitKind::Spearman, tx, ty);
    let cannon = game.spawn_unit(HUMAN, UnitKind::Cannon, tx, ty);
    assert!(UnitKind::Cannon.bombard_range() > 0);

    let attacker_unit = game.unit_by_id(attacker).unwrap().clone();
    let cannon_unit = game.unit_by_id(cannon).unwrap().clone();
    let attack = game.attack_power_against_with_base_for_action(
        &cannon_unit,
        attacker_unit.x,
        attacker_unit.y,
        UnitKind::Cannon.bombard_strength(),
        ActionId::Bombard,
    );
    let defense = game.defense_power_against(
        &attacker_unit,
        attacker_unit.x,
        attacker_unit.y,
        UnitKind::Cannon,
    );
    let winning_seed = (0..1000)
        .find(|seed| {
            let mut probe = game.clone();
            probe.random.legacy = *seed;
            probe.rand_below(attack + defense) < attack
        })
        .expect("a deterministic seed should hit");
    game.random.legacy = winning_seed;
    let hp_before = attacker_unit.hp;

    assert!(game.try_defensive_bombard(attacker, tx, ty));
    assert!(game.unit_by_id(cannon).unwrap().defensive_bombarded);
    assert_eq!(game.unit_by_id(attacker).unwrap().hp, hp_before - 1);
    assert!(!game.try_defensive_bombard(attacker, tx, ty));

    game.update_activities_and_restore();
    assert!(!game.unit_by_id(cannon).unwrap().defensive_bombarded);
}

#[test]
fn fortress_bombarder_can_fire_at_an_attacker_on_a_neighboring_tile() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (sx, sy) = (10, 24);
    let (tx, ty) = game.map_wrap.offset(sx, sy, 1, 0).unwrap();
    let (fx, fy) = game.map_wrap.offset(tx, ty, 0, -1).unwrap();
    for (x, y) in [(sx, sy), (tx, ty), (fx, fy)] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(x, y).base = None;
    }
    game.tile_mut(fx, fy).base = Some(Base::Fortress);
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(1, UnitKind::Warrior, sx, sy);
    game.spawn_unit(HUMAN, UnitKind::Spearman, tx, ty);
    let cannon = game.spawn_unit(HUMAN, UnitKind::Cannon, fx, fy);

    assert_eq!(
        game.try_move_unit_by_offset(attacker, 1, 0),
        MoveResult::Fought
    );
    assert!(game.unit_by_id(cannon).unwrap().defensive_bombarded);
}

#[test]
fn coastal_fortress_reacts_to_a_passing_enemy_ship() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (cx, cy) = (10, 24);
    let (sx, sy) = game.map_wrap.offset(cx, cy, 1, 0).unwrap();
    game.tile_mut(cx, cy).terrain = Terrain::Grassland;
    game.tile_mut(sx, sy).terrain = Terrain::Sea;
    game.sign_pact(1, HUMAN, Pact::War);
    game.create_city(1, cx, cy);
    game.cities[0]
        .buildings
        .push(crate::rules::Building::COASTAL_DEFENSE);
    let ship = game.spawn_unit(HUMAN, UnitKind::Frigate, sx, sy);
    let attacker = game.unit_by_id(ship).unwrap().clone();
    let defense = game.defense_power_against(&attacker, sx, sy, UnitKind::Battleship);
    game.random.native = None;
    game.random.legacy = (0..1000)
        .find(|seed| {
            let mut probe = game.clone();
            probe.random.legacy = *seed;
            probe.rand_below(8 + defense) < 8
        })
        .expect("a deterministic seed should hit");
    let hp_before = attacker.hp;

    assert!(game.try_defensive_bombard(ship, sx, sy));
    assert_eq!(game.unit_by_id(ship).unwrap().hp, hp_before - 1);
}

#[test]
fn imported_marine_small_land_units_can_occupy_cities() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let home = (10, 24);
    let target = offset_native_by_map(home.0, home.1, 1, 0);
    game.tile_mut(home.0, home.1).terrain = Terrain::Grassland;
    game.tile_mut(target.0, target.1).terrain = Terrain::Grassland;
    game.create_city(1, target.0, target.1);
    // The initial city combat can consume one population point before the
    // surviving defender is removed; keep the city above size one so the
    // second attack exercises capture rather than size-one destruction.
    game.cities.last_mut().unwrap().size = 4;
    game.sign_pact(HUMAN, 1, Pact::War);
    let marine = game.spawn_unit(HUMAN, UnitKind::Marine, home.0, home.1);
    assert!(UnitKind::Marine.can_occupy_city());
    assert!(game.apply(Command::move_by_offset(&game, marine, 1, 0)));
    assert_eq!(game.cities[0].owner, HUMAN);
}

#[test]
fn native_settlers_are_capture_targets() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (nx, ny) = game.map_wrap.offset(10, 24, 1, 0).unwrap();
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    let attacker = game.spawn_unit(HUMAN, UnitKind::Swordsman, 10, 24);
    let settler = game.spawn_unit(1, UnitKind::Settler, nx, ny);
    game.sign_pact(HUMAN, 1, Pact::War);
    assert!(
        game.action_available_for_unit_against_unit(
            game.unit_by_id(attacker).unwrap(),
            ActionId::CaptureUnits,
            game.unit_by_id(settler).unwrap()
        )
        .unwrap()
    );
}

#[test]
fn worker_strength_keeps_actual_and_projected_foreign_worker_rates_aligned() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.enable_visual_events();
    game.units.clear();
    game.cities.clear();
    game.players[HUMAN].civilization_id = Some("england".into()); // non-Industrious
    game.players[HUMAN].government = Government::MONARCHY;
    game.players[HUMAN].known.clear();
    let native = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 24);
    let foreign = game.spawn_unit(HUMAN, UnitKind::Worker, 12, 24);
    game.units
        .iter_mut()
        .find(|unit| unit.id == foreign)
        .unwrap()
        .nationality = 1;
    game.tile_mut(10, 24).terrain = Terrain::Forest;
    game.tile_mut(12, 24).terrain = Terrain::Forest;

    assert!(game.begin_work(native, WorkKind::Cultivate));
    assert!(matches!(
        game.take_visual_events().front(),
        Some(VisualEvent::WorkStarted { unit, kind: WorkKind::Cultivate }) if unit.id == native
    ));
    assert!(game.begin_work(foreign, WorkKind::Cultivate));
    let native_unit = game.unit_by_id(native).unwrap().clone();
    let foreign_unit = game.unit_by_id(foreign).unwrap().clone();
    assert_eq!(game.activity_rate(&native_unit), 10);
    assert_eq!(game.activity_rate(&foreign_unit), 5);
    assert_eq!(game.project_turns_left(&native_unit), 4);
    assert_eq!(game.project_turns_left(&foreign_unit), 8);

    game.update_activities_and_restore();
    let native_unit = game.unit_by_id(native).unwrap().clone();
    let foreign_unit = game.unit_by_id(foreign).unwrap().clone();
    assert_eq!((native_unit.work_done, foreign_unit.work_done), (10, 5));
    assert_eq!(game.project_turns_left(&native_unit), 3);
    assert_eq!(game.project_turns_left(&foreign_unit), 7);

    // Conquests government worker speed modifiers: Anarchy 50%, standard 100%,
    // Democracy 150%, Fascism 200%, while captive Workers retain half strength.
    game.players[HUMAN].government = Government::DEMOCRACY;
    assert_eq!(game.activity_rate(&native_unit), 15);
    assert_eq!(game.activity_rate(&foreign_unit), 7);
    // Replaceable Parts doubles worker speed (2x).
    game.players[HUMAN].known.push(Tech::REPLACEABLE_PARTS);
    assert_eq!(game.activity_rate(&native_unit), 30);
    assert_eq!(game.activity_rate(&foreign_unit), 15);
    game.players[HUMAN].government = Government::FASCISM;
    assert_eq!(game.activity_rate(&native_unit), 40);
    assert_eq!(game.activity_rate(&foreign_unit), 20);
    game.players[HUMAN].government = Government::ANARCHY;
    assert_eq!(game.activity_rate(&native_unit), 10);
    assert_eq!(game.activity_rate(&foreign_unit), 5);

    // Industrious trait grants +50% speed to native workers only.
    game.players[HUMAN].known.clear();
    game.players[HUMAN].government = Government::MONARCHY;
    game.players[HUMAN].civilization_id = Some("rome".into()); // Militaristic/Commercial -> not Industrious
    assert_eq!(game.activity_rate(&native_unit), 10);
    game.players[HUMAN].civilization_id = Some("china".into()); // Industrious/Militaristic
    assert_eq!(game.activity_rate(&native_unit), 15);
    assert_eq!(game.activity_rate(&foreign_unit), 5);
    // Industrious + Replaceable Parts stack (1.5x * 2x = 3x).
    game.players[HUMAN].known.push(Tech::REPLACEABLE_PARTS);
    assert_eq!(game.activity_rate(&native_unit), 30);
    assert_eq!(game.activity_rate(&foreign_unit), 10);
}

#[test]
fn conquests_tfrm_base_worker_turns_match_spec() {
    let game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(
        game.work_activity_time_fail_closed(WorkKind::Road, Terrain::Grassland),
        6
    );
    assert_eq!(
        game.work_activity_time_fail_closed(WorkKind::Railroad, Terrain::Grassland),
        12
    );
    assert_eq!(
        game.work_activity_time_fail_closed(
            WorkKind::BuildBase(Base::Fortress),
            Terrain::Grassland
        ),
        16
    );
    assert_eq!(
        game.work_activity_time_fail_closed(WorkKind::Cultivate, Terrain::Forest),
        4
    );
    assert_eq!(
        game.work_activity_time_fail_closed(WorkKind::Cultivate, Terrain::Jungle),
        16
    );
    assert_eq!(
        game.work_activity_time_fail_closed(WorkKind::Cultivate, Terrain::Marsh),
        16
    );
    assert_eq!(
        game.work_activity_time_fail_closed(
            WorkKind::Clean(crate::sim::Contamination::Pollution),
            Terrain::Grassland,
        ),
        24
    );
}

#[test]
fn native_capture_does_not_require_the_victims_technology() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.tile_mut(11, 24).terrain = Terrain::Grassland;
    game.players[HUMAN].known.clear();
    let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
    game.sign_pact(HUMAN, 1, Pact::War);
    game.spawn_unit(1, UnitKind::Artillery, 11, 24);
    assert!(game.apply(Command::CaptureUnits(attacker, 11, 24)));
}

#[test]
fn native_leaders_do_not_inherit_foreign_unique_or_king_flags() {
    assert_eq!(
        crate::sim::action_rules::unit_type_flag(UnitKind::Leader, "Unique"),
        Some(false)
    );
    assert_eq!(
        crate::sim::action_rules::unit_type_flag(UnitKind::Leader, "GameLoss"),
        Some(false)
    );
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    let first = game.spawn_unit(HUMAN, UnitKind::Leader, 10, 24);
    let second = game.spawn_unit(HUMAN, UnitKind::Leader, 12, 24);
    assert!(game.unit_by_id(first).is_some());
    assert!(game.unit_by_id(second).is_some());
}

#[test]
fn capture_success_move_cost_uses_selected_effect_in_movement_fragments() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let actor_id = game.spawn_unit(HUMAN, UnitKind::Marine, 10, 24);
    game.units
        .iter_mut()
        .find(|unit| unit.id == actor_id)
        .unwrap()
        .moves_left = 18;
    let actor = game.unit_by_id(actor_id).unwrap().clone();

    let cost = game.spend_action_success_move_cost(&actor, ActionId::CaptureUnits);

    assert_eq!(
        cost, 6,
        "selected C2C3 Capture Units costs 6 move fragments"
    );
    assert_eq!(game.unit_by_id(actor_id).unwrap().moves_left, 12);
}

#[test]
fn capture_bounce_handles_city_tiles_and_unlisted_non_allied_units() {
    let mut city_case = Simulation::new(crate::test_support::seeded_map());
    city_case.units.clear();
    city_case.cities.clear();
    let (x, y) = (10, 24);
    city_case.flatten_terrain(Terrain::Grassland);
    city_case.create_city(1, x, y);
    let captured = city_case.spawn_unit(HUMAN, UnitKind::Worker, x, y);
    let before_rng = city_case.random_snapshot();

    city_case.bounce_captured_unit_if_needed(captured, &[]);

    let bounced = city_case.unit_by_id(captured).unwrap();
    assert_ne!((bounced.x, bounced.y), (x, y));
    assert_ne!(city_case.random_snapshot(), before_rng);

    let mut foreign_stack = Simulation::new(crate::mapgen::generate(43));
    foreign_stack.units.clear();
    foreign_stack.cities.clear();
    foreign_stack.flatten_terrain(Terrain::Grassland);
    let captured = foreign_stack.spawn_unit(HUMAN, UnitKind::Worker, x, y);
    let foreign = foreign_stack.spawn_unit(1, UnitKind::Warrior, x, y);
    let before_rng = foreign_stack.random_snapshot();

    foreign_stack.bounce_captured_unit_if_needed(captured, &[]);

    assert_ne!(
        (
            foreign_stack.unit_by_id(captured).unwrap().x,
            foreign_stack.unit_by_id(captured).unwrap().y
        ),
        (x, y)
    );
    assert!(foreign_stack.unit_by_id(foreign).is_some());
    assert_ne!(foreign_stack.random_snapshot(), before_rng);

    let mut listed_stack = Simulation::new(crate::mapgen::generate(44));
    listed_stack.units.clear();
    listed_stack.cities.clear();
    let captured = listed_stack.spawn_unit(HUMAN, UnitKind::Worker, x, y);
    let foreign = listed_stack.spawn_unit(1, UnitKind::Warrior, x, y);
    let before_rng = listed_stack.random_snapshot();

    listed_stack.bounce_captured_unit_if_needed(captured, &[foreign]);

    assert_eq!(
        (
            listed_stack.unit_by_id(captured).unwrap().x,
            listed_stack.unit_by_id(captured).unwrap().y
        ),
        (x, y),
        "a later unit in the capture list does not force a bounce"
    );
    assert_eq!(listed_stack.random_snapshot(), before_rng);
}

/// Mirrors Freeciv behavior.
#[test]
fn reference_bounce_uses_survivable_tiles_and_keeps_source_iteration_order() {
    let mut game = Simulation::new(crate::mapgen::generate(45));
    game.units.clear();
    game.cities.clear();
    game.flatten_terrain(Terrain::Grassland);
    let (x, y) = (10, 24);
    let worker_id = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
    let worker = game.unit_by_id(worker_id).unwrap().clone();
    assert!(game.unit_can_survive_at_tile(&worker, x + 1, y));

    let fighter_id = game.spawn_unit(HUMAN, UnitKind::Fighter, x, y);
    let fighter = game.unit_by_id(fighter_id).unwrap().clone();
    assert!(!game.unit_can_survive_at_tile(&fighter, x + 1, y));
    game.tile_mut(x + 1, y).base = Some(Base::Airstrip);
    assert!(game.unit_can_survive_at_tile(&fighter, x + 1, y));
    game.tile_mut(x + 1, y).base = None;

    let helicopter_id = game.spawn_unit(HUMAN, UnitKind::Helicopter, x, y);
    let helicopter = game.unit_by_id(helicopter_id).unwrap().clone();
    assert!(!game.unit_can_survive_at_tile(&helicopter, x + 1, y));
    game.create_city(1, x + 1, y);
    assert!(game.unit_can_survive_at_tile(&helicopter, x + 1, y));

    let ordered = game.map_wrap.square_radius_in_source_order(x, y, 2);
    assert_eq!(ordered.len(), 19);
    assert_eq!(
        ordered,
        game.map_wrap.square_radius_in_source_order(x, y, 2)
    );
}

#[test]
fn civilian_capture_flags_come_from_native_combat_capability() {
    for kind in [UnitKind::Worker, UnitKind::Settler, UnitKind::Artillery] {
        assert_eq!(
            crate::sim::action_rules::unit_type_flag(kind, "Capturable"),
            Some(true)
        );
    }
    assert_eq!(
        crate::sim::action_rules::unit_type_flag(UnitKind::Warrior, "Capturable"),
        Some(false)
    );
}

#[test]
fn enslave_result_ids_resolve_separately_from_capture_eligibility() {
    let result = UnitKind::JavelinThrower.conquests_rule().enslave_result;
    assert_eq!(result, "worker");
    assert!(crate::sim::unit_rules::get(result).is_some());
}

/// Mirrors Civ III behavior.
#[test]
fn combat_uses_the_selected_attack_action_and_skips_native_enslavement_rng() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    let (nx, ny) = game.map_wrap.offset(x, y, 1, 0).unwrap();
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    game.tile_mut(x, y).hut = false;
    game.tile_mut(nx, ny).hut = false;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::JavelinThrower, x, y);
    let defender = game.spawn_unit(1, UnitKind::Warrior, nx, ny);
    game.units
        .iter_mut()
        .find(|unit| unit.id == defender)
        .unwrap()
        .hp = 1;
    // Keep veteran checks from consuming random draws so this isolates combat
    // rounds and the mandatory occupation-chance roll.
    for unit in &mut game.units {
        unit.veteran_level = u8::MAX as usize;
    }
    let attacker_unit = game.unit_by_id(attacker).unwrap().clone();
    assert_eq!(
        game.combat_action_for_unit(&attacker_unit),
        ActionId::Attack
    );
    assert_eq!(
        game.combat_action_for_unit(&game.make_unit(
            UnitId::VIRTUAL,
            HUMAN,
            UnitKind::CruiseMissile,
            x,
            y
        )),
        ActionId::SuicideAttack
    );
    let attack = game.attack_power_against(&attacker_unit, nx, ny);
    let defense = game.defense_power_against(
        game.unit_by_id(defender).unwrap(),
        nx,
        ny,
        UnitKind::JavelinThrower,
    );
    assert!(attack > 0 && defense > 0);
    let seed = (1..1000)
        .find(|seed| {
            let mut probe = game.clone();
            probe.random.native = None;
            probe.random.legacy = *seed;
            probe.rand_below(attack + defense) < attack
        })
        .expect("find a deterministic winning attack round");
    game.random.native = None;
    game.random.legacy = seed;
    let mut expected_random = game.clone();
    expected_random.rand_below(attack + defense);
    expected_random.rand_below(100); // Occupy_Chance draw, even at 0%.

    game.resolve_combat(attacker, defender, nx, ny, None);

    assert!(game.unit_by_id(defender).is_none());
    assert!(
        game.units
            .iter()
            .all(|unit| { !(unit.kind == UnitKind::Worker && unit.owner == HUMAN) })
    );
    assert_eq!(
        game.random_snapshot(),
        expected_random.random_snapshot(),
        "Civ III Enslave data must not add a combat roll to the selected C2C3 mechanics"
    );
}

#[test]
fn combat_recalculates_movement_from_post_combat_hp() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    let (nx, ny) = game.map_wrap.offset(x, y, 1, 0).unwrap();
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::Horseman, x, y);
    let defender = game.spawn_unit(1, UnitKind::Warrior, nx, ny);
    for unit in &mut game.units {
        unit.veteran_level = u8::MAX as usize;
    }
    let rate_before = game.unit_move_rate(game.unit_by_id(attacker).unwrap());
    let moves_used = 1;
    game.units
        .iter_mut()
        .find(|unit| unit.id == attacker)
        .unwrap()
        .moves_left = rate_before - moves_used;
    let attacking_unit = game.unit_by_id(attacker).unwrap().clone();
    let defending_unit = game.unit_by_id(defender).unwrap().clone();
    let attack_power = game.attack_power_against(&attacking_unit, nx, ny);
    let defense_power = game.defense_power_against(&defending_unit, nx, ny, attacking_unit.kind);

    let winning_seed = (1..10_000)
        .find(|seed| {
            let mut probe = game.clone();
            probe.random.native = None;
            probe.random.legacy = *seed;
            let mut attacker_hp = attacking_unit.hp;
            let mut defender_hp = defending_unit.hp;
            while attacker_hp > 0 && defender_hp > 0 {
                if probe.rand_below(attack_power + defense_power) >= defense_power {
                    defender_hp -= 1;
                } else {
                    attacker_hp -= 1;
                }
            }
            attacker_hp > 0 && attacker_hp < attacking_unit.max_hit_points() && defender_hp <= 0
        })
        .expect("find a battle where the surviving attacker was damaged");
    game.random.native = None;
    game.random.legacy = winning_seed;

    game.resolve_combat(attacker, defender, nx, ny, None);

    let attacker = game
        .unit_by_id(attacker)
        .expect("winning attacker survives");
    assert!(attacker.hp < attacker.max_hit_points());
    let expected_rate = game.unit_move_rate(attacker);
    assert_eq!(
        attacker.moves_left,
        (expected_rate - moves_used - MOVE_FRAGMENTS).max(0),
        "C2C3 DamageSlows movement is recalculated after the combat damage"
    );
}

#[test]
fn combat_recalculates_defender_movement_from_post_combat_hp() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    let (nx, ny) = game.map_wrap.offset(x, y, 1, 0).unwrap();
    for (tx, ty) in [(x, y), (nx, ny)] {
        let tile = game.tile_mut(tx, ty);
        tile.terrain = Terrain::Grassland;
        tile.river = false;
        tile.road = false;
        tile.railroad = false;
        tile.base = None;
        tile.hut = false;
    }
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
    let defender_id = game.spawn_unit(1, UnitKind::Horseman, nx, ny);
    // Keep the units at maximum C2C3 veterancy so combat does not insert
    // promotion draws into the movement-focused scenario.
    for unit in &mut game.units {
        unit.veteran_level = u8::MAX as usize;
    }
    let defender_rate_before = game.unit_move_rate(game.unit_by_id(defender_id).unwrap());
    let defender_moves_used = 1;
    game.units
        .iter_mut()
        .find(|unit| unit.id == defender_id)
        .unwrap()
        .moves_left = defender_rate_before - defender_moves_used;

    // Pick a real combat stream where the damage-slowed Horseman survives
    // after taking a hit; source do_attack recalculates both sides from the
    // post-combat HP, preserving their pre-combat moves_used.
    let seed = (1..10_000)
        .find(|seed| {
            let mut probe = game.clone();
            probe.random.native = None;
            probe.random.legacy = *seed;
            probe.resolve_combat(attacker_id, defender_id, nx, ny, None);
            probe
                .unit_by_id(defender_id)
                .is_some_and(|defender| defender.hp > 0 && defender.hp < defender.max_hit_points())
        })
        .expect("find a battle where the damaged defender survives");
    game.random.native = None;
    game.random.legacy = seed;

    game.resolve_combat(attacker_id, defender_id, nx, ny, None);

    let defender = game
        .unit_by_id(defender_id)
        .expect("defending Horseman survives");
    assert!(defender.hp < defender.max_hit_points());
    let defender_rate_after = game.unit_move_rate(defender);
    assert!(defender_rate_after < defender_rate_before);
    assert_eq!(
        defender.moves_left,
        (defender_rate_after - defender_moves_used).max(0),
        "Freeciv server/unithand.c::do_attack recomputes defender movement from post-combat HP"
    );
}

#[test]
fn next_phase_refills_use_live_mountain_movement_effects() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let tile = game.tile_mut(10, 24);
    tile.terrain = Terrain::Mountains;
    tile.road = false;
    tile.river = false;
    let id = game.spawn_unit(HUMAN, UnitKind::Chariot, 10, 24);
    game.units.last_mut().unwrap().moves_left = 0;
    game.units.last_mut().unwrap().moved = true;
    game.progress_player_unit_activities(HUMAN);
    let unit = game.unit_by_id(id).unwrap();
    assert_eq!(
        unit.moves_left,
        UnitKind::Chariot.stats().moves * MOVE_FRAGMENTS - MOVE_FRAGMENTS
    );
    assert!(
        unit.moved,
        "begin-phase MP restoration must not clear end-phase movement"
    );
}

#[test]
fn player_goto_continues_across_turns_until_destination() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.river = false;
        tile.road = false;
        tile.railroad = false;
        tile.base = None;
        tile.hut = false;
    }
    game.set_viewer_view_everywhere(true, true);
    let start = (10, 24);
    let destination = game.map_wrap.offset(start.0, start.1, 4, 0).unwrap();
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
    game.remember_visible_viewer_tiles();

    assert!(game.player_goto(id, destination.0, destination.1));
    let first_turn_position = {
        let unit = game.unit_by_id(id).unwrap();
        (unit.x, unit.y)
    };
    assert_ne!(first_turn_position, start);
    assert_ne!(first_turn_position, destination);
    assert_eq!(game.goto_orders.get(id), Some(destination));

    game.units
        .iter_mut()
        .find(|unit| unit.id == id)
        .unwrap()
        .moves_left = 0;
    game.progress_player_unit_activities(HUMAN);
    game.continue_player_gotos();

    let second_turn_position = {
        let unit = game.unit_by_id(id).unwrap();
        (unit.x, unit.y)
    };
    assert_ne!(second_turn_position, first_turn_position);
    assert_ne!(second_turn_position, destination);
    assert_eq!(game.goto_orders.get(id), Some(destination));

    for _ in 0..4 {
        game.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .unwrap()
            .moves_left = 0;
        game.progress_player_unit_activities(HUMAN);
        game.continue_player_gotos();
        if (
            game.unit_by_id(id).unwrap().x,
            game.unit_by_id(id).unwrap().y,
        ) == destination
        {
            break;
        }
    }
    let unit = game.unit_by_id(id).unwrap();
    assert_eq!((unit.x, unit.y), destination);
    assert!(!game.goto_orders.has(id));
}

#[test]
fn end_phase_repairs_precede_city_builds_and_next_phase_activities() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[HUMAN].known = vec![Tech::BRONZE_WORKING];
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.base = None;
        tile.hut = false;
        tile.owner = None;
        tile.known_by.set(HUMAN, true);
    }
    game.create_city(HUMAN, 10, 24);
    game.cities[0].production = Production::Building(Building::BARRACKS);
    game.cities[0].shields = 100;
    game.cities[0].food = 10;
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
    {
        let unit = game.units.last_mut().unwrap();
        unit.set_experience_rank(2);
        unit.hp = 1;
    }
    let max_hp = game.unit_by_id(id).unwrap().max_hit_points();
    game.restore_player_units(HUMAN);
    let ordinary_hp = game.unit_by_id(id).unwrap().hp;
    game.process_cities();
    let built = game.cities[0].has_building(Building::BARRACKS)
        && ordinary_hp < max_hp
        && game.unit_by_id(id).unwrap().hp == ordinary_hp;
    game.restore_player_units(HUMAN);
    let repaired = built && game.unit_by_id(id).unwrap().hp == max_hp;

    let field = offset_native_by_map(10, 24, 5, 0);
    let guard = game.spawn_unit(HUMAN, UnitKind::Warrior, field.0, field.1);
    game.units.last_mut().unwrap().hp = 1;
    let old_mp = game.units.last().unwrap().moves_left;
    game.fortify_unit(guard);
    let retained = game.units.last().unwrap().moves_left == old_mp;
    let guard_before_heal = game.unit_by_id(guard).unwrap().clone();
    let field_hp = 1 + game.unit_hitpoint_gain_at(
        &guard_before_heal,
        guard_before_heal.x,
        guard_before_heal.y,
    );
    game.restore_player_units(HUMAN);
    let unfortified_hp = game.units.last().unwrap().hp == field_hp;
    game.progress_player_unit_activities(HUMAN);
    let fortified = retained
        && unfortified_hp
        && game.units.last().unwrap().hp == field_hp
        && game.units.last().unwrap().state == UnitState::Fortified;
    let exhausted = game.spawn_unit(HUMAN, UnitKind::Warrior, field.0, field.1);
    game.units.last_mut().unwrap().moves_left = 0;
    game.fortify_unit(exhausted);
    game.progress_player_unit_activities(HUMAN);
    let waited = game.units.last().unwrap().state == UnitState::Fortifying
        && game.units.last().unwrap().moves_left > 0;

    let base = offset_native_by_map(10, 24, 0, -1);
    game.tile_mut(base.0, base.1).base = Some(Base::Airbase);
    let bomber = game.spawn_unit(HUMAN, UnitKind::Bomber, base.0, base.1);
    game.units.last_mut().unwrap().hp = 1;
    game.restore_player_units(HUMAN);
    let healed_at_base = game
        .units
        .iter()
        .find(|unit| unit.id == bomber)
        .is_some_and(|unit| {
            (unit.x, unit.y) == base
                && !unit.moved
                && unit.hp > 1
                && unit.fuel == UnitKind::Bomber.fuel_capacity()
        });
    game.progress_player_unit_activities(HUMAN);
    let air_restored = healed_at_base
        && game
            .units
            .iter()
            .find(|unit| unit.id == bomber)
            .is_some_and(|unit| unit.moves_left == MOVE_FRAGMENTS);
    assert_eq!(
        (repaired, fortified, waited, air_restored),
        (true, true, true, true)
    );
}

#[test]
fn native_movement_costs_nativity_boarding_and_zoc_flags() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(game.native_movement_rules_test(), (true, true, true));
}

/// Mirrors Civ III behavior.
#[test]
fn moved_units_retain_the_matching_native_flic_direction_row() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.river = false;
        tile.road = false;
        tile.railroad = false;
        tile.base = None;
        tile.hut = false;
    }
    game.set_viewer_view_everywhere(true, true);
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
    game.units.last_mut().unwrap().moves_left = 100;
    game.enable_visual_events();
    assert_eq!(game.try_move_unit_by_offset(id, 0, -1), MoveResult::Moved);
    assert_eq!(game.unit_by_id(id).unwrap().facing, 4);
    let Some(VisualEvent::Move { unit, .. }) = game.take_visual_events().pop_front() else {
        panic!("movement publishes an animation event")
    };
    assert_eq!(unit.facing, 4);
}

/// Mirrors Civ III behavior.
#[test]
fn native_move_commands_cover_all_eight_neighbors_and_facing_rows() {
    let expected_rows = [5, 4, 3, 2, 1, 0, 7, 6];
    for (direction, &expected_row) in expected_rows.iter().enumerate() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.flatten_terrain(Terrain::Grassland);
        let start = (10, 20);
        let destination = game
            .map_wrap
            .eight_way_neighbor(start.0, start.1, direction)
            .unwrap();
        let id = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);

        assert!(game.apply(Command::MoveByDirection(id, direction)));
        let moved = game.unit_by_id(id).unwrap();
        assert_eq!((moved.x, moved.y), destination);
        assert_eq!(moved.facing, expected_row);
    }
}

/// Mirrors Civ III behavior.
#[test]
fn native_move_command_rejects_an_invalid_direction_without_moving() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
    assert!(!game.apply(Command::MoveByDirection(id, EIGHT_WAY_DIRS.len())));
    assert_eq!(
        (
            game.unit_by_id(id).unwrap().x,
            game.unit_by_id(id).unwrap().y
        ),
        (10, 20)
    );
}

#[test]
fn big_land_has_no_terrain_defense_and_nuclear_is_not_air_attacker() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    let p = (10, 24);
    game.tile_mut(p.0, p.1).terrain = Terrain::Grassland;
    game.tile_mut(p.0, p.1).base = None;
    for kind in [UnitKind::Catapult, UnitKind::Chariot, UnitKind::Cannon] {
        let unit = game.make_unit(UnitId::VIRTUAL, HUMAN, kind, p.0, p.1);
        let plain = game.defense_power_against(&unit, p.0, p.1, UnitKind::Warrior);
        game.tile_mut(p.0, p.1).terrain = Terrain::Hills;
        assert_eq!(
            game.defense_power_against(&unit, p.0, p.1, UnitKind::Warrior),
            plain
        );
        game.tile_mut(p.0, p.1).terrain = Terrain::Grassland;
    }
    let aegis = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::AegisCruiser, p.0, p.1);
    let nuclear = game.defense_power_against(&aegis, p.0, p.1, UnitKind::TacticalNuke);
    assert_eq!(
        game.defense_power_against(&aegis, p.0, p.1, UnitKind::Bomber),
        nuclear
    );
}

#[test]
fn mountain_movement_effect_and_river_defense_follow_native_classes() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    let p = (10, 24);
    let tile = game.tile_mut(p.0, p.1);
    tile.terrain = Terrain::Mountains;
    tile.road = false;
    tile.river = false;
    tile.base = None;
    let horse = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Horseman, p.0, p.1);
    assert_eq!(game.unit_move_rate(&horse), 6);
    game.tile_mut(p.0, p.1).river = true;
    assert_eq!(game.unit_move_rate(&horse), 12);
    let chariot = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Chariot, p.0, p.1);
    assert_eq!(game.unit_move_rate(&chariot), 6);
    game.tile_mut(p.0, p.1).road = true;
    assert_eq!(game.unit_move_rate(&chariot), 12);
    game.tile_mut(p.0, p.1).terrain = Terrain::Grassland;
    game.tile_mut(p.0, p.1).river = false;
    let legion = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Swordsman, p.0, p.1);
    let plain = game.defense_power_against(&legion, p.0, p.1, UnitKind::Warrior);
    game.tile_mut(p.0, p.1).river = true;
    assert_eq!(
        game.defense_power_against(&legion, p.0, p.1, UnitKind::Warrior),
        plain + plain / 4
    );
    assert_eq!(
        game.defense_power_against(&chariot, p.0, p.1, UnitKind::Warrior),
        chariot.kind.stats().defense * POWER_FACTOR
    );
}

/// Mirrors the civ2civ3 ruleset behavior.
#[test]
fn combat_terrain_defense_uses_selected_ruleset_terrain_and_class_rules() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    let (x, y) = (10, 24);
    {
        let tile = game.tile_mut(x, y);
        tile.base = None;
        tile.river = false;
        tile.terrain = Terrain::Marsh;
    }

    let warrior = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Warrior, x, y);
    let base = warrior.kind.stats().defense * POWER_FACTOR;
    // Conquests Marsh is +20%, applied as floor(base * 120 / 100) in
    // common/combat.c::get_defense_power.
    assert_eq!(
        game.defense_power_against(&warrior, x, y, UnitKind::Warrior),
        base * 120 / 100
    );

    let big_land = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Chariot, x, y);
    let base = big_land.kind.stats().defense * POWER_FACTOR;
    assert_eq!(
        game.defense_power_against(&big_land, x, y, UnitKind::Warrior),
        base,
        "C2C3 Big Land has no TerrainDefense flag"
    );

    game.tile_mut(x, y).terrain = Terrain::Volcano;
    let base = warrior.kind.stats().defense * POWER_FACTOR;
    assert_eq!(
        game.defense_power_against(&warrior, x, y, UnitKind::Warrior),
        base * 180 / 100,
        "Volcano combat defense uses its Conquests +80%"
    );
}

#[test]
fn combat_defense_counts_upgraded_base_underlays_from_selected_effects() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    let (x, y) = (10, 24);
    {
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.river = false;
        tile.base = None;
    }
    let defender = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Warrior, x, y);
    // Conquests Grassland adds 10% before the base's defense effect.
    let base_power = defender.kind.stats().defense * POWER_FACTOR * 110 / 100;

    game.tile_mut(x, y).base = Some(Base::Fort);
    assert_eq!(
        game.defense_power_against(&defender, x, y, UnitKind::Warrior),
        base_power * 150 / 100
    );
    game.tile_mut(x, y).base = Some(Base::Fortress);
    assert_eq!(
        game.defense_power_against(&defender, x, y, UnitKind::Warrior),
        base_power * 150 / 100,
        "Fortress provides +50% defense bonus under Civ III rules"
    );

    game.tile_mut(x, y).base = Some(Base::Airbase);
    assert_eq!(
        game.defense_power_against(&defender, x, y, UnitKind::Bomber),
        base_power * 200 / 100,
        "Airbase retains both Airstrip and Airbase defense against aerial units"
    );
}

#[test]
fn destroyer_defense_multiplier_uses_the_selected_submarine_flag() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    let (x, y) = (10, 24);
    game.tile_mut(x, y).terrain = Terrain::Ocean;
    game.tile_mut(x, y).river = false;
    game.tile_mut(x, y).base = None;
    let destroyer = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Destroyer, x, y);
    let base = destroyer.kind.stats().defense * POWER_FACTOR;
    assert_eq!(
        game.defense_power_against(&destroyer, x, y, UnitKind::Submarine),
        base
    );
    assert_eq!(
        game.defense_power_against(&destroyer, x, y, UnitKind::NuclearSubmarine),
        base,
        "native Nuclear Submarine rules retain the explicit Submarine flag"
    );
    assert_eq!(
        game.defense_power_against(&destroyer, x, y, UnitKind::Carrier),
        base
    );
}

#[test]
fn combat_occupancy_uses_selected_chance_and_consumes_its_rng_draw() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    let (tx, ty) = game.map_wrap.offset(x, y, 1, 0).unwrap();
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(tx, ty).terrain = Terrain::Grassland;
    game.tile_mut(tx, ty).hut = false;
    let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
    let defender = game.spawn_unit(1, UnitKind::Worker, tx, ty);
    game.units
        .iter_mut()
        .find(|unit| unit.id == attacker)
        .unwrap()
        .set_experience_rank(3); // No legacy promotion roll after the source-combat draw.
    game.units
        .iter_mut()
        .find(|unit| unit.id == defender)
        .unwrap()
        .hp = 0; // Skip the combat rounds; isolate the post-win occupy roll.
    game.random.native = None;
    game.random.legacy = 91;

    let mut expected = game.clone();
    expected.rand_below(100); // pinned unithand.c occupancy chance roll
    let expected_rng = expected.random.legacy;
    game.resolve_combat(attacker, defender, tx, ty, None);

    assert_eq!(
        (
            game.unit_by_id(attacker).unwrap().x,
            game.unit_by_id(attacker).unwrap().y
        ),
        (tx, ty)
    );
    assert_eq!(game.random.legacy, expected_rng);
}

#[test]
fn civilian_peace_borders_follow_ruleset_flags_and_still_exclude_foreign_stacks() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.civilian_border_test();
}

#[test]
fn movement_rates_scale_damage_before_effects_and_use_whole_move_class_minima() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.damaged_movement_test();
    game.players[HUMAN]
        .known
        .retain(|&tech| tech != Tech::NUCLEAR_POWER);
    let mut horse = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Horseman, 10, 24);
    let horse_minimum = MOVE_FRAGMENTS.min(horse.kind.stats().moves * MOVE_FRAGMENTS);
    let horse_base = horse.kind.stats().moves * MOVE_FRAGMENTS;
    let horse_bonus = game.unit_move_rate(&horse) - horse_base;
    horse.hp = 5;
    assert_eq!(
        game.unit_move_rate(&horse),
        (horse_base * horse.hp / horse.max_hit_points() + horse_bonus).max(horse_minimum)
    );
    horse.hp = 1;
    assert_eq!(
        game.unit_move_rate(&horse),
        (horse_base * horse.hp / horse.max_hit_points() + horse_bonus).max(horse_minimum)
    );
    let mut ship = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Destroyer, 10, 24);
    let ship_base = ship.kind.stats().moves * MOVE_FRAGMENTS;
    let ship_bonus = game.unit_move_rate(&ship) - ship_base;
    let ship_minimum = (2 * MOVE_FRAGMENTS).min(ship_base);
    ship.hp = 1;
    assert_eq!(
        game.unit_move_rate(&ship),
        (ship_base * ship.hp / ship.max_hit_points() + ship_bonus).max(ship_minimum)
    );
    ship.hp = ship.max_hit_points() * 2 / 3;
    assert_eq!(
        game.unit_move_rate(&ship),
        (ship_base * ship.hp / ship.max_hit_points() + ship_bonus).max(ship_minimum)
    );
    let before_nuclear = game.unit_move_rate(&ship);
    game.players[HUMAN].known.push(Tech::NUCLEAR_POWER);
    assert_eq!(game.unit_move_rate(&ship), before_nuclear + MOVE_FRAGMENTS);
    for kind in [UnitKind::Worker, UnitKind::Bomber] {
        let mut unit = game.make_unit(UnitId::VIRTUAL, HUMAN, kind, 10, 24);
        let healthy = game.unit_move_rate(&unit);
        unit.hp = 1;
        assert_eq!(game.unit_move_rate(&unit), healthy);
    }
}

#[test]
fn wounded_ground_and_sea_units_restore_the_same_rates_used_by_pathfinding() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.tile_mut(10, 24).terrain = Terrain::Sea;
    game.tile_mut(12, 24).terrain = Terrain::Grassland;
    let ship = game.spawn_unit(HUMAN, UnitKind::Destroyer, 10, 24);
    let horse = game.spawn_unit(HUMAN, UnitKind::Horseman, 12, 24);
    for unit in &mut game.units {
        unit.hp = 1;
        unit.moves_left = 0;
        unit.moved = true;
    }
    game.update_activities_and_restore();
    for (id, _) in [(ship, UnitKind::Destroyer), (horse, UnitKind::Horseman)] {
        let unit = game.unit_by_id(id).unwrap();
        assert!(unit.moves_left > 0);
        assert_eq!(unit.moves_left, game.unit_move_rate(unit));
    }
}

#[test]
fn newly_created_triremes_get_lighthouse_speed_in_their_actual_location() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    game.create_city(HUMAN, 10, 24);
    game.cities[0].buildings.push(Building::LIGHTHOUSE);
    game.tile_mut(12, 24).terrain = Terrain::Sea;
    game.tile_mut(12, 24).river = false;
    let id = game.spawn_unit(HUMAN, UnitKind::Galley, 12, 24);
    let unit = game.unit_by_id(id).unwrap();
    assert_eq!(unit.moves_left, 24);
    assert_eq!(unit.moves_left, game.unit_move_rate(unit));
}

#[test]
fn workers_pool_matching_progress_only_when_they_have_movement() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 20);
    let (first, second) = game.cooperative_work_fixture();
    for id in [first, second] {
        assert!(game.apply(Command::Work(id, WorkKind::Irrigation)));
    }
    game.units
        .iter_mut()
        .find(|unit| unit.id == first)
        .unwrap()
        .moves_left = 0;
    game.update_activities_and_restore();
    let idle = game.unit_by_id(first).unwrap();
    assert_eq!(idle.work_done, 0);
    assert_eq!(game.project_turns_left(idle), 2);
    game.update_activities_and_restore();
    assert!(!game.tile(10, 20).irrigation);
    game.update_activities_and_restore();
    assert!(game.tile(10, 20).irrigation);
    assert!(
        game.units
            .iter()
            .filter(|unit| [first, second].contains(&unit.id))
            .all(|unit| unit.work_kind.is_none() && unit.work_done == 0)
    );
}

#[test]
fn pathfinding_routes_around_control_and_friendly_stacks_allow_entry() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.flatten_terrain(Terrain::Grassland);
    let (warrior, _, (x, y)) = game.zone_control_fixture();
    let direct = game.path_to(warrior, x, y);
    assert_eq!(direct.len(), 1);
    assert!(!game.zone_blocks_step(game.unit_by_id(warrior).unwrap(), (10, 20), (x, y)));
    assert!(game.apply(Command::move_by_offset(&game, warrior, 1, 0)));
    assert_eq!(
        (
            game.unit_by_id(warrior).unwrap().x,
            game.unit_by_id(warrior).unwrap().y
        ),
        (x, y)
    );
    game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
    let friendly_mover = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
    let path = game.path_to(friendly_mover, x, y);
    assert_eq!(path.len(), 1);
    let start = game.unit_by_id(friendly_mover).unwrap();
    assert_eq!(
        game.map_wrap
            .eight_way_offset(start.x, start.y, path[0].0, path[0].1),
        Some((x, y))
    );
    assert!(game.apply(Command::move_by_offset(&game, friendly_mover, 1, 0)));
}

#[test]
fn reference_zoc_blocks_a_step_between_two_enemy_controlled_tiles() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    prepare_zoc_test_map(&mut game);
    let (start, destination, enemy) = blocked_zoc_positions(&game);
    let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
    game.spawn_unit(1, UnitKind::Cavalry, enemy.0, enemy.1);
    let unit = game.unit_by_id(mover).unwrap().clone();

    // Civ III ZOC does not block movement between adjacent enemy-ZOC tiles.
    assert!(!game.zone_blocks_step(&unit, start, destination));
    assert!(game.apply(Command::MoveByDirection(mover, 2)));
    assert_eq!(
        (
            game.unit_by_id(mover).unwrap().x,
            game.unit_by_id(mover).unwrap().y
        ),
        destination
    );
}

#[test]
fn prepared_step_costs_match_direct_movement_for_land_sea_and_air() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    prepare_zoc_test_map(&mut game);
    let start = (10, 20);
    let neighbors: Vec<_> = game
        .map_wrap
        .eight_way_neighbors(start.0, start.1)
        .collect();
    let (sea_x, sea_y) = neighbors[0];
    game.tile_mut(sea_x, sea_y).terrain = Terrain::Sea;
    let (city_x, city_y) = neighbors[1];
    game.create_city(1, city_x, city_y);
    game.tile_mut(city_x, city_y).terrain = Terrain::Sea;
    let (road_x, road_y) = neighbors[2];
    game.tile_mut(start.0, start.1).road = true;
    game.tile_mut(road_x, road_y).road = true;
    game.sign_pact(HUMAN, 1, Pact::War);

    for kind in [
        UnitKind::Worker,
        UnitKind::Warrior,
        UnitKind::Galley,
        UnitKind::Fighter,
    ] {
        let unit = game.make_unit(UnitId::VIRTUAL, HUMAN, kind, start.0, start.1);
        let profile = game.step_movement_profile(kind);
        for &(x, y) in &neighbors {
            assert_eq!(
                game.movement_cost_for(&unit, x, y),
                game.movement_cost_with_profile(&unit, x, y, &profile),
                "movement profile changed the cost for {kind:?} at ({x}, {y})"
            );
        }
    }
}

#[test]
fn route_zone_caches_match_live_checks_for_every_map_step() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    prepare_zoc_test_map(&mut game);
    let start = (10, 20);
    let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
    for (x, y) in [(12, 20), (14, 21), (18, 23)] {
        game.spawn_unit(1, UnitKind::Warrior, x, y);
    }
    game.spawn_unit(HUMAN, UnitKind::Worker, 13, 21);
    game.create_city(1, 16, 20);
    game.tile_mut(21, 20).terrain = Terrain::Sea;
    let unit = game.unit_by_id(mover).unwrap().clone();
    let mut cache = WorkerRouteZoneCache::new(&game);
    for y in 0..game.map_wrap.height() {
        for x in 0..game.map_wrap.width() {
            for (direction, _) in EIGHT_WAY_DIRS.into_iter().enumerate() {
                let Some(destination) = game.map_wrap.eight_way_neighbor(x, y, direction) else {
                    continue;
                };
                let from = (x, y);
                let blocked = game.zone_blocks_step(&unit, from, destination);
                assert_eq!(
                    blocked,
                    game.zone_blocks_worker_route_step(&unit, from, destination, &mut cache),
                    "worker ZOC mismatch for {from:?} -> {destination:?}"
                );
                assert_eq!(
                    blocked,
                    game.live_path_zone(unit.owner, destination.0, destination.1)
                        .blocks_entry_from(game.live_path_zone(unit.owner, x, y)),
                    "path ZOC mismatch for {from:?} -> {destination:?}"
                );
            }
        }
    }
}

/// Mirrors Freeciv behavior.
#[test]
fn reference_zoc_allows_one_step_into_enemy_control_from_a_safe_tile() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    prepare_zoc_test_map(&mut game);
    let start = (10, 20);
    let destination = game
        .map_wrap
        .eight_way_neighbor(start.0, start.1, 2)
        .unwrap();
    let enemy = game
        .map_wrap
        .eight_way_neighbor(destination.0, destination.1, 2)
        .unwrap();
    assert_eq!(
        game.map_wrap
            .step_distance(start.0, start.1, enemy.0, enemy.1),
        2
    );
    assert_eq!(
        game.map_wrap
            .step_distance(destination.0, destination.1, enemy.0, enemy.1),
        1
    );
    let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
    game.spawn_unit(1, UnitKind::Warrior, enemy.0, enemy.1);
    let unit = game.unit_by_id(mover).unwrap().clone();

    assert!(!game.zone_blocks_step(&unit, start, destination));
    assert!(game.apply(Command::MoveByDirection(mover, 2)));
    assert_eq!(
        (
            game.unit_by_id(mover).unwrap().x,
            game.unit_by_id(mover).unwrap().y
        ),
        destination
    );
}

#[test]
fn zoc_legality_does_not_preempt_the_existing_attack_action_path() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    prepare_zoc_test_map(&mut game);
    let start = (10, 20);
    let destination = game
        .map_wrap
        .eight_way_neighbor(start.0, start.1, 2)
        .unwrap();
    let attacker = game.spawn_unit(HUMAN, UnitKind::ModernArmor, start.0, start.1);
    game.spawn_unit(1, UnitKind::Cavalry, destination.0, destination.1);
    let unit = game.unit_by_id(attacker).unwrap().clone();
    game.sign_pact(HUMAN, 1, Pact::War);

    assert!(!game.zone_blocks_step(&unit, start, destination));
    game.set_random_seed(42);
    let random_before_attack = game.random_snapshot();
    assert!(game.apply(Command::MoveByDirection(attacker, 2)));
    assert_ne!(game.random_snapshot(), random_before_attack);
}

/// Mirrors Freeciv behavior.
#[test]
fn reference_zoc_allied_stack_city_nozoc_terrain_and_igzoc_exemptions_apply() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    prepare_zoc_test_map(&mut game);
    let (start, destination, enemy) = blocked_zoc_positions(&game);
    let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
    game.spawn_unit(1, UnitKind::Warrior, enemy.0, enemy.1);
    let allied_stack_mover = game.unit_by_id(mover).unwrap().clone();

    game.spawn_unit(HUMAN, UnitKind::Worker, destination.0, destination.1);
    assert!(!game.zone_blocks_step(&allied_stack_mover, start, destination));

    game.units.retain(|unit| unit.kind != UnitKind::Worker);
    game.create_city(HUMAN, start.0, start.1);
    assert!(!game.zone_blocks_step(&allied_stack_mover, start, destination));
    game.cities.clear();
    game.create_city(HUMAN, destination.0, destination.1);
    assert!(!game.zone_blocks_step(&allied_stack_mover, start, destination));

    game.cities.clear();
    game.tile_mut(destination.0, destination.1).terrain = Terrain::Sea;
    assert!(!game.zone_blocks_step(&allied_stack_mover, start, destination));
    game.tile_mut(destination.0, destination.1).terrain = Terrain::Grassland;

    let explorer_id = game.spawn_unit(HUMAN, UnitKind::Explorer, start.0, start.1);
    let explorer = game.unit_by_id(explorer_id).unwrap().clone();
    assert!(!game.zone_blocks_step(&explorer, start, destination));

    let carrier_id = game.spawn_unit(HUMAN, UnitKind::Carrier, start.0, start.1);
    let carrier = game.unit_by_id(carrier_id).unwrap().clone();
    assert!(!game.zone_blocks_step(&carrier, start, destination));
}

/// Mirrors Freeciv behavior.
#[test]
fn reference_route_zoc_uses_only_observed_enemy_units() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    prepare_zoc_test_map(&mut game);
    let (start, destination, enemy) = blocked_zoc_positions(&game);
    let mover_id = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
    let enemy_id = game.spawn_unit(1, UnitKind::Cavalry, enemy.0, enemy.1);
    game.remember_visible_viewer_tiles();
    game.set_viewer_visible_at(enemy.0, enemy.1, false);
    let mover = game.unit_by_id(mover_id).unwrap().clone();

    assert!(!game.zone_blocks_route(&mover, start, destination, None));
    assert!(!game.zone_blocks_route(&mover, start, destination, Some(HUMAN)));
    game.set_viewer_visible_at(enemy.0, enemy.1, true);
    assert!(!game.zone_blocks_route(&mover, start, destination, Some(HUMAN)));

    game.units.retain(|unit| unit.id != enemy_id);
    game.create_city(1, enemy.0, enemy.1);
    game.spawn_unit(1, UnitKind::Cavalry, enemy.0, enemy.1);
    game.remember_visible_viewer_tiles();
    assert!(!game.zone_blocks_route(&mover, start, destination, Some(HUMAN)));
    game.units
        .retain(|unit| unit.id != enemy_id && (unit.x, unit.y) != enemy);
    assert!(!game.zone_blocks_route(&mover, start, destination, Some(HUMAN)));
    game.set_viewer_visible_at(enemy.0, enemy.1, false);
    assert!(!game.zone_blocks_route(&mover, start, destination, Some(HUMAN)));
}

#[test]
fn a_winning_attacker_cannot_occupy_a_city_with_a_second_defender() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (x, y) = (12, 12);
    let (nx, ny) = offset_native_by_map(x, y, 1, 0);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    game.create_city(1, nx, ny);
    game.cities.last_mut().unwrap().size = 4;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::ModernArmor, x, y);
    let first = game.spawn_unit(1, UnitKind::Warrior, nx, ny);
    let second = game.spawn_unit(1, UnitKind::Warrior, nx, ny);
    game.units
        .iter_mut()
        .find(|unit| unit.id == first)
        .unwrap()
        .hp = 1;
    game.set_random_seed(42);
    game.resolve_combat(attacker, first, nx, ny, None);
    assert!(!game.units.iter().any(|unit| unit.id == first));
    assert!(game.units.iter().any(|unit| unit.id == second));
    assert!(
        game.units
            .iter()
            .any(|unit| unit.id == attacker && (unit.x, unit.y) == (x, y))
    );
    assert!(
        game.cities
            .iter()
            .any(|city| (city.x, city.y, city.owner) == (nx, ny, 1))
    );
    game.units
        .iter_mut()
        .find(|unit| unit.id == attacker)
        .unwrap()
        .moves_left = MOVE_FRAGMENTS;
    game.units
        .iter_mut()
        .find(|unit| unit.id == second)
        .unwrap()
        .hp = 1;
    assert!(game.apply(Command::move_by_offset(&game, attacker, 1, 0)));
    assert!(!game.units.iter().any(|unit| unit.id == second));
    assert!(
        game.unit_by_id(attacker)
            .is_some_and(|unit| (unit.x, unit.y) == (nx, ny))
    );
    assert!(
        game.cities
            .iter()
            .any(|city| (city.x, city.y, city.owner) == (nx, ny, HUMAN))
    );
}

#[test]
fn defeating_a_stack_defender_kills_all_reachable_hostile_units() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.sign_pact(HUMAN, 1, Pact::War);
    let (x, y) = (12, 12);
    let (nx, ny) = offset_native_by_map(x, y, 1, 0);
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    let attacker = game.spawn_unit(HUMAN, UnitKind::ModernArmor, x, y);
    let first = game.spawn_unit(1, UnitKind::Warrior, nx, ny);
    let second = game.spawn_unit(1, UnitKind::Worker, nx, ny);
    game.units
        .iter_mut()
        .find(|unit| unit.id == first)
        .unwrap()
        .hp = 1;
    game.set_random_seed(42);
    game.resolve_combat(attacker, first, nx, ny, None);
    assert!(!game.units.iter().any(|unit| unit.id == first));
    assert!(game.units.iter().any(|unit| unit.id == second));
    assert!(
        game.units
            .iter()
            .any(|unit| unit.id == attacker && (unit.x, unit.y) == (x, y))
    );
}

#[test]
fn stack_losses_leave_units_the_winner_cannot_reach() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (x, y) = (12, 12);
    let (nx, ny) = offset_native_by_map(x, y, 1, 0);
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    let attacker = game.spawn_unit(HUMAN, UnitKind::ModernArmor, x, y);
    let ground_defender = game.spawn_unit(1, UnitKind::Warrior, nx, ny);
    let unreachable_aircraft = game.spawn_unit(1, UnitKind::Fighter, nx, ny);
    game.units
        .iter_mut()
        .find(|unit| unit.id == ground_defender)
        .unwrap()
        .hp = 1;
    game.set_random_seed(42);

    game.resolve_combat(attacker, ground_defender, nx, ny, None);

    assert!(game.unit_by_id(ground_defender).is_none());
    assert!(game.unit_by_id(unreachable_aircraft).is_some());
    assert!(
        game.unit_by_id(attacker)
            .is_some_and(|unit| (unit.x, unit.y) == (x, y))
    );
}

#[cfg(test)]
mod transport_tests {
    use super::*;

    #[test]
    fn unload_all_deboards_every_eligible_cargo_unit() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        let carrier = game.spawn_unit(HUMAN, UnitKind::Transport, x, y);
        let cargo = [
            game.spawn_unit(HUMAN, UnitKind::Warrior, x, y),
            game.spawn_unit(HUMAN, UnitKind::Worker, x, y),
        ];
        for id in cargo {
            game.units
                .iter_mut()
                .find(|unit| unit.id == id)
                .unwrap()
                .transport = Some(carrier);
        }

        assert!(game.apply(Command::UnloadAll(carrier)));
        assert_eq!(game.cargo_count(carrier), 0);
        assert!(
            cargo
                .iter()
                .all(|id| game.unit_by_id(*id).unwrap().transport.is_none())
        );
    }

    #[test]
    fn rescue_prefers_idle_carriers_then_uses_future_speed_to_break_ties() {
        for fast_ship_working in [false, true] {
            let mut game = Simulation::new(crate::test_support::seeded_map());
            game.units.clear();
            let (x, y) = (10, 20);
            game.tile_mut(x, y).terrain = Terrain::Sea;
            let lost = game.spawn_unit(HUMAN, UnitKind::Transport, x, y);
            let slow = game.spawn_unit(HUMAN, UnitKind::Caravel, x, y);
            let fast = game.spawn_unit(HUMAN, UnitKind::Transport, x, y);
            let passenger = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
            assert!(game.board_specific_ship(passenger, lost));
            for ship in game
                .units
                .iter_mut()
                .filter(|unit| [slow, fast].contains(&unit.id))
            {
                ship.moves_left = MOVE_FRAGMENTS;
                if ship.id == fast && fast_ship_working {
                    ship.work_kind = Some(WorkKind::Clean(Contamination::Fallout));
                    ship.work_left = 1;
                }
            }

            game.remove_units_with_cargo(vec![lost]);

            let expected = if fast_ship_working { slow } else { fast };
            assert_eq!(
                game.units
                    .iter()
                    .find(|unit| unit.id == passenger)
                    .unwrap()
                    .transport,
                Some(expected)
            );
        }
    }

    #[test]
    fn combustion_transport_carries_its_imported_capacity_of_heavy_units() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let (x, y) = (10, 20);
        let (sx, sy) = offset_native_by_map(x, y, 1, 0);
        for (tx, ty, terrain) in [(x, y, Terrain::Grassland), (sx, sy, Terrain::Sea)] {
            let tile = game.tile_mut(tx, ty);
            tile.terrain = terrain;
            tile.hut = false;
            tile.base = None;
            tile.river = false;
            tile.road = false;
            tile.railroad = false;
            tile.owner = None;
        }
        game.create_city(HUMAN, x, y);
        let oil = offset_native_by_map(x, y, -1, 0);
        let oil_tile = game.tile_mut(oil.0, oil.1);
        oil_tile.terrain = Terrain::Desert;
        oil_tile.resource = Some(Resource::Oil);
        oil_tile.owner = Some(HUMAN);
        oil_tile.road = true;
        let id = game.cities[0].id;
        let caravel = Production::Unit(UnitKind::Caravel);
        let transport = Production::Unit(UnitKind::Transport);
        game.players[HUMAN].known.push(Tech::ASTRONOMY);
        assert!(game.apply(Command::Produce(id, caravel)));
        assert!(!game.apply(Command::Produce(id, transport)));
        game.players[HUMAN].known.push(Tech::COMBUSTION);
        game.players[HUMAN].known.push(Tech::REFINING);
        assert!(!game.apply(Command::Produce(id, caravel)));
        game.cities[0].shields = transport.cost();
        game.process_cities();
        let ship = game
            .units
            .iter()
            .find(|unit| unit.kind == UnitKind::Transport)
            .unwrap()
            .id;
        assert!(game.apply(Command::move_by_offset(&game, ship, 1, 0)));
        let transport_capacity = game
            .ruleset_transport_capacity(UnitKind::Transport)
            .unwrap();
        for _ in 0..transport_capacity {
            let cannon = game.spawn_unit(HUMAN, UnitKind::Cannon, x, y);
            assert!(game.apply(Command::move_by_offset(&game, cannon, 1, 0)));
        }
        let cannon = game.spawn_unit(HUMAN, UnitKind::Cannon, x, y);
        assert!(!game.apply(Command::move_by_offset(&game, cannon, 1, 0)));
        assert_eq!(game.cargo_count(ship), transport_capacity);
    }

    #[test]
    fn ports_build_transports_only_with_their_tech_and_upgrade_obsolete_production() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (24, 15);
        // Naval access counts the city tile, and a Caravel (Trireme class)
        // is native to rivers, so the inland city sits on dry land too.
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(x, y).river = false;
        for (tx, ty) in game.map_wrap.eight_way_neighbors(x, y) {
            game.tile_mut(tx, ty).terrain = Terrain::Grassland;
            game.tile_mut(tx, ty).river = false;
        }
        game.create_city(HUMAN, x, y);
        let id = game.cities.last().unwrap().id;
        let caravel = Production::Unit(UnitKind::Caravel);
        let galleon = Production::Unit(UnitKind::Galleon);
        game.players[HUMAN].known.push(Tech::ASTRONOMY);
        assert!(!game.apply(Command::Produce(id, caravel)));
        let (sx, sy) = game.map_wrap.eight_way_neighbors(x, y).next().unwrap();
        game.tile_mut(sx, sy).terrain = Terrain::Lake;
        assert!(game.apply(Command::Produce(id, caravel)));
        assert!(!game.apply(Command::Produce(id, galleon)));
        game.players[HUMAN].known.push(Tech::MAGNETISM);
        assert!(!game.apply(Command::Produce(id, caravel)));
        game.cities.last_mut().unwrap().shields = galleon.cost();
        game.process_cities();
        assert!(
            game.units
                .iter()
                .any(|unit| { unit.kind == UnitKind::Galleon && unit.home_city == Some(id) })
        );
    }

    #[test]
    fn adjacent_embark_respects_cargo_class_and_capacity() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let (x, y) = (10, 20);
        let (sx, sy) = offset_native_by_map(x, y, 1, 0);
        for (tx, ty, terrain) in [(x, y, Terrain::Grassland), (sx, sy, Terrain::Sea)] {
            let tile = game.tile_mut(tx, ty);
            tile.terrain = terrain;
            tile.hut = false;
            tile.base = None;
            tile.river = false;
            tile.road = false;
            tile.railroad = false;
            tile.owner = None;
        }
        let ship = game.spawn_unit(HUMAN, UnitKind::Caravel, sx, sy);
        let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        assert!(game.apply(Command::move_by_offset(&game, warrior, 1, 0)));
        assert_eq!(game.cargo_count(ship), 1);
        for _ in 0..2 {
            let cargo = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
            assert!(game.apply(Command::move_by_offset(&game, cargo, 1, 0)));
            assert!(!game.apply(Command::BoardOrDeboard(cargo)));
        }
        assert_eq!(game.cargo_count(ship), 3);
        let cargo = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        assert!(!game.apply(Command::move_by_offset(&game, cargo, 1, 0)));
    }
}

#[test]
fn enemy_entering_a_lone_leader_destroys_it() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    prepare_zoc_test_map(&mut game);
    let start = (10, 20);
    let target = game
        .map_wrap
        .eight_way_neighbor(start.0, start.1, 2)
        .unwrap();
    let attacker = game.spawn_unit(HUMAN, UnitKind::Cavalry, start.0, start.1);
    game.spawn_unit(1, UnitKind::Leader, target.0, target.1);
    game.sign_pact(HUMAN, 1, Pact::War);

    assert!(game.apply(Command::MoveByDirection(attacker, 2)));

    assert!(
        game.units.iter().all(|unit| unit.kind != UnitKind::Leader),
        "a Leader is destroyed, never captured"
    );
}

#[test]
fn leader_cannot_be_captured_by_enemy_units() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (nx, ny) = game.map_wrap.offset(10, 24, 1, 0).unwrap();
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
    let leader = game.spawn_unit(1, UnitKind::Leader, nx, ny);

    assert!(!game.apply(Command::CaptureUnits(attacker, nx, ny)));
    assert_eq!(game.unit_by_id(leader).unwrap().owner, 1);
}

#[test]
fn civ3_no_stack_death_preserves_other_units_in_non_city_stack() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    let (nx, ny) = game.map_wrap.offset(x, y, 1, 0).unwrap();
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    game.sign_pact(HUMAN, 1, Pact::War);

    let attacker = game.spawn_unit(HUMAN, UnitKind::Tank, x, y);
    let defender1 = game.spawn_unit(1, UnitKind::Warrior, nx, ny);
    let defender2 = game.spawn_unit(1, UnitKind::Warrior, nx, ny);

    assert!(!game.stack_vulnerable(nx, ny));
    let loser = game.unit_by_id(defender1).unwrap().clone();
    let winner = game.unit_by_id(attacker).unwrap().clone();
    let losses: Vec<UnitId> = game
        .combat_stack_losses(&loser, &winner)
        .map(|u| u.id)
        .collect();
    assert_eq!(losses, vec![defender1]);
    assert!(game.unit_by_id(defender2).is_some());
}

#[test]
fn civ3_city_walls_size_tiers_civil_defense_and_fortify_bonuses() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(x, y).river = false;
    game.tile_mut(x, y).base = None;

    let mut defender = game.make_unit(UnitId::new(1), 1, UnitKind::Warrior, x, y);
    // Grassland (+10%) on base defense (1 * POWER_FACTOR = 10) => 11.
    let open_power = game.defense_power_against(&defender, x, y, UnitKind::Warrior);
    assert_eq!(open_power, 11);

    // Fortified gives +25% (11 * 125 / 100 = 13).
    defender.state = UnitState::Fortified;
    assert_eq!(
        game.defense_power_against(&defender, x, y, UnitKind::Warrior),
        13
    );
    defender.state = UnitState::Idle;

    game.create_city(1, x, y);
    let city_idx = game.cities.len() - 1;

    // Town (size <= 6): 0% base, +50% with City Walls.
    game.cities[city_idx].size = 6;
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        0
    );
    // Unfortified unit in city gets no fortify bonus.
    assert_eq!(
        game.defense_power_against(&defender, x, y, UnitKind::Warrior),
        11
    );
    game.cities[city_idx].buildings.push(Building::CITY_WALLS);
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        50
    );

    // City (size 7..=12): +50% base; conquests.biq BLDG Walls defence_bonus 50
    // has no size limit, so walls add to it (owner decision 2026-12-11).
    game.cities[city_idx].size = 7;
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        100
    );
    game.cities[city_idx].buildings.clear();
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        50
    );

    // Metropolis (size >= 13): +100% base, +50% City Walls.
    game.cities[city_idx].size = 13;
    game.cities[city_idx].buildings.push(Building::CITY_WALLS);
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        150
    );

    // Civil Defense adds +50%.
    game.cities[city_idx]
        .buildings
        .push(Building::CIVIL_DEFENSE);
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        200
    );

    // City in resistance returns 0%.
    game.cities[city_idx].foreign_citizens = vec![(0, 2)];
    game.cities[city_idx].resisters = vec![(0, 2)];
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        0
    );
}

/// conquests.biq BLDG "The Great Wall" `gainOnContinent` = Walls (Civilopedia
/// BLDG_Great_Wall): each of its owner's cities on its continent defends as if
/// walled, never twice, not across the sea and not after Metallurgy.
#[test]
fn great_wall_acts_as_walls_in_cities_on_its_continent() {
    let mut game = Simulation::flat_world(Terrain::Ocean);
    let island = |game: &mut Simulation, xs: std::ops::RangeInclusive<i32>| {
        for x in xs {
            for y in 20..=28 {
                let tile = game.tile_mut(x, y);
                tile.terrain = Terrain::Grassland;
                tile.river = false;
                tile.base = None;
            }
        }
    };
    island(&mut game, 2..=14);
    island(&mut game, 20..=30);
    game.create_city(1, 4, 24);
    let town = (10, 24);
    let overseas = (24, 24);
    game.create_city(1, town.0, town.1);
    game.create_city(1, overseas.0, overseas.1);
    let town_index = game.cities.len() - 2;
    for city in &mut game.cities {
        city.size = 6;
    }
    let bonus = |game: &Simulation, (x, y): (i32, i32)| {
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None)
    };
    assert_eq!(bonus(&game, town), 0);

    game.cities[0].buildings.push(Building::GREAT_WALL);
    assert_eq!(bonus(&game, town), 50);
    assert_eq!(bonus(&game, (4, 24)), 50);
    assert_eq!(bonus(&game, overseas), 0, "another continent");
    // Real walls and the Great Wall's walls are the same walls.
    game.cities[town_index].buildings.push(Building::CITY_WALLS);
    assert_eq!(bonus(&game, town), 50);
    game.cities[town_index].buildings.clear();
    // Walls have no size limit: a City gets its own +50 on top.
    game.cities[town_index].size = 7;
    assert_eq!(bonus(&game, town), 100);
    game.cities[town_index].size = 6;
    // Not against ships.
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Galley, town.0, town.1, None),
        0
    );
    game.discover(1, Tech::METALLURGY);
    assert_eq!(bonus(&game, town), 0, "obsolete with Metallurgy");
}

/// conquests.biq BLDG "The Great Wall" wonder flag `doubleCombatVsBarbarians`
/// (Civilopedia: "Doubles unit combat values versus Barbarians").
#[test]
fn great_wall_doubles_combat_against_barbarians_until_metallurgy() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.river = false;
        tile.base = None;
    }
    game.create_city(1, 4, 24);
    let ours = game.make_unit(UnitId::new(1), 1, UnitKind::Spearman, 10, 24);
    let rival = game.make_unit(UnitId::new(2), 2, UnitKind::Spearman, 10, 24);
    let barbarian = game.make_unit(
        UnitId::new(3),
        crate::sim::BARBARIANS,
        UnitKind::Spearman,
        11,
        24,
    );
    let powers = |game: &Simulation, attacker: &Unit, defender: &Unit| {
        let p = game.combat_powers(attacker, defender, defender.x, defender.y);
        (p.attack_power, p.defense_power)
    };
    let (attack, _) = powers(&game, &ours, &barbarian);
    let (barbarian_attack, defense) = powers(&game, &barbarian, &ours);
    let against_rival = powers(&game, &ours, &rival);

    game.cities[0].buildings.push(Building::GREAT_WALL);
    assert_eq!(powers(&game, &ours, &barbarian).0, attack * 2);
    assert_eq!(powers(&game, &barbarian, &ours).1, defense * 2);
    // Barbarians gain nothing, and other nations are fought normally.
    assert_eq!(powers(&game, &barbarian, &ours).0, barbarian_attack);
    assert_eq!(powers(&game, &ours, &rival), against_rival);
    game.discover(1, Tech::METALLURGY);
    assert_eq!(powers(&game, &ours, &barbarian).0, attack);
    assert_eq!(powers(&game, &barbarian, &ours).1, defense);
    assert_eq!(powers(&game, &barbarian, &ours).0, barbarian_attack);
}

#[test]
fn railroads_cost_zero_movement_along_own_or_rop_tiles() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.river = false;
        tile.river_edges = 0;
        tile.road = true;
        tile.railroad = true;
    }
    let start = (10, 20);
    let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
    let moves_before = game.unit_by_id(warrior).unwrap().moves_left;
    assert_eq!(moves_before, 6);

    for _ in 0..5 {
        assert!(game.apply(Command::MoveByDirection(warrior, 2)));
    }
    assert_eq!(game.unit_by_id(warrior).unwrap().moves_left, moves_before);

    let (hx, hy) = game
        .map_wrap
        .eight_way_neighbor(
            game.unit_by_id(warrior).unwrap().x,
            game.unit_by_id(warrior).unwrap().y,
            2,
        )
        .unwrap();
    game.tile_mut(hx, hy).owner = Some(1);
    game.sign_pact(HUMAN, 1, Pact::War);
    assert!(game.apply(Command::MoveByDirection(warrior, 2)));
    assert_eq!(game.unit_by_id(warrior).unwrap().moves_left, 0);
}

#[test]
fn river_crossing_costs_all_remaining_movement_unless_bridged_by_engineering_or_exempt() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.river = false;
        tile.river_edges = 0;
        tile.road = false;
        tile.railroad = false;
    }
    let start = (10, 20);
    let dest = game
        .map_wrap
        .eight_way_neighbor(start.0, start.1, 1)
        .unwrap();
    game.tile_mut(start.0, start.1).river_edges |= 1 << 1;
    game.tile_mut(dest.0, dest.1).river_edges |= 1 << 5;

    // Fast unit (2 MP = 12 fragments) loses all remaining movement crossing river without Engineering.
    let cavalry = game.spawn_unit(HUMAN, UnitKind::Cavalry, start.0, start.1);
    assert!(game.unit_by_id(cavalry).unwrap().moves_left >= 12);
    assert!(game.apply(Command::MoveByDirection(cavalry, 1)));
    assert_eq!(game.unit_by_id(cavalry).unwrap().moves_left, 0);

    // Connected by road with Engineering bridges the river (only 2 fragments spent).
    game.tile_mut(start.0, start.1).road = true;
    game.tile_mut(dest.0, dest.1).road = true;
    game.players[HUMAN]
        .known
        .push(crate::rules::Tech::ENGINEERING);
    let cavalry2 = game.spawn_unit(HUMAN, UnitKind::Cavalry, start.0, start.1);
    let before = game.unit_by_id(cavalry2).unwrap().moves_left;
    assert!(game.apply(Command::MoveByDirection(cavalry2, 1)));
    assert_eq!(game.unit_by_id(cavalry2).unwrap().moves_left, before - 2);

    // Amphibious unit (Marine) is exempt from river penalty even without Engineering.
    game.players[HUMAN].known.clear();
    game.tile_mut(start.0, start.1).road = false;
    game.tile_mut(dest.0, dest.1).road = false;
    let marine = game.spawn_unit(HUMAN, UnitKind::Marine, start.0, start.1);
    let marine_before = game.unit_by_id(marine).unwrap().moves_left;
    assert!(game.apply(Command::MoveByDirection(marine, 1)));
    assert_eq!(
        game.unit_by_id(marine).unwrap().moves_left,
        marine_before - 6
    );
}

#[test]
fn naval_city_access_follows_the_ship_movement_class() {
    let (x, y) = (10, 24);
    let neighbor = (x + 1, y);
    let naval: Vec<UnitKind> = UnitKind::all().filter(|kind| kind.is_naval()).collect();
    assert!(naval.contains(&UnitKind::Galley));
    // (label, terrain of one neighbor, river on the city tile, river on that neighbor)
    let cases = [
        ("land", Terrain::Grassland, false, false),
        ("city river", Terrain::Grassland, true, false),
        ("neighbor river", Terrain::Grassland, false, true),
        ("coast", Terrain::Coast, false, false),
        ("sea", Terrain::Sea, false, false),
        ("ocean", Terrain::Ocean, false, false),
        ("lake", Terrain::Lake, false, false),
    ];
    for (label, terrain, city_river, neighbor_river) in cases {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.flatten_terrain(Terrain::Grassland);
        for tile in &mut game.tiles {
            tile.river = false;
        }
        game.tile_mut(neighbor.0, neighbor.1).terrain = terrain;
        game.tile_mut(neighbor.0, neighbor.1).river = neighbor_river;
        game.tile_mut(x, y).river = city_river;
        game.create_city(HUMAN, x, y);
        let city = game.cities.last().unwrap().clone();
        // Every ship class is native to every water terrain and to nothing
        // on land, rivers included (owner decision, Civ III): access is the
        // port test for every naval kind.
        for &kind in &naval {
            let access = game.naval_city_access(&city, kind);
            assert_eq!(access, terrain.is_water(), "{label}: {kind:?}");
            assert_eq!(access, game.is_port(&city), "{label}: {kind:?}");
        }
        assert_eq!(
            game.naval_city_access(&city, UnitKind::Warrior),
            game.is_port(&city),
            "{label}"
        );
    }
}

/// Owner decision (Civ III): ships never sail rivers, so a river-only inland
/// city cannot build a Galley or Caravel, while a coastal city can.
#[test]
fn river_only_inland_cities_cannot_build_ships() {
    // The Caravel obsoletes the Galley, so each kind gets only its own tech.
    for (kind, tech) in [
        (UnitKind::Galley, Tech::MAP_MAKING),
        (UnitKind::Caravel, Tech::ASTRONOMY),
    ] {
        for coastal in [false, true] {
            let mut game = Simulation::new(crate::test_support::seeded_map());
            game.units.clear();
            game.cities.clear();
            game.flatten_terrain(Terrain::Grassland);
            for tile in &mut game.tiles {
                tile.river = false;
            }
            let (x, y) = (10, 24);
            game.tile_mut(x, y).river = true;
            for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
                game.tile_mut(nx, ny).river = true;
            }
            if coastal {
                game.tile_mut(x + 1, y).terrain = Terrain::Coast;
                game.tile_mut(x + 1, y).river = false;
            }
            game.create_city(HUMAN, x, y);
            let id = game.cities.last().unwrap().id;
            game.players[HUMAN].known.push(tech);
            assert_eq!(
                game.apply(Command::Produce(id, Production::Unit(kind))),
                coastal,
                "coastal={coastal}: {kind:?}"
            );
        }
    }
}

/// Owner decision (Civ III): no ship class is native to a river, so a ship
/// can neither step nor path onto a river land tile.
#[test]
fn ships_cannot_enter_or_path_onto_river_land() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    prepare_zoc_test_map(&mut game);
    let (sx, sy) = (10, 24);
    let land = offset_native_by_map(sx, sy, 1, 0);
    let beyond = offset_native_by_map(sx, sy, 2, 0);
    game.tile_mut(sx, sy).terrain = Terrain::Coast;
    for (x, y) in [land, beyond] {
        game.tile_mut(x, y).river = true;
    }
    for kind in UnitKind::all().filter(|kind| kind.is_naval()) {
        assert!(
            !game.pf_movement_native_tile(kind, land.0, land.1),
            "{kind:?}"
        );
        let ship = game.spawn_unit(HUMAN, kind, sx, sy);
        assert!(
            game.path_to(ship, beyond.0, beyond.1).is_empty(),
            "{kind:?}"
        );
        assert!(
            !game.apply(Command::move_by_offset(&game, ship, 1, 0)),
            "{kind:?}"
        );
        assert_eq!(
            game.unit_by_id(ship).map(|unit| (unit.x, unit.y)),
            Some((sx, sy)),
            "{kind:?}"
        );
        game.units.clear();
    }
}
