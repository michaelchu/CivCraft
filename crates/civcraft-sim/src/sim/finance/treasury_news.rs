//! The Domestic Advisor's warning that the treasury is running dry
//! (`SUMMARY_LOW_TREASURY`).

use crate::sim::{City, Simulation, economy::CityForecast};

/// Turns of losses the treasury must cover before the advisor speaks up.
const WARNING_TURNS: i32 = 5;

impl Simulation {
    /// Warns the viewer once when, at the present rate, the treasury will be
    /// empty within a few turns; again only after it has recovered.
    pub(in crate::sim) fn warn_of_low_treasury(&mut self, owner: usize) {
        if owner != self.viewer() {
            return;
        }
        let per_turn = self.net_gold_per_turn(owner);
        let low = per_turn < 0 && self.players[owner].gold + per_turn * WARNING_TURNS < 0;
        let warned = std::mem::replace(&mut self.players[owner].treasury_warned, low);
        if low && !warned {
            self.add_event("Our treasury is running dangerously low!");
            self.in_script_words("SUMMARY_LOW_TREASURY", &[]);
        }
    }

    /// City gold, coinage included, less building and unit upkeep. Wall
    /// Street's interest is left out: it is paid only on a positive balance.
    fn net_gold_per_turn(&self, owner: usize) -> i32 {
        let cities: i32 = self
            .cities_owned_by(owner)
            .map(|city| {
                let forecast = self.city_forecast(city);
                forecast.gold + self.forecast_coinage(city, &forecast) - forecast.building_upkeep
            })
            .sum();
        let units: i32 = self
            .national_unit_gold_upkeep(owner)
            .paid
            .iter()
            .map(|&(_, cost)| cost)
            .sum();
        cities - units
    }

    /// Shields converted this turn if production and the current work force hold.
    pub(in crate::sim) fn forecast_coinage(&self, city: &City, forecast: &CityForecast) -> i32 {
        let converts = matches!(city.production, crate::sim::Production::Building(building)
            if building.data().genus == crate::rules::Genus::Convert);
        if converts && self.can_produce(city, city.production) {
            (city.shields + forecast.shield_surplus()).max(0)
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sim::{Building, HUMAN, Simulation};

    #[test]
    fn a_treasury_losing_gold_is_warned_of_once_until_it_recovers() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let warnings = |game: &Simulation| {
            game.notifications
                .iter()
                .filter(|notice| {
                    notice
                        .script
                        .as_ref()
                        .is_some_and(|line| line.tag == "SUMMARY_LOW_TREASURY")
                })
                .count()
        };
        // No tax and costly buildings: the treasury loses gold each turn.
        game.players[HUMAN].rates = [100, 0, 0];
        game.create_city(HUMAN, 10, 20);
        let city = game.cities.len() - 1;
        game.cities[city].buildings.extend([
            Building::TEMPLE,
            Building::LIBRARY,
            Building::BARRACKS,
        ]);
        // A treasury with plenty is not news.
        game.players[HUMAN].gold = 10_000;
        game.warn_of_low_treasury(HUMAN);
        assert_eq!(warnings(&game), 0);
        game.players[HUMAN].gold = 0;
        game.warn_of_low_treasury(HUMAN);
        game.warn_of_low_treasury(HUMAN);
        assert_eq!(warnings(&game), 1);
        // Once it recovers, a new shortfall is news again.
        game.players[HUMAN].gold = 10_000;
        game.warn_of_low_treasury(HUMAN);
        game.players[HUMAN].gold = 0;
        game.warn_of_low_treasury(HUMAN);
        assert_eq!(warnings(&game), 2);
    }
}
