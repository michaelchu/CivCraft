//! The public interface a computer seat's agent plays through.
//!
//! An agent implements [`SeatAgent`]. On its seat's turn it gets a
//! [`SeatTurn`]: it reads the seat's [`SeatView`], applies one [`Command`] at a
//! time, learns whether each was accepted, and returns to end the turn. A
//! decision the rules need while it is not on its turn (a city's next build,
//! research, a government after anarchy, a deal offered, a capture made by a
//! queued move, the Philosophy free advance, the United Nations) arrives as a
//! [`Prompt`] through [`SeatAgent::answer`], answered with a command of the
//! prompt's own kind.
//!
//! To try out plans first, an agent can build an [`ImaginedGame`] from its
//! seat's knowledge (`SeatView::imagine`) and play it forward within
//! a per-turn budget (`SeatView::imagine` lists it).
//!
//! The binary that runs the game registers its agents in an
//! [`AgentRegistry`] and hands it to the game when it creates or loads one
//! (`Simulation::attach_agents`, `Simulation::load_campaign_with_agents`).
//! Nothing here exposes `Simulation` itself.

pub mod view;

mod brain;
mod imagined;
mod registry;
mod session;

#[cfg(test)]
mod tests;

pub use crate::sim::economy::{EconomicRates, TradeAllocation};
pub use crate::sim::{DealId, PlayerSlot};
pub(in crate::sim) use brain::AgentBrain;
pub(in crate::sim) use imagined::Imagining;
pub use imagined::{
    Assumptions, IMAGINED_COMMANDS_PER_TURN, IMAGINED_GAMES_PER_TURN, IMAGINED_TURNS_PER_TURN,
    ImaginedGame,
};
pub use registry::{AgentEntry, AgentRegistry, MissingAgent};
pub use session::{
    MAX_COMMANDS_PER_TURN, MAX_TRACE_DETAIL_BYTES, MAX_TRACE_KIND_BYTES, MAX_TRACES_PER_TURN,
    SeatTurn,
};
pub use view::{
    Attitude, BombardCityOdds, BombardOdds, BudgetForecast, CityDetails, CityMood, CombatOdds,
    Departure, EIGHT_WAY_DIRS, EightWayDirection, GovernmentEstimate, GrowthRules,
    ImprovementYield, MapOffset, MapSize, OwnCity, OwnUnit, Pending, PublishedBuildingEffects,
    Relation, RivalCivilization, SeaSafety, SeatDeal, SeatView, SeenCity, SeenTile, SeenUnit,
    TilePos, TileYield, TradeTable, Turn, TurnDuration, UnitSupport, WorkOption, allocate_trade,
    eight_way_direction_between, published_building_effects, staggered_fat_cross, staggered_offset,
    staggered_ring, unwrapped_step_distance, wrapped_step_distance,
};

pub use crate::rules::native::{CivTrait, TRAIT_ADVANTAGES};
pub use crate::rules::{Building, Requirement as BuildingRequirement, Tech};
pub use crate::sim::{
    AgentId, Base, CaptureResponse, CityId, Command, Concessions, Contamination, DealEndReason,
    DiplomaticNews, EspionageMission, EspionageRisk, Government, MAX_DIPLOMATIC_NEWS,
    MAX_MEMORY_BYTES, Pact, Production, Resource, Specialist, Terrain, TreatyMap, TreatyOffer,
    UnitId, UnitKind, VassalKind, VassalTerms, WorkKind, WorklistEdit,
};

/// An agent's saved notes: opaque bytes it encodes and versions itself. They
/// clone and save with the game, at most [`MAX_MEMORY_BYTES`] per seat.
pub type AgentMemory = Vec<u8>;

/// A computer player. Its code sees only what its seat could see as a
/// person, and acts only through the same validated commands.
///
/// An agent keeps no state outside its [`AgentMemory`]: no statics,
/// thread-locals, `OnceLock`s or locks, and nothing in `self` that changes.
/// The memory is all that clones and saves with the game, so anything kept
/// elsewhere would make a copied or loaded game play differently. The
/// `civcraft-agents` source scan enforces this.
pub trait SeatAgent: Sync {
    /// Resolve this seat's policy before a run. With no file, report the
    /// saved policy or the agent's defaults. An explicit file replaces the
    /// policy in the memory slot, keeping the seat's other notes. The agent
    /// owns the format and returns its effective settings for run reports.
    fn configure_profile(
        &self,
        _memory: &mut AgentMemory,
        source: Option<&str>,
    ) -> Result<Option<serde_json::Value>, String> {
        if source.is_some() {
            return Err("this agent does not support tuning profiles".into());
        }
        Ok(None)
    }

    /// The seat's turn. Act through `turn`, then return to end it. A decision
    /// the agent's own commands raise (a captured city, a free advance) waits
    /// in `turn.view().pending()`; whatever is still waiting when this
    /// returns takes the neutral default.
    fn take_turn(&self, turn: &mut SeatTurn<'_>);

    /// A decision the rules need while the agent is not taking its turn. The
    /// answer must be a command of the prompt's kind (see [`Prompt`]); any
    /// other command, or an illegal choice, takes the neutral default and is
    /// traced. The command is read, never applied as such.
    fn answer(&self, view: &SeatView<'_>, memory: &mut AgentMemory, prompt: &Prompt) -> Command;
}

/// A decision asked of an agent off its turn, with the answer it takes and
/// the neutral default.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(
    clippy::large_enum_variant,
    reason = "the deal is handed over as offered; prompts are few and short-lived"
)]
pub enum Prompt {
    /// What `city` builds next: `Command::Produce(city, ..)`. Default Coinage.
    ChooseProduction { city: CityId },
    /// What to research next: `Command::Research(tech)` with an advance it
    /// may research now. Default the cheapest.
    ChooseResearch,
    /// The government after anarchy: `Command::Government(..)`. Default the
    /// first the seat may adopt.
    ChooseGovernment,
    /// A deal `from` offers: `Command::AcceptOffer(from, offer)` or
    /// `Command::DeclineOffer(from)`. Default declined. `offer.terms[0]` is
    /// what the lower player id of the two gives, `terms[1]` the higher.
    DealOffered { from: usize, offer: TreatyOffer },
    /// A city the seat's queued move just took: `Command::answer_capture(response)`.
    /// Default kept.
    CaptureCity { city: CityId },
    /// The first-discovery free advance: `Command::ChooseFreeAdvance(tech)`
    /// among `Pending::FreeAdvance`'s choices. Default the cheapest.
    FreeAdvance,
    /// Whether to call the election the United Nations offers:
    /// `Command::HoldElection(..)`. Default not held.
    HoldElection,
    /// The vote for Secretary-General: `Command::Vote(..)`, one of
    /// `candidates` or none. Default abstain.
    Vote { candidates: Vec<usize> },
}

impl Prompt {
    /// A stable name for traces.
    fn kind(&self) -> &'static str {
        match self {
            Self::ChooseProduction { .. } => "choose_production",
            Self::ChooseResearch => "choose_research",
            Self::ChooseGovernment => "choose_government",
            Self::DealOffered { .. } => "deal_offered",
            Self::CaptureCity { .. } => "capture_city",
            Self::FreeAdvance => "free_advance",
            Self::HoldElection => "hold_election",
            Self::Vote { .. } => "vote",
        }
    }
}
