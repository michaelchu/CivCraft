//! Regression tests for the behavior of the parent module.

use super::*;

use crate::rules::unit_capabilities::Capability;
use crate::sim::UnitId;
use crate::sim::diplomacy::record::Deed;
use crate::sim::military::fight::{ODDS_SCALE, round_odds};
use crate::sim::{
    Base, Building, Command, Government, MOVE_FRAGMENTS, POWER_FACTOR, Pact, Production, Resource,
    Tech, offset_native_by_map,
};

fn keep_alive(game: &mut Simulation, owners: &[usize]) {
    for (idx, &owner) in owners.iter().enumerate() {
        game.spawn_unit(owner, UnitKind::Settler, 1 + idx as i32 * 2, 1);
    }
}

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

#[test]
fn completion_clears_the_crew_and_refill_is_independent() {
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
    let game = Simulation::flat_world(Terrain::Grassland);
    assert!(game.combat_target_reachable(UnitKind::Warrior, UnitKind::Worker, 10, 20));
    assert!(!game.combat_target_reachable(UnitKind::Warrior, UnitKind::Fighter, 10, 20));
    assert!(game.combat_target_reachable(UnitKind::Fighter, UnitKind::Warrior, 10, 20));
    assert!(!game.combat_target_reachable(UnitKind::StealthFighter, UnitKind::Fighter, 10, 20));
    assert!(game.combat_target_reachable(UnitKind::Fighter, UnitKind::Fighter, 10, 20));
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

    // A Leader does not defend; it is there to be taken.
    assert_eq!(game.best_defender_id(&attacker, 11, 24), None);
    assert_eq!(game.attack_target_id(&attacker, 11, 24), Some(defender));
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

/// Two enemy units on one tile of a flat world and the unit attacking them.
fn defender_choice(
    first: (UnitKind, i32),
    second: (UnitKind, i32),
) -> (Simulation, Unit, [UnitId; 2], (i32, i32)) {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.sign_pact(HUMAN, 1, Pact::War);
    let at = (11, 24);
    let attacker = game.spawn_unit(HUMAN, UnitKind::ModernArmor, 10, 24);
    let ids = [first, second].map(|(kind, hp)| {
        let id = game.spawn_unit(1, kind, at.0, at.1);
        game.units.iter_mut().find(|unit| unit.id == id).unwrap().hp = hp;
        id
    });
    let attacker = game.unit_by_id(attacker).unwrap().clone();
    (game, attacker, ids, at)
}

#[test]
fn the_defender_is_the_unit_with_the_most_defense_times_hit_points() {
    // A Pikeman at 1 hit point scores 3, a Spearman at 3 scores 6.
    let (mut game, attacker, [pikeman, spearman], at) =
        defender_choice((UnitKind::Pikeman, 1), (UnitKind::Spearman, 3));
    let best = |game: &Simulation| game.best_defender_id(&attacker, at.0, at.1);
    assert_eq!(best(&game), Some(spearman));
    for (id, hp) in [(pikeman, 2), (spearman, 3)] {
        game.units.iter_mut().find(|unit| unit.id == id).unwrap().hp = hp;
    }
    // Both 6: a fortified unit counts 25% more.
    for fortified in [pikeman, spearman] {
        for unit in &mut game.units {
            unit.state = if unit.id == fortified {
                UnitState::Fortified
            } else {
                UnitState::Idle
            };
        }
        assert_eq!(best(&game), Some(fortified));
    }
}

#[test]
fn a_defender_tie_goes_to_the_weaker_attacker_and_then_the_first_in_the_stack() {
    // Defense 1 both; the Archer's attack 2 is the greater loss.
    let (game, attacker, [_, warrior], at) =
        defender_choice((UnitKind::Archer, 3), (UnitKind::Warrior, 3));
    assert_eq!(game.best_defender_id(&attacker, at.0, at.1), Some(warrior));
    let (game, attacker, [warrior, _], at) =
        defender_choice((UnitKind::Warrior, 3), (UnitKind::Archer, 3));
    assert_eq!(game.best_defender_id(&attacker, at.0, at.1), Some(warrior));
    let (game, attacker, _, at) = defender_choice((UnitKind::Warrior, 3), (UnitKind::Warrior, 3));
    assert_eq!(
        game.best_defender_id(&attacker, at.0, at.1),
        game.tile_units_ordered(at.0, at.1)
            .next()
            .map(|unit| unit.id)
    );
}

#[test]
fn units_without_a_defense_never_defend() {
    let (game, attacker, [_, warrior], at) =
        defender_choice((UnitKind::Catapult, 3), (UnitKind::Warrior, 1));
    assert_eq!(game.best_defender_id(&attacker, at.0, at.1), Some(warrior));
    let (game, attacker, [first, second], at) =
        defender_choice((UnitKind::Settler, 3), (UnitKind::Catapult, 3));
    assert_eq!(game.best_defender_id(&attacker, at.0, at.1), None);
    let target = game.attack_target_id(&attacker, at.0, at.1);
    assert!(target == Some(first) || target == Some(second));
}

#[test]
fn a_unit_attacks_once_a_turn_unless_it_has_blitz() {
    for (kind, attacks) in [(UnitKind::Cavalry, 1), (UnitKind::ModernArmor, 2)] {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        keep_alive(&mut game, &[HUMAN, 1]);
        game.sign_pact(HUMAN, 1, Pact::War);
        let id = game.spawn_unit(HUMAN, kind, 10, 24);
        let mut fought = 0;
        for _ in 0..2 {
            let (x, y) = {
                let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
                unit.hp = 100;
                (unit.x, unit.y)
            };
            let target = game.map_wrap.eight_way_neighbor(x, y, 2).unwrap();
            let enemy = game.spawn_unit(1, UnitKind::Warrior, target.0, target.1);
            game.units.iter_mut().find(|u| u.id == enemy).unwrap().hp = 1;
            fought += i32::from(game.try_move_unit(id, 2) == MoveResult::Fought);
        }
        assert_eq!(fought, attacks, "{kind:?}");
        assert!(game.unit_by_id(id).unwrap().moves_left > 0);
        // It may still move, and attack again next turn.
        assert_eq!(game.try_move_unit(id, 6), MoveResult::Moved, "{kind:?}");
        game.restore_player_units(HUMAN);
        assert!(!game.unit_by_id(id).unwrap().attacked);
    }
}

#[test]
fn an_armed_unit_walking_in_captures_what_cannot_defend() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.players[HUMAN].known = Tech::all().collect();
    game.sign_pact(HUMAN, 1, Pact::War);
    let at = game.map_wrap.eight_way_neighbor(10, 24, 2).unwrap();
    let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
    let settler = game.spawn_unit(1, UnitKind::Settler, at.0, at.1);
    let catapult = game.spawn_unit(1, UnitKind::Catapult, at.0, at.1);
    let leader = game.spawn_unit(1, UnitKind::Leader, at.0, at.1);
    let explorer = game.spawn_unit(HUMAN, UnitKind::Explorer, 10, 24);
    assert_eq!(
        game.try_move_unit(explorer, 2),
        MoveResult::Blocked,
        "an unarmed unit captures nothing"
    );
    assert_eq!(game.try_move_unit(warrior, 2), MoveResult::Moved);
    let unit = game.unit_by_id(warrior).unwrap();
    assert_eq!((unit.x, unit.y), at);
    assert!(!unit.attacked, "walking in is no attack");
    // A Settler becomes two Workers of its old nationality, the Catapult
    // changes hands and the Leader dies.
    let mut taken: Vec<_> = game
        .tile_units_ordered(at.0, at.1)
        .filter(|unit| unit.id != warrior)
        .map(|unit| (unit.owner, unit.kind, unit.nationality))
        .collect();
    taken.sort_by_key(|&(_, kind, _)| kind.index());
    let mut expected = vec![
        (HUMAN, UnitKind::Worker, 1),
        (HUMAN, UnitKind::Worker, 1),
        (HUMAN, UnitKind::Catapult, 1),
    ];
    expected.sort_by_key(|&(_, kind, _): &(usize, UnitKind, usize)| kind.index());
    assert_eq!(taken, expected);
    for gone in [settler, catapult, leader] {
        assert!(game.unit_by_id(gone).is_none_or(|unit| unit.owner != 1));
    }
    assert_eq!(
        game.notifications
            .last()
            .unwrap()
            .script
            .as_ref()
            .unwrap()
            .tag,
        "THEIRUNITSCAPTURED"
    );
}

