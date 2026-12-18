//! Specialists as Conquests counts them (ECO-40 to ECO-45, docs/civ3-rules-audit).

use crate::sim::{
    Building, City, Command, Government, HUMAN, Production, Simulation, Specialist, Tech, Terrain,
    UnitKind,
};

/// A capital of `size` on open land with no units or buildings.
fn nation(size: i32) -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 24);
    game.create_city(1, 30, 24);
    game.units.clear();
    let city = &mut game.cities[0];
    city.size = size;
    city.buildings.clear();
    city.worked_tiles.clear();
    city.specialists = [0; 3];
    game.players[HUMAN].government = Government::REPUBLIC;
    game
}

/// City_recompute_commerce (0x4b7770). Round slider shares before
/// applying building bonuses. Add specialist output last.
#[test]
fn tax_buildings_leave_luxury_spending_alone_in_live_and_cached_commerce() {
    let mut game = nation(8);
    let city = &mut game.cities[0];
    city.buildings = vec![
        Building::MARKETPLACE,
        Building::LIBRARY,
        Building::UNIVERSITY,
    ];
    city.specialists = [2, 1, 1];
    let city = &game.cities[0];
    let rates = [60, 30, 10];
    let cache = game.city_output_rule_cache(city, Government::REPUBLIC, None);
    assert_eq!(game.split_city_trade(city, 15, rates), [24, 8, 3]);
    assert_eq!(
        game.split_city_trade_from_citizens_cached(
            city,
            15,
            rates,
            city.specialist_commerce(),
            &cache.trade
        ),
        [24, 8, 3]
    );
}

#[test]
fn palaces_do_not_multiply_taxes_and_anarchy_does_not_halve_luxury() {
    let mut game = nation(4);
    for palace in [Building::PALACE, Building::FORBIDDEN_PALACE] {
        game.cities[0].buildings = vec![palace];
        for government in [
            Government::DESPOTISM,
            Government::MONARCHY,
            Government::ANARCHY,
        ] {
            assert_eq!(
                game.split_city_trade_under(&game.cities[0], 8, [0, 50, 50], government),
                [0, 4, 4]
            );
        }
    }
}

#[test]
fn anarchy_corruption_precedes_luxury_spending_and_entertainers() {
    let mut game = nation(8);
    game.players[HUMAN].government = Government::ANARCHY;
    game.cities[0].specialists = [0, 0, 1];
    for (capital, expected) in [(false, 5), (true, 1)] {
        if capital {
            game.cities[0].buildings.push(Building::PALACE);
        }
        let city = &game.cities[0];
        let net = game.finalize_city_outputs(city, (0, 0, 8), Government::ANARCHY, None);
        assert_eq!(game.split_city_trade(city, net.2, [0, 50, 50])[2], expected);
    }
}

/// Net trade 20 at 60% science and 40% tax, with +100% on each: the two
/// Scientists and two Tax Collectors add 6 beakers and 4 gold, unmultiplied.
#[test]
fn buildings_do_not_multiply_specialists() {
    let mut game = nation(8);
    game.cities[0].buildings = vec![
        Building::LIBRARY,
        Building::UNIVERSITY,
        Building::MARKETPLACE,
        Building::BANK,
    ];
    game.cities[0].specialists = [2, 2, 1];
    let split = |game: &Simulation| game.split_city_trade(&game.cities[0], 20, [60, 40, 0]);
    assert_eq!(split(&game), [12 * 2 + 6, 8 * 2 + 4, 1]);

    // Neither Smith's nor Shakespeare's adds to them.
    for wonder in [
        Building::A_SMITHS_TRADING_CO,
        Building::SHAKESPEARES_THEATER,
    ] {
        game.cities[0].buildings.push(wonder);
        game.completed_wonders.push(wonder);
    }
    assert_eq!(split(&game), [30, 20, 1]);
}

/// Two citizens of size 6 are born content on Regent. Two Tax Collectors leave
/// four laborers, two of them still content.
#[test]
fn specialists_take_no_place_among_the_content() {
    let mut game = nation(6);
    game.game_rules.difficulty = crate::rules::game_rules::Difficulty::Regent;
    assert_eq!(game.city_feelings(&game.cities[0], 0), (0, 4, 0));
    game.cities[0].specialists = [0, 2, 0];
    assert_eq!(game.city_feelings(&game.cities[0], 0), (0, 2, 0));
    game.cities[0].specialists = [0, 4, 0];
    assert_eq!(game.city_feelings(&game.cities[0], 0), (0, 0, 0));
    // Nor do resisters.
    game.cities[0].specialists = [0; 3];
    game.cities[0].foreign_citizens = vec![(1, 2)];
    game.cities[0].resisters = vec![(1, 2)];
    assert_eq!(game.city_feelings(&game.cities[0], 0), (0, 2, 0));
}

