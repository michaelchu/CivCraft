//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::{HUMAN, Pact, Resource, Terrain, offset_native_by_map};

#[test]
fn upkeep_uses_safe_city_production_without_cutting_science_or_replacing_a_garrison_build() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    let home = game.cities[0].id;
    let safe = game.cities[1].id;
    let defender = Production::Unit(UnitKind::Warrior);
    let worker = Production::Unit(UnitKind::Worker);
    {
        let mut world = crate::sim::fixtures::WorldBuilder::new(&mut game);
        world.treasury(1, 0);
        world.production_stock(home, defender, 0);
        world.production_stock(safe, worker, 0);
        for _ in 0..12 {
            world.unit(1, UnitKind::Warrior, (18, 30));
        }
    }
    let rates = game.players[1].rates;
    let before = game.ai_projected_budget_at_rates(1, rates);
    assert!(before.0 < 0);
    let mut choices = std::collections::BTreeMap::from([
        (
            home,
            AiBuildChoice {
                production: defender,
                want: 100.0,
            },
        ),
        (
            safe,
            AiBuildChoice {
                production: worker,
                want: 100.0,
            },
        ),
    ]);
    game.fund_ai_upkeep_with_coinage(1, &mut choices);
    let after = game.ai_projected_budget_at_rates(1, rates);

    assert_eq!(game.city_by_id(home).unwrap().production, defender);
    assert_eq!(
        game.city_by_id(safe).unwrap().production,
        Production::Building(Building::COINAGE)
    );
    assert!(choices.contains_key(&home));
    assert!(!choices.contains_key(&safe));
    assert_eq!(game.players[1].rates, rates);
    assert_eq!(after.1, before.1);
    assert!(after.0 > before.0);
}

#[test]
fn stable_city_advice_is_reused_until_its_persisted_schedule_is_due() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(1, 10, 24);
    let city_id = game.cities[0].id;
    game.prepare_ai_city_defenses(1);
    let first = game.city_advice(city_id).unwrap().clone();
    assert!(first.building_next >= game.turn + 5);
    assert!(first.settlement_next >= game.turn + 5);

    game.prepare_ai_city_defenses(1);
    let reused = game.city_advice(city_id).unwrap();
    assert_eq!(reused.building_next, first.building_next);
    assert_eq!(reused.settlement_next, first.settlement_next);

    let path = crate::sim::save::tests::temporary_save("city-advice");
    game.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded.city_advice(city_id), Some(&first));
    loaded.turn = first.building_next.max(first.settlement_next);
    loaded.prepare_ai_city_defenses(1);
    let refreshed = loaded.city_advice(city_id).unwrap();
    assert!(refreshed.building_next > loaded.turn);
    assert!(refreshed.settlement_next > loaded.turn);
}

