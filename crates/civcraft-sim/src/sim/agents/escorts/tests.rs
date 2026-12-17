//! Escorts for computer nations' units, and Settlers in danger.

use super::*;
use crate::sim::guards::GuardState;
use crate::sim::settler_danger::{Barbarians, DANGER};
use crate::sim::{HUMAN, Pact, Terrain, UnitKind, offset_native_by_map};

const HOME: (i32, i32) = (20, 24);

/// Open grassland with one city of nation 1.
fn homeland() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, HOME.0, HOME.1);
    for tile in &mut game.tiles {
        tile.owner = None;
        tile.river_edges = 0;
    }
    game
}

fn away(dx: i32, dy: i32) -> (i32, i32) {
    offset_native_by_map(HOME.0, HOME.1, dx, dy)
}

fn put(game: &mut Simulation, owner: usize, kind: UnitKind, at: (i32, i32)) -> UnitId {
    game.spawn_unit(owner, kind, at.0, at.1)
}

fn at(game: &Simulation, id: UnitId) -> (i32, i32) {
    let unit = game.unit_by_id(id).unwrap();
    (unit.x, unit.y)
}

fn takes(game: &mut Simulation, id: UnitId) -> bool {
    let unit = game.unit_by_id(id).unwrap().clone();
    game.take_charge(&unit, Charge::BEFORE_GARRISON)
}

fn moves(game: &mut Simulation, id: UnitId) {
    let founder = game.unit_by_id(id).unwrap().clone();
    game.run_ai_founder(&founder);
}

fn charge(game: &Simulation, id: UnitId) -> Option<UnitId> {
    game.escorted_charge(id).map(|unit| unit.id)
}

fn seeks_settlers(game: &Simulation, unit: &Unit, call: EscortCall) -> bool {
    game.charges_sought(unit, call).contains(&Charge::Settler)
}

#[test]
fn a_unit_takes_the_settler_beside_it_or_the_nearest_within_four_turns() {
    let mut game = homeland();
    let guard = put(&mut game, 1, UnitKind::Spearman, away(8, 0));
    let far = put(&mut game, 1, UnitKind::Settler, away(13, 0));
    assert!(!takes(&mut game, guard));
    let near = put(&mut game, 1, UnitKind::Settler, away(11, 0));
    assert!(takes(&mut game, guard));
    assert_eq!(charge(&game, guard), Some(near));
    let beside = put(&mut game, 1, UnitKind::Settler, away(8, 0));
    assert!(takes(&mut game, guard));
    assert_eq!(charge(&game, guard), Some(beside));
    assert_eq!(game.ai_guard_state(near), GuardState::None);
    assert_eq!(game.ai_guard_state(far), GuardState::None);
}

#[test]
fn a_damaged_unit_escorts_no_one() {
    let mut game = homeland();
    let guard = put(&mut game, 1, UnitKind::Spearman, away(8, 0));
    put(&mut game, 1, UnitKind::Settler, away(8, 0));
    game.units.iter_mut().find(|u| u.id == guard).unwrap().hp -= 1;
    assert!(!takes(&mut game, guard));
}

#[test]
fn only_a_nearer_unit_takes_an_escorts_place() {
    let mut game = homeland();
    let settler = put(&mut game, 1, UnitKind::Settler, away(8, 0));
    let first = put(&mut game, 1, UnitKind::Spearman, away(10, 0));
    let level = put(&mut game, 1, UnitKind::Spearman, away(6, 0));
    let nearer = put(&mut game, 1, UnitKind::Spearman, away(9, 0));
    assert!(takes(&mut game, first));
    assert!(!takes(&mut game, level));
    assert!(takes(&mut game, nearer));
    assert_eq!(charge(&game, nearer), Some(settler));
    assert_eq!(charge(&game, first), None);
}

