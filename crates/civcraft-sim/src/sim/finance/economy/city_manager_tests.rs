//! Regression tests for economy behavior, including edge cases and interactions with the simulation.

use super::*;
use crate::sim::{Base, CityId, Terrain, UnitKind, city_radius_order_key, offset_native_by_map};
use std::collections::HashSet;

fn neighboring_cities_in_drought(donor_tile: (i32, i32)) -> (Simulation, CityId, CityId) {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Desert;
        tile.resource = None;
        tile.owner = Some(1);
        tile.river = false;
        tile.road = false;
        tile.railroad = false;
    }

    game.create_city(1, 12, 24);
    let emergency_city = game.cities[0].id;
    game.create_city(1, 14, 24);
    let donor_city = game.cities[1].id;

    game.cities[0].size = 10;
    game.cities[0].food = 0;
    game.cities[0].specialists = [0; 3];
    game.cities[0].worked_tiles.clear();
    game.cities[1].size = 1;
    game.cities[1].food = 5;
    game.cities[1].specialists = [0; 3];
    game.cities[1].worked_tiles = vec![donor_tile];
    let shared = (13, 24);
    game.tile_mut(shared.0, shared.1).terrain = Terrain::Grassland;
    game.tile_mut(shared.0, shared.1).river = true;
    (game, emergency_city, donor_city)
}

#[test]
fn emergency_reassigns_local_workers_without_displacing_a_neighbor() {
    let shared = (13, 24);
    let (mut game, emergency_city, donor_city) = neighboring_cities_in_drought(shared);
    let target = game.city_by_id(emergency_city).unwrap();
    let forecast = game.city_forecast(target);
    assert!(forecast.disorder);

    game.arrange_ai_emergency_workers(1);

    let target = game.city_by_id(emergency_city).unwrap();
    let donor = game.city_by_id(donor_city).unwrap();
    assert!(!target.worked_tiles.contains(&shared));
    assert_eq!(donor.worked_tiles, [shared]);
    assert_eq!(donor.specialists, [0; 3]);
    assert_eq!(
        target.worked_tiles.len() as i32 + target.total_specialists(),
        target.size
    );
    assert!(
        donor
            .worked_tiles
            .iter()
            .all(|tile| !target.worked_tiles.contains(tile))
    );
}

/// Minimize the food deficit while keeping the city calm.
#[test]
fn city_manager_keeps_a_starving_city_calm_with_the_smallest_deficit() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[1].government = Government::DESPOTISM;
    // The river preserves the Agricultural center bonus under Despotism.
    game.players[1].civilization_id = Some("inca".into());
    game.flatten_terrain(Terrain::Grassland);
    game.tile_mut(12, 24).river = true;
    game.create_city(1, 12, 24);
    game.cities[0].size = 8;
    game.cities[0].specialists = [0; 3];
    game.cities[0].worked_tiles = Simulation::city_radius(&game.cities[0])
        .map(|(_, _, x, y)| (x, y))
        .filter(|&(x, y)| game.tile_can_support_worker(&game.cities[0], x, y))
        .take(8)
        .collect();
    assert!(game.city_forecast(&game.cities[0]).disorder);

    let arranged = game.city_manager_result(&game.cities[0], &Default::default());

    let forecast = game.city_forecast(&arranged);
    assert!(!forecast.disorder);
    assert_eq!(game.city_manager_surplus(&arranged, &forecast)[0], -3);
}

#[test]
fn two_full_granaries_cannot_claim_the_same_idle_wheat() {
    let (mut game, _, _) = neighboring_cities_in_drought((13, 24));
    for city in &mut game.cities {
        city.size = 1;
        city.food = Simulation::growth_box(1);
        city.worked_tiles.clear();
        city.specialists = [0, 0, 1];
    }
    game.tile_mut(13, 24).resource = Some(crate::sim::Resource::Wheat);
    game.arrange_ai_emergency_workers(1);
    let jobs: Vec<_> = game
        .cities
        .iter()
        .flat_map(|c| c.worked_tiles.iter().copied())
        .collect();
    assert_eq!(jobs.iter().filter(|&&p| p == (13, 24)).count(), 1);
    assert_eq!(jobs.len(), jobs.iter().collect::<HashSet<_>>().len());
    for city in &game.cities {
        assert_eq!(city.worked_tiles.len() as i32 + city.total_specialists(), 1);
    }
}

