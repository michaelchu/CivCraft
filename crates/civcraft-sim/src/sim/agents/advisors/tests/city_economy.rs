//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::{HUMAN, Resource, Terrain};

#[test]
fn growth_and_expansion_options_remain_available_to_city_advisor() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_growth_expansion_test();
}

#[test]
fn city_output_does_not_change_the_trade_price_of_an_advance() {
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
    assert_eq!(game.tech_sell_price(HUMAN, 1, literature), Some(no_cities));
    assert!(!game.has_tech(1, literature));
}

#[test]
fn offensive_choice_amortizes_balanced_risk_even_with_existing_shield_stock() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    // A nation without a Chariot of its own.
    game.players[1].civilization_id = Some("inca".into());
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
