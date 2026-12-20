//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::UnitId;
use crate::sim::{HUMAN, POWER_FACTOR, Resource, Terrain, offset_native_by_map};

/// AI estimates and real combat share one attack power (review DRY-8). A
/// Cruise Missile has PRTO attack 0 but strikes with its bombard strength, so
/// the advisor must see an enemy missile as a threat to the city.
#[test]
fn ai_attack_power_matches_combat_and_sees_cruise_missiles() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 24);
    let city = game.cities[0].clone();
    for kind in UnitKind::all() {
        let unit = game.make_unit(UnitId::VIRTUAL, 1, kind, city.x, city.y);
        assert_eq!(
            Simulation::attack_power(&unit),
            unit.veteran_attack_power(),
            "{kind:?}"
        );
    }
    let missile = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::CruiseMissile, city.x, city.y);
    assert_eq!(UnitKind::CruiseMissile.stats().attack, 0);
    assert_eq!(
        missile.veteran_attack_power(),
        UnitKind::CruiseMissile.conquests_rule().bombard_strength * POWER_FACTOR
    );
    assert!(game.advisor_threat_vulnerability(&city, &missile) > 1);
}

#[test]
fn a_reachable_enemy_does_not_change_the_price_of_an_advance() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known = vec![Tech::BRONZE_WORKING];
    game.players[1].known.clear();
    let (x, y) = (20, 20);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.create_city(1, x, y);
    // Contact itself lowers the beaker price. Hold it fixed across the move.
    game.make_diplomatic_contact(HUMAN, 1);
    let peaceful_price = game.tech_sell_price(HUMAN, 1, Tech::BRONZE_WORKING);
    let (nx, ny) = offset_native_by_map(x, y, 1, 0);
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).known_by.set(1, true);
    game.spawn_unit(HUMAN, UnitKind::Swordsman, nx, ny);
    assert_eq!(
        game.tech_sell_price(HUMAN, 1, Tech::BRONZE_WORKING),
        peaceful_price
    );
}

#[test]
fn defender_forecast_preserves_stronger_veterans_and_production_heals_estimates() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.create_city(HUMAN, 10, 24);
    game.players[HUMAN].known = vec![Tech::GUNPOWDER];
    let city = game.cities[0].clone();
    let id = game.spawn_unit(HUMAN, UnitKind::Marine, city.x, city.y);
    game.units.last_mut().unwrap().set_experience_rank(3);
    let attacker = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Chariot, city.x, city.y);
    assert_eq!(
        game.anticipated_city_defender(&city, &attacker, 3, false)
            .unwrap()
            .id,
        id
    );
    game.units.last_mut().unwrap().hp = 1;
    let actual = game
        .anticipated_city_defender(&city, &attacker, 1, false)
        .unwrap();
    let production = game
        .anticipated_city_defender(&city, &attacker, 1, true)
        .unwrap();
    assert_eq!(actual.hp, 1);
    assert_eq!(production.hp, production.max_hit_points());
    assert_eq!(game.units.last().unwrap().hp, 1);
}

#[test]
fn counter_defender_selection_accounts_for_attacker_class_and_naval_city_penalty() {
    let mut game = Simulation::flat_world(Terrain::Sea);
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.create_city(HUMAN, 10, 24);
    game.players[HUMAN].known = vec![Tech::BRONZE_WORKING, Tech::GUNPOWDER, Tech::ROBOTICS];
    for (step, terrain, resource) in [
        (-1, Terrain::Hills, Resource::Aluminum),
        (-2, Terrain::Mountains, Resource::Uranium),
        (-3, Terrain::Desert, Resource::Saltpeter),
    ] {
        let (x, y) = offset_native_by_map(10, 24, step, 0);
        let tile = game.tile_mut(x, y);
        tile.terrain = terrain;
        tile.owner = Some(HUMAN);
        tile.resource = Some(resource);
        tile.road = true;
    }
    let city = &game.cities[0];
    let air = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Fighter, city.x, city.y);
    let land = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Swordsman, city.x, city.y);
    // Only anti-air units counter aircraft; no ground unit is ever the answer.
    assert_eq!(
        game.defender_versus(city, &air).unwrap().kind,
        UnitKind::AegisCruiser
    );
    // A ship in port cannot replace the land garrison.
    assert_eq!(
        game.defender_versus(city, &land).unwrap().kind,
        UnitKind::Musketman
    );
    assert!(game.production_city_defender(city).is_some_and(|kind| {
        crate::sim::action_rules::unit_has_role(kind, "DefendGood")
            || crate::sim::action_rules::unit_has_role(kind, "DefendOk")
    }));
}

