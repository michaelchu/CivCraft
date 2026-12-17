//! Small control surface for deterministic, headless campaign runs.

use super::{ControlMode, Simulation};

impl Simulation {
    /// Treat every active civilization as computer controlled for simulation runs.
    /// Seats already played by an agent keep it; the rest get the classic AI.
    pub fn enable_all_civilizations_as_ai(&mut self) {
        for owner in self.campaign_civilizations() {
            if self.agent_id(owner).is_none() {
                self.players[owner].control = ControlMode::Ai;
            }
        }
    }

    /// Advance one full campaign turn through the normal turn orchestrator.
    pub fn simulate_turn(&mut self) {
        self.simulate_turn_with_mode(super::turn::InterturnMode::Local);
    }

    /// Complete a round with the specified seat scheduling. For turnless
    /// play this is the world tick, independent of individual unit timers.
    pub fn simulate_turn_with_mode(&mut self, mode: super::turn::InterturnMode) {
        // An active timer owns the calendar until stop_turnless.
        if self.turnless.is_some() {
            return;
        }
        self.simulate_world_step(mode);
    }

    pub(super) fn simulate_world_step(&mut self, mode: super::turn::InterturnMode) {
        self.trace
            .begin_turn_profile(self.turn, self.cities.len(), self.units.len());
        self.end_turn_in(mode);
        self.trace.finish_turn_profile();
    }
}
