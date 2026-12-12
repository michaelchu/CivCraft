//! Identity of a computer player other than the classic AI.

/// A registered agent's stable number. The binary that runs the game
/// registers agents under these ids; an id is never reused, so a save that
/// names one always means the same agent.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct AgentId(pub u16);