#[test]
fn a_winner_moves_in_unless_a_unit_there_can_still_defend() {
    for (left, moves_in) in [(UnitKind::Worker, true), (UnitKind::Warrior, false)] {
        let (mut game, attacker, [first, second], at) =
            defender_choice((UnitKind::Infantry, 1), (left, 3));
        keep_alive(&mut game, &[HUMAN, 1]);
        game.units
            .iter_mut()
            .find(|unit| unit.id == attacker.id)
            .unwrap()
            .hp = 100;
        // In a city a stack does not die with its defender.
        game.create_city(1, at.0, at.1);
        game.cities.last_mut().unwrap().size = 3;
        game.resolve_combat(attacker.id, first, at.0, at.1, None);
        assert!(game.unit_by_id(first).is_none());
        let unit = game.unit_by_id(attacker.id).unwrap();
        assert_eq!((unit.x, unit.y) == at, moves_in, "{left:?}");
        assert_eq!(
            game.city_at(at.0, at.1).map(|city| city.owner == HUMAN),
            Some(moves_in)
        );
        if !moves_in {
            assert_eq!(game.unit_by_id(second).unwrap().owner, 1);
        }
    }
}

#[test]
fn barbarians_destroy_what_they_would_capture() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let at = game.map_wrap.eight_way_neighbor(10, 24, 2).unwrap();
    let raider = game.spawn_unit(crate::sim::BARBARIANS, UnitKind::Warrior, 10, 24);
    let worker = game.spawn_unit(1, UnitKind::Worker, at.0, at.1);
    assert_eq!(game.try_move_unit(raider, 2), MoveResult::Moved);
    assert!(game.unit_by_id(worker).is_none());
    assert_eq!(game.units.len(), 1);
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
    // Civ III exception: aircraft do not defend against ground attacks, and
    // capturing the undefended city destroys them.
    let fighter = game.spawn_unit(1, UnitKind::Fighter, x + 1, y);
    assert_eq!(game.best_defender_id(&attacker, x + 1, y), None);
    assert!(game.apply(Command::MoveByDirection(ground, 2)));
    assert_eq!(game.city_at(x + 1, y).unwrap().owner, HUMAN);
    assert!(game.unit_by_id(fighter).is_none());
    assert!(game.unit_by_id(heli).is_none());
}

#[test]
fn native_workers_can_be_captured_without_foreign_unit_aliases() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    keep_alive(&mut game, &[HUMAN, 1]);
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
    keep_alive(&mut game, &[HUMAN, 1]);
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
    let spearman = game.spawn_unit(HUMAN, UnitKind::Spearman, tx, ty);
    let cannon = game.spawn_unit(HUMAN, UnitKind::Cannon, tx, ty);
    assert!(UnitKind::Cannon.bombard_range() > 0);

    let attacker_unit = game.unit_by_id(attacker).unwrap().clone();
    let miss = round_odds(
        UnitKind::Cannon.bombard_strength(),
        UnitKind::Warrior.stats().defense,
    );
    let winning_seed = (0..1000)
        .find(|seed| {
            let mut probe = game.clone();
            probe.random.legacy = *seed;
            probe.rand_below(ODDS_SCALE) >= miss
        })
        .expect("a deterministic seed should hit");
    game.random.legacy = winning_seed;
    let hp_before = attacker_unit.hp;

    game.fire_defensive_shot(attacker, spearman);
    assert!(game.unit_by_id(cannon).unwrap().defensive_bombarded);
    assert_eq!(game.unit_by_id(attacker).unwrap().hp, hp_before - 1);
    // One shot a turn.
    let (us, them) = (
        game.unit_by_id(attacker).unwrap(),
        game.unit_by_id(spearman).unwrap(),
    );
    assert!(game.defensive_shooter(us, them).is_none());

    game.update_activities_and_restore();
    assert!(!game.unit_by_id(cannon).unwrap().defensive_bombarded);
}