fn island_city_with_known(known: Vec<Tech>) -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Sea);
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.create_city(HUMAN, 10, 24);
    game.players[HUMAN].known = known;
    // Connect the strategic resources the units below need.
    for (step, terrain, resource) in [
        (-1, Terrain::Hills, Resource::Aluminum),
        (-2, Terrain::Mountains, Resource::Uranium),
        (-3, Terrain::Desert, Resource::Saltpeter),
    ] {
        let (x, y) = offset_native_by_map(10, 24, step, 0);
        let tile = game.tile_mut(x, y);
        tile.terrain = terrain;
        tile.owner = Some(HUMAN);
        tile.resource = Some(resource);
        tile.road = true;
    }
    game
}

#[test]
fn counter_defender_is_never_older_than_the_newest_dedicated_defender() {
    let game = island_city_with_known(vec![Tech::BRONZE_WORKING, Tech::GUNPOWDER]);
    let city = &game.cities[0];
    let land = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Swordsman, city.x, city.y);
    // Without connected Iron a Warrior is still buildable and cheap, but a
    // Musketman (Middle Ages defender) must replace it as the counter.
    assert!(UnitKind::Musketman.era() > UnitKind::Warrior.era());
    assert!(game.unit_buildable(city, UnitKind::Warrior));
    assert!(game.unit_buildable(city, UnitKind::Musketman));
    let floor = UnitKind::Musketman.era();
    let pick = game.defender_versus(city, &land).unwrap().kind;
    assert!(pick.era() >= floor, "{pick:?}");
    assert_ne!(pick, UnitKind::Warrior);
}

#[test]
fn newer_offensive_units_do_not_remove_the_standing_defender() {
    // Invention unlocks Longbowman/Berserk (Offense role) but no new defender:
    // the Ancient Spearman remains a valid counter and a counter still exists.
    let game = island_city_with_known(vec![Tech::BRONZE_WORKING, Tech::INVENTION]);
    let city = &game.cities[0];
    let land = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Swordsman, city.x, city.y);
    assert!(game.unit_buildable(city, UnitKind::Spearman));
    assert!(game.defender_versus(city, &land).is_some());
}

#[test]
fn counter_defender_versus_aircraft_is_never_a_ground_unit() {
    let air = |game: &Simulation| {
        let city = &game.cities[0];
        game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Fighter, city.x, city.y)
    };
    // Without any anti-air unit available there is no counter at all.
    let game = island_city_with_known(vec![Tech::BRONZE_WORKING, Tech::GUNPOWDER]);
    assert!(game.defender_versus(&game.cities[0], &air(&game)).is_none());
    // With an anti-air option, the pick can always answer aircraft.
    let game = island_city_with_known(vec![Tech::BRONZE_WORKING, Tech::GUNPOWDER, Tech::ROBOTICS]);
    let pick = game.defender_versus(&game.cities[0], &air(&game)).unwrap();
    assert!(pick.kind.can_counter_air(), "{:?}", pick.kind);
}

