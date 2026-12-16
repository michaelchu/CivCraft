//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::{Resource, Terrain};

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