#[test]
fn attackers_answer_first_abroad_then_before_any_contact_and_else_last() {
    let mut game = homeland();
    let id = put(&mut game, 1, UnitKind::Swordsman, away(5, 0));
    let unit = game.unit_by_id(id).unwrap().clone();
    game.diplomacy.relations.clear();
    assert!(!seeks_settlers(&game, &unit, EscortCall::First));
    assert!(seeks_settlers(&game, &unit, EscortCall::Second));
    game.create_city(HUMAN, away(-12, 0).0, away(-12, 0).1);
    // A nation met counts, at peace as in war.
    for pact in [Pact::Peace, Pact::War] {
        game.sign_pact(1, HUMAN, pact);
        assert!(!seeks_settlers(&game, &unit, EscortCall::Second));
        assert!(seeks_settlers(&game, &unit, EscortCall::Last));
    }
    game.cities.retain(|city| city.owner != 1);
    assert!(seeks_settlers(&game, &unit, EscortCall::First));
}

#[test]
fn an_escort_steps_first_and_the_settler_follows() {
    let mut game = homeland();
    let start = away(1, 0);
    let settler = put(&mut game, 1, UnitKind::Settler, start);
    let guard = put(&mut game, 1, UnitKind::Spearman, start);
    assert!(takes(&mut game, guard));
    moves(&mut game, settler);
    assert_ne!(at(&game, settler), start);
    assert_eq!(at(&game, settler), at(&game, guard));
    assert_eq!(charge(&game, guard), Some(settler));
}

#[test]
fn a_settler_leaves_alone_when_nothing_threatens() {
    let mut game = homeland();
    let settler = put(&mut game, 1, UnitKind::Settler, HOME);
    moves(&mut game, settler);
    assert_ne!(at(&game, settler), HOME);
}

#[test]
fn a_lone_settler_flees_even_a_neighbour_at_peace() {
    let mut game = homeland();
    put(&mut game, 1, UnitKind::Spearman, HOME);
    let settler = put(&mut game, 1, UnitKind::Settler, away(3, 0));
    put(&mut game, HUMAN, UnitKind::Warrior, away(6, 0));
    moves(&mut game, settler);
    let (x, y) = at(&game, settler);
    assert!(game.civ3_distance(x, y, HOME.0, HOME.1) < 3);
    assert_eq!(game.goto_orders.get(settler), Some(HOME));
}

#[test]
fn a_lone_settler_halts_at_danger_four_tiles_off() {
    let mut game = homeland();
    let settler = put(&mut game, 1, UnitKind::Settler, away(2, 0));
    put(&mut game, HUMAN, UnitKind::Warrior, away(6, 0));
    moves(&mut game, settler);
    assert_eq!(at(&game, settler), away(2, 0));
}

#[test]
fn a_settler_waits_in_a_guarded_city_and_goes_with_a_ready_escort() {
    let mut game = homeland();
    put(&mut game, 1, UnitKind::Spearman, HOME);
    let settler = put(&mut game, 1, UnitKind::Settler, HOME);
    put(&mut game, HUMAN, UnitKind::Warrior, away(-3, 0));
    moves(&mut game, settler);
    assert_eq!(at(&game, settler), HOME);
    let guard = put(&mut game, 1, UnitKind::Spearman, HOME);
    assert!(takes(&mut game, guard));
    moves(&mut game, settler);
    assert_ne!(at(&game, settler), HOME);
}

#[test]
fn a_settler_waits_for_a_wounded_escort() {
    let mut game = homeland();
    let start = away(1, 0);
    let settler = put(&mut game, 1, UnitKind::Settler, start);
    let guard = put(&mut game, 1, UnitKind::Spearman, start);
    assert!(takes(&mut game, guard));
    game.units.iter_mut().find(|u| u.id == guard).unwrap().hp -= 1;
    moves(&mut game, settler);
    assert_eq!(at(&game, settler), start);
}

