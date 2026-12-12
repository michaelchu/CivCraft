//! Computer players that play a seat through [`civcraft_sim::agent_api`]
//! alone. A binary hands [`AGENTS`] to the game it runs.
#![warn(clippy::wildcard_imports)]

mod scripted;

use civcraft_sim::agent_api::{AgentEntry, AgentId, AgentRegistry};

static ENTRIES: [AgentEntry; 1] = [AgentEntry {
    id: AgentId(1),
    name: "scripted",
    agent: &scripted::Scripted,
}];

/// Every agent this crate offers. An id is saved with the seats it plays and
/// is never reused.
pub const AGENTS: AgentRegistry = AgentRegistry::new(&ENTRIES);