#[test]
fn a_gun_on_a_neighboring_tile_stays_silent_even_in_a_fortress() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    keep_alive(&mut game, &[HUMAN, 1]);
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
    assert!(!game.unit_by_id(cannon).unwrap().defensive_bombarded);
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
    // Keep the city large enough to survive transfer.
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
    keep_alive(&mut game, &[HUMAN, 1]);
    let (nx, ny) = game.map_wrap.offset(10, 24, 1, 0).unwrap();
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    let attacker = game.spawn_unit(HUMAN, UnitKind::Swordsman, 10, 24);
    game.spawn_unit(1, UnitKind::Settler, nx, ny);
    game.sign_pact(HUMAN, 1, Pact::War);
    assert!(game.apply(Command::CaptureUnits(attacker, nx, ny)));
    assert_eq!(
        game.tile_units_ordered(nx, ny)
            .filter(|unit| unit.owner == HUMAN
                && unit.kind == UnitKind::Worker
                && unit.nationality == 1)
            .count(),
        2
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
    let events = game.take_visual_events();
    let Some(VisualEvent::WorkStarted {
        unit,
        kind: WorkKind::Cultivate,
    }) = events.front()
    else {
        panic!("clearing raises a work event");
    };
    assert_eq!(unit.id, native);
    assert_eq!(
        game.rendered_unit_override_view(unit).clearing,
        Some(Terrain::Forest)
    );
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
    assert_eq!(game.activity_rate(&foreign_unit), 5);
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

    // Industrious also applies to foreign Workers before truncation.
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
    assert_eq!(game.activity_rate(&foreign_unit), 15);
    game.players[HUMAN].government = Government::DEMOCRACY;
    assert_eq!(game.activity_rate(&foreign_unit), 20);
    game.players[HUMAN].known.clear();
    game.players[HUMAN].government = Government::ANARCHY;
    assert_eq!(game.activity_rate(&foreign_unit), 5);
}

#[test]
fn conquests_tfrm_base_worker_turns_match_spec() {
    let game = Simulation::new(crate::test_support::seeded_map());
    for (job, terrain, turns) in [
        (WorkKind::Road, Terrain::Grassland, 3),
        (WorkKind::Road, Terrain::Forest, 6),
        (WorkKind::Road, Terrain::Mountains, 9),
        (WorkKind::Railroad, Terrain::Grassland, 6),
        (WorkKind::Mine, Terrain::Hills, 12),
        (WorkKind::Irrigation, Terrain::Grassland, 4),
        (WorkKind::BuildBase(Base::Fortress), Terrain::Grassland, 8),
        (WorkKind::BuildBase(Base::Barricade), Terrain::Hills, 16),
        (WorkKind::Plant, Terrain::Grassland, 9),
        (WorkKind::Cultivate, Terrain::Forest, 4),
        (WorkKind::Cultivate, Terrain::Jungle, 24),
        (WorkKind::Cultivate, Terrain::Marsh, 16),
        (
            WorkKind::Clean(crate::sim::Contamination::Pollution),
            Terrain::Grassland,
            12,
        ),
    ] {
        assert_eq!(
            game.work_activity_time_fail_closed(job, terrain),
            turns,
            "{job:?} on {terrain:?}"
        );
    }
}

#[test]
fn captured_artillery_is_kept_only_by_a_nation_that_could_build_it() {
    for (known, kept) in [(Vec::new(), false), (Tech::all().collect(), true)] {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        keep_alive(&mut game, &[HUMAN, 1]);
        game.tile_mut(10, 24).terrain = Terrain::Grassland;
        game.tile_mut(11, 24).terrain = Terrain::Grassland;
        game.players[HUMAN].known = known;
        let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
        game.sign_pact(HUMAN, 1, Pact::War);
        game.spawn_unit(1, UnitKind::Artillery, 11, 24);
        assert!(game.apply(Command::CaptureUnits(attacker, 11, 24)));
        let guns = |unit: &&Unit| unit.kind == UnitKind::Artillery;
        let owners: Vec<_> = game.units.iter().filter(guns).map(|u| u.owner).collect();
        assert_eq!(owners, if kept { vec![HUMAN] } else { vec![] });
    }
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
fn capture_command_and_movement_enter_and_pay_the_same_cost() {
    for (terrain, road, points) in [
        (Terrain::Grassland, true, 1),
        (Terrain::Grassland, false, 1),
        (Terrain::Hills, false, 2),
    ] {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        keep_alive(&mut game, &[HUMAN, 1]);
        let (x, y) = game.map_wrap.eight_way_neighbor(10, 24, 2).unwrap();
        game.tile_mut(x, y).terrain = terrain;
        game.tile_mut(x, y).road = road;
        game.tile_mut(10, 24).road = road;
        game.sign_pact(HUMAN, 1, Pact::War);
        let rider = game.spawn_unit(HUMAN, UnitKind::Cavalry, 10, 24);
        game.spawn_unit(1, UnitKind::Worker, x, y);
        let before = game.unit_by_id(rider).unwrap().moves_left;
        let mut via_move = game.clone();
        assert!(via_move.apply(Command::MoveByDirection(rider, 2)));
        assert!(game.apply(Command::CaptureUnits(rider, x, y)));
        for sim in [&game, &via_move] {
            let actor = sim.unit_by_id(rider).unwrap();
            assert_eq!(
                (actor.x, actor.y, actor.moves_left),
                (x, y, before - points * MOVE_FRAGMENTS)
            );
            assert!(
                sim.tile_units_ordered(x, y)
                    .any(|u| u.owner == HUMAN && u.kind == UnitKind::Worker)
            );
        }
        assert_eq!(game.random_snapshot(), via_move.random_snapshot());
    }
}

#[test]
fn capture_command_rejects_defenders_and_neutral_bystanders() {
    for (other, kind) in [(1, UnitKind::Spearman), (2, UnitKind::Worker)] {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        keep_alive(&mut game, &[HUMAN, 1]);
        game.sign_pact(HUMAN, 1, Pact::War);
        game.sign_pact(HUMAN, 2, Pact::Peace);
        let actor = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
        let (x, y) = game.map_wrap.eight_way_neighbor(10, 24, 2).unwrap();
        let worker = game.spawn_unit(1, UnitKind::Worker, x, y);
        let other_id = game.spawn_unit(other, kind, x, y);
        let before = game.unit_by_id(actor).unwrap().moves_left;
        assert!(!game.apply(Command::CaptureUnits(actor, x, y)));
        assert_eq!(game.unit_by_id(actor).unwrap().moves_left, before);
        assert_eq!(game.unit_by_id(worker).unwrap().owner, 1);
        assert_eq!(game.unit_by_id(other_id).unwrap().owner, other);
    }
}

#[test]
fn relocation_requires_own_aircraft_bases_and_keeps_tile_order() {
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
    game.place_structure(Base::Airfield, HUMAN, (x + 1, y));
    assert!(game.unit_can_survive_at_tile(&fighter, x + 1, y));
    game.tile_mut(x + 1, y).base = None;

    let helicopter_id = game.spawn_unit(HUMAN, UnitKind::Helicopter, x, y);
    let helicopter = game.unit_by_id(helicopter_id).unwrap().clone();
    assert!(!game.unit_can_survive_at_tile(&helicopter, x + 1, y));
    game.create_city(1, x + 1, y);
    assert!(!game.unit_can_survive_at_tile(&helicopter, x + 1, y));
    game.create_city(HUMAN, x - 2, y);
    assert!(game.unit_can_survive_at_tile(&helicopter, x - 2, y));

    let ordered = game.map_wrap.tiles_within_steps(x, y, 2);
    assert_eq!(ordered.len(), 25);
    assert_eq!(ordered, game.map_wrap.tiles_within_steps(x, y, 2));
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

#[test]
fn combat_draws_only_rounds_and_enslavement_when_promotion_is_disabled() {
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
    // rounds and the enslavement roll.
    for unit in &mut game.units {
        unit.veteran_level = u8::MAX as usize;
    }
    let attacker_unit = game.unit_by_id(attacker).unwrap().clone();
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
            probe.rand_below(1024) >= defense * 1024 / (attack + defense)
                && probe.rand_below(3) != 0
        })
        .expect("find a deterministic winning attack round");
    game.random.native = None;
    game.random.legacy = seed;
    let mut expected_random = game.clone();
    expected_random.rand_below(1024);
    expected_random.rand_below(3); // Enslaving.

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
        "a round and the enslaving roll only"
    );
}

