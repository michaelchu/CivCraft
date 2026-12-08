//! Small control surface for deterministic, headless campaign runs.

use super::Simulation;

impl Simulation {
    /// Treat every active civilization as computer controlled for simulation runs.
    pub(crate) fn enable_all_civilizations_as_ai(&mut self) {
        for owner in self.campaign_civilizations() {
            self.players[owner].ai = true;
        }
    }

    /// Advance one full campaign turn through the normal turn orchestrator.
    pub(crate) fn simulate_turn(&mut self) {
        self.trace
            .begin_turn_profile(self.turn, self.cities.len(), self.units.len());
        self.end_turn();
        self.trace.finish_turn_profile();
    }
}
