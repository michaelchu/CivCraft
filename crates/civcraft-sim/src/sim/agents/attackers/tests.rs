//! Attackers and Armies on the march, and the cities they march on.

use super::*;
use crate::sim::{Building, HUMAN, Pact, Terrain, UnitKind, offset_native_by_map};

const HOME: (i32, i32) = (20, 24);

/// Open grassland at war, with one city of nation 1 that two units hold.
fn front() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, HOME.0, HOME.1);
    for tile in &mut game.tiles {
        tile.owner = None;
        tile.river_edges = 0;
        tile.river = false;
        tile.road = false;
        tile.hut = false;
    }
    game.sign_pact(1, HUMAN, Pact::War);
    for _ in 0..2 {
        put(&mut game, 1, UnitKind::Spearman, HOME);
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

fn hurt(game: &mut Simulation, id: UnitId, hp: i32) {
    game.units.iter_mut().find(|unit| unit.id == id).unwrap().hp = hp;
}

fn refill(game: &mut Simulation, id: UnitId) {
    let moves = game.unit_move_rate(game.unit_by_id(id).unwrap());
    let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
    unit.moves_left = moves;
    unit.attacked = false;
}

fn enemy_city(game: &mut Simulation, at: (i32, i32), guards: usize) -> CityId {
    game.create_city(HUMAN, at.0, at.1);
    let id = game.cities.last().unwrap().id;
    for tile in &mut game.tiles {
        tile.owner = None;
    }
    for _ in 0..guards {
        put(game, HUMAN, UnitKind::Spearman, at);
    }
    id
}

fn war(game: &mut Simulation, id: UnitId) -> Option<&'static str> {
    let unit = game.unit_by_id(id).unwrap().clone();
    game.attacker_goes_to_war(&unit, &mut AttackersTurn::default())
}

fn target(game: &Simulation) -> Option<CityId> {
    let land = game.landmass(HOME.0, HOME.1).unwrap();
    game.land_target(1, land).map(|city| city.id)
}

#[test]
fn the_target_is_the_city_worth_most_to_the_forces_near_it() {
    let mut game = front();
    let far = enemy_city(&mut game, away(12, 0), 1);
    let near = enemy_city(&mut game, away(6, 0), 1);
    put(&mut game, 1, UnitKind::Swordsman, away(1, 0));
    game.choose_land_targets(1);
    assert_eq!(target(&game), Some(near));
    // A stronger garrison turns the choice.
    for _ in 0..8 {
        put(&mut game, HUMAN, UnitKind::Pikeman, away(6, 0));
    }
    game.choose_land_targets(1);
    assert_eq!(target(&game), Some(far));
    // Peace leaves nothing to march on, a new war finds it again at once.
    game.sign_pact(1, HUMAN, Pact::Peace);
    assert_eq!(target(&game), None);
    game.sign_pact(1, HUMAN, Pact::War);
    assert_eq!(target(&game), Some(far));
}

#[test]
fn a_nation_with_no_forces_has_no_target() {
    let mut game = front();
    enemy_city(&mut game, away(6, 0), 1);
    game.units.retain(|unit| unit.owner != 1);
    game.choose_land_targets(1);
    assert_eq!(target(&game), None);
}

#[test]
fn a_target_lasts_until_the_nation_looks_again() {
    let mut game = front();
    let first = enemy_city(&mut game, away(6, 0), 1);
    put(&mut game, 1, UnitKind::Swordsman, away(1, 0));
    game.choose_land_targets(1);
    let better = enemy_city(&mut game, away(3, 0), 0);
    assert_eq!(target(&game), Some(first));
    let looks = (0..200)
        .filter(|_| {
            game.ai.memory.land_targets = [(1, first)].into();
            game.refresh_land_targets(1);
            target(&game) == Some(better)
        })
        .count();
    assert!((15..=55).contains(&looks), "{looks} of 200");
}

#[test]
fn an_attacker_takes_fair_odds_and_declines_poor_ones() {
    let prey = away(5, 0);
    for (kind, fights) in [(UnitKind::Spearman, true), (UnitKind::Infantry, false)] {
        let mut game = front();
        let sword = put(&mut game, 1, UnitKind::Swordsman, away(4, 0));
        put(&mut game, HUMAN, kind, prey);
        assert_eq!(war(&mut game, sword) == Some("attack"), fights, "{kind:?}");
    }
}

