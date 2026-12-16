use super::*;
use crate::sim::diplomacy::war_planning_game;
use crate::sim::state::war_damage::{damage, fire_damage};
use crate::sim::{Command, HUMAN};

const ENEMY: usize = 1;

/// The human and one neighbor in contact, with a city each.
fn neighbors(pact: Pact) -> Simulation {
    let mut game = war_planning_game();
    game.set_scenario_diplomacy(HUMAN, ENEMY, pact, 0, [0, 0]);
    game.units.clear();
    game.diplomacy.weariness = WarWeariness::default();
    game
}

fn points(game: &Simulation, owner: usize, other: usize) -> i32 {
    let points = &game.diplomacy.weariness.points;
    points.get(&(owner, other)).copied().unwrap_or(0)
}

fn set_points(game: &mut Simulation, owner: usize, other: usize, value: i32) {
    game.change_war_points(owner, other, |_| value);
}

fn losses(game: &Simulation, victim: usize, doer: usize) -> i32 {
    let damage = &game.diplomacy.weariness.damage;
    damage.get(&(victim, doer)).copied().unwrap_or(0)
}

fn city_of(game: &mut Simulation, owner: usize) -> &mut City {
    game.cities
        .iter_mut()
        .find(|city| city.owner == owner)
        .unwrap()
}

/// A land tile next to `owner`'s city, in its territory.
fn tile_of(game: &mut Simulation, owner: usize) -> (i32, i32) {
    let city = city_of(game, owner);
    let (cx, cy) = (city.x, city.y);
    let (x, y) = game.map_wrap.eight_way_neighbor(cx, cy, 2).unwrap();
    let tile = game.tile_mut(x, y);
    tile.terrain = crate::sim::Terrain::Grassland;
    tile.owner = Some(owner);
    (x, y)
}

#[test]
fn unhappy_citizens_step_up_at_31_61_and_121_points() {
    let steps = |size, rating| {
        [30, 31, 60, 61, 120, 121].map(|points| war_weariness_of(size, rating, points))
    };
    assert_eq!(steps(12, 2), [0, 6, 6, 12, 12, 24]);
    assert_eq!(steps(12, 1), [0, 3, 3, 6, 6, 12]);
    assert_eq!(steps(12, 0), [0; 6]);
}

#[test]
fn government_police_and_universal_suffrage_decide_the_unrest() {
    let mut game = neighbors(Pact::War);
    set_points(&mut game, HUMAN, ENEMY, 70);
    let weary = |game: &mut Simulation, size, government| {
        city_of(game, HUMAN).size = size;
        let city = city_of(game, HUMAN).clone();
        game.city_war_weariness_under(&city, government)
    };
    for (size, democracy, policed, suffrage, republic) in [(12, 12, 9, 8, 6), (8, 8, 6, 5, 4)] {
        city_of(&mut game, HUMAN).buildings.clear();
        for (government, expected) in [
            (Government::DEMOCRACY, democracy),
            (Government::REPUBLIC, republic),
            (Government::FEUDALISM, republic),
            (Government::MONARCHY, 0),
        ] {
            assert_eq!(weary(&mut game, size, government), expected);
        }
        let city = city_of(&mut game, HUMAN);
        city.buildings.push(Building::POLICE_STATION);
        assert_eq!(weary(&mut game, size, Government::DEMOCRACY), policed);
        let city = city_of(&mut game, HUMAN);
        city.buildings.push(Building::UNIVERSAL_SUFFRAGE);
        assert_eq!(weary(&mut game, size, Government::DEMOCRACY), suffrage);
    }
    // Never more than the city has citizens, and nothing in peace.
    city_of(&mut game, HUMAN).buildings.clear();
    set_points(&mut game, HUMAN, ENEMY, 121);
    assert_eq!(weary(&mut game, 12, Government::DEMOCRACY), 12);
    game.sign_pact(HUMAN, ENEMY, Pact::Peace);
    assert_eq!(weary(&mut game, 12, Government::DEMOCRACY), 0);
    assert_eq!(points(&game, HUMAN, ENEMY), 121, "peace keeps the points");
}

#[test]
fn several_wars_add_up() {
    let mut game = neighbors(Pact::War);
    game.set_scenario_diplomacy(HUMAN, 2, Pact::War, 0, [0, 0]);
    city_of(&mut game, HUMAN).size = 12;
    set_points(&mut game, HUMAN, ENEMY, 40);
    set_points(&mut game, HUMAN, 2, 70);
    let city = city_of(&mut game, HUMAN).clone();
    assert_eq!(
        game.city_war_weariness_under(&city, Government::REPUBLIC),
        9
    );
    set_points(&mut game, HUMAN, ENEMY, -30);
    set_points(&mut game, HUMAN, 2, -1);
    assert_eq!(game.city_war_happiness(&city), 6);
}

