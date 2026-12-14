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
    assert_eq!(
        details.food_surplus,
        forecast.food_surplus(city.size, forecast.support.food)
    );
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
    }
    assert_eq!(a.government_estimates(), b.government_estimates());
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