#[test]
fn past_this_turn_only_enemies_beside_own_land_are_attacked() {
    let mut game = front();
    let sword = put(&mut game, 1, UnitKind::Swordsman, away(4, 0));
    let prey = away(7, 0);
    put(&mut game, HUMAN, UnitKind::Warrior, prey);
    assert_ne!(war(&mut game, sword), Some("attack"));
    game.tile_mut(prey.0, prey.1).owner = Some(1);
    assert_eq!(war(&mut game, sword), Some("attack"));
    assert_eq!(at(&game, sword), away(5, 0));
}

#[test]
fn a_farther_enemy_never_replaces_a_nearer_one() {
    let mut game = front();
    game.spawn_unit(HUMAN, UnitKind::Settler, 2, 2);
    game.spawn_unit(1, UnitKind::Settler, 4, 2);
    for tile in &mut game.tiles {
        tile.owner = Some(1);
    }
    let sword = put(&mut game, 1, UnitKind::Swordsman, away(4, 0));
    let near = put(&mut game, HUMAN, UnitKind::Spearman, away(5, 0));
    let easy = put(&mut game, HUMAN, UnitKind::Warrior, away(1, 0));
    hurt(&mut game, easy, 1);
    assert_eq!(war(&mut game, sword), Some("attack"));
    // It fought beside where it stood.
    let fought = game.unit_by_id(sword).is_none_or(|unit| unit.attacked);
    assert!(fought && game.unit_by_id(easy).is_some());
    let _ = near;
}

#[test]
fn the_city_marched_on_wants_better_odds() {
    let mut game = front();
    game.players[1].civilization_id = Some("germany".into());
    let city = enemy_city(&mut game, away(5, 0), 0);
    let pikeman = put(&mut game, HUMAN, UnitKind::Pikeman, away(5, 0));
    game.set_unit_state(pikeman, UnitState::Fortified);
    let sword = put(&mut game, 1, UnitKind::Swordsman, away(4, 0));
    let unit = game.unit_by_id(sword).unwrap().clone();
    let (x, y) = away(5, 0);
    let aggression = 8 * game.effective_aggression(1);
    let score = game.chance_at(&unit, x, y) + CITY;
    assert!(
        (ODDS + aggression..GOOD_ODDS + aggression).contains(&score),
        "{score} at aggression {aggression}"
    );
    let land = game.landmass(x, y).unwrap();
    game.ai.memory.land_targets = [(1, city)].into();
    assert!(!game.attacks_nearby(&unit, land, false, ODDS));
    game.ai.memory.land_targets.clear();
    assert!(game.attacks_nearby(&unit, land, false, ODDS));
}

#[test]
fn a_lone_attacker_goes_and_the_foremost_of_several_waits() {
    let mut game = front();
    enemy_city(&mut game, away(12, 0), 2);
    let first = put(&mut game, 1, UnitKind::Swordsman, away(5, 0));
    game.choose_land_targets(1);
    assert_eq!(war(&mut game, first), Some("ground_invasion"));
    assert_eq!(at(&game, first), away(6, 0));
    refill(&mut game, first);
    let second = put(&mut game, 1, UnitKind::Swordsman, away(3, 0));
    assert_eq!(war(&mut game, first), Some("awaits_attackers"));
    assert_eq!(at(&game, first), away(6, 0));
    assert_eq!(war(&mut game, second), Some("ground_invasion"));
    assert_eq!(at(&game, second), away(4, 0));
}

#[test]
fn a_hurt_attacker_rests_before_it_marches() {
    let mut game = front();
    enemy_city(&mut game, away(12, 0), 2);
    let sword = put(&mut game, 1, UnitKind::Swordsman, away(4, 0));
    hurt(&mut game, sword, 2);
    game.choose_land_targets(1);
    assert_eq!(war(&mut game, sword), Some("heals"));
    assert_eq!(at(&game, sword), away(4, 0));
    assert_eq!(game.unit_by_id(sword).unwrap().state, UnitState::Fortifying);
}