#[test]
fn threat_arrival_counts_partial_and_full_movement_turns() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.road = false;
        tile.river = false;
        tile.railroad = false;
        tile.known_by.set(1, true);
    }
    let home = (10, 24);
    game.create_city(1, home.0, home.1);
    game.players[1].known.push(Tech::BRONZE_WORKING);
    let attack = offset_native_by_map(home.0, home.1, 1, 0);
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, attack.0, attack.1);
    // The two met in peace when the unit appeared.
    game.sign_pact(HUMAN, 1, crate::sim::Pact::War);
    let turn = game
        .city_threat_arrivals(&game.cities[0])
        .find(|(u, _, _)| u.id == id)
        .unwrap()
        .2;
    assert_eq!(turn, 1);
    game.tile_mut(attack.0, attack.1).road = true;
    let turn = game
        .city_threat_arrivals(&game.cities[0])
        .find(|(u, _, _)| u.id == id)
        .unwrap()
        .2;
    // Enemy-owned infrastructure is unavailable to the approaching
    // Warrior: the city's final step still costs a full movement point.
    assert_eq!(turn, 1);
    game.units.iter_mut().find(|u| u.id == id).unwrap().kind = UnitKind::Horseman;
    let turn = game
        .city_threat_arrivals(&game.cities[0])
        .find(|(u, _, _)| u.id == id)
        .unwrap()
        .2;
    assert_eq!(turn, 1);
    let third = offset_native_by_map(home.0, home.1, 3, 0);
    let unit = game.units.iter_mut().find(|u| u.id == id).unwrap();
    unit.kind = UnitKind::Warrior;
    (unit.x, unit.y) = third;
    game.tile_mut(attack.0, attack.1).road = false;
    let turn = game
        .city_threat_arrivals(&game.cities[0])
        .find(|(u, _, _)| u.id == id)
        .unwrap()
        .2;
    assert_eq!(turn, 3);
    assert_eq!(
        UnitKind::Spearman.required_tech(),
        Some(Tech::BRONZE_WORKING)
    );
    assert_eq!(UnitKind::Spearman.stats().defense, 2);
}

#[test]
fn only_first_turn_occupiers_are_grave_and_third_turn_is_inclusive() {
    for (distance, expected, grave) in [
        (2, Some(1), true),
        (3, Some(2), false),
        (6, Some(3), false),
        (7, None, false),
    ] {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(1, 10, 24);
        game.sign_pact(1, HUMAN, crate::sim::Pact::War);
        let (x, y) = offset_native_by_map(10, 24, distance, 0);
        let id = game.spawn_unit(HUMAN, UnitKind::Horseman, x, y);
        let city = &game.cities[0];
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!(game.city_danger_arrival(unit, city), expected);
        assert_eq!(game.city_has_grave_danger(city), grave);
        game.begin_ai_advisor_cache();
        assert_eq!(game.city_danger_arrival(unit, city), expected);
        let assessment = game.advisor_guard_city_assessment(city);
        assert_eq!(assessment.grave > 0, grave);
        assert_eq!(assessment.urgency > 0, expected.is_some());
    }
}

#[test]
fn city_threat_uses_four_strongest_local_aa_units_and_no_ship_type_multiplier() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 24);
    let city = game.cities[0].clone();
    let fighter = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Fighter, city.x, city.y);
    let submarine = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Submarine, city.x, city.y);
    let swordsman = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Swordsman, city.x, city.y);
    let baseline = [
        game.advisor_threat_vulnerability(&city, &fighter),
        game.advisor_threat_vulnerability(&city, &submarine),
        game.advisor_threat_vulnerability(&city, &swordsman),
    ];

    let mut flak = game.clone();
    flak.spawn_unit(HUMAN, UnitKind::Flak, city.x, city.y);
    assert!(flak.advisor_threat_vulnerability(&city, &fighter) < baseline[0]);
    game.spawn_unit(HUMAN, UnitKind::AegisCruiser, city.x, city.y);
    game.spawn_unit(HUMAN, UnitKind::Destroyer, city.x, city.y);
    assert_eq!(
        game.advisor_guard_city_assessment(&city).defense,
        0,
        "ships in port do not defend against occupation"
    );
    let protected = [
        game.advisor_threat_vulnerability(&city, &fighter),
        game.advisor_threat_vulnerability(&city, &submarine),
        game.advisor_threat_vulnerability(&city, &swordsman),
    ];

    let aa = UnitKind::all()
        .max_by_key(|kind| kind.air_defense())
        .unwrap();
    for _ in 0..4 {
        game.spawn_unit(HUMAN, aa, city.x, city.y);
    }
    let full = game.advisor_threat_vulnerability(&city, &fighter);
    assert!(full < protected[0]);
    game.spawn_unit(HUMAN, aa, city.x, city.y);
    assert_eq!(full, game.advisor_threat_vulnerability(&city, &fighter));
    assert!(
        protected[0] < baseline[0],
        "Aegis Cruiser protects against air"
    );
    assert_eq!(
        protected[1], baseline[1],
        "the native submarine threat rating is already zero"
    );
    assert_eq!(
        protected[2], baseline[2],
        "special anti-air and anti-submarine defenses do not affect land threats"
    );
}

