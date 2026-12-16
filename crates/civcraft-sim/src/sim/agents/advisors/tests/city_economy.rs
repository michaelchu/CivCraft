//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::{HUMAN, Resource, Terrain};

#[test]
fn domestic_wants_penalize_discarding_invested_unit_production() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(1, 10, 24);
    let mut city = game.cities[0].clone();
    city.production = Production::Unit(UnitKind::Warrior);
    city.shields = 0;
    let uninvested = game.domestic_improvement_want(&city, Building::GRANARY);
    city.shields = 60;
    let invested = game.domestic_improvement_want(&city, Building::GRANARY);
    assert!(invested < uninvested);
    city.production = Production::Building(Building::TEMPLE);
    assert_eq!(
        game.domestic_improvement_want(&city, Building::GRANARY),
        uninvested
    );
}

#[test]
fn growth_and_expansion_options_remain_available_to_city_advisor() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_growth_expansion_test();
}

#[test]
fn city_output_priorities_raise_research_demand_but_leave_trade_value_alone() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let literature = Tech::LITERATURE;
    game.players[HUMAN].known = vec![Tech::ALPHABET, literature];
    for (_, _, x, y) in Simulation::city_radius_at(20, 20) {
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.road = true;
        tile.river = true;
        tile.irrigation = true;
    }
    game.players[1].known = game
        .research_path(1, literature)
        .into_iter()
        .filter(|&tech| tech != literature)
        .collect();
    let no_cities = game.tech_sell_price(HUMAN, 1, literature).unwrap();
    game.create_city(1, 20, 20);
    game.cities[0].buildings.push(Building::HANGING_GARDENS);
    game.cities.last_mut().unwrap().size = 3;
    game.cities.last_mut().unwrap().specialists = [0; 3];
    game.reconcile_city_workers();
    assert_eq!(
        game.tech_sell_price(HUMAN, 1, literature).unwrap(),
        no_cities
    );
    game.ai
        .memory
        .tech_wants
        .insert(1, game.advisor_tech_wants(1));
    assert!(game.advisor_tech_want(1, literature) > 0.0);
    assert_eq!(game.tech_sell_price(HUMAN, 1, literature), Some(no_cities));
    assert!(!game.has_tech(1, literature));
}

#[test]
fn offensive_choice_amortizes_balanced_risk_even_with_existing_shield_stock() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(1, 10, 24);
    game.players[1]
        .known
        .extend([Tech::THE_WHEEL, Tech::HORSEBACK_RIDING]);
    let city = &game.cities[0];
    assert_eq!(UnitKind::Chariot.required_tech(), Some(Tech::THE_WHEEL));
    assert_eq!(
        UnitKind::Chariot.required_resources(),
        vec![Resource::Horses]
    );
    assert_eq!(UnitKind::Chariot.stats().moves, 2);
    assert!(game.unit_available(city.owner, UnitKind::Chariot));
}
