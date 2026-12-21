//! Computer players that play a seat through [`civcraft_sim::agent_api`]
//! alone. A binary hands [`AGENTS`] to the game it runs.
#![warn(clippy::wildcard_imports)]

mod scripted;
pub mod sonata;

use civcraft_sim::agent_api::{AgentEntry, AgentId, AgentRegistry};

/// Every agent this crate offers. An id is saved with the seats it plays and
/// is never reused. A constant, as the crate holds no `static` (see
/// [`civcraft_sim::agent_api::SeatAgent`]).
pub const AGENTS: AgentRegistry = AgentRegistry::new(&[
    AgentEntry {
        id: AgentId(1),
        name: "scripted",
        agent: &scripted::Scripted,
    },
    AgentEntry {
        id: AgentId(2),
        name: "sonata",
        agent: &sonata::Sonata::<false>,
    },
    AgentEntry {
        id: AgentId(3),
        name: "sonata-director",
        agent: &sonata::Sonata::<true>,
    },
]);
