//! City details, mood forecasts and government estimates read the seat's
//! own cities with the game's own numbers, and nothing of a rival's.

use super::super::SeatView;
use super::super::tests::{AGENT, HOME, RIVAL, fogged_world};
use crate::sim::{CityId, Government, Simulation};

/// The agent's size-8 city at [`HOME`] working roads, and a rival city.
/// `rival_rich` makes the rival city larger, with a Temple and a different
/// luxury rate.
fn cities(rival_rich: bool) -> (Simulation, CityId, CityId) {
    let mut sim = fogged_world();
    for (x, y, _) in sim.map_wrap.tiles_within_steps(HOME.0, HOME.1, 2) {
        sim.tile_mut(x, y).road = true;
    }
    let ours = sim.create_city(AGENT, HOME.0, HOME.1);
    let far = sim.east_by(HOME, 20);
    let theirs = sim.create_city(RIVAL, far.0, far.1);
    let index = sim.cities.iter().position(|city| city.id == ours).unwrap();
    sim.cities[index].size = 8;
    let tiles: Vec<_> = sim
        .map_wrap
        .city_radius(HOME.0, HOME.1)
        .map(|(_, _, x, y)| (x, y))
        .filter(|&tile| tile != HOME)
        .take(8)
        .collect();
    sim.cities[index].worked_tiles = tiles;
    if rival_rich {
        let index = sim
            .cities
            .iter()
            .position(|city| city.id == theirs)
            .unwrap();
        sim.cities[index].size = 10;
        sim.cities[index]
            .buildings
            .push(crate::sim::Building::TEMPLE);
        sim.players[RIVAL].rates = [40, 0, 60];
    }
    sim.refresh_visibility();
    (sim, ours, theirs)
}

#[test]
fn city_details_are_the_city_screens_numbers() {
    let (sim, ours, theirs) = cities(false);
    let view = SeatView::new(&sim, AGENT);
    let details = view.city_details(ours).unwrap();
    let city = sim.city_by_id(ours).unwrap();
    let forecast = sim.city_forecast(city);
    assert_eq!(details.size, 8);
    assert_eq!(details.food_box, sim.city_growth_box(city));
    assert_eq!(details.food_surplus, forecast.food_surplus(city));
    assert_eq!(details.shield_surplus, forecast.shield_surplus());
    assert_eq!(details.trade, forecast.trade);
    assert_eq!(details.worked_tiles.len(), 8);
    assert_eq!(details.mood.disorder, forecast.disorder);
    let mood = details.mood;
    assert_eq!(mood.happy + mood.content + mood.unhappy + mood.angry, 8);
    // Not a rival's city.
    assert_eq!(view.city_details(theirs), None);
}

#[test]
fn the_mood_forecast_changes_nothing_and_matches_the_city_screen() {
    let (sim, ours, _) = cities(false);
    let view = SeatView::new(&sim, AGENT);
    let rates = view.rates();
    let now = view.mood_forecast(rates).unwrap();
    assert_eq!(now, vec![view.city_details(ours).unwrap().mood]);
    let max = view.max_rate();
    let luxury = [100 - max, 0, max];
    let merry = view.mood_forecast(luxury).unwrap();
    assert!(merry[0].luxury > now[0].luxury);
    assert!(merry[0].unhappy + merry[0].angry <= now[0].unhappy + now[0].angry);
    assert_eq!(view.rates(), rates);
    assert_eq!(sim.players[AGENT].rates, rates);
    // Rates the game would refuse get no forecast.
    assert_eq!(view.mood_forecast([50, 50, 10]), None);
    assert_eq!(view.mood_forecast([95, 0, 5]), None);
    if max < 100 {
        assert_eq!(view.mood_forecast([0, 0, 100]), None);
    }
}