#[test]
fn wounded_winner_pays_one_move_from_its_pre_attack_balance() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    keep_alive(&mut game, &[HUMAN, 1]);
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
                if probe.rand_below(1024) >= round_odds(attack_power, defense_power) {
                    defender_hp -= 1;
                } else {
                    attacker_hp -= 1;
                }
            }
            // At 1 hit point it would have rolled to retreat.
            attacker_hp > 1 && attacker_hp < attacking_unit.max_hit_points() && defender_hp <= 0
        })
        .expect("find a battle where the surviving attacker was damaged");
    game.random.native = None;
    game.random.legacy = winning_seed;

    game.resolve_combat(attacker, defender, nx, ny, None);

    let attacker = game
        .unit_by_id(attacker)
        .expect("winning attacker survives");
    assert!(attacker.hp < attacker.max_hit_points());
    assert_eq!(
        attacker.moves_left,
        attacking_unit.moves_left - MOVE_FRAGMENTS,
        "an attack costs one move, and damage none"
    );
}

#[test]
fn next_phase_refills_every_move_on_a_mountain() {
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
        UnitKind::Chariot.stats().moves * MOVE_FRAGMENTS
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
    game.continue_orders_of(&[HUMAN]);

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
        game.continue_orders_of(&[HUMAN]);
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
    game.place_structure(Base::Airfield, HUMAN, base);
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

#[test]
fn native_move_commands_reject_bad_inputs_before_feedback() {
    let mut game = Simulation::empty_grassland_world();
    let ours = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 0);
    let theirs = game.spawn_unit(1, UnitKind::Warrior, 20, 10);
    let seen = game.last_notification_id();
    for command in [
        Command::move_by_offset(&game, UnitId::VIRTUAL, 1, 0),
        Command::move_by_offset(&game, ours, i32::MAX, 1),
        Command::move_by_offset(&game, ours, i32::MIN, -1),
        Command::move_by_offset(&game, ours, 4, 0),
        Command::move_by_offset(&game, ours, 0, -1),
        Command::MoveByDirection(ours, 0),
        Command::MoveByDirection(ours, usize::MAX),
        Command::move_by_offset(&game, theirs, 1, 0),
    ] {
        assert!(!game.apply(command));
    }
    for (id, expected) in [(ours, (10, 0)), (theirs, (20, 10))] {
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!((unit.x, unit.y), expected);
    }

    game.units
        .iter_mut()
        .find(|u| u.id == ours)
        .unwrap()
        .moves_left = 0;
    assert!(!game.apply(Command::move_by_offset(&game, ours, 4, 0)));
    assert_eq!(game.last_notification_id(), seen);
    assert!(!game.apply(Command::move_by_offset(&game, ours, 1, 0)));
    assert_eq!(game.script_tags_since(seen), ["ALREADYMOVED"]);
}

