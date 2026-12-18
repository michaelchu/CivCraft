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

    /// Reserve enough for the most expensive local alarm response.
    pub fn ai_urgent_defense_price(&self, owner: usize) -> i32 {
        self.cities_owned_by(owner)
            .filter_map(|city| self.alarm_rush_price(city))
            .max()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests;
