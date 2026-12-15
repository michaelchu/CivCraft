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

/// Something an agent seat was told about its diplomacy, kept in
/// `Player::diplomatic_news` until the end of the first turn of the seat
/// that starts after it (`SeatView::diplomatic_news`). Players are seat
/// numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DiplomaticNews {
    /// `by` declared war on `on`. Told to `on`; also to `by` when it was
    /// `forced`: a declaration Mutual Protection obliged it to make.
    WarDeclared { by: usize, on: usize, forced: bool },
    /// `by` broke a pact with the seat without cause (a breach every
    /// nation in contact remembers).
    PactBroken { by: usize },
    /// The deal `deal` with `with` ended; `broken_by` names the side that
    /// broke it, if one did.
    DealEnded {
        with: usize,
        deal: crate::sim::DealId,
        reason: DealEndReason,
        broken_by: Option<usize>,
    },
    /// A treaty with `with` was carried out (a gift either way included).
    DealMade { with: usize },
    /// `from` gave the seat something for nothing.
    GiftReceived { from: usize },
    /// `by` turned down the seat's proposal.
    ProposalRefused { by: usize },
    /// `by` began preparing for war with the seat: the warning a person in
    /// the seat is shown ("... is preparing for war with you").
    WarPrepared { by: usize },
}

/// Why a deal ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DealEndReason {
    War,
    Cancelled,
    Unpaid,
    ResourceLost,
    Disconnected,
}

/// The most news an agent seat keeps between two of its turns; older news
/// is dropped first.
pub const MAX_DIPLOMATIC_NEWS: usize = 256;