#[test]
fn unarmed_foreigners_and_quiet_camps_are_no_danger() {
    let mut game = homeland();
    let id = put(&mut game, 1, UnitKind::Settler, away(3, 0));
    let settler = game.unit_by_id(id).unwrap().clone();
    let camp = away(5, 0);
    put(&mut game, HUMAN, UnitKind::Worker, away(4, 0));
    put(&mut game, BARBARIANS, UnitKind::Warrior, camp);
    assert!(!game.settler_in_danger(&settler, DANGER, Barbarians::None));
    assert!(game.settler_in_danger(&settler, DANGER, Barbarians::NotQuietCamps));
    game.camps.push(crate::sim::environment::camps::Camp {
        tribe: "Huns".into(),
        at: camp,
    });
    assert!(!game.settler_in_danger(&settler, DANGER, Barbarians::NotQuietCamps));
    assert!(game.settler_in_danger(&settler, DANGER, Barbarians::All));
    put(&mut game, BARBARIANS, UnitKind::Warrior, camp);
    assert!(game.settler_in_danger(&settler, DANGER, Barbarians::NotQuietCamps));
}

#[test]
fn a_fleeing_settler_prefers_a_guarded_city_to_a_nearer_empty_one() {
    let mut game = homeland();
    let (x, y) = away(8, 0);
    game.create_city(1, x, y);
    put(&mut game, 1, UnitKind::Spearman, HOME);
    let settler = put(&mut game, 1, UnitKind::Settler, away(6, 0));
    put(&mut game, HUMAN, UnitKind::Warrior, away(6, 3));
    moves(&mut game, settler);
    assert_eq!(game.goto_orders.get(settler), Some(HOME));
}

#[test]
fn an_escort_boards_the_ship_its_settler_is_on() {
    let mut game = homeland();
    for dx in 1..=2 {
        let (x, y) = away(dx, 0);
        game.tile_mut(x, y).terrain = Terrain::Coast;
    }
    put(&mut game, 1, UnitKind::Spearman, HOME);
    let guard = put(&mut game, 1, UnitKind::Spearman, HOME);
    let settler = put(&mut game, 1, UnitKind::Settler, HOME);
    let ship = put(&mut game, 1, UnitKind::Galley, HOME);
    assert!(takes(&mut game, guard));
    assert!(game.board_specific_ship(settler, ship));
    game.call_escorts(settler);
    assert_eq!(game.unit_by_id(guard).unwrap().transport, Some(ship));
    assert_eq!(charge(&game, guard), Some(settler));
}

fn escorts(game: &Simulation, id: UnitId) -> usize {
    game.escorts_of(id).count()
}

fn dear_kind(role: Role, least: i32) -> UnitKind {
    UnitKind::all()
        .find(|kind| kind.has_ai_strategy(role) && kind.conquests_rule().cost >= least)
        .unwrap()
}

#[test]
fn a_dear_unit_is_worth_more_escorts() {
    let mut game = homeland();
    let needed = |game: &mut Simulation, kind| {
        let id = put(game, 1, kind, away(8, 0));
        game.escorts_needed(game.unit_by_id(id).unwrap())
    };
    assert_eq!(needed(&mut game, UnitKind::Leader), 1);
    assert_eq!(needed(&mut game, UnitKind::Settler), 1);
    assert_eq!(needed(&mut game, UnitKind::Catapult), 1);
    assert_eq!(needed(&mut game, dear_kind(Role::Artillery, 80)), 2);
    assert_eq!(needed(&mut game, UnitKind::Army), 3);
}

#[test]
fn an_army_gathers_three_escorts_and_no_more() {
    let mut game = homeland();
    let army = put(&mut game, 1, UnitKind::Army, away(8, 0));
    for _ in 0..3 {
        let guard = put(&mut game, 1, UnitKind::Spearman, away(8, 0));
        assert!(takes(&mut game, guard));
    }
    let fourth = put(&mut game, 1, UnitKind::Spearman, away(8, 0));
    assert!(!takes(&mut game, fourth));
    assert_eq!(escorts(&game, army), 3);
    assert!(game.validate_ai_guards());
    game.refresh_ai_guards();
    assert_eq!(escorts(&game, army), 3);
}

