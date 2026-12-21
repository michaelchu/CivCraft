//! [`SeatTurn`]: an agent's turn, one command at a time.

use super::imagined::Budget;
use super::view::Planning;
use super::{AgentMemory, OwnCity, SeatView};
use crate::sim::{Command, Simulation, trace};
use std::rc::Rc;

/// The most commands an agent may send in one turn, accepted or refused.
/// Past it every command is refused and the turn traced, so a runaway agent
/// cannot hang a game.
pub const MAX_COMMANDS_PER_TURN: usize = 10_000;

/// The most self-reports ([`SeatTurn::trace`]) an agent may make in one turn.
/// Past it they are dropped and the turn traced once, so a chatty agent
/// cannot crowd the game's own events out of a report.
pub const MAX_TRACES_PER_TURN: usize = 256;

/// The longest `kind` and `detail` a self-report keeps, in bytes; the rest is
/// cut at a character boundary.
pub const MAX_TRACE_KIND_BYTES: usize = 64;
pub const MAX_TRACE_DETAIL_BYTES: usize = 512;

/// An agent seat's turn in progress. It acts for that seat alone and never
/// exposes the game itself.
pub struct SeatTurn<'a> {
    sim: &'a mut Simulation,
    seat: usize,
    memory: AgentMemory,
    commands: usize,
    traces: usize,
    /// What the seat may still imagine this turn, shared with its imagined
    /// games and their copies.
    budget: Rc<Budget>,
    profiler: trace::ProfileHandle,
    /// Each build menu checks every production option. Reuse it only while
    /// the game is immutable. This cache never travels into an imagined game.
    cities: std::cell::OnceCell<Vec<OwnCity>>,
    started_memos: bool,
}

#[derive(serde::Serialize)]
struct CommandLimitReached {
    seat: usize,
}

impl trace::Payload for CommandLimitReached {
    const KIND: &'static str = "agent.command_limit";
}

pub(super) fn prompt_trace(sim: &mut Simulation, seat: usize, detail: String) {
    sim.trace.emit(
        sim.turn,
        || vec![trace::Entity::Civilization(seat)],
        || AgentTrace {
            seat,
            kind: "production_prompt".into(),
            detail,
        },
    );
}

/// An agent's report on its own play (`SeatTurn::trace`).
#[derive(serde::Serialize)]
pub(super) struct AgentTrace {
    seat: usize,
    kind: String,
    detail: String,
}

impl trace::Payload for AgentTrace {
    const KIND: &'static str = "agent.trace";
}

#[derive(serde::Serialize)]
struct TraceLimitReached {
    seat: usize,
}

impl trace::Payload for TraceLimitReached {
    const KIND: &'static str = "agent.trace_limit";
}

/// `text` cut to at most `max` bytes at a character boundary.
fn clipped(text: &str, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

impl<'a> SeatTurn<'a> {
    /// Opens `seat`'s turn with `memory`; the seat's sight is brought up to
    /// date first.
    pub(super) fn open(sim: &'a mut Simulation, seat: usize, memory: AgentMemory) -> Self {
        sim.flush_deferred_visibility();
        let budget = sim.open_imagining(seat);
        let profiler = sim.trace.profiler();
        let started_memos = sim.ai.advisor_cache.begin_memos();
        Self {
            sim,
            seat,
            memory,
            commands: 0,
            traces: 0,
            budget,
            profiler,
            cities: std::cell::OnceCell::new(),
            started_memos,
        }
    }

    /// Ends the turn, handing back the memory. What is left of the imagined
    /// turns goes back to the game for the seat's answers this turn.
    pub(super) fn close(self) -> AgentMemory {
        if self.started_memos {
            self.sim.ai.advisor_cache.finish_memos();
        }
        self.sim.close_imagining(self.seat, &self.budget);
        self.memory
    }

    /// What the seat knows now, its sight current after every command.
    pub fn view(&self) -> SeatView<'_> {
        let planning = Planning {
            budget: &self.budget,
            profiler: &self.profiler,
        };
        SeatView::planning(self.sim, self.seat, planning).with_city_cache(&self.cities)
    }

    /// Applies `command` for the seat; true when it was accepted. Commands
    /// that end the turn (`EndTurn`: return instead), take terms by force
    /// (`DemandTreaty`) or belong to a person or the game's helpers
    /// (`Automate`, `SetCityGovernor`, `OrderGovernor`, `Retire`,
    /// `DismissOutbreak`) are refused, as is anything naming another seat's
    /// unit, city or spaceship, and every command past
    /// [`MAX_COMMANDS_PER_TURN`].
    pub fn apply(&mut self, command: Command) -> bool {
        self.commands += 1;
        if self.commands > MAX_COMMANDS_PER_TURN {
            if self.commands == MAX_COMMANDS_PER_TURN + 1 {
                let (turn, seat) = (self.sim.turn, self.seat);
                self.sim.trace.emit(
                    turn,
                    || vec![trace::Entity::Civilization(seat)],
                    || CommandLimitReached { seat },
                );
            }
            return false;
        }
        self.cities.take();
        if self.started_memos {
            self.sim.ai.advisor_cache.finish_memos();
        } else {
            self.sim.ai.advisor_cache.clear_memos();
        }
        let applied = self.sim.apply_for(self.seat, command);
        if self.started_memos {
            self.sim.ai.advisor_cache.begin_memos();
        } else {
            self.sim.ai.advisor_cache.clear_memos();
        }
        self.sim.flush_deferred_visibility();
        applied
    }

    /// Reports something about the agent's own play, such as a fault it
    /// caught itself making, as an `agent.trace` event for the seat in the
    /// headless report. `kind` names it (the Sonata harness fails a game on
    /// any kind starting `fault_`, e.g. `fault_campaign_expired` or
    /// `fault_unassigned_unit`); `detail` is free text. Both are clipped
    /// ([`MAX_TRACE_KIND_BYTES`], [`MAX_TRACE_DETAIL_BYTES`]) and at most
    /// [`MAX_TRACES_PER_TURN`] are kept per turn.
    ///
    /// It returns nothing and changes nothing in the game, so the agent learns
    /// nothing from it, and when no report listens it costs one check.
    pub fn trace(&mut self, kind: &str, detail: &str) {
        self.traces += 1;
        let (turn, seat) = (self.sim.turn, self.seat);
        if self.traces > MAX_TRACES_PER_TURN {
            if self.traces == MAX_TRACES_PER_TURN + 1 {
                self.sim.trace.emit(
                    turn,
                    || vec![trace::Entity::Civilization(seat)],
                    || TraceLimitReached { seat },
                );
            }
            return;
        }
        self.sim.trace.emit(
            turn,
            || vec![trace::Entity::Civilization(seat)],
            || AgentTrace {
                seat,
                kind: clipped(kind, MAX_TRACE_KIND_BYTES),
                detail: clipped(detail, MAX_TRACE_DETAIL_BYTES),
            },
        );
    }

    /// The seat's saved notes.
    pub fn memory(&mut self) -> &mut AgentMemory {
        &mut self.memory
    }
}
