use super::super::{Building, UnitKind};
use super::*;
use crate::sim::{Pact, offset_native_by_map};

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
    game.balance_national_building_upkeep(1);
    observed.balance_national_building_upkeep(1);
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
    // One forced loss per turn: the unit goes on a later turn.
    observed.turn += 1;
    let unit = observed.spawn_unit(1, UnitKind::Warrior, 10, 24);
    observed.players[1].gold = -1;
    observed.balance_unit_gold_upkeep(1, &[(unit, 1)]);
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

/// A nation that cannot pay loses one building or one unit a turn (owner
/// decision 2026-12-11, community report), and the debt left over is written
/// off, so the treasury never carries a negative balance into the next turn.
#[test]
fn an_upkeep_shortfall_forces_at_most_one_loss_per_turn() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    game.cities[0]
        .buildings
        .extend([Building::LIBRARY, Building::TEMPLE, Building::MARKETPLACE]);
    let count = |game: &Simulation| game.cities[0].buildings.len();
    let before = count(&game);
    game.players[1].gold = -500;
    game.trace = trace::Collector::enabled(["*".to_owned()].into(), 1000);
    game.balance_national_building_upkeep(1);
    assert_eq!(count(&game), before - 1, "exactly one building is sold");
    assert_eq!(
        game.players[1].gold, 0,
        "the rest of the debt is written off"
    );
    let actions: Vec<_> = game
        .trace
        .drain()
        .iter()
        .filter(|event| event.kind == "economy.upkeep_shortfall")
        .map(|event| event.payload["action"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(actions, ["building_sale", "treasury_writeoff"]);

    // The same turn, a unit shortfall costs no unit: the debt is written off.
    let unit = game.spawn_unit(1, UnitKind::Warrior, 10, 24);
    game.players[1].gold = -3;
    game.balance_unit_gold_upkeep(1, &[(unit, 1)]);
    assert!(game.unit_by_id(unit).is_some());
    assert_eq!(game.players[1].gold, 0);
    assert_eq!(count(&game), before - 1);

    // The next turn the forced loss is available again.
    game.turn += 1;
    game.players[1].gold = -3;
    game.balance_unit_gold_upkeep(1, &[(unit, 1)]);
    assert!(game.unit_by_id(unit).is_none());
    assert_eq!(game.players[1].gold, 0);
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
fn suggested_defense_is_not_a_purchase_commitment_in_a_guarded_city() {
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
    assert!(game.native_city_defense_choice(&game.cities[0]).0.is_some());
    let need = game.ai_military_funding_need(1, false);
    assert_eq!(
        need.purchase(),
        0,
        "Unselected advice must not starve research"
    );
}

#[test]
fn an_unaffordable_rush_does_not_consume_all_discretionary_research() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    game.sign_pact(1, 2, Pact::War);
    game.manage_ai_taxes(1);
    game.players[1].gold = 0;
    game.cities[0].production = Production::Unit(UnitKind::Warrior);
    game.cities[0].shields = 0;
    let price = game.rush_cost(&game.cities[0]).unwrap();
    let strategy = game.strategic_priorities(1);
    let decision = game.ai_funding_decision(
        1,
        [70, 30, 0],
        &strategy,
        MilitaryNeed {
            routine_purchase: 0,
            urgent_purchase: price,
        },
    );
    assert!(!decision.urgent_purchase_affordable);
    assert!(decision.rates[0] >= decision.refill_science_floor);
    assert!(decision.rates[0] > 0);
    game.players[1].gold = price + game.strategic_upkeep_buffer(1) + strategy.gold_reserve;
    let decision = game.ai_funding_decision(
        1,
        [70, 30, 0],
        &game.strategic_priorities(1),
        MilitaryNeed {
            routine_purchase: 0,
            urgent_purchase: price,
        },
    );
    assert_eq!(decision.rates, [70, 30, 0]);
}

#[test]
fn a_funded_urgent_purchase_does_not_waive_research_for_other_preparation_costs() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    game.sign_pact(1, 2, Pact::War);
    game.manage_ai_taxes(1);
    game.players[1].gold = 100;
    let strategy = game.strategic_priorities(1);
    let decision = game.ai_funding_decision(
        1,
        [70, 30, 0],
        &strategy,
        MilitaryNeed {
            routine_purchase: 1000,
            urgent_purchase: 10,
        },
    );
    assert!(decision.urgent_purchase_affordable);
    assert!(decision.rates[0] >= decision.refill_science_floor);
}

#[test]
fn scientific_traits_preserve_a_larger_share_during_discretionary_military_refills() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    game.sign_pact(1, 2, Pact::War);
    game.manage_ai_taxes(1);
    game.players[1].gold = 0;
    let mut choices = Vec::new();
    for id in ["rome", "korea"] {
        game.players[1].civilization_id = Some(id.into());
        let decision = game.ai_funding_decision(
            1,
            [70, 30, 0],
            &game.strategic_priorities(1),
            MilitaryNeed {
                routine_purchase: 1000,
                urgent_purchase: 0,
            },
        );
        assert!(decision.projected_income >= 0);
        choices.push(decision.rates[0]);
    }
    assert!(choices[1] > choices[0]);
}