#[test]
fn a_rival_city_changes_no_answer() {
    let (with, ours, _) = cities(true);
    let (without, _, _) = cities(false);
    let (a, b) = (SeatView::new(&with, AGENT), SeatView::new(&without, AGENT));
    assert_eq!(a.city_details(ours), b.city_details(ours));
    for rates in [[60, 40, 0], [40, 0, 60], [30, 30, 40]] {
        assert_eq!(a.mood_forecast(rates), b.mood_forecast(rates));
        assert_eq!(a.budget_at_rates(rates), b.budget_at_rates(rates));
    }
    assert_eq!(a.government_estimates(), b.government_estimates());
    assert_eq!(a.courthouse_gain(ours), b.courthouse_gain(ours));
    let (x, y) = with.east_by(HOME, 1);
    assert_eq!(
        a.site_output(x, y, 6, 12, 20),
        b.site_output(x, y, 6, 12, 20)
    );
    for government in [
        Government::ANARCHY,
        Government::DESPOTISM,
        Government::MONARCHY,
    ] {
        assert_eq!(
            a.government_estimate(government),
            b.government_estimate(government)
        );
        assert_eq!(a.unit_gold_under(government), b.unit_gold_under(government));
        assert_eq!(
            a.unit_support_under(government),
            b.unit_support_under(government)
        );
        assert_eq!(
            a.recurring_budget_under(government, [40, 40, 20]),
            b.recurring_budget_under(government, [40, 40, 20])
        );
    }
    assert_eq!(a.expected_anarchy_turns(), b.expected_anarchy_turns());
}

#[test]
fn anarchy_is_estimated_and_costs_its_trade() {
    let (mut sim, _, _) = cities(false);
    sim.players[AGENT].government = Government::DESPOTISM;
    let view = SeatView::new(&sim, AGENT);
    let now = view.government_estimates()[0];
    assert_eq!(view.government_estimate(Government::DESPOTISM), now);
    let anarchy = view.government_estimate(Government::ANARCHY);
    assert_eq!(anarchy.government, Government::ANARCHY);
    assert!(anarchy.trade <= now.trade);
    assert!(view.expected_anarchy_turns() >= 2);
    // Every unit beyond the free support costs gold; Anarchy supports none.
    assert!(
        view.unit_gold_under(Government::ANARCHY) >= view.unit_gold_under(Government::DESPOTISM)
    );
}

#[test]
fn government_estimates_start_with_the_current_output() {
    let (mut sim, ours, _) = cities(false);
    sim.players[AGENT].government = Government::DESPOTISM;
    for (x, y) in sim.city_by_id(ours).unwrap().worked_tiles.clone() {
        sim.tile_mut(x, y).irrigation = true;
    }
    let view = SeatView::new(&sim, AGENT);
    let estimates = view.government_estimates();
    let city = sim.city_by_id(ours).unwrap();
    let (food, shields, trade) = sim.city_yields(city);
    assert_eq!(estimates[0].government, Government::DESPOTISM);
    assert_eq!(
        (estimates[0].food, estimates[0].shields, estimates[0].trade),
        (food, shields, trade)
    );
    let governments: Vec<_> = estimates.iter().map(|e| e.government).collect();
    let mut expected = vec![Government::DESPOTISM];
    expected.extend(
        view.available_governments()
            .into_iter()
            .filter(|&government| government != Government::DESPOTISM),
    );
    assert_eq!(governments, expected);
    // Monarchy, once known, lifts Despotism's tile penalty from the
    // irrigated grassland.
    let mut monarch = sim.clone();
    monarch.players[AGENT].government = Government::MONARCHY;
    let under_monarchy = SeatView::new(&monarch, AGENT).government_estimates()[0];
    assert!(under_monarchy.food > estimates[0].food);
}

#[test]
fn the_turn_limit_is_the_games_and_the_same_for_every_seat() {
    let (sim, _, _) = cities(false);
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(
        view.turn_limit(),
        u32::try_from(crate::sim::score::TURN_LIMIT).unwrap()
    );
    assert!(view.turn_limit() > view.turn());
    assert_eq!(view.turn_limit(), SeatView::new(&sim, 0).turn_limit());
}

