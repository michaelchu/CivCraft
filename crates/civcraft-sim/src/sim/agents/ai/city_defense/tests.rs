use super::super::UnitKind;
use super::*;
use crate::sim::{Base, CityId, Government, HUMAN, Pact, Resource, Tech, Terrain};
use crate::sim::{MOVE_FRAGMENTS, offset_native_by_map};

fn city_fixture(size: i32) -> (Simulation, CityId) {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.ai.memory.ground_targets.clear();
    game.ai.memory.settlement_targets.clear();
    game.ai.memory.guard_targets.clear();
    game.ai.memory.unit_guards.clear();
    game.ai.hunter_targets.clear();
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
fn future_defender_forecast_scores_a_buildable_trained_counter_unit() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.ai.memory.ground_targets.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.hut = false;
        tile.resource = None;
        tile.road = false;
        tile.railroad = false;
        tile.river = false;
        tile.known_by.set(1, true);
    }
    game.sign_pact(1, HUMAN, Pact::War);
    let origin = (10, 24);
    let target = offset_native_by_map(origin.0, origin.1, 5, 0);
    game.create_city(HUMAN, target.0, target.1);
    game.cities[0].buildings.push(Building::BARRACKS);
    game.players[HUMAN].known = vec![Tech::GUNPOWDER];
    // Musketman requires connected Saltpeter in the Conquests roster.
    let center = game.tile_mut(target.0, target.1);
    center.terrain = Terrain::Hills;
    center.resource = Some(Resource::Saltpeter);
    center.owner = Some(HUMAN);
    center.road = true;
    game.players[HUMAN].gold = 0;
    let guard = game.spawn_unit(HUMAN, UnitKind::Warrior, target.0, target.1);
    game.units.last_mut().unwrap().hp = 1;
    let id = game.spawn_unit(1, UnitKind::Marine, origin.0, origin.1);
    game.units
        .iter_mut()
        .find(|unit| unit.id == id)
        .unwrap()
        .moves_left = UnitKind::Marine.stats().moves * MOVE_FRAGMENTS;
    let attacker = game.unit_by_id(id).unwrap().clone();
    let city = &game.cities[0];
    let near = game.anticipated_city_defender(city, &attacker, 1, false);
    let far = game.anticipated_city_defender(city, &attacker, 2, false);
    let immediate = near.as_ref().is_some_and(|u| u.id == guard && u.hp == 1);
    let musketman_buildable = game.unit_buildable(city, UnitKind::Musketman);
    let prepared = far.as_ref().is_some_and(|u| {
        u.id != guard
            && game.unit_buildable(city, u.kind)
            && u.veteran > 0
            && u.hp >= u.kind.stats().hp
    });
    assert!(immediate);
    assert!(musketman_buildable);
    assert!(prepared);
}

/// Two towns of one nation, and as many Spearmen in the first as given.
fn two_towns(spearmen: usize) -> (Simulation, Vec<UnitId>) {
    let (mut game, _) = city_fixture(5);
    game.players[1].known = vec![Tech::BRONZE_WORKING];
    game.create_city(1, 14, 24);
    game.cities[1].size = 5;
    let units = (0..spearmen)
        .map(|_| {
            let id = game.spawn_unit(1, UnitKind::Spearman, 10, 24);
            set_moves(&mut game, id);
            id
        })
        .collect();
    (game, units)
}

#[test]
fn a_spare_defender_walks_to_a_city_short_of_defenders_in_peace() {
    let (mut game, units) = two_towns(3);
    game.run_ai_player(1);
    let left = units
        .iter()
        .filter(|&&id| {
            game.unit_by_id(id)
                .is_some_and(|unit| (unit.x, unit.y) != (10, 24))
        })
        .count();
    assert_eq!(left, 1);
}

#[test]
fn only_a_spare_defender_sallies() {
    for (spearmen, sallies) in [(2, false), (3, true)] {
        let (mut game, _) = two_towns(spearmen);
        // The other town wants nobody sent to it.
        for _ in 0..2 {
            game.spawn_unit(1, UnitKind::Spearman, 14, 24);
        }
        game.sign_pact(1, HUMAN, Pact::War);
        let (x, y) = offset_native_by_map(10, 24, 1, 0);
        let prey = game.spawn_unit(HUMAN, UnitKind::Catapult, x, y);
        game.run_ai_player(1);
        let hurt = game
            .unit_by_id(prey)
            .is_none_or(|unit| unit.owner != HUMAN || unit.hp < unit.max_hit_points());
        assert_eq!(hurt, sallies, "{spearmen} Spearmen");
    }
}

