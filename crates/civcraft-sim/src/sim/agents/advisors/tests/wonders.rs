//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::{Government, Resource, Terrain};

#[test]
fn small_wonder_projects_government_center_effects_across_empire() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.river = true;
    }
    game.create_city(1, 5, 8);
    game.create_city(1, 20, 40);
    game.create_city(1, 25, 40);
    // The Forbidden Palace needs a large empire.
    for (x, y) in [(5, 16), (5, 24), (5, 32), (12, 8), (12, 16)] {
        game.create_city(1, x, y);
    }
    game.players[1].known = vec![Tech::THEOLOGY];
    game.players[1].government = Government::DESPOTISM;
    game.players[1].rates = [80, 20, 0];
    for city in &mut game.cities {
        city.size = 4;
        city.buildings.push(Building::COLOSSEUM);
    }
    game.reconcile_city_workers();
    game.cities[1].production = Production::Building(Building::FORBIDDEN_PALACE);
    let city = game.cities[1].clone();
    let original = game.advisor_city_output(&game.cities[2], None);
    let mut scratch = game.clone();
    let want = game.projected_wonder_want(&city, Building::FORBIDDEN_PALACE);
    assert!(want > 0.0);
    scratch.cities[1].buildings.push(Building::FORBIDDEN_PALACE);
    assert!(scratch.advisor_city_output(&scratch.cities[2], None) > original);
    assert_eq!(
        game.wonder_build_choice(&city).unwrap().production,
        Production::Building(Building::FORBIDDEN_PALACE)
    );
    game.players[1].known.push(Tech::ECONOMICS);
    game.cities[2].buildings.push(Building::FORBIDDEN_PALACE);
    assert!(
        game.wonder_build_choice(&city).is_none_or(
            |choice| choice.production != Production::Building(Building::FORBIDDEN_PALACE)
        )
    );
}

#[test]
fn wonder_production_and_helpers_compete_using_empire_effects() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_wonder_advisor_test();
}

#[test]
fn city_advisor_pass_selects_the_wonder_city_once_for_the_owner() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.create_city(1, 5, 8);
    game.create_city(1, 20, 24);
    game.reconcile_city_workers();
    game.trace.enable_profiling();
    game.trace
        .begin_turn_profile(game.turn, game.cities.len(), game.units.len());
    let wonder_city = game.ai_wonder_city(1);
    let cities = game.cities.clone();
    for city in &cities {
        game.ai_build_choice_in_place(city, wonder_city);
    }
    game.trace.finish_turn_profile();

    let profiles = game.trace.drain_profiles();
    assert_eq!(profiles[0].operations["advisor.wonder_city_searches"], 1);
}

#[test]
fn projected_wonder_counts_other_cities_and_restores_scratch_state() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.river = true;
    }
    game.create_city(1, 10, 24);
    game.players[1].known = game.research_path(1, Tech::MONARCHY);
    game.players[1].rates = [80, 20, 0];
    game.cities[0].buildings.push(Building::LIBRARY);
    let city = game.cities[0].clone();
    let before = game.encode_campaign().unwrap();
    let single = game.projected_wonder_want(&city, Building::HANGING_GARDENS);
    assert_eq!(game.encode_campaign().unwrap(), before);
    game.create_city(1, 20, 24);
    game.cities[1].size = 5;
    game.cities[1].buildings.push(Building::LIBRARY);
    game.reconcile_city_workers();
    let empire = game.projected_wonder_want(&city, Building::HANGING_GARDENS);
    assert!(empire > single);
    // The Hanging Gardens' empire-wide content is projected over other cities.
    assert!(!game.completed_wonders.contains(&Building::HANGING_GARDENS));
    assert!(!game.cities[0].has_building(Building::HANGING_GARDENS));
}

