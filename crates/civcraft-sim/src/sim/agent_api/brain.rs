//! [`AgentBrain`]: the one [`Brain`] every agent seat runs. It opens the
//! seat's turn session for the registered [`SeatAgent`], turns off-turn
//! decisions into [`Prompt`]s, and reads each answer.
//!
//! An answer is read, never applied as a command: a hook with a return value
//! hands the value to the rule, and the two that apply inside the brain
//! (government, free advance) apply only that value, through
//! `change_government` and `choose_free_advance`. A command of the wrong
//! kind or an illegal value takes the neutral default and is traced.
//!
//! While the seat's own turn session is open no prompt is sent: the default
//! stands, or the decision waits in its view (`SeatView::pending`). What
//! still waits when `take_turn` returns takes the default.
//!
//! An agent seat bound to no registered agent (only fixtures that set the
//! control directly; a loaded or attached game is checked) runs the stub.

use super::view::Planning;
use super::{AgentMemory, MAX_MEMORY_BYTES, Prompt, SeatAgent, SeatTurn, SeatView};
use crate::rules::{Building, Tech};
use crate::sim::{
    Brain, CaptureResponse, CityId, Command, Production, Simulation, StubBrain, TreatyOffer, trace,
};

pub(in crate::sim) struct AgentBrain;

#[derive(serde::Serialize)]
struct InvalidAnswer {
    seat: usize,
    prompt: &'static str,
}

impl trace::Payload for InvalidAnswer {
    const KIND: &'static str = "agent.invalid_answer";
}

#[derive(serde::Serialize)]
struct MemoryRefused {
    seat: usize,
    bytes: usize,
}

impl trace::Payload for MemoryRefused {
    const KIND: &'static str = "agent.memory_refused";
}

/// The seat's saved memory, taken out of the game while the agent holds it
/// (a view borrows the game meanwhile), and a copy to restore should the
/// agent hand back too much.
fn take_memory(sim: &mut Simulation, owner: usize) -> (AgentMemory, AgentMemory) {
    let memory = std::mem::take(&mut sim.players[owner].agent_memory);
    let kept = memory.clone();
    (memory, kept)
}

/// Puts the seat's memory back: the agent's, unless it is over
/// [`MAX_MEMORY_BYTES`], when the refusal is traced and `kept` goes back.
fn store_memory(sim: &mut Simulation, owner: usize, memory: AgentMemory, kept: AgentMemory) {
    let stored = if memory.len() <= MAX_MEMORY_BYTES {
        memory
    } else {
        let (turn, bytes) = (sim.turn, memory.len());
        sim.trace.emit(
            turn,
            || vec![trace::Entity::Civilization(owner)],
            || MemoryRefused { seat: owner, bytes },
        );
        kept
    };
    sim.players[owner].agent_memory = stored;
}

/// Whether the seat's agent may be asked now: alive, the game going on, and
/// not in the middle of its own turn.
fn may_ask(sim: &Simulation, owner: usize) -> bool {
    sim.game_over.is_none() && sim.player_alive(owner) && !sim.is_agent_turn_open(owner)
}

/// The agent's answer to `prompt`, or `None` when it may not be asked now.
fn ask(
    sim: &mut Simulation,
    agent: &'static dyn SeatAgent,
    owner: usize,
    prompt: &Prompt,
) -> Option<Command> {
    if !may_ask(sim, owner) {
        return None;
    }
    sim.flush_deferred_visibility();
    let (mut memory, kept) = take_memory(sim, owner);
    let budget = sim.open_imagining(owner);
    let profiler = sim.trace.profiler();
    let planning = Planning {
        budget: &budget,
        profiler: &profiler,
    };
    let cities = std::cell::OnceCell::new();
    let report = std::cell::OnceCell::new();
    let answer = agent.answer(
        &SeatView::planning(sim, owner, planning)
            .with_city_cache(&cities)
            .with_report(&report),
        &mut memory,
        prompt,
    );
    if let (Prompt::ChooseProduction { .. }, Some(detail)) = (prompt, report.into_inner()) {
        super::session::prompt_trace(sim, owner, detail);
    }
    sim.close_imagining(owner, &budget);
    store_memory(sim, owner, memory, kept);
    Some(answer)
}

/// Traces an answer that was not of the prompt's kind or not legal.
fn trace_invalid(sim: &mut Simulation, owner: usize, prompt: &Prompt) {
    let turn = sim.turn;
    let kind = prompt.kind();
    sim.trace.emit(
        turn,
        || vec![trace::Entity::Civilization(owner)],
        || InvalidAnswer {
            seat: owner,
            prompt: kind,
        },
    );
}