#[test]
fn a_defender_prefers_leaders_then_armies_then_settlers() {
    let mut game = homeland();
    let guard = put(&mut game, 1, UnitKind::Spearman, away(8, 0));
    let settler = put(&mut game, 1, UnitKind::Settler, away(8, 0));
    assert!(takes(&mut game, guard));
    assert_eq!(charge(&game, guard), Some(settler));
    let army = put(&mut game, 1, UnitKind::Army, away(8, 0));
    assert!(takes(&mut game, guard));
    assert_eq!(charge(&game, guard), Some(army));
    let leader = put(&mut game, 1, UnitKind::Leader, away(9, 0));
    assert!(takes(&mut game, guard));
    assert_eq!(charge(&game, guard), Some(leader));
}

#[test]
fn an_attacker_goes_to_leaders_but_never_to_armies_or_artillery() {
    let mut game = homeland();
    let id = put(&mut game, 1, UnitKind::Swordsman, away(5, 0));
    let attacker = game.unit_by_id(id).unwrap().clone();
    assert!(
        game.charges_sought(&attacker, EscortCall::First)
            .contains(&Charge::Leader)
    );
    for call in [EscortCall::First, EscortCall::Second, EscortCall::Last] {
        let sought = game.charges_sought(&attacker, call);
        assert!(!sought.contains(&Charge::Army) && !sought.contains(&Charge::Artillery));
    }
    let id = put(&mut game, 1, UnitKind::Spearman, away(5, 0));
    let defender = game.unit_by_id(id).unwrap().clone();
    assert_eq!(
        game.charges_sought(&defender, EscortCall::Second),
        [Charge::Artillery]
    );
}

#[test]
fn a_defender_with_nothing_else_to_do_goes_to_an_attacker_no_faster_than_it() {
    let mut game = homeland();
    let guard = put(&mut game, 1, UnitKind::Spearman, away(5, 0));
    let unit = game.unit_by_id(guard).unwrap().clone();
    for call in [EscortCall::First, EscortCall::Second] {
        assert!(!game.charges_sought(&unit, call).contains(&Charge::Attacker));
    }
    let sought = game.charges_sought(&unit, EscortCall::Last);
    assert_eq!(sought, [Charge::Attacker]);
    put(&mut game, 1, UnitKind::Horseman, away(5, 0));
    assert!(!game.take_charge(&unit, &sought));
    let foot = put(&mut game, 1, UnitKind::Archer, away(5, 0));
    assert!(game.take_charge(&unit, &sought));
    assert_eq!(charge(&game, guard), Some(foot));
    // Another attacker never does.
    let id = put(&mut game, 1, UnitKind::Swordsman, away(5, 0));
    let attacker = game.unit_by_id(id).unwrap().clone();
    assert!(
        !game
            .charges_sought(&attacker, EscortCall::Last)
            .contains(&Charge::Attacker)
    );
}

#[test]
fn an_attacker_waits_for_hurt_escorts_unless_more_are_sound() {
    let mut game = homeland();
    let id = put(&mut game, 1, UnitKind::Archer, away(5, 0));
    let attacker = game.unit_by_id(id).unwrap().clone();
    // It does not wait for an escort to come.
    assert!(!game.waits_for_hurt_escorts(&attacker));
    let hurt = put(&mut game, 1, UnitKind::Spearman, away(5, 0));
    assert!(game.assign_ai_guard(hurt, GuardTarget::Unit(id)));
    assert!(!game.waits_for_hurt_escorts(&attacker));
    game.units.iter_mut().find(|u| u.id == hurt).unwrap().hp = 1;
    assert!(game.waits_for_hurt_escorts(&attacker));
    for _ in 0..2 {
        let sound = put(&mut game, 1, UnitKind::Spearman, away(5, 0));
        assert!(game.assign_ai_guard(sound, GuardTarget::Unit(id)));
    }
    assert!(!game.waits_for_hurt_escorts(&attacker));
}

#[test]
fn artillery_resting_in_a_city_calls_for_no_escort() {
    let mut game = homeland();
    let gun = put(&mut game, 1, UnitKind::Catapult, HOME);
    let guard = put(&mut game, 1, UnitKind::Spearman, HOME);
    let unit = game.unit_by_id(guard).unwrap().clone();
    game.set_unit_state(gun, UnitState::Fortified);
    assert!(!game.take_charge(&unit, &[Charge::Artillery]));
    game.set_unit_state(gun, UnitState::Idle);
    assert!(game.take_charge(&unit, &[Charge::Artillery]));
}