#[test]
fn wonder_city_requires_a_helper_cluster_and_rejects_immediate_danger() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.tile_mut(10, 24).terrain = Terrain::Hills;
    game.create_city(1, 10, 24);
    game.players[1].known = Tech::all().collect();
    let city = game.cities[0].clone();
    assert_eq!(
        game.building_blocker(&city, Building::SS_THRUSTERS)
            .as_deref(),
        Some("Needs the Apollo Program")
    );
    game.cities[0].buildings.push(Building::APOLLO_PROGRAM);
    game.tile_mut(10, 24).resource = Some(Resource::Aluminum);
    let city = game.cities[0].clone();
    assert_eq!(game.building_blocker(&city, Building::SS_THRUSTERS), None);
}

#[test]
fn productive_wonder_city_retains_project_and_suppresses_space_parts() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.tile_mut(10, 24).terrain = Terrain::Hills;
    game.create_city(1, 10, 24);
    game.players[1].known = Tech::all().collect();
    game.cities[0].production = Production::Building(Building::APOLLO_PROGRAM);
    let city = game.cities[0].clone();
    assert_eq!(Building::APOLLO_PROGRAM.data().genus, Genus::SmallWonder);
    assert_eq!(
        game.building_blocker(&city, Building::SS_THRUSTERS)
            .as_deref(),
        Some("Needs the Apollo Program")
    );
    game.cities[0].buildings.push(Building::APOLLO_PROGRAM);
    game.tile_mut(10, 24).resource = Some(Resource::Aluminum);
    let city = game.cities[0].clone();
    assert_eq!(game.building_blocker(&city, Building::SS_THRUSTERS), None);
}

#[test]
fn space_parts_need_a_competitive_empire_or_an_active_race() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.tile_mut(10, 24).terrain = Terrain::Hills;
    game.create_city(1, 10, 24);
    game.players[1].known = Tech::all().collect();
    game.cities[0].buildings.push(Building::APOLLO_PROGRAM);
    game.tile_mut(10, 24).resource = Some(Resource::Aluminum);
    let city = game.cities[0].clone();
    assert_eq!(game.building_blocker(&city, Building::SS_THRUSTERS), None);
    game.space_race.add_part(1, 0);
    assert_eq!(
        game.building_blocker(&city, Building::SS_THRUSTERS)
            .as_deref(),
        Some("Spaceship part unavailable")
    );
}

#[test]
fn wonder_city_waits_for_the_minimum_number_of_cities() {
    let minimum = crate::rules::engine_rules::SettlementAiSettings::campaign()
        .wonder_city_min_cities as usize;
    assert!(
        minimum >= 2,
        "the default must keep lone capitals expanding"
    );
    let mut game = Simulation::flat_world(Terrain::Forest);
    let sites = [(5, 8), (20, 24), (20, 40), (30, 30)];
    for (count, &(x, y)) in sites.iter().take(minimum).enumerate() {
        game.create_city(1, x, y);
        game.reconcile_city_workers();
        if count + 1 < minimum {
            assert_eq!(
                game.ai_wonder_city(1),
                None,
                "{} cities is below the wonder-city minimum",
                count + 1
            );
        }
    }
    assert!(
        game.ai_wonder_city(1).is_some(),
        "{minimum} productive cities can host a wonder city"
    );
}

#[test]
fn only_the_active_wonder_gains_commitment_as_shields_accumulate() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(1, 10, 24);
    let mut city = game.cities[0].clone();
    let wonder = Building::HANGING_GARDENS;
    city.production = Production::Building(wonder);
    let cost = game.production_cost(1, city.production);
    assert_eq!(game.wonder_commitment(&city, wonder), 1.25);
    city.shields = cost / 2;
    assert!(game.wonder_commitment(&city, wonder) > 1.25);
    assert_eq!(game.wonder_commitment(&city, Building::COLOSSUS), 1.0);
    city.shields = cost + 1;
    assert_eq!(game.wonder_commitment(&city, wonder), 2.25);
}
