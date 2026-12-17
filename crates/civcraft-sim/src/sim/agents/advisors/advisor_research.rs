//! What a city's output is worth to the advisors.

use super::{City, FOOD_WEIGHT, SHIELD_WEIGHT, Simulation, TRADE_WEIGHT, Tech};

impl Simulation {
    pub(in crate::sim) fn advisor_city_output(&self, city: &City, granted: Option<Tech>) -> i32 {
        self.advisor_city_output_exact(city, granted) as i32
    }

    pub(in crate::sim) fn cached_advisor_city_output(&self, city: &City) -> i32 {
        if self.ai.advisor_cache.active()
            && let Some(output) = self.ai.advisor_cache.memos().advisor_city_output(city.id)
        {
            return output;
        }
        let output = self.advisor_city_output(city, None);
        if self.ai.advisor_cache.active() {
            self.ai
                .advisor_cache
                .memos()
                .remember_advisor_city_output(city.id, output);
        }
        output
    }

    pub(in crate::sim) fn advisor_city_output_exact(
        &self,
        city: &City,
        granted: Option<Tech>,
    ) -> f64 {
        let forecast = self.city_forecast_with_tech(city, granted);
        self.advisor_city_output_from_forecast(city, &forecast)
    }

    pub(in crate::sim) fn advisor_city_output_from_forecast(
        &self,
        city: &City,
        forecast: &crate::sim::economy::CityForecast,
    ) -> f64 {
        // advdata.h stores priorities as int: 18*1.2 truncates to21.
        let (science_weight, luxury_weight) =
            if self.players[city.owner].researching != Tech::FUTURE {
                (21, 1)
            } else {
                (1, TRADE_WEIGHT)
            };
        // daicity.c:dai_city_want stores adv_want after each compound
        // assignment, so retain source f32 rounding at those boundaries.
        let mut value = 0.0_f32;
        value += (FOOD_WEIGHT * forecast.food) as f32;
        if forecast.shields != 0 {
            value += (SHIELD_WEIGHT * forecast.shields) as f32;
        }
        // Freeciv gates this on shields because its pollution came from
        // production. Civ III pollution comes from the city's improvements
        // (BIQ BLDG `pollution`) and citizens above 12, not from the
        // forecast, so the penalty is charged whatever the shield output.
        // Within one city it is a common offset that cancels when two
        // forecasts of the same city are compared (technology and
        // government previews). It only moves a score when the scored city
        // itself differs: a candidate that adds a polluting improvement
        // (Factory, Power Plant) scores lower, and Mass Transit or a
        // Recycling Center earns credit for the pollution it removes.
        value -= (self.pollution_risk(city) * 20) as f32;
        value += (luxury_weight * forecast.luxury) as f32;
        value += (science_weight * forecast.gross_science) as f32;
        let gold = forecast.gross_gold - forecast.building_upkeep;
        let tax = self.players[city.owner].rates[crate::sim::TradeShare::Tax];
        if tax > 50 {
            value = (f64::from(value) + f64::from(gold * TRADE_WEIGHT * (tax - 40)) / 14.0) as f32;
        } else {
            value += (gold * TRADE_WEIGHT) as f32;
        }
        f64::from(value)
    }

    pub(super) fn building_growth_value(
        &self,
        city: &City,
        improved: &City,
        food_surplus: i32,
    ) -> i32 {
        let mut benefit = 0;
        // Growth headroom matters when a city is about to reach its current limit.
        let limit = self.city_size_limit(city);
        let new_limit = self.city_size_limit(improved);
        if new_limit > limit && limit != i32::MAX {
            let increase = (new_limit - limit).min(8);
            benefit += increase * 4 / limit;
            if city.size >= limit {
                let stored = if city.food == self.city_growth_box(city) {
                    city.food - self.food_box(city.owner, city.size - 1)
                } else {
                    0
                };
                benefit += (food_surplus + stored) * (FOOD_WEIGHT * increase + 30);
            }
        }
        // A Granary keeps half of the previous box when the city grows. The
        // AI values it as the 50% carry-over it is worth.
        let retention = 50
            * (i32::from(self.city_has_granary(improved)) - i32::from(self.city_has_granary(city)));
        if retention > 0 {
            benefit +=
                8 + retention / 10 * food_surplus.max(0) + retention / 15 * (-food_surplus).max(1);
        }
        benefit
    }
}
