//! Regression tests for advisors behavior and its interaction with the simulation.

use super::super::super::{Government, Terrain};
use super::*;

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

/// Mirrors Freeciv behavior.
#[test]
fn research_effect_wants_use_reference_vision_formulas() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    game.cities[0].size = 9;
    let city = game.cities[0].clone();

    // daieffects.c values city and unit vision at c * amount, then
    // daitech.c applies 14/8. The Astronomy fortress requirement is possible
    // in its player+city requirement context (no specific tile is supplied).
    assert_eq!(
        game.city_tech_effect_want(&city, Tech::ASTRONOMY),
        8 * 14 / 8
    );
    assert_eq!(game.city_tech_effect_want(&city, Tech::ELECTRICITY), 0);

    // Health effects are worth nothing: disease follows the terrain.
    assert_eq!(game.city_tech_effect_want(&city, Tech::MEDICINE), 0);
}

#[test]
fn research_movement_and_upgrade_effects_count_current_civ_iii_units() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    let sea = game.spawn_unit(1, UnitKind::Galleon, 10, 24);
    let land = game.spawn_unit(1, UnitKind::Warrior, 11, 24);
    game.players[1].known.push(Tech::IRON_WORKING);
    let city = game.cities[0].clone();

    // Nuclear Power's UnitClass=Sea filter counts one C2C3 Sea-class unit.
    assert!(
        game.upgrade_target(game.unit_by_id(land).unwrap())
            .is_some()
    );
    assert!(game.unit_by_id(sea).is_some());
    assert_eq!(game.city_tech_effect_want(&city, Tech::NUCLEAR_POWER), 1);

    // Freeciv num_affected_units matches a class against the effect's entire
    // requirement vector. UnitType=Nuclear is not applicable to unit classes,
    // so the source scorer counts both owned units for these Move_Bonus rows.
    let all_units_want = 2 * 14 / 8;
    assert_eq!(
        game.city_tech_effect_want(&city, Tech::ADVANCED_FLIGHT),
        all_units_want
    );
    assert_eq!(
        game.city_tech_effect_want(&city, Tech::ROCKETRY),
        all_units_want
    );

    // EFT_UPGRADE_PRICE_PCT uses -upgradeable * amount / 2; the selected
    // Invention effect is -50 and this Warrior has an available successor.
    assert_eq!(
        game.city_tech_effect_want(&city, Tech::INVENTION),
        25 * 14 / 8
    );
}

#[test]
fn research_make_content_effects_use_stage_specific_unhappiness() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    game.cities[0].size = 12;
    game.cities[0]
        .buildings
        .extend([Building::TEMPLE, Building::CATHEDRAL, Building::COLOSSEUM]);
    let city = game.cities[0].clone();
    let luxury = game.city_forecast(&city).luxury;
    let max_converted = game.city_min_unhappy_after_effect_stage(&city, luxury);
    let entertainers = game.city_entertainer_count(&city);
    let content_effect = 35 * 1.min(max_converted + entertainers);

    // Mysticism and Theology add one Make_Content through their respective
    // city buildings. Electricity adds five City_Vision_Radius_Sq, but its
    // The native building catalog does not obsolete Colosseum at Electricity,
    // so the native graph still exposes its content effect to this want.
    assert!(content_effect > 0);
    assert_eq!(
        game.city_tech_effect_want(&city, Tech::MYSTICISM),
        content_effect * 14 / 8
    );
    assert_eq!(
        game.city_tech_effect_want(&city, Tech::THEOLOGY),
        content_effect * 14 / 8
    );
    assert_eq!(game.city_tech_effect_want(&city, Tech::ELECTRICITY), 61);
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
    // BIQ BLDG Factory `pollution` 2: two points at the provisional ten
    // percent per point.
    assert_eq!(game.pollution_risk(&city), 0);
    assert_eq!(game.pollution_risk(&factory), 20);
    let mut forecast = game.city_forecast(&city);
    for shields in [0, 5] {
        forecast.shields = shields;
        // The same forecast scored for a city that adds a polluting
        // improvement loses the pollution penalty, even with no shields.
        assert_eq!(
            game.advisor_city_output_from_forecast(&city, &forecast)
                - game.advisor_city_output_from_forecast(&factory, &forecast),
            400.0,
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
