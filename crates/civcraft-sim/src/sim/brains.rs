//! The brain table every `Simulation` uses: the classic AI for `Ai` seats,
//! and for `Agent` seats the stub until the agent interface exists (Task 9).
//!
//! It is defined at the root because only the root may name `agents/`
//! (`layering_tests.rs`); rule code reaches a brain through
//! `Simulation::brain` without naming either.

use crate::sim::agents::classic_brain::ClassicBrain;
use crate::sim::{BrainTable, StubBrain};

static BRAINS: BrainTable = BrainTable {
    classic: &ClassicBrain,
    agent: &StubBrain,
};

/// `Simulation` derives `Default`, and its constructor and loader take the
/// table from here.
impl Default for &'static BrainTable {
    fn default() -> Self {
        &BRAINS
    }
}