fn employ(game: &mut Simulation, specialist: Specialist) -> bool {
    let city_id = game.cities[0].id;
    game.apply(Command::Specialist {
        city_id,
        index: specialist.index(),
        delta: 1,
    })
}

#[test]
fn policemen_and_civil_engineers_need_their_technology() {
    let mut game = nation(6);
    game.reconcile_city_workers();
    game.players[HUMAN].known.clear();
    for specialist in [
        Specialist::Scientist,
        Specialist::Taxman,
        Specialist::Entertainer,
    ] {
        assert!(employ(&mut game, specialist));
    }
    for (specialist, tech) in [
        (Specialist::Policeman, Tech::NATIONALISM),
        (Specialist::CivilEngineer, Tech::REPLACEABLE_PARTS),
    ] {
        assert!(!employ(&mut game, specialist));
        assert_eq!(game.cities[0].specialist(specialist), 0);
        game.players[HUMAN].known.push(tech);
        assert!(employ(&mut game, specialist));
        assert_eq!(game.cities[0].specialist(specialist), 1);
    }
}

#[test]
fn a_new_owner_without_the_technology_gets_entertainers() {
    let mut game = nation(6);
    game.players[1].known = vec![Tech::NATIONALISM];
    game.cities[0].specialists = [1, 0, 1];
    game.cities[0].extra_specialists = [1, 2];
    game.cities[0].owner = 1;
    game.release_unavailable_specialists(0);
    assert_eq!(game.cities[0].specialists, [1, 0, 3]);
    assert_eq!(game.cities[0].extra_specialists, [1, 0]);

    let mut game = nation(6);
    game.players[1].known.clear();
    game.cities[0].extra_specialists = [2, 2];
    game.cities[0].engineer_shields = 9;
    game.transfer_traded_city(0, 1);
    let city = &game.cities[0];
    assert_eq!((city.owner, city.extra_specialists), (1, [0, 0]));
    assert!(city.total_specialists() <= city.size);
    assert_eq!(city.engineer_shields, 9, "the store goes with the city");
}

#[test]
fn specialists_and_the_engineers_store_survive_a_save() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 20);
    game.players[HUMAN].known.push(Tech::REPLACEABLE_PARTS);
    game.cities[0].size = 6;
    game.cities[0].specialists = [0; 3];
    game.cities[0].extra_specialists = [1, 2];
    game.cities[0].engineer_shields = 16;
    let path = std::env::temp_dir().join(format!("civcraft-engineers-{}.save", std::process::id()));
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let city = &loaded.cities[0];
    assert_eq!(city.engineer_shields, 16);
    // The Policeman lacks Nationalism, as in a save from before the rule.
    assert_eq!((city.entertainers(), city.extra_specialists), (1, [0, 2]));
}

/// A city with two Civil Engineers building `production`, `short` shields of
/// the box away from its cost after this turn's surplus.
fn workshop(production: Production, short: i32, store: i32) -> Simulation {
    let mut game = nation(6);
    // Keep the four specialists fed through production.
    game.cities[0].food = 10;
    game.players[HUMAN].known = vec![Tech::REPLACEABLE_PARTS, Tech::CEREMONIAL_BURIAL];
    game.cities[0].production = production;
    game.cities[0].extra_specialists = [0, 2];
    game.cities[0].specialists = [0, 0, 2];
    game.reconcile_city_workers();
    let surplus = game.city_forecast(&game.cities[0]).shield_surplus();
    let cost = game.production_cost(HUMAN, production);
    game.cities[0].shields = cost - surplus - short;
    game.cities[0].engineer_shields = store;
    game
}

const TEMPLE: Production = Production::Building(Building::TEMPLE);
const WORKER: Production = Production::Unit(UnitKind::Worker);
const WEALTH: Production = Production::Building(Building::COINAGE);

fn turn(mut game: Simulation) -> (Simulation, City) {
    game.process_player_cities(HUMAN);
    let city = game.cities[0].clone();
    (game, city)
}