#[test]
fn scoped_threat_cache_preserves_arrivals_across_multiple_cities() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.create_city(1, 18, 24);
    game.spawn_unit(HUMAN, UnitKind::Warrior, 13, 24);
    game.spawn_unit(HUMAN, UnitKind::Warrior, 13, 24);
    game.spawn_unit(HUMAN, UnitKind::Warrior, 14, 24);
    game.spawn_unit(HUMAN, UnitKind::Horseman, 15, 24);

    let arrivals = |simulation: &Simulation| {
        simulation
            .cities
            .iter()
            .flat_map(|city| {
                simulation
                    .city_threat_arrivals(city)
                    .map(move |(unit, _, turns)| (city.id, unit.id, turns))
            })
            .collect::<Vec<_>>()
    };
    let uncached = arrivals(&game);
    game.begin_ai_advisor_cache();
    let cached = arrivals(&game);
    let repeated = arrivals(&game);
    // Stacked warriors share a map. Warriors at both positions share step costs.
    assert_eq!(game.ai.advisor_cache.threats().route_sizes(), (3, 2));
    game.end_ai_advisor_cache();

    assert_eq!(cached, uncached);
    assert_eq!(repeated, uncached);
}

#[test]
fn naval_threat_map_can_attack_a_coastal_city_but_cannot_route_through_it() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let sea = (10, 24);
    game.tile_mut(sea.0, sea.1).terrain = Terrain::Sea;
    for steps in [1, 2] {
        let (x, y) = offset_native_by_map(sea.0, sea.1, steps, 0);
        game.create_city(1, x, y);
    }
    let ship = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Transport, sea.0, sea.1);
    let arrivals = || {
        game.cities
            .iter()
            .map(|city| game.danger_route_turns(&ship, city))
            .collect::<Vec<_>>()
    };
    assert_eq!(arrivals(), [Some(1), None]);
    game.begin_ai_advisor_cache();
    assert_eq!(arrivals(), [Some(1), None]);
    assert_eq!(game.ai.advisor_cache.threats().route_sizes(), (1, 1));
}

#[test]
fn danger_route_bound_keeps_rail_routes_at_the_horizon_across_wrap() {
    let map = crate::mapgen::generate_for_map_size(42, crate::mapgen::MapSize::Tiny);
    let mut game = Simulation::new(map);
    game.units.clear();
    game.cities.clear();
    let home = (5, 24);
    let point = |x: i32| ((home.0 - x).rem_euclid(game.map_wrap.width()), home.1);
    let inside = point(23);
    let outside = point(24);
    for distance in 0..=24 {
        let (x, y) = point(distance);
        let tile = &mut game.tiles[game.map_wrap.index(x, y)];
        tile.terrain = Terrain::Grassland;
        tile.railroad = true;
    }
    // A city's own railroad comes with Steam Power.
    game.players[HUMAN].known.push(Tech::STEAM_POWER);
    game.create_city(HUMAN, home.0, home.1);
    let city = &game.cities[0];
    let inside = game.make_unit(
        UnitId::VIRTUAL,
        HUMAN,
        UnitKind::Warrior,
        inside.0,
        inside.1,
    );
    let outside = game.make_unit(
        UnitId::new(1),
        HUMAN,
        UnitKind::Warrior,
        outside.0,
        outside.1,
    );

    assert_eq!(game.danger_route_turns(&inside, city), Some(0));
    assert_eq!(game.danger_route_turns(&outside, city), Some(0));
    game.begin_ai_advisor_cache();
    assert_eq!(game.danger_route_turns(&inside, city), Some(0));
    assert_eq!(game.danger_route_turns(&outside, city), Some(0));
    assert_eq!(game.ai.advisor_cache.threats().route_sizes(), (2, 1));
}