/// The worked example of the audit: the human declares on turn 1, loses a
/// unit on turns 2 and 5, and makes peace in its own turn 8.
fn example_war(trust: i32, abroad: bool) -> (Vec<i32>, Vec<i32>) {
    let mut game = neighbors(Pact::Peace);
    game.set_scenario_diplomacy(HUMAN, ENEMY, Pact::Peace, 0, [trust, 0]);
    if abroad {
        let (x, y) = tile_of(&mut game, ENEMY);
        game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
    }
    assert!(game.cancel_pact(HUMAN, ENEMY));
    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
    for turn in 1..=10 {
        if turn == 2 || turn == 5 {
            game.diplomacy
                .record_war_damage(ENEMY, HUMAN, damage::UNIT_KILLED);
        }
        if turn == 8 {
            game.sign_pact(HUMAN, ENEMY, Pact::Peace);
        }
        game.advance_war_weariness();
        ours.push(points(&game, HUMAN, ENEMY));
        theirs.push(points(&game, ENEMY, HUMAN));
    }
    (ours, theirs)
}

#[test]
fn the_worked_example_of_a_whole_war() {
    let neighbor = [-30, -28, -28, -28, -26, -26, -26, -26, -26, -26];
    let (polite, gracious, cautious) = (3000, 6000, 0);
    let (ours, theirs) = example_war(polite, true);
    assert_eq!(ours, [31, 34, 35, 36, 39, 40, 41, 38, 36, 34]);
    assert_eq!(theirs, neighbor);
    let (ours, theirs) = example_war(polite, false);
    assert_eq!(ours, [30, 31, 30, 30, 31, 30, 30, 28, 26, 24]);
    assert_eq!(theirs, neighbor);
    let (ours, _) = example_war(gracious, true);
    assert_eq!(ours, [61, 64, 65, 66, 69, 70, 71, 67, 63, 59]);
    let (ours, _) = example_war(cautious, true);
    assert_eq!(ours[6], 11);
}

#[test]
fn points_fade_by_a_twentieth_in_peace_and_freeze_while_mobilized() {
    let mut game = neighbors(Pact::Peace);
    set_points(&mut game, HUMAN, ENEMY, 100);
    set_points(&mut game, ENEMY, HUMAN, -30);
    let mut faded = Vec::new();
    for _ in 0..5 {
        game.advance_war_weariness();
        faded.push(points(&game, HUMAN, ENEMY));
    }
    assert_eq!(faded, [95, 90, 85, 80, 76]);
    assert_eq!(points(&game, ENEMY, HUMAN), -30);

    set_points(&mut game, HUMAN, ENEMY, 34);
    let turns = (1..100).find(|_| {
        game.advance_war_weariness();
        points(&game, HUMAN, ENEMY) == 0
    });
    assert_eq!(turns, Some(27));

    set_points(&mut game, HUMAN, ENEMY, 34);
    game.players[HUMAN].mobilized = true;
    game.advance_war_weariness();
    assert_eq!(points(&game, HUMAN, ENEMY), 34);
}

#[test]
fn armies_on_foreign_soil_and_mobilization_raise_the_points() {
    let mut game = neighbors(Pact::War);
    let home = tile_of(&mut game, HUMAN);
    let abroad = tile_of(&mut game, ENEMY);
    let mut after = |kind, (x, y): (i32, i32), owner, mobilized| {
        game.units.clear();
        game.spawn_unit(owner, kind, x, y);
        game.players[HUMAN].mobilized = mobilized;
        set_points(&mut game, HUMAN, ENEMY, 50);
        game.advance_war_weariness();
        points(&game, HUMAN, ENEMY)
    };
    assert_eq!(after(UnitKind::Warrior, abroad, HUMAN, false), 51);
    assert_eq!(after(UnitKind::Warrior, abroad, HUMAN, true), 52);
    assert_eq!(after(UnitKind::Worker, abroad, HUMAN, false), 49);
    assert_eq!(after(UnitKind::Warrior, home, HUMAN, false), 49);
    assert_eq!(after(UnitKind::Warrior, home, ENEMY, false), 50);
    assert_eq!(after(UnitKind::Worker, home, ENEMY, false), 49);
}

