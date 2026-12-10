//! Small control surface for deterministic, headless campaign runs.

use super::{ControlMode, Simulation};

impl Simulation {
    /// Treat every active civilization as computer controlled for simulation runs.
    pub fn enable_all_civilizations_as_ai(&mut self) {
        for owner in self.campaign_civilizations() {
            self.players[owner].control = ControlMode::Ai;
        }
    }

    /// Advance one full campaign turn through the normal turn orchestrator.
    pub fn simulate_turn(&mut self) {
        self.trace
            .begin_turn_profile(self.turn, self.cities.len(), self.units.len());
        self.end_turn();
        self.trace.finish_turn_profile();
    }
}