/// The box reaches 64 of 80 and the store 12 + 4: together they finish it,
/// and both are emptied.
#[test]
fn the_engineers_store_finishes_a_building_with_the_box() {
    let forecast_turns = |game: &Simulation| {
        game.production_turns(&game.cities[0], &game.city_forecast(&game.cities[0]))
    };
    let game = workshop(TEMPLE, 16, 12);
    assert_eq!(forecast_turns(&game), Some(1));
    let (_, city) = turn(game);
    assert!(city.has_building(Building::TEMPLE));
    assert_eq!((city.shields, city.engineer_shields), (0, 0));

    let game = workshop(TEMPLE, 16, 11);
    assert_eq!(forecast_turns(&game), Some(2));
    let (_, city) = turn(game);
    assert!(!city.has_building(Building::TEMPLE));
    assert_eq!(city.engineer_shields, 15);
}

#[test]
fn units_and_wealth_ignore_the_engineers_store() {
    // It neither grows nor counts while a unit is built.
    let (_, city) = turn(workshop(WORKER, 1, 50));
    assert_eq!(city.engineer_shields, 50);
    // A finished unit empties it.
    let (game, city) = turn(workshop(WORKER, 0, 50));
    assert!(game.units.iter().any(|unit| unit.kind == UnitKind::Worker));
    assert_eq!(city.engineer_shields, 0);
    // Wealth empties the box and keeps the store.
    let mut game = workshop(WEALTH, 0, 50);
    game.cities[0].shields = 7;
    // Only the turn's own shields pay.
    let surplus = game.city_forecast(&game.cities[0]).shield_surplus();
    let expected = game.wealth_gold(HUMAN, surplus);
    let gold = game.forecast_coinage(&game.cities[0], &game.city_forecast(&game.cities[0]));
    let (_, city) = turn(game);
    assert_eq!(
        (gold, city.shields, city.engineer_shields),
        (expected, 0, 50)
    );
}

#[test]
fn switching_builds_hides_the_store_and_returns_it() {
    let mut game = workshop(TEMPLE, 20, 12);
    let id = game.cities[0].id;
    let progress = game.cities[0].build_progress();
    assert_eq!(progress, game.cities[0].shields + 12);
    assert!(game.change_production(id, WORKER));
    let worker_cost = game.production_cost(HUMAN, WORKER);
    assert_eq!(game.cities[0].build_progress(), worker_cost);
    assert!(game.change_production(id, TEMPLE));
    // The ordinary stock was capped at the Worker price. Only the engineer store returns.
    assert_eq!(game.cities[0].build_progress(), worker_cost + 12);
}

/// Neither disorder, waste nor a Factory changes the engineers' points.
#[test]
fn disorder_waste_and_factories_leave_the_engineers_alone() {
    let mut game = workshop(TEMPLE, 40, 0);
    game.cities[0].buildings.push(Building::FACTORY);
    game.cities[0].confused_citizens = 6;
    let forecast = game.city_forecast(&game.cities[0]);
    assert!(forecast.disorder);
    assert_eq!(forecast.build_rate(&game.cities[0], TEMPLE), 4);
    assert_eq!(forecast.build_rate(&game.cities[0], WORKER), 0);
    let box_before = game.cities[0].shields;
    let (_, city) = turn(game);
    assert_eq!((city.shields, city.engineer_shields), (box_before, 4));
}

/// Hurrying pays for what the box and the store lack, and doubles only when
/// both are empty.
#[test]
fn hurrying_counts_the_engineers_store() {
    let mut game = workshop(TEMPLE, 0, 12);
    game.players[HUMAN].government = Government::MONARCHY;
    game.players[HUMAN].gold = 10_000;
    game.turn += 1;
    game.cities[0].shields = 0;
    let cost = game.production_cost(HUMAN, TEMPLE);
    assert_eq!(game.rush_cost(&game.cities[0]), Some(4 * (cost - 12)));
    let id = game.cities[0].id;
    assert!(game.rush_production(HUMAN, id));
    assert_eq!(game.cities[0].build_progress(), cost);

    game.cities[0].bought_production = false;
    game.cities[0].shields = 0;
    game.cities[0].engineer_shields = 0;
    assert_eq!(game.rush_cost(&game.cities[0]), Some(8 * cost));
}

#[test]
fn the_city_manager_works_around_policemen_and_engineers() {
    let mut game = nation(8);
    game.players[HUMAN].known = vec![Tech::NATIONALISM, Tech::REPLACEABLE_PARTS];
    game.cities[0].extra_specialists = [2, 1];
    let id = game.cities[0].id;
    game.arrange_city_event_workers(id);
    let city = &game.cities[0];
    assert_eq!(city.extra_specialists, [2, 1]);
    assert_eq!(
        city.worked_tiles.len() as i32 + city.total_specialists(),
        city.size
    );
}