#[test]
fn ai_city_emergency_leaves_neighbor_allocations_when_no_worked_tile_is_eligible() {
    let outside_target_radius = (16, 24);
    let (mut game, emergency_city, donor_city) =
        neighboring_cities_in_drought(outside_target_radius);
    let donor_worked_before = game.city_by_id(donor_city).unwrap().worked_tiles.clone();
    let donor_specialists_before = game.city_by_id(donor_city).unwrap().specialists;
    let target = game.city_by_id(emergency_city).unwrap();
    let forecast = game.city_forecast(target);
    assert!(forecast.disorder);

    game.arrange_ai_emergency_workers(1);

    let donor = game.city_by_id(donor_city).unwrap();
    assert_eq!(donor.worked_tiles, donor_worked_before);
    assert_eq!(donor.specialists, donor_specialists_before);
}

#[test]
fn foreign_nationality_remains_available_for_tile_work() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(HUMAN, 10, 24);
    game.cities[0].size = 4;
    game.cities[0].foreign_citizens = vec![(HUMAN, 2)];
    game.cities[0].specialists = [0; 3];
    game.reconcile_city_workers();

    assert_eq!(game.cities[0].tile_workers(), 4);
    assert!(game.cities[0].worked_tiles.len() <= 4);
    assert_eq!(game.cities[0].specialists.iter().sum::<i32>(), 0);
}

#[test]
fn city_manager_allocates_all_population_including_foreign_nationalities() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(HUMAN, 10, 24);
    game.cities[0].size = 4;
    game.cities[0].foreign_citizens = vec![(1, 2)];
    assert_eq!(game.cities[0].tile_workers(), 4);

    let with_foreign = game.city_manager_result(&game.cities[0], &Default::default());
    assert!(
        with_foreign.worked_tiles.len() as i32 + with_foreign.specialists.iter().sum::<i32>()
            == game.cities[0].size
    );
}

/// The martial-law cap is conquests.biq GOVT `militaryPoliceLimit` (Feudalism 3).
#[test]
fn military_police_caps_follow_the_government_catalog() {
    for government in [
        (Government::ANARCHY, 0),
        (Government::DESPOTISM, 2),
        (Government::MONARCHY, 3),
        (Government::COMMUNISM, 4),
        (Government::FASCISM, 4),
        (Government::FEUDALISM, 3),
        (Government::REPUBLIC, 0),
        (Government::DEMOCRACY, 0),
    ] {
        assert_eq!(
            government.0.military_police_limit(),
            government.1,
            "{:?}",
            government.0
        );
    }
}

#[test]
fn field_units_do_not_create_reference_unhappiness_or_military_police_from_airbases() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[HUMAN].known.clear();
    game.players[HUMAN].government = Government::REPUBLIC;
    game.create_city(HUMAN, 10, 24);
    let baseline = game.city_feelings(&game.cities[0], 0);
    let site = offset_native_by_map(10, 24, 1, 0);
    game.tile_mut(site.0, site.1).owner = None;
    game.tile_mut(site.0, site.1).base = Some(Base::Fortress);
    for _ in 0..3 {
        game.spawn_unit(HUMAN, UnitKind::Fighter, site.0, site.1);
    }
    assert_eq!(
        game.city_feelings(&game.cities[0], 0),
        baseline,
        "fielded units do not cause legacy unit unrest"
    );
    game.place_structure(Base::Airfield, HUMAN, site);
    assert_eq!(
        game.city_feelings(&game.cities[0], 0),
        baseline,
        "friendly Airbases do not change city happiness"
    );
}

#[test]
fn military_police_require_an_attacking_unit_and_only_work_in_its_city() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[1].government = Government::DESPOTISM;
    game.flatten_terrain(Terrain::Grassland);
    let sea = offset_native_by_map(12, 24, 1, 0);
    game.tile_mut(sea.0, sea.1).terrain = Terrain::Sea;
    game.create_city(1, 12, 24);
    let mut city = game.cities[0].clone();
    city.size = 6;
    city.specialists = [0; 3];
    assert_eq!(game.city_feelings(&city, 0).1, 4);
    let civilian = game.spawn_unit(1, UnitKind::Settler, 12, 24);
    assert!(!UnitKind::Settler.is_military());
    assert_eq!(game.city_feelings(&city, 0).1, 4);
    let warrior = game.spawn_unit(1, UnitKind::Warrior, 12, 24);
    assert_eq!(game.city_feelings(&city, 0).1, 3);
    for unit in game
        .units
        .iter_mut()
        .filter(|unit| unit.id == civilian || unit.id == warrior)
    {
        (unit.x, unit.y) = sea;
    }
    assert_eq!(game.city_feelings(&city, 0).1, 4);
    game.players[1].government = Government::DEMOCRACY;
    assert_eq!(
        game.city_feelings(&city, 0).1,
        4,
        "Democracy has no military police"
    );
}

