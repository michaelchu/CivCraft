//! The Domestic Advisor's warning that the treasury is running dry
//! (`SUMMARY_LOW_TREASURY`).

use crate::sim::{Building, City, Simulation, economy::CityForecast};

/// Turns of losses the treasury must cover before the advisor speaks up.
const WARNING_TURNS: i32 = 5;

/// Wall Street's interest: 5% of the treasury per turn, at most 50 gold
/// (Civilopedia mirror, small wonders; AGENTS.md "Wall Street").
pub(in crate::sim) fn wall_street_interest(treasury: i32) -> i32 {
    (treasury.max(0) / 20).min(50)
}

impl Simulation {
    fn has_wall_street(&self, owner: usize) -> bool {
        self.cities_owned_by(owner)
            .any(|city| city.has_building(Building::WALL_STREET))
    }

    /// ENV-05 pays on opening gold. Exchanges only gate construction.
    pub(in crate::sim) fn treasury_interest(&self, owner: usize) -> i32 {
        if self.has_wall_street(owner) {
            wall_street_interest(self.players[owner].gold)
        } else {
            0
        }
    }

    /// Gold the AI reserves to earn the full Wall Street payment.
    pub(in crate::sim) fn interest_reserve(&self, owner: usize) -> i32 {
        if self.has_wall_street(owner) { 1000 } else { 0 }
    }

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
        cities - self.national_unit_gold(owner)
    }

    /// What Wealth pays for a turn's net `shields` (`0x4b7a70`, Civilopedia
    /// `BLDG_Wealth`): one gold for four, or for two with Economics, and at
    /// least one if there are any.
    pub(in crate::sim) fn wealth_gold(&self, owner: usize, shields: i32) -> i32 {
        if shields <= 0 {
            return 0;
        }
        let ratio = if self.has_tech(owner, crate::sim::Tech::ECONOMICS) {
            2
        } else {
            4
        };
        (shields / ratio).max(1)
    }

    /// Gold from Wealth this turn if production and the current work force hold.
    pub(in crate::sim) fn forecast_coinage(&self, city: &City, forecast: &CityForecast) -> i32 {
        let converts = matches!(city.production, crate::sim::Production::Building(building)
            if building.data().genus == crate::rules::Genus::Convert);
        if converts && self.can_produce(city, city.production) {
            self.wealth_gold(city.owner, forecast.shield_surplus())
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

    #[test]
    fn wealth_pays_one_gold_for_four_shields_or_two_with_economics() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let economics = crate::sim::Tech::ECONOMICS;
        game.players[HUMAN].known.retain(|&t| t != economics);
        let paid = |game: &Simulation| [-2, 0, 1, 7, 13].map(|n| game.wealth_gold(HUMAN, n));
        assert_eq!(paid(&game), [0, 0, 1, 1, 3]);
        game.players[HUMAN].known.push(economics);
        assert_eq!(paid(&game), [0, 0, 1, 3, 6]);
    }
}
