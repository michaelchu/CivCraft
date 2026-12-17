//! The decision code behind a computer seat (Freeciv's `struct ai_type`,
//! common/ai.h).
//!
//! Rule code asks a seat's [`Brain`] for every computer decision, through
//! `Simulation::brain` (`state/seats.rs`), and never names the classic AI in
//! `agents/` directly. Brains hold no state of their own: what they remember
//! lives in `Simulation`, so it clones and saves with the game. The table that
//! maps a seat to its brain is stored on `Simulation` as
//! `&'static BrainTable`; the root module `sim/brains.rs` defines the table,
//! because only the root may name `agents/` (`layering_tests.rs`).

use crate::rules::{Building, Tech};
use crate::sim::{CityId, Production, Simulation, TreatyOffer};

/// How the conqueror answers a captured city's pending question.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureResponse {
    Keep,
    Raze,
}

impl CaptureResponse {
    pub(in crate::sim) fn from_raze_flag(raze: bool) -> Self {
        if raze { Self::Raze } else { Self::Keep }
    }
}

/// One computer player's decisions. `ClassicBrain` (`agents/classic_brain.rs`)
/// forwards each method to the classic AI.
pub(in crate::sim) trait Brain: Sync {
    /// The turn opens, before the seat's units get their moves back.
    fn open_turn(&self, _sim: &mut Simulation, _owner: usize) {}
    /// Freeciv `phase_begin` / `first_activities`: the seat's turn. True when
    /// planning ran.
    fn plan_turn(&self, sim: &mut Simulation, owner: usize) -> bool;
    /// Freeciv `last_activities`: government, rates, city management, research.
    fn last_activities(&self, sim: &mut Simulation, owner: usize);
    /// What `city` builds next.
    fn choose_production(&self, sim: &mut Simulation, owner: usize, city: CityId) -> Production;
    /// `city`'s turn, after its growth and before its shields are added.
    fn manage_city(&self, _sim: &mut Simulation, _city: CityId) {}
    /// `city` can no longer build the wonder on order.
    fn lost_wonder(&self, sim: &mut Simulation, owner: usize, city: CityId) {
        let next = self.choose_production(sim, owner, city);
        if let Some(index) = sim.city_index_by_id(city) {
            sim.set_production(index, next);
        }
    }
    /// A war began between the seat and another nation.
    fn war_declared(&self, _sim: &mut Simulation, _owner: usize) {}
    /// Picks and applies the seat's government.
    fn choose_government(&self, sim: &mut Simulation, owner: usize);
    /// The advance to research next.
    fn choose_research(&self, sim: &mut Simulation, owner: usize) -> Tech;
    /// Takes the seat's first-discovery free advance. For an agent seat the
    /// choice is pending (`Player::pending_free_advance`) and the brain takes
    /// it with `Simulation::choose_free_advance`, which clears it; with
    /// nothing pending it does nothing. The classic brain grants its own pick
    /// whether or not a choice is pending and does not clear it, so callers
    /// clear `pending_free_advance` first for every seat that is not an agent
    /// (`science/research.rs`, `resolve_research_turn`).
    fn choose_free_advance(&self, sim: &mut Simulation, owner: usize);
    /// Whether the seat agrees to `offer` from `from`. It must not change
    /// game state: the caller (`execute_offer`) applies the offer only when
    /// every computer side consents, so a brain that changed the game here
    /// would act on an offer that may still be refused.
    fn consents(
        &self,
        sim: &mut Simulation,
        owner: usize,
        from: usize,
        offer: &TreatyOffer,
    ) -> bool;
    /// How the seat treats `city`, which it has just captured.
    fn capture_response(&self, sim: &mut Simulation, owner: usize, city: CityId)
    -> CaptureResponse;
    /// Whether the seat, holding the United Nations, calls an election.
    fn hold_election(&self, sim: &mut Simulation, owner: usize) -> bool;
    /// The seat's vote among `candidates`; none abstains.
    fn vote(&self, sim: &mut Simulation, owner: usize, candidates: &[usize]) -> Option<usize>;
}

/// The brain for each kind of computer seat: `ControlMode::Ai` seats get
/// `classic`, `ControlMode::Agent` seats get `agent`.
pub(in crate::sim) struct BrainTable {
    pub classic: &'static dyn Brain,
    pub agent: &'static dyn Brain,
}

/// A brain that does nothing and answers with neutral defaults (Freeciv
/// `ai/stub`): it plans nothing, builds Coinage, researches the cheapest
/// advance, consents to nothing, keeps captured cities, holds no election and
/// abstains. It runs an agent seat bound to no registered agent (only
/// fixtures that set the control directly), and gives `AgentBrain` its
/// defaults. It never draws from the game's random stream.
pub(in crate::sim) struct StubBrain;

/// The cheapest of `choices` for `owner`, the first in catalog order on a tie.
fn cheapest(sim: &Simulation, owner: usize, choices: impl Iterator<Item = Tech>) -> Option<Tech> {
    choices.min_by_key(|&tech| sim.target_cost(owner, tech))
}

impl Brain for StubBrain {
    fn plan_turn(&self, _sim: &mut Simulation, _owner: usize) -> bool {
        false
    }

    fn last_activities(&self, _sim: &mut Simulation, _owner: usize) {}

    fn choose_production(&self, _sim: &mut Simulation, _owner: usize, _city: CityId) -> Production {
        Production::Building(Building::COINAGE)
    }

    fn choose_government(&self, _sim: &mut Simulation, _owner: usize) {}

    fn choose_research(&self, sim: &mut Simulation, owner: usize) -> Tech {
        let available = Tech::all()
            .filter(|&tech| tech.is_researchable_advance() && sim.tech_available(owner, tech));
        cheapest(sim, owner, available).unwrap_or(Tech::FUTURE)
    }

    fn choose_free_advance(&self, sim: &mut Simulation, owner: usize) {
        let choices = sim.free_advance_choices(owner);
        if let Some(tech) = cheapest(sim, owner, choices.into_iter()) {
            sim.choose_free_advance(owner, tech);
        }
    }

    fn consents(
        &self,
        _sim: &mut Simulation,
        _owner: usize,
        _from: usize,
        _offer: &TreatyOffer,
    ) -> bool {
        false
    }

    fn capture_response(
        &self,
        _sim: &mut Simulation,
        _owner: usize,
        _city: CityId,
    ) -> CaptureResponse {
        CaptureResponse::Keep
    }

    fn hold_election(&self, _sim: &mut Simulation, _owner: usize) -> bool {
        false
    }

    fn vote(&self, _sim: &mut Simulation, _owner: usize, _candidates: &[usize]) -> Option<usize> {
        None
    }
}