#[test]
fn native_move_commands_resolve_staggered_offsets_across_the_seam() {
    let mut game = Simulation::empty_grassland_world();
    let west = game.map_wrap.width() - 1;
    for (y, expected_x) in [(20, west), (21, 0)] {
        let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 0, y);
        assert!(game.apply(Command::move_by_offset(&game, id, -1, 0)));
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!((unit.x, unit.y), (expected_x, y - 1));
    }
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
fn every_class_has_terrain_defense_and_nuclear_is_not_air_attacker() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    let p = (10, 24);
    game.tile_mut(p.0, p.1).terrain = Terrain::Grassland;
    game.tile_mut(p.0, p.1).base = None;
    for kind in [UnitKind::Catapult, UnitKind::Chariot, UnitKind::Spearman] {
        let unit = game.make_unit(UnitId::VIRTUAL, HUMAN, kind, p.0, p.1);
        let defense = kind.stats().defense;
        assert_eq!(
            game.defense_power_against(&unit, p.0, p.1, UnitKind::Warrior),
            defense * 110
        );
        game.tile_mut(p.0, p.1).terrain = Terrain::Hills;
        assert_eq!(
            game.defense_power_against(&unit, p.0, p.1, UnitKind::Warrior),
            defense * 150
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
fn rivers_add_no_lone_defense() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    let p = (10, 24);
    let tile = game.tile_mut(p.0, p.1);
    tile.terrain = Terrain::Grassland;
    tile.river = false;
    tile.base = None;
    let legion = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Swordsman, p.0, p.1);
    let plain = game.defense_power_against(&legion, p.0, p.1, UnitKind::Warrior);
    game.tile_mut(p.0, p.1).river = true;
    assert_eq!(
        game.defense_power_against(&legion, p.0, p.1, UnitKind::Warrior),
        plain,
        "only an attack across a river meets its bonus"
    );
}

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
    // Marsh adds 20% before integer truncation.
    assert_eq!(
        game.defense_power_against(&warrior, x, y, UnitKind::Warrior),
        base * 120 / 100
    );

    let big_land = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Chariot, x, y);
    let base = big_land.kind.stats().defense * POWER_FACTOR;
    assert_eq!(
        game.defense_power_against(&big_land, x, y, UnitKind::Warrior),
        base * 120 / 100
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
fn combat_defense_counts_fortress_and_barricade_once_each() {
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
    // Conquests Grassland's 10% and the base's defense are one sum.
    let defense = defender.kind.stats().defense * POWER_FACTOR;

    game.tile_mut(x, y).base = Some(Base::Fortress);
    assert_eq!(
        game.defense_power_against(&defender, x, y, UnitKind::Warrior),
        defense * 160 / 100
    );
    game.tile_mut(x, y).base = Some(Base::Barricade);
    assert_eq!(
        game.defense_power_against(&defender, x, y, UnitKind::Warrior),
        defense * 210 / 100,
        "Barricade includes the underlying Fortress"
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
    // Water's 10%.
    let base = destroyer.kind.stats().defense * POWER_FACTOR * 110 / 100;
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
fn uncontested_occupation_consumes_no_extra_random_draw() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    keep_alive(&mut game, &[HUMAN, 1]);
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
        .hp = 0; // Skip the combat rounds; isolate post-win occupation.
    game.random.native = None;
    game.random.legacy = 91;

    let expected_rng = game.random.legacy;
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
fn damaged_units_refill_every_move_and_nuclear_power_adds_none() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.damaged_movement_test();
    game.players[HUMAN]
        .known
        .retain(|&tech| tech != Tech::NUCLEAR_POWER);
    let mut horse = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Horseman, 10, 24);
    let horse_moves = horse.kind.stats().moves * MOVE_FRAGMENTS;
    horse.hp = 1;
    assert_eq!(game.unit_move_rate(&horse), horse_moves);
    let mut ship = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Destroyer, 10, 24);
    let healthy = game.unit_move_rate(&ship);
    ship.hp = 1;
    assert_eq!(game.unit_move_rate(&ship), healthy);
}

#[test]
fn nuclear_technologies_do_not_extend_missile_movement() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN]
        .known
        .extend([Tech::ADVANCED_FLIGHT, Tech::ROCKETRY]);
    for kind in [UnitKind::ICBM, UnitKind::TacticalNuke] {
        let missile = game.make_unit(UnitId::VIRTUAL, HUMAN, kind, 10, 24);
        assert_eq!(game.unit_move_rate(&missile), MOVE_FRAGMENTS);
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
fn partial_move_pays_for_one_dispatch_and_spares_later_helpers() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let helper = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 24);
    let actor = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 24);
    for id in [actor, helper] {
        assert!(game.begin_work(id, WorkKind::Road));
    }
    let first = game.player_units_ordered(HUMAN).next().unwrap().id;
    let later = if first == actor { helper } else { actor };
    let i = game.unit_index_by_id(first).unwrap();
    let rate = game.activity_rate(&game.units[i]);
    game.units[i].moves_left = 1;
    game.progress_unit_activities(HUMAN, false);
    assert_eq!(game.units[i].moves_left, 0);
    assert_eq!(game.units[i].work_done, rate);
    assert!(!game.tile(10, 24).road);
    game.refill_seat_moves(HUMAN);
    let remaining = game.unit_by_id(later).unwrap().moves_left;
    game.progress_unit_activities(HUMAN, false);
    assert!(game.tile(10, 24).road);
    assert_eq!(game.unit_by_id(first).unwrap().moves_left, 0);
    assert_eq!(game.unit_by_id(later).unwrap().moves_left, remaining);
    assert!(game.units.iter().all(|u| u.work_kind.is_none()));
}