#[test]
fn artillery_and_leaders_wait_for_an_escort() {
    for kind in [UnitKind::Catapult, UnitKind::Leader] {
        let mut game = homeland();
        let id = put(&mut game, 1, kind, away(4, 0));
        let unit = game.unit_by_id(id).unwrap().clone();
        assert!(!game.travels_with_escort(&unit));
        let guard = put(&mut game, 1, UnitKind::Spearman, away(4, 0));
        assert!(game.assign_ai_guard(guard, GuardTarget::Unit(id)));
        assert!(game.travels_with_escort(&unit));
    }
}

#[test]
fn a_lone_leader_flees_to_a_city() {
    let mut game = homeland();
    put(&mut game, 1, UnitKind::Spearman, HOME);
    let id = put(&mut game, 1, UnitKind::Leader, away(3, 0));
    put(&mut game, HUMAN, UnitKind::Warrior, away(5, 0));
    let unit = game.unit_by_id(id).unwrap().clone();
    game.diplomacy.relations.clear();
    assert!(!game.travels_with_escort(&unit));
    assert_eq!(
        at(&game, id),
        away(3, 0),
        "a neighbour at peace is no threat"
    );
    game.sign_pact(1, HUMAN, Pact::War);
    assert!(!game.travels_with_escort(&unit));
    assert_ne!(at(&game, id), away(3, 0));
    assert_eq!(game.goto_orders.get(id), Some(HOME));
}

#[test]
fn an_escort_takes_an_empty_enemy_city() {
    let mut game = homeland();
    let army = put(&mut game, 1, UnitKind::Army, away(5, 0));
    let guard = put(&mut game, 1, UnitKind::Spearman, away(5, 0));
    assert!(takes(&mut game, guard));
    let (x, y) = away(6, 0);
    game.create_city(HUMAN, x, y);
    game.cities.last_mut().unwrap().size = 4;
    game.units.retain(|unit| unit.owner != HUMAN);
    game.sign_pact(1, HUMAN, Pact::War);
    assert!(game.follow_charge(guard));
    assert_eq!(game.city_at(x, y).map(|city| city.owner), Some(1));
    assert_eq!(charge(&game, guard), Some(army));
}

#[test]
fn an_escort_pillages_enemy_land_once_its_charge_is_spent() {
    let mut game = homeland();
    let (x, y) = away(8, 0);
    let army = put(&mut game, 1, UnitKind::Army, (x, y));
    let guard = put(&mut game, 1, UnitKind::Spearman, (x, y));
    assert!(takes(&mut game, guard));
    game.sign_pact(1, HUMAN, Pact::War);
    game.tile_mut(x, y).owner = Some(HUMAN);
    game.tile_mut(x, y).road = true;
    assert!(game.follow_charge(guard));
    assert!(game.tile(x, y).road);
    game.units
        .iter_mut()
        .find(|u| u.id == army)
        .unwrap()
        .moves_left = 0;
    assert!(game.follow_charge(guard));
    assert!(!game.tile(x, y).road);
    assert_eq!(charge(&game, guard), Some(army));
}

#[test]
fn a_metropolis_keeps_its_only_gun() {
    let mut game = homeland();
    let gun = put(&mut game, 1, UnitKind::Catapult, HOME);
    let gun = game.unit_by_id(gun).unwrap().clone();
    assert!(!game.keeps_artillery_in_city(&gun));
    game.cities[0].size = 13;
    assert!(game.keeps_artillery_in_city(&gun));
    put(&mut game, 1, UnitKind::Catapult, HOME);
    assert!(!game.keeps_artillery_in_city(&gun));
}

/// Open shallow water with ships of nation 1.
fn fleet() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Coast);
    for tile in &mut game.tiles {
        tile.known_by.fill(true);
        tile.hut = false;
    }
    game
}