#[test]
fn city_defender_does_not_apply_an_extra_wall_factor_without_threats() {
    let (mut game, _) = city_fixture(1);
    let (x, y) = (10, 24);
    game.tile_mut(x, y).base = Some(Base::Fortress);
    game.spawn_unit(1, UnitKind::Warrior, x, y);

    assert!(game.advisor_city_has_defense_effect(&game.cities[0]));
    let assessment = game.advisor_guard_city_assessment(&game.cities[0]);
    // Matchup defense is already included. No additional wall multiplier.
    assert_eq!(assessment.danger, 0);
    assert_eq!(assessment.defense, 1);
    assert_eq!(assessment.defense_igwall, 1);
}

/// The worked example of `0x454600`: a town of five wants two defenders.
#[test]
fn a_town_holds_the_defenders_it_wants_and_lets_the_weakest_go() {
    let (mut game, _) = city_fixture(5);
    // Use the standard Spearman line regardless of the generated civilization.
    game.use_output_neutral_civilization(1);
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
    assert!(game.follow_charge(escort));
    assert!(!game.escorts_a_unit(escort));
    assert!(game.held_garrisons(1).contains(&escort));
    game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    game.sign_pact(1, HUMAN, Pact::War);
    game.tile_mut(11, 25).owner = Some(1);
    game.spawn_unit(HUMAN, UnitKind::Warrior, 11, 25);
    assert_eq!(game.held_garrisons(1).len(), 2);
}

#[test]
fn spare_defender_prefers_an_empty_own_city_only_within_three_turns() {
    for (distance, stationed, prefers_home) in [
        (3, UnitKind::Worker, true),
        (4, UnitKind::Worker, false),
        (3, UnitKind::Spearman, false),
    ] {
        let mut game = Simulation::empty_grassland_world();
        let home = offset_native_by_map(20, 24, distance, 0);
        let enemy = offset_native_by_map(20, 24, -1, 0);
        game.create_city(1, home.0, home.1);
        game.create_city(HUMAN, enemy.0, enemy.1);
        game.sign_pact(1, HUMAN, Pact::War);
        game.spawn_unit(1, stationed, home.0, home.1);
        let id = game.spawn_unit(1, UnitKind::Spearman, 20, 24);
        let unit = game.unit_by_id(id).unwrap().clone();
        let land = game.landmass(20, 24).unwrap();
        assert!(game.defender_to_empty_city(&unit, land));
        let now = game.unit_by_id(id).unwrap();
        assert_eq!(
            (now.x, now.y) != enemy,
            prefers_home,
            "{distance} {stationed:?}"
        );
    }
}

#[test]
fn hostile_city_needs_a_ground_defender_to_stop_the_early_search() {
    let mut game = Simulation::empty_grassland_world();
    game.create_city(1, 10, 24);
    game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    let enemy = offset_native_by_map(20, 24, -2, 0);
    game.create_city(HUMAN, enemy.0, enemy.1);
    game.sign_pact(1, HUMAN, Pact::War);
    game.spawn_unit(HUMAN, UnitKind::Warrior, enemy.0, enemy.1);
    let id = game.spawn_unit(1, UnitKind::Spearman, 20, 24);
    let unit = game.unit_by_id(id).unwrap().clone();
    let land = game.landmass(20, 24).unwrap();
    assert!(!game.defender_to_empty_city(&unit, land));
}

#[test]
fn spare_defender_explores_before_retreating_to_a_full_city() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 20, 24);
    for _ in 0..2 {
        game.spawn_unit(1, UnitKind::Spearman, 20, 24);
    }
    let (x, y) = offset_native_by_map(20, 24, 2, 0);
    let id = game.spawn_unit(1, UnitKind::Spearman, x, y);
    game.tile_mut(x, y).known_by.set(1, true);
    let frontier = offset_native_by_map(x, y, 1, 0);
    game.tile_mut(frontier.0, frontier.1).known_by.set(1, true);
    let unknown = offset_native_by_map(x, y, 2, 0);
    game.tile_mut(unknown.0, unknown.1).known_by.set(1, false);
    let unit = game.unit_by_id(id).unwrap().clone();
    assert_eq!(game.run_spare_defender(&unit), "fallback_explore");
}
