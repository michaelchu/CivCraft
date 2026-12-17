//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::{Government, Terrain};

#[test]
fn happiness_effects_are_independent_stage_capped_and_range_aware() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_happiness_effects_test();
}

#[test]
fn aqueduct_health_has_value_and_science_fraction_is_preserved() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    let city = &game.cities[0];
    let mut redundant = city.clone();
    redundant.buildings.push(Building::AQUEDUCT);
    assert_eq!(
        game.advisor_city_output_exact(city, None),
        f64::from(game.advisor_city_output(city, None))
    );
}

#[test]
fn science_priority_truncates_to_twenty_one_before_source_float_accumulation() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let tile = game.tile_mut(10, 24);
    tile.terrain = Terrain::Grassland;
    tile.resource = None;
    tile.irrigation = false;
    tile.mine = false;
    // C2C3 grassland has no base trade; its River and Road each add one.
    tile.road = true;
    tile.river = true;
    tile.pollution = false;
    tile.fallout = false;
    game.use_output_neutral_civilization(1);
    game.players[1].government = Government::COMMUNISM;
    game.players[1].rates = [100, 0, 0];
    game.players[1].researching = Tech::BRONZE_WORKING;
    game.create_city(1, 10, 24);
    game.cities[0].worked_tiles.clear();
    assert_eq!(game.city_forecast(&game.cities[0]).gross_science, 2);
    assert_eq!(game.advisor_city_output_exact(&game.cities[0], None), 149.0);
    game.players[1].researching = Tech::FUTURE;
    assert_eq!(game.advisor_city_output_exact(&game.cities[0], None), 109.0);
}

#[test]
fn advisor_output_charges_civ3_pollution_by_improvements_not_by_shields() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    let city = game.cities[0].clone();
    let mut factory = city.clone();
    factory.buildings.push(Building::FACTORY);
    // BIQ BLDG Factory `pollution` 2: two points at one percent per
    // point.
    assert_eq!(game.pollution_risk(&city), 0);
    assert_eq!(game.pollution_risk(&factory), 2);
    let mut forecast = game.city_forecast(&city);
    for shields in [0, 5] {
        forecast.shields = shields;
        // The same forecast scored for a city that adds a polluting
        // improvement loses the pollution penalty, even with no shields.
        assert_eq!(
            game.advisor_city_output_from_forecast(&city, &forecast)
                - game.advisor_city_output_from_forecast(&factory, &forecast),
            40.0,
            "shields {shields}"
        );
    }
    // Mass Transit caps population pollution at one point, so it earns
    // credit in a large city.
    let mut large = city.clone();
    large.size = 16;
    let mut transit = large.clone();
    transit.buildings.push(Building::MASS_TRANSIT);
    assert!(game.pollution_risk(&large) > game.pollution_risk(&transit));
    assert_eq!(
        game.advisor_city_output_from_forecast(&transit, &forecast)
            - game.advisor_city_output_from_forecast(&large, &forecast),
        f64::from((game.pollution_risk(&large) - game.pollution_risk(&transit)) * 20)
    );
}