fn loaded(game: &mut Simulation, ship: UnitId, kind: UnitKind, count: usize) {
    let at = game.unit_by_id(ship).map(|ship| (ship.x, ship.y)).unwrap();
    for _ in 0..count {
        let id = game.spawn_unit(1, kind, at.0, at.1);
        assert!(game.board_specific_ship(id, ship));
    }
}

#[test]
fn ships_are_worth_one_to_three_escorts_by_cost_cargo_and_room() {
    let mut game = fleet();
    let mut needed = |kind, aboard| {
        let ship = game.spawn_unit(1, kind, 20, 24);
        loaded(&mut game, ship, UnitKind::Marine, aboard);
        game.escorts_needed(game.unit_by_id(ship).unwrap())
    };
    assert_eq!(needed(UnitKind::Galley, 0), 1);
    assert_eq!(needed(UnitKind::Galleon, 0), 2);
    assert_eq!(needed(UnitKind::Galleon, 4), 3);
    assert_eq!(needed(UnitKind::Transport, 0), 3);
    assert_eq!(needed(UnitKind::Transport, 6), 3);
}

#[test]
fn warships_escort_loaded_ships_first_then_those_no_faster() {
    let mut game = fleet();
    let guard = game.spawn_unit(1, UnitKind::Ironclad, 20, 24);
    let charge_of = |game: &Simulation| {
        let mut game = game.clone();
        let unit = game.unit_by_id(guard).unwrap().clone();
        game.escorts_a_ship(&unit)
            .then(|| game.escorted_charge(guard).unwrap().id)
    };
    assert_eq!(charge_of(&game), None);
    // An Ironclad has three moves, a Transport six and a Galley three.
    let fast = game.spawn_unit(1, UnitKind::Transport, 21, 24);
    assert_eq!(charge_of(&game), Some(fast));
    let slow = game.spawn_unit(1, UnitKind::Galley, 23, 24);
    assert_eq!(charge_of(&game), Some(slow));
    let full = game.spawn_unit(1, UnitKind::Galley, 25, 24);
    loaded(&mut game, full, UnitKind::Warrior, 1);
    assert_eq!(charge_of(&game), Some(full));
    // Nobody past four turns, and no damaged, hidden or unseen escort.
    let mut far = game.clone();
    for unit in far.units.iter_mut().filter(|unit| unit.id != guard) {
        unit.x = 36;
    }
    assert_eq!(charge_of(&far), None);
    for kind in [UnitKind::Privateer, UnitKind::Submarine, UnitKind::Galley] {
        let other = game.spawn_unit(1, kind, 22, 24);
        let unit = game.unit_by_id(other).unwrap().clone();
        assert!(!game.clone().escorts_a_ship(&unit), "{}", kind.name());
    }
    game.units
        .iter_mut()
        .find(|unit| unit.id == guard)
        .unwrap()
        .hp -= 1;
    assert_eq!(charge_of(&game), None);
}

#[test]
fn a_ship_waits_for_its_escorts_and_some_never_sail_alone() {
    let mut game = fleet();
    let galleon = game.spawn_unit(1, UnitKind::Galleon, 20, 24);
    let transport = game.spawn_unit(1, UnitKind::Transport, 20, 24);
    let waits = |game: &Simulation, id| game.waits_for_ship_escorts(game.unit_by_id(id).unwrap());
    assert!(!waits(&game, galleon) && waits(&game, transport));
    let guard = game.spawn_unit(1, UnitKind::Destroyer, 20, 24);
    for ship in [galleon, transport] {
        assert!(game.assign_ai_guard(guard, GuardTarget::Unit(ship)));
        assert!(!waits(&game, ship));
        let mut elsewhere = game.clone();
        let unit = elsewhere.units.iter_mut().find(|unit| unit.id == guard);
        unit.unwrap().x = 21;
        assert!(waits(&elsewhere, ship));
        let mut spent = game.clone();
        let unit = spent.units.iter_mut().find(|unit| unit.id == guard);
        unit.unwrap().moves_left = 0;
        assert!(waits(&spent, ship));
    }
}