/// Asks the agent and reads its answer with `read`. `None` from `read` is an
/// invalid answer: traced, and the caller takes the default. The outer
/// `None` means nobody was asked.
fn ask_and_read<T>(
    sim: &mut Simulation,
    agent: &'static dyn SeatAgent,
    owner: usize,
    prompt: Prompt,
    read: impl FnOnce(&Simulation, Command) -> Option<T>,
) -> Option<T> {
    let answer = ask(sim, agent, owner, &prompt)?;
    let value = read(sim, answer);
    if value.is_none() {
        trace_invalid(sim, owner, &prompt);
    }
    value
}

/// The first government the seat may adopt, if any.
fn first_available_government(sim: &mut Simulation, owner: usize) {
    if let Some(&target) = SeatView::new(sim, owner).available_governments().first() {
        sim.change_government(owner, target);
    }
}

/// Settles what the agent left waiting when its turn ended: captured cities
/// are kept, and a free advance takes the cheapest choice (or is dropped when
/// none is left). An imagined seat settles the same way when it advances.
pub(super) fn settle_left_pending(sim: &mut Simulation, owner: usize) {
    while let Some(capture) = sim.capture_decision_for(owner) {
        sim.settle_capture(owner, capture.city_id, CaptureResponse::Keep);
    }
    if sim.players[owner].pending_free_advance.is_some() {
        if sim.free_advance_choices(owner).is_empty() {
            sim.players[owner].pending_free_advance = None;
        } else {
            StubBrain.choose_free_advance(sim, owner);
        }
    }
}

/// Drops the `shown` news the seat's turn opened with: it has been shown for
/// a whole turn. What arrived during the turn stays, so each item is read
/// exactly once, at the start of one turn, saved games included. Only a feed
/// that reached `MAX_DIPLOMATIC_NEWS` during the turn (its oldest items
/// dropped to make room) can lose a new item here, as the cap already does.
fn forget_shown_news(sim: &mut Simulation, owner: usize, shown: usize) {
    let feed = &mut sim.players[owner].diplomatic_news;
    feed.drain(..shown.min(feed.len()));
}

impl Brain for AgentBrain {
    fn plan_turn(&self, sim: &mut Simulation, owner: usize) -> bool {
        let Some(agent) = sim.seat_agent(owner) else {
            return StubBrain.plan_turn(sim, owner);
        };
        if sim.game_over.is_some() || !sim.player_alive(owner) {
            return false;
        }
        let (memory, kept) = take_memory(sim, owner);
        // The news shown when the turn opens; what its own turn adds (a deal
        // it proposed, made or refused) is kept for its next turn.
        let shown = sim.players[owner].diplomatic_news.len();
        let enclosing = sim.agent_turn.replace(owner);
        let was_planning = sim.list_order.planning_active();
        if !was_planning {
            sim.begin_list_order_planning();
        }
        let mut turn = SeatTurn::open(sim, owner, memory);
        agent.take_turn(&mut turn);
        let memory = turn.close();
        if !was_planning {
            sim.end_list_order_planning();
        }
        sim.agent_turn = enclosing;
        store_memory(sim, owner, memory, kept);
        forget_shown_news(sim, owner, shown);
        settle_left_pending(sim, owner);
        // The classic AI's post-planning pruning has nothing to do here.
        false
    }

    fn after_workers(&self, _sim: &mut Simulation, _owner: usize) {}

    fn choose_production(&self, sim: &mut Simulation, owner: usize, city: CityId) -> Production {
        let Some(agent) = sim.seat_agent(owner) else {
            return StubBrain.choose_production(sim, owner, city);
        };
        let prompt = Prompt::ChooseProduction { city };
        ask_and_read(sim, agent, owner, prompt, |sim, answer| match answer {
            Command::Produce(id, production) if id == city => sim
                .city_by_id(city)
                .filter(|city| {
                    city.owner == owner
                        && sim.can_produce(city, production)
                        && sim.can_change_production(city, production)
                })
                .map(|_| production),
            _ => None,
        })
        .unwrap_or(Production::Building(Building::COINAGE))
    }

    fn choose_government(&self, sim: &mut Simulation, owner: usize) {
        let Some(agent) = sim.seat_agent(owner) else {
            return StubBrain.choose_government(sim, owner);
        };
        let chosen = ask_and_read(
            sim,
            agent,
            owner,
            Prompt::ChooseGovernment,
            |sim, answer| match answer {
                Command::Government(target) if sim.can_change_government(owner, target) => {
                    Some(target)
                }
                _ => None,
            },
        );
        match chosen {
            Some(target) => {
                sim.change_government(owner, target);
            }
            None => first_available_government(sim, owner),
        }
    }

    fn choose_research(&self, sim: &mut Simulation, owner: usize) -> Tech {
        let Some(agent) = sim.seat_agent(owner) else {
            return StubBrain.choose_research(sim, owner);
        };
        ask_and_read(
            sim,
            agent,
            owner,
            Prompt::ChooseResearch,
            |sim, answer| match answer {
                Command::Research(tech) if sim.tech_available(owner, tech) => Some(tech),
                _ => None,
            },
        )
        .unwrap_or_else(|| StubBrain.choose_research(sim, owner))
    }