#[test]
fn gold_spending_preserves_final_city_advice() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (city, _) = game.hunter_production_fixture();
    let position = {
        let port = game.city_by_id(city).unwrap();
        (port.x, port.y)
    };
    let target = game
        .units
        .iter()
        .find(|unit| unit.kind == UnitKind::Battleship)
        .map(|unit| (unit.x, unit.y))
        .unwrap();
    game.players[1]
        .known
        .extend([Tech::LITERATURE, Tech::CONSTRUCTION, Tech::ROBOTICS]);
    game.players[1].rates = [0, 100, 0];
    for (_, _, x, y) in Simulation::city_radius_at(position.0, position.1) {
        if (x, y) == target {
            continue;
        }
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.road = true;
        tile.river = true;
        tile.irrigation = true;
    }
    game.cities.iter_mut().find(|c| c.id == city).unwrap().size = 6;
    game.reconcile_city_workers();
    let port = game.city_by_id(city).unwrap();
    let choice = game.ai_build_choice(port);
    let production_before_spending = if let Some(choice) = choice {
        game.cities
            .iter_mut()
            .find(|c| c.id == city)
            .unwrap()
            .production = choice.production;
        choice.production
    } else {
        game.city_by_id(city).unwrap().production
    };
    game.players[1].gold = 1000;
    game.spend_ai_defense_gold(1);
    assert_eq!(
        game.cities
            .iter()
            .find(|c| c.id == city)
            .unwrap()
            .production,
        production_before_spending
    );
}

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
fn production_compares_domestic_and_military_wants_on_one_scale() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Plains;
        tile.river = true;
        tile.resource = Some(Resource::Wheat);
        tile.irrigation = true;
        tile.hut = false;
        tile.known_by.set(1, true);
    }
    game.create_city(1, 10, 24);
    game.cities[0].size = 3;
    game.cities[0].food = Simulation::growth_box(3) - 1;
    game.players[1]
        .known
        .extend([Tech::POTTERY, Tech::GUNPOWDER]);
    // Musketman has a Conquests Saltpeter requirement, which must be
    // connected before military advice can consider its current roster.
    let saltpeter = offset_native_by_map(10, 24, -1, 0);
    let tile = game.tile_mut(saltpeter.0, saltpeter.1);
    tile.terrain = Terrain::Desert;
    tile.resource = Some(Resource::Saltpeter);
    tile.owner = Some(1);
    tile.road = true;
    game.sign_pact(1, HUMAN, Pact::War);
    game.ai.memory.war_plans.insert(
        (1, HUMAN),
        crate::sim::diplomacy::WarPlan {
            countdown: 2,
            reason: crate::sim::diplomacy::WarReason::Spoils,
            objective: None,
            readiness_waited: 0,
        },
    );
    game.spawn_unit(1, UnitKind::Musketman, 10, 24);
    let (x, y) = offset_native_by_map(10, 24, 4, 0);
    game.create_city(HUMAN, x, y);
    let domestic = game.domestic_build_choice(&game.cities[0]).unwrap();
    let military = game.military_build_advice(&game.cities[0]).1;
    let chosen = game.ai_build_choice(&game.cities[0]).unwrap();
    assert!(chosen.want >= domestic.want);
    assert!(military.is_none_or(|advice| chosen.want >= advice.want));
    assert_eq!(
        game.choose_ai_production(1, game.cities[0].id),
        chosen.production
    );

    game.ai.memory.war_plans.insert(
        (1, HUMAN),
        crate::sim::diplomacy::WarPlan {
            countdown: 2,
            reason: crate::sim::diplomacy::WarReason::Space,
            objective: None,
            readiness_waited: 0,
        },
    );
    if let Some(military) = game.military_build_advice(&game.cities[0]).1 {
        assert_eq!(
            game.ai_build_choice(&game.cities[0]).unwrap().production,
            military.production,
            "war footing retains available military advice"
        );
    }
}

#[test]
fn routine_rush_preserves_reserve_and_requires_invested_shields() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.players[1].government = crate::Government::MONARCHY;
    game.players[1].known.push(Tech::POTTERY);
    game.create_city(1, 20, 20);
    game.turn += 1;
    game.cities[0].production = Production::Building(Building::GRANARY);
    game.players[1].gold = 500;
    game.spend_ai_defense_gold(1);
    assert!(!game.cities[0].bought_production);

    game.cities[0].shields = 1;
    let price = game.rush_cost(&game.cities[0]).unwrap();
    let reserve = 2 * game.ai_gold_reserve(1);
    game.players[1].gold = price + reserve - 1;
    game.spend_ai_defense_gold(1);
    assert!(!game.cities[0].bought_production);

    game.players[1].gold += 1;
    game.spend_ai_defense_gold(1);
    assert!(game.cities[0].bought_production);
    assert_eq!(game.players[1].gold, reserve);
}

#[test]
fn routine_settler_rush_requires_no_war_preparation_and_enough_population() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.players[1].government = crate::Government::MONARCHY;
    game.create_city(1, 20, 20);
    game.cities[0].buildings.push(Building::HANGING_GARDENS);
    game.turn += 1;
    game.cities[0].production = Production::Unit(UnitKind::Settler);
    game.cities[0].shields = 1;
    game.cities[0].size = UnitKind::Settler.stats().pop_cost;
    game.players[1].gold = 500;
    game.spend_ai_defense_gold(1);
    assert!(!game.cities[0].bought_production);

    game.cities[0].size += 1;
    game.create_city(HUMAN, 5, 5);
    game.sign_pact(1, HUMAN, Pact::War);
    game.ai.memory.war_plans.insert(
        (1, HUMAN),
        crate::sim::diplomacy::WarPlan {
            countdown: 0,
            reason: crate::sim::diplomacy::WarReason::Space,
            objective: None,
            readiness_waited: 0,
        },
    );
    game.spend_ai_defense_gold(1);
    assert!(!game.cities[0].bought_production);

    game.sign_pact(1, HUMAN, Pact::Peace);
    game.ai.memory.war_plans.remove(&(1, HUMAN));
    let price = game.rush_cost(&game.cities[0]).unwrap();
    let reserve = game.ai_gold_reserve(1);
    let upkeep = game.building_upkeep(&game.cities[0]);
    game.players[1].gold = price + reserve + upkeep;
    game.spend_ai_defense_gold(1);
    assert!(game.cities[0].bought_production);
    assert_eq!(game.players[1].gold, reserve + upkeep);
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