#[test]
fn job_completion_uses_only_matching_work_on_the_tile_across_owners() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let builder = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 24);
    let helper = game.spawn_unit(1, UnitKind::Worker, 10, 24);
    let other = game.spawn_unit(1, UnitKind::Worker, 10, 24);
    let remote = game.spawn_unit(1, UnitKind::Worker, 14, 24);
    for id in [builder, helper, remote] {
        assert!(game.begin_work(id, WorkKind::Road));
    }
    assert!(game.begin_work(other, WorkKind::Mine));
    let rate = game.activity_rate(game.unit_by_id(builder).unwrap());
    let needed = game.unit_by_id(builder).unwrap().work_left - rate;
    for id in [helper, other, remote] {
        let index = game.unit_index_by_id(id).unwrap();
        game.units[index].work_done = needed;
        game.units[index].work_left -= needed;
    }
    game.progress_unit_activities(HUMAN, false);
    assert!(game.tile(10, 24).road);
    assert!(!game.tile(14, 24).road);
    for id in [helper, builder] {
        assert_eq!(game.unit_by_id(id).unwrap().work_kind, None);
    }
    for id in [remote, other] {
        assert_eq!(game.unit_by_id(id).unwrap().work_done, needed);
    }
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
    game.sign_pact(HUMAN, 1, Pact::War);

    game.set_random_seed(42);
    let random_before_attack = game.random_snapshot();
    assert!(game.apply(Command::MoveByDirection(attacker, 2)));
    assert_ne!(game.random_snapshot(), random_before_attack);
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
    assert_eq!(game.city_at(nx, ny).unwrap().size, 4);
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
fn defeating_the_last_defender_captures_the_worker_on_entry() {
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
    // The Worker left there is captured as the winner moves in.
    assert!(!game.units.iter().any(|unit| unit.id == second));
    assert!(
        game.units
            .iter()
            .any(|unit| unit.id == attacker && (unit.x, unit.y) == (nx, ny))
    );
    assert!(game.units.iter().any(|unit| {
        (unit.kind, unit.owner) == (UnitKind::Worker, HUMAN) && (unit.x, unit.y) == (nx, ny)
    }));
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
    fn cargo_follows_a_sinking_ship_but_disembarks_in_port() {
        for at_sea in [true, false] {
            let mut game = Simulation::new(crate::test_support::seeded_map());
            game.units.clear();
            game.cities.clear();
            let (x, y) = (10, 20);
            game.tile_mut(x, y).terrain = if at_sea {
                Terrain::Sea
            } else {
                Terrain::Grassland
            };
            if !at_sea {
                game.create_city(HUMAN, x, y);
            }
            let lost = game.spawn_unit(HUMAN, UnitKind::Transport, x, y);
            let spare = game.spawn_unit(HUMAN, UnitKind::Caravel, x, y);
            let passenger = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
            assert!(game.board_specific_ship(passenger, lost));
            game.remove_units_with_cargo(vec![lost]);
            assert_eq!(game.cargo_count(spare), 0);
            if at_sea {
                assert!(game.unit_by_id(passenger).is_none());
            } else {
                let unit = game.unit_by_id(passenger).unwrap();
                assert_eq!((unit.x, unit.y, unit.transport), (x, y, None));
            }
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
        let transport_capacity = UnitKind::Transport.transport_capacity();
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
fn civ3_city_walls_size_tiers_civil_defense_and_fortify_bonuses() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (10, 24);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(x, y).river = false;
    game.tile_mut(x, y).base = None;

    let mut defender = game.make_unit(UnitId::new(1), 1, UnitKind::Warrior, x, y);
    // Grassland (+10%) on base defense (1 * POWER_FACTOR = 100).
    let open_power = game.defense_power_against(&defender, x, y, UnitKind::Warrior);
    assert_eq!(open_power, 110);

    // Fortified adds 25 to the same sum.
    defender.state = UnitState::Fortified;
    assert_eq!(
        game.defense_power_against(&defender, x, y, UnitKind::Warrior),
        135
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
        110
    );
    game.cities[city_idx].buildings.push(Building::CITY_WALLS);
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        50
    );

    // Any attacker meets them, a ship too.
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Galley, x, y, None),
        50
    );

    // City (size 7..=12): +50% base, and its Walls no longer count.
    game.cities[city_idx].size = 7;
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        50
    );
    game.cities[city_idx].buildings.clear();
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        50
    );

    // Metropolis (size >= 13): +100% base.
    game.cities[city_idx].size = 13;
    game.cities[city_idx].buildings.push(Building::CITY_WALLS);
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        100
    );

    // Civil Defense adds +50% at any size, but in a town only the better
    // of it and the Walls counts.
    game.cities[city_idx]
        .buildings
        .push(Building::CIVIL_DEFENSE);
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        150
    );
    game.cities[city_idx].size = 6;
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        50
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
    // A City gets its own +50 instead.
    game.cities[town_index].size = 7;
    assert_eq!(bonus(&game, town), 50);
    game.cities[town_index].size = 6;
    // Against ships too.
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Galley, town.0, town.1, None),
        50
    );
    game.discover(1, Tech::METALLURGY);
    assert_eq!(bonus(&game, town), 0, "obsolete with Metallurgy");
}

/// conquests.biq BLDG "The Great Wall" wonder flag `doubleCombatVsBarbarians`
/// (Civilopedia: "Doubles unit combat values versus Barbarians").
#[test]
fn great_wall_strengthens_combat_against_barbarians_until_metallurgy() {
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
        game.fight(attacker, defender, defender.x, defender.y)
            .strengths()
    };
    let (attack, _) = powers(&game, &ours, &barbarian);
    let (barbarian_attack, defense) = powers(&game, &barbarian, &ours);
    let against_rival = powers(&game, &ours, &rival);

    game.cities[0].buildings.push(Building::GREAT_WALL);
    // 100 more in the same sum as every other bonus.
    assert_eq!(powers(&game, &ours, &barbarian).0, attack + 100);
    assert_eq!(powers(&game, &barbarian, &ours).1, defense + 2 * 100);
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
fn river_crossing_uses_terrain_cost_until_engineering_bridges_roads() {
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

    // Grassland costs one movement point even across a river.
    let cavalry = game.spawn_unit(HUMAN, UnitKind::Cavalry, start.0, start.1);
    let initial = game.unit_by_id(cavalry).unwrap().moves_left;
    assert!(game.apply(Command::MoveByDirection(cavalry, 1)));
    assert_eq!(
        game.unit_by_id(cavalry).unwrap().moves_left,
        initial - MOVE_FRAGMENTS
    );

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

    // The ordinary land cost also applies to Marines.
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
fn a_port_requires_adjacent_water_and_rivers_do_not_count() {
    let (x, y) = (10, 24);
    let neighbor = (x + 1, y);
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
        assert_eq!(game.is_port(&city), terrain.is_water(), "{label}");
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
/// `0x5dbb50`: a step across a corner needs water on one side of it.
#[test]
fn a_ship_passes_a_corner_only_beside_water() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let from = (10, 24);
    // The four steps that cross a corner, in direction order.
    for direction in [0, 2, 4, 6] {
        game.flatten_terrain(Terrain::Grassland);
        game.units.clear();
        let to = game
            .map_wrap
            .eight_way_neighbor(from.0, from.1, direction)
            .unwrap();
        for at in [from, to] {
            game.tile_mut(at.0, at.1).terrain = Terrain::Coast;
        }
        let ship = game.spawn_unit(HUMAN, UnitKind::Galley, from.0, from.1);
        game.refresh_visibility();
        assert!(game.path_to(ship, to.0, to.1).is_empty(), "{direction}");
        assert_eq!(game.try_move_unit(ship, direction), MoveResult::Blocked);
        let flank = game
            .map_wrap
            .eight_way_neighbor(from.0, from.1, (direction + 1) % 8)
            .unwrap();
        game.tile_mut(flank.0, flank.1).terrain = Terrain::Coast;
        game.refresh_visibility();
        assert_eq!(game.try_move_unit(ship, direction), MoveResult::Moved);
    }
}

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

#[test]
fn observed_river_crossing_uses_the_remembered_bridge_until_revealed() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let (x, y) = (10, 20);
    let (nx, ny) = game.map_wrap.eight_way_neighbor(x, y, 1).unwrap();
    for (a, b) in [(x, y), (nx, ny)] {
        let tile = game.tile_mut(a, b);
        tile.road = true;
        tile.railroad = false;
    }
    game.tile_mut(x, y).river_edges = 1 << 1;
    game.players[HUMAN]
        .known
        .push(crate::rules::Tech::ENGINEERING);
    let id = game.spawn_unit(HUMAN, UnitKind::Cavalry, x, y);
    game.set_viewer_view_everywhere(true, true);
    game.remember_visible_viewer_tiles();
    game.set_viewer_visible_at(nx, ny, false);
    let cost = |game: &Simulation| {
        let unit = game.unit_by_id(id).unwrap();
        game.observed_move_cost_with_profile(
            HUMAN,
            unit,
            nx,
            ny,
            game.observed_route_tile(HUMAN, nx, ny),
            &game.step_movement_profile(unit.kind),
        )
        .unwrap()
    };
    assert_eq!(cost(&game), 2);
    game.tile_mut(nx, ny).road = false;
    assert_eq!(cost(&game), 2);
    game.set_viewer_visible_at(nx, ny, true);
    assert_eq!(cost(&game), MOVE_FRAGMENTS);
}