#[test]
fn danger_counts_the_ship_and_paradrops_without_revealing_cargo() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_embarked_paradrop_danger_test();
}

#[test]
fn cargo_danger_forecast_accounts_for_transport_capacity_and_disembark() {
    let mut game = Simulation::flat_world(Terrain::Sea);
    let home = (10, 24);
    game.tile_mut(home.0, home.1).terrain = Terrain::Grassland;
    game.create_city(1, home.0, home.1);
    let mut sea = home;
    for _ in 0..4 {
        sea = game.map_wrap.eight_way_neighbor(sea.0, sea.1, 2).unwrap();
    }
    let ferry = game.spawn_unit(HUMAN, UnitKind::Transport, sea.0, sea.1);
    let troop = game.spawn_unit(HUMAN, UnitKind::Warrior, sea.0, sea.1);
    assert!(game.board_specific_ship(troop, ferry));
    let city = game.cities[0].clone();
    let soldier = game.unit_by_id(troop).unwrap();
    assert!(game.danger_route_turns(soldier, &city).is_none());
    assert_eq!(game.city_danger_arrival(soldier, &city), Some(2));
    let marine = game.spawn_unit(HUMAN, UnitKind::Marine, sea.0, sea.1);
    assert!(game.board_specific_ship(marine, ferry));
    assert_eq!(
        game.city_danger_arrival(game.unit_by_id(marine).unwrap(), &city),
        Some(1)
    );
    assert_eq!(UnitKind::Transport.transport_capacity(), 6);
    assert_eq!(UnitKind::Transport.stats().moves, 6);
    assert_eq!(UnitKind::Warrior.transport_capacity(), 0);
}

#[test]
fn paradrop_forecast_requires_a_base_and_adjacent_landing_and_spends_a_turn() {
    let mut game = Simulation::flat_world(Terrain::Sea);
    let home = (10, 24);
    game.tile_mut(home.0, home.1).terrain = Terrain::Grassland;
    game.create_city(1, home.0, home.1);
    let city = game.cities[0].clone();
    let landing = offset_native_by_map(home.0, home.1, 1, 0);
    for kind in [UnitKind::Paratrooper, UnitKind::ModernParatrooper] {
        let (x, y) = offset_native_by_map(landing.0, landing.1, kind.operational_range(), 0);
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(x, y).base = None;
        let mut para = game.make_unit(UnitId::VIRTUAL, HUMAN, kind, x, y);
        para.moves_left = 0;
        game.tile_mut(landing.0, landing.1).terrain = Terrain::Grassland;
        assert_eq!(game.city_danger_arrival(&para, &city), None);
        game.tile_mut(x, y).base = Some(crate::sim::Base::Airfield);
        assert_eq!(game.city_danger_arrival(&para, &city), Some(2));
        game.tile_mut(landing.0, landing.1).terrain = Terrain::Sea;
        assert_eq!(game.city_danger_arrival(&para, &city), None);
        assert_eq!(para.moves_left, 0);
    }
}