#[test]
fn per_city_remainders_and_rate_checks_match_the_engine() {
    use super::allocate_trade;
    assert_eq!(allocate_trade(1, [0, 90, 10]), Some([0, 1, 0]));
    assert_eq!(allocate_trade(1, [50, 50, 0]), Some([1, 0, 0]));
    assert_eq!(allocate_trade(5, [30, 50, 20]), Some([2, 2, 1]));
    assert_eq!(allocate_trade(-1, [0, 90, 10]), None);
    assert_eq!(allocate_trade(i32::MAX, [0, 90, 10]), None);
    assert_eq!(allocate_trade(10, [i32::MAX; 3]), None);
    assert_eq!(allocate_trade(10, [50, 35, 15]), None);
    assert_eq!(allocate_trade(10, [50, 30, 10]), None);
}

#[test]
fn budget_matches_current_and_alternative_city_forecasts_without_changing_rates() {
    use crate::sim::{Building, Production};
    let (mut sim, ours, _) = cities(false);
    let city = sim.cities.iter_mut().find(|city| city.id == ours).unwrap();
    city.buildings
        .extend([Building::MARKETPLACE, Building::LIBRARY]);
    city.production = Production::Building(Building::COINAGE);
    city.shields = 12;
    let view = SeatView::new(&sim, AGENT);
    let original = view.rates();
    for rates in [original, [40, 40, 20], [10, 30, 60]] {
        let budget = view.budget_at_rates(rates).unwrap();
        let city = sim.city_by_id(ours).unwrap();
        let forecast = sim.city_forecast_at_rates(city, rates);
        assert_eq!(budget.city_gold, forecast.gold);
        assert_eq!(budget.science, forecast.science);
        assert_eq!(budget.building_upkeep, forecast.building_upkeep);
        assert_eq!(
            budget.coinage,
            sim.wealth_gold(AGENT, forecast.shield_surplus())
        );
        assert_eq!(
            budget.net_gold(),
            forecast.gold + budget.coinage
                - forecast.building_upkeep
                - view.unit_gold_under(view.government())
        );
        assert_eq!(view.rates(), original);
    }
    assert_eq!(view.budget_at_rates([0, 0, 0]), None);
    assert_eq!(view.budget_at_rates([i32::MAX; 3]), None);
    sim.players[AGENT].government = Government::ANARCHY;
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(view.budget_at_rates([40, 30, 30]), None);
    assert_eq!(
        view.budget_at_rates(original).unwrap().unit_upkeep,
        view.unit_gold_under(Government::ANARCHY)
    );
}

#[test]
fn a_stable_budget_settles_as_forecast_including_deals_wealth_and_support() {
    use crate::sim::{Building, Pact, Production, UnitKind, diplomacy::deals::Deal};
    let (mut sim, ours, _) = cities(false);
    let city = sim.cities.iter_mut().find(|c| c.id == ours).unwrap();
    city.production = Production::Building(Building::COINAGE);
    city.shields = 7;
    city.food = 10;
    city.buildings
        .extend([Building::MARKETPLACE, Building::LIBRARY]);
    for _ in 0..12 {
        sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    }
    sim.reconcile_city_workers();
    sim.players[AGENT].gold = 500;
    sim.players[RIVAL].gold = 100;
    // Directly adding a deal bypasses negotiation. The two parties
    // must be at peace or the deal lapses before the first payment.
    sim.sign_pact(AGENT, RIVAL, Pact::Peace);
    sim.add_deal(Deal {
        parties: (AGENT, RIVAL),
        gold_per_turn: [2, 5],
        started: sim.turn,
        ..Default::default()
    });
    let rates = [30, 30, 40];
    assert!(sim.set_rates(AGENT, rates));
    let expected = SeatView::new(&sim, AGENT).budget_at_rates(rates).unwrap();
    assert_eq!(expected.deal_gold, 3);
    assert!(expected.coinage > 0 && expected.unit_upkeep > 0 && expected.building_upkeep > 0);
    assert!(expected.science > 0);

    // Settle via the turn driver’s city and national accounting. Keep
    // the city at the same size, with no new builds or intervening AI.
    sim.advance_deals_for(AGENT);
    sim.advance_deals_for(RIVAL);
    assert_eq!(sim.players[AGENT].gold - 500, expected.deal_gold);
    assert_eq!(sim.players[RIVAL].gold, 97);
    let income = sim.process_player_cities(AGENT);
    assert_eq!(sim.city_by_id(ours).unwrap().size, 8);
    assert_eq!(income, expected.science);
    sim.finish_player_national_activities(AGENT, income);
    assert_eq!(sim.players[AGENT].gold - 500, expected.net_gold());
}

