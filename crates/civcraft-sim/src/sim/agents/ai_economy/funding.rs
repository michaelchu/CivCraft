//! The gold a nation asks of its friends, or keeps from them.
use crate::sim::Simulation;

impl Simulation {
    /// Cash that can avert operating losses or enable a selected urgent defense.
    /// Routine reserve refills and speculative army purchases are not aid needs.
    pub(in crate::sim) fn diplomatic_funding_shortfall(&self, owner: usize) -> i32 {
        self.diplomatic_funding_target(owner)
            .saturating_sub(self.players[owner].gold)
            .max(0)
    }

    pub(in crate::sim) fn diplomatic_funding_target(&self, owner: usize) -> i32 {
        let strategy = self.strategic_priorities(owner);
        let defense = self.ai_urgent_defense_price(owner);
        let operating = if strategy.projected_income < 0 {
            strategy.gold_reserve
        } else {
            0
        };
        let urgent = if defense > 0 {
            defense.saturating_add(self.strategic_upkeep_buffer(owner))
        } else {
            0
        };
        operating.max(urgent)
    }

    /// The dearest defender a city in danger would have to pay for now.
    pub fn ai_urgent_defense_price(&self, owner: usize) -> i32 {
        // Diplomacy asks this outside any advisor pass. Share guard
        // assessments, threat routes and defender choices across the
        // owner's cities the way the other advisor entry points do.
        let owns_advisor_cache = self.open_ai_advisor_pass();
        let price = self.ai_urgent_defense_price_in_pass(owner);
        self.close_ai_advisor_pass(owns_advisor_cache);
        price
    }

    fn ai_urgent_defense_price_in_pass(&self, owner: usize) -> i32 {
        let mut dearest = 0;
        for city in self.cities_owned_by(owner) {
            let assessment = self.advisor_guard_city_assessment(city);
            let emergency = assessment.defense == 0 && self.city_has_grave_danger(city);
            if !emergency && assessment.urgency <= 1 {
                continue;
            }
            let Some(choice) = self.native_city_defense_choice(city).0 else {
                continue;
            };
            // An ordinary suggestion is not a purchase: the city must already
            // be training the defender.
            if !emergency && (choice.want <= 200.0 || city.production != choice.production) {
                continue;
            }
            let mut proposed = city.clone();
            proposed.production = choice.production;
            if proposed.build_progress()
                + self
                    .city_forecast(city)
                    .build_rate(city, proposed.production)
                >= self.production_cost(city.owner, proposed.production)
            {
                continue;
            }
            if let Some(price) = self.rush_cost(&proposed) {
                dearest = dearest.max(price);
            }
        }
        dearest
    }
}

#[cfg(test)]
mod tests;