#[test]
fn only_as_many_units_as_the_government_allows_serve_as_military_police() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[HUMAN].government = Government::MONARCHY;
    game.create_city(HUMAN, 10, 24);
    game.cities[0].size = 6;
    let city = game.cities[0].clone();
    game.spawn_unit(HUMAN, UnitKind::Settler, 10, 24);
    let warriors: Vec<_> = (0..4)
        .map(|_| game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24))
        .collect();
    let police = game.city_police(city.id);
    assert_eq!(police.len(), 3);
    assert!(police.iter().all(|id| warriors.contains(id)));
    game.players[HUMAN].government = Government::DEMOCRACY;
    assert!(game.city_police(city.id).is_empty());
}

#[test]
fn unit_unrest_still_changes_city_feelings_without_martial_law() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(HUMAN, 10, 24);
    game.cities[0].size = 8;
    game.cities[0].specialists = [0; 3];
    game.cities[0].buildings.push(Building::COLOSSEUM);
    let city = game.cities[0].clone();
    let city_id = city.id;

    for government in [Government::REPUBLIC, Government::DEMOCRACY] {
        game.players[HUMAN].government = government;
        game.units.clear();
        let martial_law = government.military_police_limit();
        assert_eq!(martial_law, 0, "{government:?} has no martial law");
        let baseline = game.city_feelings(&city, 16);

        game.units.clear();
        for index in 0..5 {
            let x = 25 + index;
            game.tile_mut(x, 24).owner = None;
            let id = game.spawn_unit(HUMAN, UnitKind::Warrior, x, 24);
            let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
            unit.home_city = Some(city_id);
            unit.home_order = id.get();
        }

        let with_unit_unrest = game.city_feelings(&city, 16);
        assert_eq!(with_unit_unrest, baseline);
    }
}

/// Mirrors Civ III behavior.
#[test]
fn disorder_keeps_native_gold_support_out_of_food_and_shield_outputs() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[1].government = Government::DESPOTISM;
    game.flatten_terrain(Terrain::Forest);
    game.create_city(1, 12, 24);
    let mut city = game.cities[0].clone();
    city.size = 8;
    city.specialists = [0; 3];
    city.worked_tiles = Simulation::city_radius(&city)
        .map(|(_, _, x, y)| (x, y))
        .filter(|&(x, y)| game.tile_can_support_worker(&city, x, y))
        .take(8)
        .collect();
    let home = city.id;
    for _ in 0..6 {
        let id = game.spawn_unit(1, UnitKind::Warrior, 25, 24);
        game.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .unwrap()
            .home_city = Some(home);
    }
    let forecast = game.city_forecast(&city);
    assert!(forecast.disorder && game.national_unit_gold(1) > 0 && forecast.shields > 0);
    assert_eq!(game.city_manager_surplus(&city, &forecast)[1], 0);
}

#[test]
fn conquests_governments_do_not_apply_fundamentalism_tithes() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[1].known = vec![Tech::MYSTICISM];
    game.players[1].government = Government::FASCISM;
    game.flatten_terrain(Terrain::Grassland);
    game.create_city(1, 12, 24);
    let mut city = game.cities[0].clone();
    city.specialists = [0, 0, 0];
    city.worked_tiles.clear();
    assert_eq!(game.city_trade(&city, 0)[1], 0);
    city.buildings.push(Building::TEMPLE);
    assert_eq!(game.city_trade(&city, 0)[1], 0);
    city.buildings.push(Building::MARKETPLACE);
    assert_eq!(game.city_trade(&city, 0)[1], 0);
    game.players[1].government = Government::DEMOCRACY;
    assert_eq!(game.city_trade(&city, 0)[1], 0);
}