#[test]
fn river_crossing_on_a_later_turn_uses_the_restored_allowance() {
    let mut game = Simulation::flat_world(Terrain::Ocean);
    let start = (10, 20);
    let next = |(x, y)| game.map_wrap.eight_way_neighbor(x, y, 1).unwrap();
    let bank = next(start);
    let other = next(bank);
    let end = next(other);
    for (x, y) in [start, bank, other, end] {
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.river = false;
        tile.river_edges = 0;
        tile.road = true;
        tile.railroad = false;
    }
    game.tile_mut(bank.0, bank.1).river_edges = 1 << 1;
    let id = game.spawn_unit(HUMAN, UnitKind::Cavalry, start.0, start.1);
    game.set_viewer_view_everywhere(true, true);
    let mut unit = game.unit_by_id(id).unwrap().clone();
    unit.moves_left = 1;
    let cost = |game: &Simulation| {
        game.search_route_graph(&unit, TilePos::new(end.0, end.1), Some(HUMAN), None)
            .unwrap()
            .1
            .get()
    };
    // One fragment to reach the bank, a grassland crossing, then a road step.
    assert_eq!(cost(&game), 1 + MOVE_FRAGMENTS + 2);
    game.players[HUMAN]
        .known
        .push(crate::rules::Tech::ENGINEERING);
    assert_eq!(cost(&game), 1 + 2 + 2);
}

#[test]
fn route_graph_respects_inclusive_fragment_limits_and_partial_first_turns() {
    let mut game = Simulation::empty_grassland_world();
    let start = (10, 24);
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
    let mut unit = game.unit_by_id(id).unwrap().clone();
    unit.moves_left = 1;
    let near = game.east_by(start, 1);
    let far = game.east_by(start, 2);
    let route = |limit| game.search_route_graph(&unit, TilePos::new(far.0, far.1), None, limit);
    let unrestricted = route(None).unwrap();
    let cost = MoveFragments::new(1 + MOVE_FRAGMENTS);
    assert_eq!(unrestricted.1, cost);
    assert!(route(Some(MoveFragments::new(MOVE_FRAGMENTS))).is_none());
    assert_eq!(route(Some(cost)), Some(unrestricted));
    assert_eq!(
        game.route_costs_to_many(&unit, &[start, near, far, near]),
        [0, 1, 1 + MOVE_FRAGMENTS, 1].map(|n| Some(MoveFragments::new(n)))
    );
}

#[test]
fn fragment_travel_time_matches_partial_and_full_turn_boundaries() {
    for points in 1..=4 {
        let allowance = MovePoints(points).fragments();
        assert_eq!(allowance.get(), points * MOVE_FRAGMENTS);
        for first in 0..=allowance.get() {
            for spent in 0..=3 * allowance.get() {
                let expected = if spent <= first {
                    1
                } else {
                    1 + (spent - first + allowance.get() - 1) / allowance.get()
                };
                let cost = MoveFragments::new(spent);
                let first = MoveFragments::new(first);
                assert_eq!(
                    cost.additional_turns(first, allowance),
                    (expected - 1) as u32
                );
                if spent > 0 {
                    assert_eq!(cost.travel_turns(first, allowance), expected as u32);
                }
            }
        }
    }
}

/// Civ III's movement rules as read from the program and the Civilopedia
/// (`docs/civ3-rules-audit/movement.md`).
mod civ3_movement {
    use super::*;

    const START: (i32, i32) = (10, 10);
    const NEXT: (i32, i32) = (11, 11);