#[test]
fn danger_counter_choice_assumes_the_next_full_turn_without_mutating_the_enemy() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_embarked_paradrop_danger_test();
    game.players[1].known.extend(Tech::all());
    let (sx, sy) = offset_native_by_map(game.cities[0].x, game.cities[0].y, -1, 0);
    let saltpeter = game.tile_mut(sx, sy);
    saltpeter.terrain = Terrain::Desert;
    saltpeter.resource = Some(Resource::Saltpeter);
    saltpeter.owner = Some(1);
    saltpeter.road = true;
    let enemy = game
        .units
        .iter_mut()
        .find(|u| u.kind == UnitKind::Paratrooper)
        .unwrap();
    enemy.moves_left = 0;
    let id = enemy.id;
    for (step, terrain, resource) in [
        (-1, Terrain::Desert, Resource::Oil),
        (-2, Terrain::Hills, Resource::Rubber),
    ] {
        let (x, y) = offset_native_by_map(game.cities[0].x, game.cities[0].y, step, 0);
        let tile = game.tile_mut(x, y);
        tile.terrain = terrain;
        tile.resource = Some(resource);
        tile.owner = Some(1);
        tile.road = true;
    }
    assert!(game.best_city_defender(&game.cities[0]).is_some());
    assert_eq!(game.unit_by_id(id).unwrap().moves_left, 0);
}

/// A city of player 1 at war with the human, Mech Infantry inside, and a
/// connected Aluminum source so a SAM Battery is buildable.
fn air_danger_world() -> (Simulation, (i32, i32)) {
    let mut game = Simulation::empty_grassland_world();
    let all_techs: Vec<Tech> = Tech::all().collect();
    for owner in [HUMAN, 1] {
        game.players[owner].known = all_techs.clone();
    }
    game.sign_pact(HUMAN, 1, crate::sim::Pact::War);
    let home = (10, 24);
    let source = game.east_by(home, 1);
    game.tile_mut(source.0, source.1).terrain = Terrain::Hills;
    game.tile_mut(source.0, source.1).resource = Some(Resource::Aluminum);
    game.tile_mut(source.0, source.1).road = true;
    game.create_city(1, home.0, home.1);
    game.cities[0].size = 8;
    game.spawn_unit(1, UnitKind::MechInfantry, home.0, home.1);
    (game, home)
}

fn arrival(game: &Simulation, id: UnitId) -> Option<(i32, i32)> {
    game.city_threat_arrivals(&game.cities[0])
        .find(|(unit, _, _)| unit.id == id)
        .map(|(_, rating, turns)| (rating, turns))
}

/// A Civ III aircraft reaches any tile within its operational range each
/// turn and strikes with its bombard strength (Bomber attack 0, bombard 12).
#[test]
fn danger_counts_aircraft_by_operational_range_and_bombard_strength() {
    let (mut game, home) = air_danger_world();
    let base = game.east_by(home, 8);
    game.create_city(HUMAN, base.0, base.1);
    let bomber = game.spawn_unit(HUMAN, UnitKind::Bomber, base.0, base.1);
    // A bomber hidden in its city, from a nation that never raided us, is
    // not an observed air threat (AGENTS.md aircraft exception).
    assert!(!game.unit_visible_to(1, game.unit_by_id(bomber).unwrap()));
    assert_eq!(arrival(&game, bomber), None);

    game.ai.memory.air_raid_turn.insert((1, HUMAN), game.turn);
    let plane = game.unit_by_id(bomber).unwrap().clone();
    assert_eq!(UnitKind::Bomber.stats().attack, 0);
    assert_eq!(
        Simulation::threat_attack_power(&plane),
        UnitKind::Bomber.bombard_strength() * POWER_FACTOR
    );
    let (rating, turns) = arrival(&game, bomber).expect("raiding bomber is a danger");
    assert_eq!(turns, 1, "8 steps is inside the Bomber's range of 10");
    assert!(rating > 0);
    assert!(game.advisor_threat_vulnerability(&game.cities[0], &plane) > 0);
    // Bombers cannot take a city: no urgency or grave danger.
    assert!(!game.city_has_grave_danger(&game.cities[0]));
    let assessment = game.advisor_guard_city_assessment(&game.cities[0]);
    assert!(assessment.danger > 0);
    assert_eq!((assessment.urgency, assessment.grave), (0, 0));

    // Reaching a target beyond mission range would require a rebase.
    let fighter = game.spawn_unit(HUMAN, UnitKind::Fighter, base.0, base.1);
    assert_eq!(arrival(&game, fighter).map(|(_, turns)| turns), None);
    let fighter_power = Simulation::threat_attack_power(&game.unit_by_id(fighter).unwrap().clone());
    assert_eq!(
        fighter_power,
        UnitKind::Fighter.bombard_strength() * POWER_FACTOR
    );
    let far = |distance: i32| {
        (0..game.map_wrap.height())
            .flat_map(|y| (0..game.map_wrap.width()).map(move |x| (x, y)))
            .find(|&(x, y)| game.map_wrap.step_distance(home.0, home.1, x, y) == distance)
            .unwrap()
    };
    for (distance, expected) in [(6, Some(1)), (7, None), (20, None)] {
        let at = far(distance);
        let unit = game.units.iter_mut().find(|u| u.id == fighter).unwrap();
        (unit.x, unit.y) = at;
        assert_eq!(arrival(&game, fighter).map(|(_, turns)| turns), expected);
    }
}

