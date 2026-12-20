use crate::sim::{
    Building, Pact, Production, Simulation, Tech, UnitKind, offset_native_by_map, trace,
};

#[test]
fn forced_upkeep_losses_are_visible_without_changing_accounting() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    game.cities[0].buildings.push(Building::LIBRARY);
    game.players[1].gold = -1;
    let mut observed = game.clone();
    observed.trace = trace::Collector::enabled(["*".to_owned()].into(), 1000);
    game.pay_upkeep(1);
    observed.pay_upkeep(1);
    assert_eq!(
        game.encode_campaign().unwrap(),
        observed.encode_campaign().unwrap()
    );
    let events = observed.trace.drain();
    assert!(
        events
            .iter()
            .any(|event| event.kind == "economy.upkeep_shortfall"
                && event.payload["action"] == "building_sale")
    );
    let unit = observed.spawn_unit(1, UnitKind::Warrior, 10, 24);
    observed.players[1].gold = -1;
    observed.pay_unit_upkeep(1);
    assert!(observed.unit_by_id(unit).is_none());
    assert!(
        observed
            .trace
            .drain()
            .iter()
            .any(|event| event.kind == "economy.upkeep_shortfall"
                && event.payload["action"] == "unit_upkeep_action")
    );
}

#[test]
fn forecast_at_proposed_rates_matches_an_actual_rate_change_and_preserves_workers() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    game.sign_pact(1, 2, Pact::War);
    game.manage_ai_taxes(1);
    let before = game.encode_campaign().unwrap();
    for rates in [[70, 30, 0], [40, 40, 20], [0, 70, 30]] {
        let projected = game.ai_projected_income_at_rates(1, rates);
        let mut changed = game.clone();
        changed.players[1].rates = rates;
        assert_eq!(projected, changed.ai_projected_income(1));
    }
    assert_eq!(game.encode_campaign().unwrap(), before);
}

#[test]
fn guarded_city_quotes_the_response_without_changing_the_queue() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    game.sign_pact(1, 2, Pact::War);
    game.manage_ai_taxes(1);
    game.players[1].known.push(Tech::MASONRY);
    game.cities[0].production = Production::Building(Building::LIBRARY);
    game.cities[1].production = Production::Building(Building::LIBRARY);
    game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    game.spawn_unit(1, UnitKind::Spearman, 18, 30);
    let threat = offset_native_by_map(10, 24, 1, 0);
    for _ in 0..3 {
        game.spawn_unit(2, UnitKind::Warrior, threat.0, threat.1);
    }
    game.refresh_visibility();
    assert!(game.advisor_guard_city_assessment(&game.cities[0]).urgency > 1);
    let before = game.encode_campaign().unwrap();
    let estimate = game.ai_urgent_defense_price(1);
    assert_eq!(game.encode_campaign().unwrap(), before);
    let id = game.cities[0].id;
    let gold = game.players[1].gold;
    game.manage_city_order(id);
    assert_eq!(estimate, gold - game.players[1].gold);
}

#[test]
fn threatened_empty_town_prices_its_defender_and_excludes_next_turn_completions() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    let threat = offset_native_by_map(10, 24, 1, 0);
    game.sign_pact(1, 2, Pact::War);
    game.spawn_unit(2, UnitKind::Warrior, threat.0, threat.1);
    game.refresh_visibility();
    game.cities[0].production = Production::Building(Building::LIBRARY);
    game.cities[0].shields = 0;
    let mut order = game.cities[0].clone();
    order.production = Production::Unit(game.best_city_defender(&order).unwrap());
    let price = game.rush_cost(&order).unwrap();
    assert!(price > 0);
    assert_eq!(game.ai_urgent_defense_price(1), price);
    let mut actual = game.clone();
    let balance = actual.players[1].gold;
    actual.manage_city_order(order.id);
    assert_eq!(actual.cities[0].production, order.production);
    assert_eq!(balance - actual.players[1].gold, price);
    game.cities[0].shields = game.production_cost(1, order.production) - 1;
    assert_eq!(game.ai_urgent_defense_price(1), 0);
    game.cities[0].shields = 0;
    game.players[1].government = crate::sim::Government::DESPOTISM;
    assert_eq!(game.ai_urgent_defense_price(1), 0);
}