    fn world() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.players[HUMAN].known = Tech::all().collect();
        game
    }

    fn unit(game: &mut Simulation, kind: UnitKind) -> Unit {
        let id = game.spawn_unit(HUMAN, kind, START.0, START.1);
        game.unit_by_id(id).unwrap().clone()
    }

    /// A third of a move on our own road, a whole one on a peaceful
    /// neighbour's until it grants Right of Passage.
    #[test]
    fn foreign_roads_need_right_of_passage() {
        let mut game = world();
        game.sign_pact(HUMAN, 1, Pact::Peace);
        for (x, y) in [START, NEXT] {
            let tile = game.tile_mut(x, y);
            tile.road = true;
            tile.owner = Some(HUMAN);
        }
        let horse = unit(&mut game, UnitKind::Horseman);
        let whole = campaign_move_fragments();
        assert_eq!(game.raw_move_cost_for(&horse, NEXT.0, NEXT.1), whole / 3);
        game.tile_mut(NEXT.0, NEXT.1).owner = Some(1);
        assert_eq!(game.raw_move_cost_for(&horse, NEXT.0, NEXT.1), whole);
        assert_eq!(game.closed_road_mask(HUMAN) & 0b11, 0b10);
        game.add_deal(crate::sim::diplomacy::deals::Deal {
            parties: (HUMAN, 1),
            passage: [false, true],
            ..Default::default()
        });
        assert!(game.diplomacy.passage_granted(1, HUMAN));
        assert_eq!(game.raw_move_cost_for(&horse, NEXT.0, NEXT.1), whole / 3);
        assert_eq!(game.closed_road_mask(HUMAN) & 0b11, 0);
    }

    #[test]
    fn neither_damage_nor_mountains_take_moves_from_next_turn() {
        let mut game = world();
        game.tile_mut(START.0, START.1).terrain = Terrain::Mountains;
        for kind in [UnitKind::Horseman, UnitKind::Cavalry] {
            let mut unit = unit(&mut game, kind);
            unit.hp = 1;
            let whole = MovePoints(kind.stats().moves).fragments().get();
            assert_eq!(game.unit_move_rate(&unit), whole, "{kind:?}");
        }
    }

    /// The program asks whether the nation has either wonder.
    #[test]
    fn the_two_ship_wonders_share_one_move() {
        use crate::sim::Building;
        let mut game = world();
        game.players[HUMAN].known.clear();
        game.players[HUMAN].civilization_id = Some("rome".into());
        game.create_city(HUMAN, START.0, START.1);
        let ship = unit(&mut game, UnitKind::Galley);
        let plain = game.unit_move_rate(&ship);
        for wonder in [Building::LIGHTHOUSE, Building::MAGELLANS_EXPEDITION] {
            game.cities[0].buildings.push(wonder);
            let faster = game.unit_move_rate(&ship);
            assert_eq!(faster - plain, campaign_move_fragments(), "{wonder:?}");
        }
    }

    #[test]
    fn landing_from_a_ship_at_sea_takes_every_move() {
        let mut game = world();
        game.tile_mut(START.0, START.1).terrain = Terrain::Coast;
        let cavalry = unit(&mut game, UnitKind::Cavalry);
        let cost = game.raw_move_cost_for(&cavalry, NEXT.0, NEXT.1);
        assert_eq!(cost, cavalry.moves_left);
        assert!(cost > campaign_move_fragments());
    }

    #[test]
    fn keshiks_and_chasquis_cross_hills_and_mountains_as_open_ground() {
        let mut game = world();
        let whole = campaign_move_fragments();
        for (terrain, horse_cost) in [(Terrain::Hills, 2), (Terrain::Mountains, 3)] {
            game.tile_mut(NEXT.0, NEXT.1).terrain = terrain;
            for (kind, cost) in [
                (UnitKind::Keshik, 1),
                (UnitKind::ChasquiScout, 1),
                (UnitKind::Horseman, horse_cost),
            ] {
                let unit = unit(&mut game, kind);
                let found = game.raw_move_cost_for(&unit, NEXT.0, NEXT.1);
                assert_eq!(found, cost * whole, "{kind:?} {terrain:?}");
            }
        }
    }

    /// Both tiles need the road, and a Fortress is no help.
    #[test]
    fn wheels_cross_rough_ground_only_from_road_to_road() {
        let mut game = world();
        let catapult = unit(&mut game, UnitKind::Catapult);
        let open = |game: &Simulation| game.movement_cost_for(&catapult, NEXT.0, NEXT.1).is_some();
        assert!(open(&game));
        game.tile_mut(NEXT.0, NEXT.1).terrain = Terrain::Mountains;
        assert!(!open(&game));
        game.tile_mut(NEXT.0, NEXT.1).base = Some(crate::sim::Base::Fortress);
        assert!(!open(&game));
        game.tile_mut(NEXT.0, NEXT.1).road = true;
        assert!(!open(&game), "no road where it stands");
        game.tile_mut(START.0, START.1).road = true;
        assert!(open(&game));
    }
}

#[test]
fn a_privateer_fights_without_a_war_but_not_in_a_city() {
    let game = || {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        for (x, y) in game
            .map_wrap
            .eight_way_neighbors(10, 24)
            .collect::<Vec<_>>()
        {
            game.tile_mut(x, y).terrain = Terrain::Coast;
        }
        game.tile_mut(10, 24).terrain = Terrain::Coast;
        game.make_diplomatic_contact(HUMAN, 1);
        game.sign_pact(HUMAN, 1, Pact::Peace);
        game.spawn_unit(HUMAN, UnitKind::Frigate, 30, 30);
        game.spawn_unit(1, UnitKind::Frigate, 32, 30);
        game
    };
    let (x, y) = game().map_wrap.eight_way_neighbors(10, 24).next().unwrap();
    for (ours, theirs, fights) in [
        (UnitKind::Privateer, UnitKind::Frigate, true),
        (UnitKind::Frigate, UnitKind::Privateer, true),
        (UnitKind::Frigate, UnitKind::Frigate, false),
    ] {
        let mut game = game();
        let ship = game.spawn_unit(HUMAN, ours, 10, 24);
        game.spawn_unit(1, theirs, x, y);
        assert_eq!(game.peace_broken_by_move(ship, x, y).is_some(), !fights);
        let result = game.try_move_unit_to(ship, x, y, None, None);
        assert_eq!(result == MoveResult::Fought, fights, "{ours:?} {theirs:?}");
        assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
        assert!(
            game.diplomacy.record(HUMAN, 1)[Deed::Damage]
                + game.diplomacy.record(1, HUMAN)[Deed::Damage]
                == 0
        );
    }
    // A ship in port is safe until there is a war.
    let mut game = game();
    game.create_city(1, x, y);
    let ship = game.spawn_unit(HUMAN, UnitKind::Privateer, 10, 24);
    game.spawn_unit(1, UnitKind::Musketman, x, y);
    assert_eq!(
        game.try_move_unit_to(ship, x, y, None, None),
        MoveResult::Blocked
    );
}