    fn choose_free_advance(&self, sim: &mut Simulation, owner: usize) {
        let Some(agent) = sim.seat_agent(owner) else {
            return StubBrain.choose_free_advance(sim, owner);
        };
        // During its own turn the choice waits in its view.
        if sim.is_agent_turn_open(owner) || sim.free_advance_choices(owner).is_empty() {
            return;
        }
        let chosen = ask_and_read(
            sim,
            agent,
            owner,
            Prompt::FreeAdvance,
            |sim, answer| match answer {
                Command::ChooseFreeAdvance(tech)
                    if sim.free_advance_choices(owner).contains(&tech) =>
                {
                    Some(tech)
                }
                _ => None,
            },
        );
        match chosen {
            Some(tech) => {
                sim.choose_free_advance(owner, tech);
            }
            None => StubBrain.choose_free_advance(sim, owner),
        }
    }

    fn consents(
        &self,
        sim: &mut Simulation,
        owner: usize,
        from: usize,
        offer: &TreatyOffer,
    ) -> bool {
        let Some(agent) = sim.seat_agent(owner) else {
            return StubBrain.consents(sim, owner, from, offer);
        };
        let prompt = Prompt::DealOffered {
            from,
            offer: offer.clone(),
        };
        ask_and_read(sim, agent, owner, prompt, |_, answer| match answer {
            Command::AcceptOffer(other, ref accepted) if other == from && accepted == offer => {
                Some(true)
            }
            Command::DeclineOffer(other) if other == from => Some(false),
            _ => None,
        })
        .unwrap_or(false)
    }

    fn capture_response(
        &self,
        sim: &mut Simulation,
        owner: usize,
        city: CityId,
    ) -> CaptureResponse {
        let Some(agent) = sim.seat_agent(owner) else {
            return StubBrain.capture_response(sim, owner, city);
        };
        let prompt = Prompt::CaptureCity { city };
        ask_and_read(sim, agent, owner, prompt, |_, answer| match answer {
            Command::AnswerCapture(raze) => Some(CaptureResponse::from_raze_flag(raze)),
            _ => None,
        })
        .unwrap_or(CaptureResponse::Keep)
    }

    fn hold_election(&self, sim: &mut Simulation, owner: usize) -> bool {
        let Some(agent) = sim.seat_agent(owner) else {
            return StubBrain.hold_election(sim, owner);
        };
        ask_and_read(
            sim,
            agent,
            owner,
            Prompt::HoldElection,
            |_, answer| match answer {
                Command::HoldElection(hold) => Some(hold),
                _ => None,
            },
        )
        .unwrap_or(false)
    }

    fn vote(&self, sim: &mut Simulation, owner: usize, candidates: &[usize]) -> Option<usize> {
        let Some(agent) = sim.seat_agent(owner) else {
            return StubBrain.vote(sim, owner, candidates);
        };
        let prompt = Prompt::Vote {
            candidates: candidates.to_vec(),
        };
        ask_and_read(sim, agent, owner, prompt, |sim, answer| match answer {
            Command::Vote(choice) => sim.checked_vote(candidates, choice),
            _ => None,
        })
        .and_then(|vote| vote.candidate())
    }
}

/// The brain of every seat inside an imagined game (`imagined.rs`), for both
/// entries of its brain table: no agent and no classic AI, only the neutral
/// defaults an agent seat takes when it leaves a decision unanswered. The
/// imagined seat's own decisions wait in its view while its turn is open,
/// as in a real turn; whatever still waits when it advances takes the
/// default (`settle_left_pending`). Inert rivals ask it only for a city's
/// next build (Coinage).
pub(in crate::sim) struct ImaginedBrain;

impl Brain for ImaginedBrain {
    fn plan_turn(&self, _sim: &mut Simulation, _owner: usize) -> bool {
        false
    }

    fn after_workers(&self, _sim: &mut Simulation, _owner: usize) {}

    fn choose_production(&self, _sim: &mut Simulation, _owner: usize, _city: CityId) -> Production {
        Production::Building(Building::COINAGE)
    }

    fn choose_government(&self, sim: &mut Simulation, owner: usize) {
        first_available_government(sim, owner);
    }

    fn choose_research(&self, sim: &mut Simulation, owner: usize) -> Tech {
        StubBrain.choose_research(sim, owner)
    }

    fn choose_free_advance(&self, sim: &mut Simulation, owner: usize) {
        if sim.is_agent_turn_open(owner) || sim.free_advance_choices(owner).is_empty() {
            return;
        }
        StubBrain.choose_free_advance(sim, owner);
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