#[test]
fn site_output_matches_founding_including_rank_ties_and_communal_corruption() {
    use crate::sim::UnitKind;
    let mut sim = fogged_world();
    sim.create_city(AGENT, HOME.0, HOME.1);
    let other = (0..6).fold(HOME, |(x, y), _| {
        sim.map_wrap.eight_way_neighbor(x, y, 6).unwrap()
    });
    sim.create_city(AGENT, other.0, other.1);
    let site = sim.east_by(HOME, 6);
    sim.spawn_unit(AGENT, UnitKind::Warrior, site.0, site.1);
    sim.refresh_visibility();
    for government in [
        Government::MONARCHY,
        Government::COMMUNISM,
        Government::ANARCHY,
    ] {
        sim.players[AGENT].government = government;
        let view = SeatView::new(&sim, AGENT);
        let mut after = sim.clone();
        let id = after.create_city(AGENT, site.0, site.1);
        after
            .cities
            .iter_mut()
            .find(|city| city.id == id)
            .unwrap()
            .size = 6;
        let city = after.city_by_id(id).unwrap();
        let output = after.city_output_after_waste(city, 18, 26, government);
        assert_eq!(view.site_output(site.0, site.1, 6, 18, 26), Some(output));
        assert_eq!(view.site_output(site.0, site.1, 6, 18, i32::MAX), None);
        let hidden = sim.east_by(HOME, 20);
        assert_eq!(view.site_output(hidden.0, hidden.1, 6, 18, 26), None);
    }
}

#[test]
fn courthouse_gain_matches_building_it_and_keeping_it() {
    use crate::sim::Building;
    let (mut sim, ours, theirs) = cities(false);
    sim.players[AGENT].government = Government::MONARCHY;
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(view.courthouse_gain(theirs), None);
    assert_eq!(view.courthouse_gain(ours), Some((0, 0)));
    // Move the Palace and give the worked city nontrivial rank.
    sim.cities
        .iter_mut()
        .find(|city| city.id == ours)
        .unwrap()
        .buildings
        .clear();
    for n in [18, 15, 12, 9, 6, 3] {
        let (x, y) = sim.east_by(HOME, n);
        let id = sim.create_city(AGENT, x, y);
        if n == 18 {
            sim.cities
                .iter_mut()
                .find(|city| city.id == id)
                .unwrap()
                .buildings
                .push(Building::PALACE);
        }
    }
    let gain = SeatView::new(&sim, AGENT).courthouse_gain(ours).unwrap();
    let (_, before_shields, before_trade) = sim.city_yields(sim.city_by_id(ours).unwrap());
    sim.cities
        .iter_mut()
        .find(|city| city.id == ours)
        .unwrap()
        .buildings
        .push(Building::COURTHOUSE);
    let (_, after_shields, after_trade) = sim.city_yields(sim.city_by_id(ours).unwrap());
    assert_eq!(
        gain,
        (after_shields - before_shields, after_trade - before_trade)
    );
    assert!(gain.0 + gain.1 > 0);
    assert_eq!(SeatView::new(&sim, AGENT).courthouse_gain(ours), Some(gain));
}

