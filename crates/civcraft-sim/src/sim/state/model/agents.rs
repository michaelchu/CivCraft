//! Identity of a computer player other than the classic AI.

/// A registered agent's stable number. The binary that runs the game
/// registers agents under these ids; an id is never reused, so a save that
/// names one always means the same agent.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct AgentId(pub u16);

/// The most memory an agent seat may keep (`Player::agent_memory`). A larger
/// write-back is refused, the previous memory kept, and the refusal traced;
/// a save holding more is rejected.
pub const MAX_MEMORY_BYTES: usize = 64 * 1024;