#[test]
fn only_an_own_choice_to_declare_moves_the_points() {
    let start = || {
        let mut game = neighbors(Pact::Peace);
        game.set_scenario_diplomacy(HUMAN, ENEMY, Pact::Peace, 0, [3000, 0]);
        game
    };
    let mut game = start();
    set_points(&mut game, HUMAN, ENEMY, 12);
    assert!(game.cancel_pact(HUMAN, ENEMY));
    assert_eq!(points(&game, HUMAN, ENEMY), 42, "added to what was left");
    assert_eq!(points(&game, ENEMY, HUMAN), -30);

    // The hidden part of the attitude counts too.
    let mut game = start();
    let hidden = &mut game.diplomacy.weariness.hidden_attitude;
    hidden.insert((HUMAN, ENEMY), 400);
    assert!(game.cancel_pact(HUMAN, ENEMY));
    assert_eq!(points(&game, HUMAN, ENEMY), 60);

    let mut game = start();
    let caught = &mut game.diplomacy.weariness.caught_spies;
    caught.insert((HUMAN, ENEMY), 1);
    assert!(game.cancel_pact(HUMAN, ENEMY));
    assert!(game.diplomacy.weariness.points.is_empty());
}

#[test]
fn a_caught_spy_is_forgotten_in_time() {
    let mut game = neighbors(Pact::Peace);
    let caught = &mut game.diplomacy.weariness.caught_spies;
    caught.insert((HUMAN, ENEMY), 2);
    let turns = (1..5000)
        .find(|_| {
            game.advance_war_weariness();
            game.diplomacy.weariness.caught_spies.is_empty()
        })
        .unwrap();
    assert!(turns > 2);
}

/// A person's nation gets the attitude the program works out, without a
/// change to its recorded trust.
#[test]
fn a_persons_nation_has_a_hidden_attitude() {
    let mut game = neighbors(Pact::War);
    assert!(!game.is_classic(HUMAN));
    let trust = game.diplomacy.relations[&(HUMAN, ENEMY)].trust[0];
    for _ in 0..40 {
        game.advance_ai_love();
    }
    assert!(matches!(
        game.attitude_towards(HUMAN, ENEMY),
        Attitude::Annoyed | Attitude::Furious
    ));
    assert_eq!(game.diplomacy.relations[&(HUMAN, ENEMY)].trust[0], trust);
}

#[test]
fn barbarians_and_a_nation_itself_record_nothing() {
    let mut game = neighbors(Pact::War);
    for (doer, victim) in [(BARBARIANS, HUMAN), (HUMAN, BARBARIANS), (HUMAN, HUMAN)] {
        game.diplomacy.record_war_damage(doer, victim, 5);
    }
    assert!(game.diplomacy.weariness.damage.is_empty());
}

/// What a computer loses in the person's turn counts for nobody; what the
/// person loses in it, and what either loses later, counts for both.
#[test]
fn a_computers_losses_in_the_persons_turn_count_for_nobody() {
    let mut game = neighbors(Pact::War);
    game.players[ENEMY].control = crate::sim::ControlMode::Ai;
    assert!(game.is_classic(ENEMY));
    game.diplomacy.record_war_damage(HUMAN, ENEMY, 16);
    game.diplomacy.record_war_damage(ENEMY, HUMAN, 2);
    assert!(game.apply(Command::EndTurn));
    let (ours, theirs) = (points(&game, HUMAN, ENEMY), points(&game, ENEMY, HUMAN));
    assert!((2..16).contains(&ours), "{ours}");
    assert!((2..16).contains(&theirs), "{theirs}");
    assert!(game.diplomacy.weariness.damage.is_empty());
}

#[test]
fn fire_counts_the_last_hit_point_and_the_kill() {
    let cannon = |before, after| fire_damage(UnitKind::Cannon, before, after);
    assert_eq!(cannon(4, 2), 0);
    let mut game = neighbors(Pact::War);
    game.diplomacy.record_war_damage(HUMAN, ENEMY, cannon(4, 2));
    assert!(game.diplomacy.weariness.damage.is_empty());
    assert_eq!(cannon(4, 1), 1);
    assert_eq!(cannon(1, 1), 0);
    assert_eq!(cannon(1, 0), 2);
    assert_eq!(cannon(4, 0), 3);
    assert_eq!(fire_damage(UnitKind::CruiseMissile, 4, 0), 1);
    assert_eq!(fire_damage(UnitKind::CruiseMissile, 4, 1), 0);
}