#[test]
fn marginal_support_agrees_with_national_upkeep_and_exempts_captured_units() {
    use crate::sim::UnitKind;
    let (mut sim, _, _) = cities(false);
    sim.spawn_unit(AGENT, UnitKind::Worker, HOME.0, HOME.1);
    sim.units.last_mut().unwrap().nationality = RIVAL;
    sim.spawn_unit(RIVAL, UnitKind::Warrior, HOME.0, HOME.1);
    for government in Government::all() {
        let view = SeatView::new(&sim, AGENT);
        let support = view.unit_support_under(government);
        assert_eq!(support.eligible, 0);
        assert_eq!(support.gold_with(0), view.unit_gold_under(government));
        let mut future = sim.clone();
        for _ in 0..12 {
            future.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
        }
        let actual = SeatView::new(&future, AGENT).unit_gold_under(government);
        assert_eq!(support.gold_with(12), actual, "{}", government.name());
    }
}

#[test]
fn recurring_budget_matches_changing_government_and_rates_on_a_copy() {
    use crate::sim::{Building, UnitKind};
    let (mut sim, ours, _) = cities(false);
    sim.cities
        .iter_mut()
        .find(|city| city.id == ours)
        .unwrap()
        .buildings
        .extend([Building::MARKETPLACE, Building::TEMPLE]);
    for _ in 0..10 {
        sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    }
    let view = SeatView::new(&sim, AGENT);
    for government in Government::all().filter(|&g| g != Government::ANARCHY) {
        let mut copy = sim.clone();
        copy.players[AGENT].government = government;
        for rates in [[40, 40, 20], [40, 60, 0], [0, 100, 0]] {
            let projected = view.recurring_budget_under(government, rates);
            if !copy.set_rates(AGENT, rates) {
                assert_eq!(projected, None);
                continue;
            }
            let mut actual = SeatView::new(&copy, AGENT).budget_at_rates(rates).unwrap();
            actual.coinage = 0;
            assert_eq!(projected, Some(actual), "{}", government.name());
        }
    }
    assert_eq!(
        view.recurring_budget_under(Government::ANARCHY, [40, 60, 0]),
        None
    );
}

#[test]
fn victory_progress_matches_public_standings() {
    let (sim, _, _) = cities(true);
    let p = SeatView::new(&sim, AGENT).victory_progress();
    let screen = sim.standings_view(AGENT);
    assert_eq!(p.scores, (screen.score.own, screen.score.rival));
    assert_eq!(
        p.culture,
        screen
            .culture
            .map(|c| (c.empire.own, c.empire.rival, c.empire_target))
    );
    assert_eq!(
        p.domination,
        screen
            .domination
            .map(|d| (d.area.own, d.people.own, d.target))
    );
}

#[test]
fn shield_prices_follow_the_seat_not_the_rival() {
    use crate::sim::{Building, Production};
    let (mut sim, _, _) = cities(false);
    sim.players[AGENT].control = crate::sim::ControlMode::Human;
    sim.players[AGENT].civilization_id = Some("babylon".into());
    sim.players[RIVAL].civilization_id = Some("rome".into());
    let view = SeatView::new(&sim, AGENT);
    for b in [Building::LIBRARY, Building::TEMPLE] {
        assert_eq!(view.building_shields(b), b.data().cost / 2);
    }
    for b in [Building::BARRACKS, Building::PYRAMIDS] {
        assert_eq!(view.building_shields(b), b.data().cost);
    }
    let other = SeatView::new(&sim, RIVAL);
    assert_eq!(
        other.building_shields(Building::BARRACKS),
        sim.production_cost(RIVAL, Production::Building(Building::BARRACKS))
    );
}