/// Bombard-only land units act hostile through their bombard action, so
/// assess_danger counts a Catapult (attack 0) by its bombard strength. It
/// cannot occupy the city, so it adds danger but no urgency.
#[test]
fn danger_counts_zero_attack_bombard_units() {
    let (mut game, home) = air_danger_world();
    let next = game.east_by(home, 1);
    let catapult = game.spawn_unit(HUMAN, UnitKind::Catapult, next.0, next.1);
    assert_eq!(UnitKind::Catapult.stats().attack, 0);
    let (rating, turns) = arrival(&game, catapult).expect("an adjacent Catapult is a danger");
    assert!(rating > 0);
    assert!(turns <= 1);
    assert!(!game.city_has_grave_danger(&game.cities[0]));
    assert_eq!(
        game.advisor_guard_city_assessment(&game.cities[0]).urgency,
        0
    );
}

/// Only the SAM Battery reduces expected fixed-wing bombardment through
/// interception. Walls supply no protection from these missions.
#[test]
fn air_danger_raises_the_sam_battery_want_and_not_walls() {
    let (mut game, home) = air_danger_world();
    let base = game.east_by(home, 6);
    game.create_city(HUMAN, base.0, base.1);
    game.spawn_unit(HUMAN, UnitKind::Bomber, base.0, base.1);
    let city = game.cities[0].clone();
    assert!(game.defense_building_danger_reduced(&city).is_empty());
    assert_eq!(
        game.defensive_building_effect_want(&city, Building::SAM_BATTERY),
        0.0
    );
    // The shot fires at every aircraft, and the battery changes no unit's
    // DefendBonus.
    for kind in [UnitKind::Bomber, UnitKind::Helicopter] {
        assert_eq!(
            game.defense_building_provider(&city, Some(kind)),
            Some(Building::SAM_BATTERY)
        );
    }
    assert_eq!(
        game.defend_bonus_against(
            1,
            UnitKind::Bomber,
            home.0,
            home.1,
            Some(Building::SAM_BATTERY)
        ),
        game.defend_bonus_against(1, UnitKind::Bomber, home.0, home.1, None)
    );

    game.ai.memory.air_raid_turn.insert((1, HUMAN), game.turn);
    assert_eq!(
        game.defensive_building_effect_want(&city, Building::SAM_BATTERY),
        50.0
    );
    assert_eq!(
        game.defensive_building_effect_want(&city, Building::CITY_WALLS),
        0.0
    );
    let reduced = game.defense_building_danger_reduced(&city);
    assert_eq!(reduced.len(), 1, "{reduced:?}");
    assert_eq!(reduced[0].0, Building::SAM_BATTERY);
    assert!(reduced[0].1 > 0);
}
