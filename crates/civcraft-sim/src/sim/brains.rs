//! The brain table every `Simulation` uses: the classic AI for `Ai` seats,
//! and [`AgentBrain`] for `Agent` seats, which runs the seat's registered
//! agent (`agent_api`).
//!
//! It is defined at the root because only the root may name `agents/`
//! (`layering_tests.rs`); rule code reaches a brain through
//! `Simulation::brain` without naming either.

use crate::sim::BrainTable;
use crate::sim::agent_api::AgentBrain;
use crate::sim::agents::classic_brain::ClassicBrain;

static BRAINS: BrainTable = BrainTable {
    classic: &ClassicBrain,
    agent: &AgentBrain,
};

/// `Simulation` derives `Default`, and its constructor and loader take the
/// table from here.
impl Default for &'static BrainTable {
    fn default() -> Self {
        &BRAINS
    }
}