#[test]
fn an_attacker_keeps_a_thin_garrison_and_fills_one_nearby() {
    let mut game = front();
    let sword = put(&mut game, 1, UnitKind::Swordsman, HOME);
    let other = away(1, 1);
    game.create_city(1, other.0, other.1);
    assert_eq!(war(&mut game, sword), Some("reinforce"));
    assert_eq!(at(&game, sword), other);
    refill(&mut game, sword);
    assert_eq!(war(&mut game, sword), Some("city_defender"));
}

#[test]
fn attackers_fill_an_army_and_a_full_one_marches_alone() {
    let mut game = front();
    enemy_city(&mut game, away(12, 0), 2);
    let army = put(&mut game, 1, UnitKind::Army, HOME);
    game.choose_land_targets(1);
    assert_eq!(war(&mut game, army), Some("retreats"));
    let first = put(&mut game, 1, UnitKind::Swordsman, away(1, 0));
    assert_eq!(war(&mut game, first), Some("joins_army"));
    assert_eq!(at(&game, first), HOME);
    for _ in 0..2 {
        put(&mut game, 1, UnitKind::Swordsman, HOME);
    }
    let troops: Vec<UnitId> = game
        .units
        .iter()
        .filter(|unit| unit.kind == UnitKind::Swordsman)
        .map(|unit| unit.id)
        .collect();
    for id in troops {
        assert_eq!(war(&mut game, id), Some("joins_army"));
        assert_eq!(game.unit_by_id(id).unwrap().transport, Some(army));
    }
    put(&mut game, 1, UnitKind::Swordsman, away(1, 0));
    refill(&mut game, army);
    assert_eq!(war(&mut game, army), Some("ground_invasion"));
    assert_ne!(at(&game, army), HOME);
}

#[test]
fn prey_that_cannot_fight_is_worth_less() {
    let mut game = front();
    let spot = away(6, 0);
    put(&mut game, HUMAN, UnitKind::Worker, spot);
    assert_eq!(game.prey_divisor(spot.0, spot.1), 4);
    put(&mut game, HUMAN, UnitKind::Catapult, spot);
    assert_eq!(game.prey_divisor(spot.0, spot.1), 2);
    put(&mut game, HUMAN, UnitKind::Warrior, spot);
    assert_eq!(game.prey_divisor(spot.0, spot.1), 1);
}

#[test]
fn an_idle_attacker_hunts_the_nearest_enemy_on_its_landmass() {
    let mut game = front();
    let sword = put(&mut game, 1, UnitKind::Swordsman, away(2, 0));
    put(&mut game, HUMAN, UnitKind::Warrior, away(14, 0));
    put(&mut game, HUMAN, UnitKind::Warrior, away(8, 0));
    let unit = game.unit_by_id(sword).unwrap().clone();
    let land = game.landmass(HOME.0, HOME.1).unwrap();
    assert!(game.attacks_anywhere(&unit, land, false));
    let (x, y) = at(&game, sword);
    let (near, far) = (away(8, 0), away(2, 0));
    assert!(
        game.civ3_distance(x, y, near.0, near.1) < game.civ3_distance(far.0, far.1, near.0, near.1)
    );
}

#[test]
fn one_attacker_explores_in_war_and_two_in_peace() {
    for (pact, wanted) in [(Pact::War, 1), (Pact::Peace, 2)] {
        let mut game = front();
        game.create_city(HUMAN, away(14, 0).0, away(14, 0).1);
        game.sign_pact(1, HUMAN, pact);
        game.ai.memory.land_targets.clear();
        let land = game.landmass(HOME.0, HOME.1).unwrap();
        for _ in 0..wanted {
            let scout = put(&mut game, 1, UnitKind::Explorer, HOME);
            game.ai.memory.explorers.insert(scout);
            game.units.last_mut().unwrap().moves_left = 0;
        }
        let sword = put(&mut game, 1, UnitKind::Swordsman, away(2, 0));
        let unit = game.unit_by_id(sword).unwrap().clone();
        assert!(!game.explores(&unit, land));
        game.ai.memory.explorers.pop_first();
        assert!(game.explores(&unit, land));
    }
}