#[test]
fn a_lost_battle_wearies_the_loser() {
    let mut game = neighbors(Pact::War);
    let (x, y) = tile_of(&mut game, ENEMY);
    let (nx, ny) = game.map_wrap.eight_way_neighbor(x, y, 2).unwrap();
    game.tile_mut(nx, ny).terrain = crate::sim::Terrain::Grassland;
    let attacker = game.spawn_unit(HUMAN, UnitKind::ModernArmor, x, y);
    let defender = game.spawn_unit(ENEMY, UnitKind::Warrior, nx, ny);
    game.resolve_combat(attacker, defender, nx, ny, None);
    assert!(game.unit_by_id(defender).is_none());
    assert_eq!(losses(&game, ENEMY, HUMAN), damage::UNIT_KILLED);
    assert_eq!(losses(&game, HUMAN, ENEMY), 0);
}

#[test]
fn a_taken_city_and_a_pillaged_road_weary_their_owner() {
    let mut game = neighbors(Pact::War);
    let (x, y) = tile_of(&mut game, ENEMY);
    game.tile_mut(x, y).road = true;
    game.finish_pillage(HUMAN, x, y, crate::sim::PillageTarget::Road);
    assert_eq!(losses(&game, ENEMY, HUMAN), 1);
    game.finish_pillage(HUMAN, x, y, crate::sim::PillageTarget::Road);
    assert_eq!(losses(&game, ENEMY, HUMAN), 1, "there was no road left");

    for (size, expected) in [(6, 17), (1, 16)] {
        let mut game = game.clone();
        game.diplomacy.weariness = WarWeariness::default();
        let city = city_of(&mut game, ENEMY);
        city.size = size;
        city.whip_turns = 41;
        city.draft_turns = 20;
        let (id, x, y) = (city.id, city.x, city.y);
        let taker = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        game.capture_city_if_needed(taker, x, y);
        assert_eq!(losses(&game, ENEMY, HUMAN), expected);
        if let Some(city) = game.city_by_id(id) {
            assert_eq!((city.whip_turns, city.draft_turns), (20, 10));
        }
    }
}

#[test]
fn a_nuclear_strike_wearies_every_nation_it_hits_once() {
    let mut game = neighbors(Pact::War);
    let city = city_of(&mut game, ENEMY);
    let (x, y) = (city.x, city.y);
    game.spawn_unit(ENEMY, UnitKind::Warrior, x, y);
    game.spawn_unit(2, UnitKind::Warrior, x, y);
    let weapon = game.spawn_unit(HUMAN, UnitKind::ICBM, 8, 20);
    let weapon = game.unit_by_id(weapon).unwrap().clone();
    game.nuclear_strike(
        &weapon,
        crate::rules::engine_rules::ActionId::ExplodeNuclear,
        x,
        y,
    );
    assert_eq!(losses(&game, ENEMY, HUMAN), damage::NUCLEAR_STRIKE);
    assert_eq!(losses(&game, 2, HUMAN), damage::NUCLEAR_STRIKE);
}

#[test]
fn a_captured_worker_wearies_its_owner() {
    let mut game = neighbors(Pact::War);
    let (x, y) = tile_of(&mut game, ENEMY);
    let (nx, ny) = game.map_wrap.eight_way_neighbor(x, y, 2).unwrap();
    game.tile_mut(nx, ny).terrain = crate::sim::Terrain::Grassland;
    let soldier = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
    let worker = game.spawn_unit(ENEMY, UnitKind::Worker, nx, ny);
    assert!(game.apply(Command::CaptureUnits(soldier, nx, ny)));
    assert!(
        game.unit_by_id(worker)
            .is_none_or(|unit| unit.owner == HUMAN)
    );
    assert_eq!(losses(&game, ENEMY, HUMAN), damage::UNIT_CAPTURED);
}

#[test]
fn democracy_falls_only_above_ninety_points_per_living_contact() {
    let mut game = neighbors(Pact::War);
    game.set_scenario_diplomacy(HUMAN, 2, Pact::Peace, 0, [0, 0]);
    game.players[HUMAN].government = Government::DEMOCRACY;
    set_points(&mut game, HUMAN, 2, 500);
    set_points(&mut game, HUMAN, ENEMY, 181);
    game.check_war_weariness_revolution(HUMAN);
    assert_eq!(game.players[HUMAN].government, Government::DEMOCRACY);
    set_points(&mut game, HUMAN, ENEMY, 182);
    game.players[HUMAN].government = Government::REPUBLIC;
    game.check_war_weariness_revolution(HUMAN);
    assert_eq!(game.players[HUMAN].government, Government::REPUBLIC);
    game.players[HUMAN].government = Government::DEMOCRACY;
    game.check_war_weariness_revolution(HUMAN);
    assert_eq!(game.players[HUMAN].government, Government::ANARCHY);
}