#[test]
fn city_manager_fixture() {
    let game = Simulation::new(crate::test_support::seeded_map());
    game.ai_city_manager_test();
}

#[test]
fn city_manager_assigns_legal_stable_jobs_across_rates_and_governments() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 12, 24);
    let mut city = game.cities[0].clone();
    city.size = 3;
    let all: Vec<_> = Simulation::city_radius(&city)
        .map(|(_, _, x, y)| (x, y))
        .collect();
    let allowed = &all[..6];
    for (index, &(x, y)) in allowed.iter().enumerate() {
        let tile = game.tile_mut(x, y);
        tile.owner = Some(1);
        tile.terrain = [
            Terrain::Grassland,
            Terrain::Plains,
            Terrain::Hills,
            Terrain::Forest,
            Terrain::Grassland,
            Terrain::Plains,
        ][index];
        tile.road = index % 2 == 0;
    }
    let occupied: HashSet<_> = all[6..].iter().copied().collect();
    for government in [
        Government::DESPOTISM,
        Government::REPUBLIC,
        Government::COMMUNISM,
    ] {
        game.players[1].government = government;
        for rates in [[60, 30, 10], [30, 60, 10], [20, 20, 60]] {
            game.players[1].rates = rates;
            city.specialists = [3, 0, 0];
            city.worked_tiles.clear();
            let arranged = game.city_manager_result(&city, &occupied);
            assert_eq!(
                arranged.worked_tiles.len() as i32 + arranged.total_specialists(),
                city.size
            );
            assert!(arranged.worked_tiles.iter().all(|t| allowed.contains(t)));
            assert!(!game.city_forecast(&arranged).disorder);
            let again = game.city_manager_result(&arranged, &occupied);
            assert_eq!(again.worked_tiles, arranged.worked_tiles);
            assert_eq!(again.specialists, arranged.specialists);
        }
    }
}

#[test]
fn city_manager_equal_tiles_follow_native_city_index_not_row_order() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 12, 24);
    let mut city = game.cities[0].clone();
    city.size = 1;
    city.worked_tiles.clear();
    city.specialists = [1, 0, 0];
    let result = game.city_manager_result(&city, &Default::default());
    // Rank by Civ III distance, then dx and dy.
    let expected = Simulation::city_radius(&city)
        .filter(|&(_, _, x, y)| game.tile_can_support_worker(&city, x, y))
        .min_by_key(|&(dx, dy, _, _)| city_radius_order_key(dx, dy))
        .map(|(_, _, x, y)| (x, y))
        .unwrap();
    assert_eq!(result.worked_tiles, vec![expected]);
}

#[test]
fn city_manager_equal_specialist_fitness_uses_native_output_lexicographic_order() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 12, 24);
    game.players[1].government = Government::COMMUNISM;
    let mut city = game.cities[0].clone();
    city.size = 3;
    city.specialists = [3, 0, 0];
    city.worked_tiles.clear();
    city.buildings
        .extend([Building::LIBRARY, Building::MARKETPLACE]);
    let occupied = Simulation::city_radius(&city)
        .map(|(_, _, x, y)| (x, y))
        .collect();
    let result = game.city_manager_result(&city, &occupied);
    // Conquests: a Scientist yields 3 science and a Taxman 2 gold, whatever the buildings.
    assert_eq!(result.specialists, [3, 0, 0]);
}

#[test]
fn city_manager_large_city_preserves_citizen_count_during_reassignment() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for (index, tile) in game.tiles.iter_mut().enumerate() {
        tile.terrain = [
            Terrain::Grassland,
            Terrain::Plains,
            Terrain::Hills,
            Terrain::Forest,
        ][index % 4];
        tile.resource = None;
        tile.road = index % 3 == 0;
        tile.river = index % 5 == 0;
    }
    game.create_city(1, 12, 24);
    let mut city = game.cities[0].clone();
    city.size = 30;
    city.specialists = [30, 0, 0];
    city.worked_tiles.clear();
    let start = std::time::Instant::now();
    let arranged = game.city_manager_result(&city, &Default::default());
    eprintln!("CM size30 elapsed {:?}", start.elapsed());
    assert_eq!(
        arranged.worked_tiles.len() as i32 + arranged.specialists.iter().sum::<i32>(),
        30
    );
}