#[test]
fn a_defender_flies_to_the_airport_city_another_nation_marches_on() {
    let mut game = front();
    let spare = put(&mut game, 1, UnitKind::Spearman, HOME);
    for dx in [6, 10] {
        let to = away(dx, 0);
        game.create_city(1, to.0, to.1);
        put(&mut game, 1, UnitKind::Spearman, to);
    }
    for city in &mut game.cities {
        city.buildings.push(Building::AIRPORT);
    }
    let unit = game.unit_by_id(spare).unwrap().clone();
    assert!(!game.airlifts_to_defend(&unit));
    let marched_on = game.cities[2].id;
    game.ai.memory.land_targets.insert((HUMAN, marched_on));
    // Without an Airport it cannot receive.
    let mut closed = game.clone();
    closed.cities[2].buildings.clear();
    assert!(!closed.airlifts_to_defend(&unit));
    // One it stands in holds it.
    let mut home = game.clone();
    home.ai.memory.land_targets = [(HUMAN, home.cities[0].id)].into();
    assert!(!home.airlifts_to_defend(&unit));
    assert!(game.airlifts_to_defend(&unit));
    assert_eq!(at(&game, spare), away(10, 0));
}

#[test]
fn spare_defender_shares_explorer_limit_and_respects_a_planned_war() {
    let mut game = front();
    let rival = away(14, 0);
    game.create_city(HUMAN, rival.0, rival.1);
    game.sign_pact(1, HUMAN, Pact::Peace);
    game.ai.memory.land_targets.clear();
    let land = game.landmass(HOME.0, HOME.1).unwrap();
    let scout = put(&mut game, 1, UnitKind::Explorer, HOME);
    game.ai.memory.explorers.insert(scout);
    let id = put(&mut game, 1, UnitKind::Spearman, away(2, 0));
    let unit = game.unit_by_id(id).unwrap().clone();
    game.ai.memory.war_plans.insert((1, HUMAN));
    assert!(!game.explores(&unit, land));
    game.ai.memory.war_plans.clear();
    assert!(game.explores(&unit, land));
    assert_eq!(game.ai.memory.explorers.len(), 2);
}

#[test]
fn exhausted_land_survives_a_new_turn_and_only_binds_the_owner() {
    let mut game = front();
    let land = game.landmass(HOME.0, HOME.1).unwrap();
    let id = put(&mut game, 1, UnitKind::Spearman, away(2, 0));
    let unit = game.unit_by_id(id).unwrap().clone();
    for tile in &mut game.tiles {
        tile.known_by.set(1, true);
    }
    assert!(!game.explores(&unit, land));
    assert_eq!(game.ai.memory.exhausted_land, BTreeSet::from([(1, land)]));
    assert!(game.ai.memory.explorers.is_empty());

    // Reintroduce a frontier so the next search would succeed without
    // the gate. The region flag survives the turn boundary.
    game.turn += 1;
    for tile in &mut game.tiles {
        tile.known_by.set(1, false);
    }
    let other = put(&mut game, 2, UnitKind::Spearman, away(5, 0));
    game.refresh_visibility();
    assert!(!game.explores(&unit, land));
    assert_eq!(at(&game, id), (unit.x, unit.y));
    assert!(game.ai.memory.explorers.is_empty());
    // A direct search still has a destination, but does not clear the flag.
    game.run_auto_explorer(id);
    assert_ne!(at(&game, id), (unit.x, unit.y));
    assert!(game.ai.memory.exhausted_land.contains(&(1, land)));
    let other = game.unit_by_id(other).unwrap().clone();
    assert!(game.explores(&other, land));
    assert!(front().ai.memory.exhausted_land.is_empty());
}

#[test]
fn an_adjacent_enemy_worker_interrupts_exploration_without_exhausting_the_land() {
    let mut game = front();
    let id = put(&mut game, 1, UnitKind::Explorer, HOME);
    let unit = game.unit_by_id(id).unwrap().clone();
    put(
        &mut game,
        crate::sim::BARBARIANS,
        UnitKind::Warrior,
        away(-1, 0),
    );
    assert!(!game.interrupts_exploration(&unit));
    put(&mut game, HUMAN, UnitKind::Worker, away(1, 0));
    assert!(game.interrupts_exploration(&unit));
    assert!(!game.dispatch_explorer(&unit));
    assert!(!game.ai.memory.explorers.contains(&id));
    assert!(game.ai.memory.exhausted_land.is_empty());
    game.sign_pact(1, HUMAN, Pact::Peace);
    assert!(!game.interrupts_exploration(&unit));
}

#[test]
fn dedicated_explorer_ignores_quota_but_releases_its_order_on_exhaustion() {
    let mut game = front();
    let land = game.landmass(HOME.0, HOME.1).unwrap();
    let first = put(&mut game, 1, UnitKind::Warrior, HOME);
    let second = put(&mut game, 1, UnitKind::Warrior, HOME);
    game.ai.memory.explorers.extend([first, second]);
    let scout = put(&mut game, 1, UnitKind::Explorer, away(2, 0));
    for tile in &mut game.tiles {
        tile.known_by.set(1, false);
    }
    game.refresh_visibility();
    let unit = game.unit_by_id(scout).unwrap().clone();
    assert_eq!(game.dedicated_explorer(&unit), "explore");
    assert_ne!(at(&game, scout), (unit.x, unit.y));
    assert!(game.ai.memory.explorers.contains(&scout));
    game.turn += 1;
    game.update_activities_and_restore();
    for tile in &mut game.tiles {
        tile.known_by.set(1, true);
    }
    let unit = game.unit_by_id(scout).unwrap().clone();
    assert!(!game.dispatch_explorer(&unit));
    assert!(!game.ai.memory.explorers.contains(&scout));
    assert!(game.ai.memory.exhausted_land.contains(&(1, land)));
    assert!(game.disband_unit(first, None));
    assert!(!game.ai.memory.explorers.contains(&first));
}

#[test]
fn dedicated_explorer_disbands_in_city_only_after_an_earlier_failed_search() {
    use crate::sim::Production;
    let mut game = front();
    game.cities[0].production = Production::Unit(UnitKind::Swordsman);
    game.cities[0].shields = 0;
    let id = put(&mut game, 1, UnitKind::Explorer, HOME);
    let outside = put(&mut game, 1, UnitKind::Explorer, away(3, 0));
    for tile in &mut game.tiles {
        tile.known_by.set(1, true);
    }
    let unit = game.unit_by_id(id).unwrap().clone();
    assert_eq!(game.dedicated_explorer(&unit), "idle");
    assert_eq!(game.unit_by_id(id).unwrap().moves_left, 0);
    assert_eq!(game.cities[0].shields, 0);
    let field = game.unit_by_id(outside).unwrap().clone();
    assert_eq!(game.dedicated_explorer(&field), "idle");
    assert!(game.unit_by_id(outside).is_some());
    game.turn += 1;
    game.update_activities_and_restore();
    let unit = game.unit_by_id(id).unwrap().clone();
    let credit = game.production_cost(1, Production::Unit(unit.kind)) / 4;
    assert_eq!(game.dedicated_explorer(&unit), "disband");
    assert!(game.unit_by_id(id).is_none());
    assert_eq!(game.cities[0].shields, credit);
}

#[test]
fn campaign_forces_ignore_stale_assignments_and_private_enemy_settings() {
    let mut game = front();
    let near = enemy_city(&mut game, away(5, 0), 0);
    let far = enemy_city(&mut game, away(12, 0), 0);
    let attacker = put(&mut game, 1, UnitKind::Swordsman, away(4, 0));
    game.ai.memory.ground_targets.insert(attacker, far);
    game.players[HUMAN].rates = [100, 0, 0];
    game.players[HUMAN].researching = crate::sim::Tech::WRITING;
    game.choose_land_targets(1);
    assert_eq!(target(&game), Some(near));
    game.players[HUMAN].rates = [0, 100, 0];
    game.players[HUMAN].researching = crate::sim::Tech::BRONZE_WORKING;
    game.ai.memory.ground_targets.clear();
    game.choose_land_targets(1);
    assert_eq!(target(&game), Some(near));
    put(&mut game, 1, UnitKind::Tank, away(11, 0));
    game.choose_land_targets(1);
    assert_eq!(target(&game), Some(far));
}
