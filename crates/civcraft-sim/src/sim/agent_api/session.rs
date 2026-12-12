//! [`SeatTurn`]: an agent's turn, one command at a time.

use super::imagined::Budget;
use super::view::Planning;
use super::{AgentMemory, SeatView};
use crate::sim::{Command, Simulation, trace};
use std::rc::Rc;

/// The most commands an agent may send in one turn, accepted or refused.
/// Past it every command is refused and the turn traced, so a runaway agent
/// cannot hang a game.
pub const MAX_COMMANDS_PER_TURN: usize = 10_000;

/// An agent seat's turn in progress. It acts for that seat alone and never
/// exposes the game itself.
pub struct SeatTurn<'a> {
    sim: &'a mut Simulation,
    seat: usize,
    memory: AgentMemory,
    commands: usize,
    /// What the seat may still imagine this turn, shared with its imagined
    /// games and their copies.
    budget: Rc<Budget>,
    profiler: trace::ProfileHandle,
}

#[derive(serde::Serialize)]
struct CommandLimitReached {
    seat: usize,
}

impl trace::Payload for CommandLimitReached {
    const KIND: &'static str = "agent.command_limit";
}

impl<'a> SeatTurn<'a> {
    /// Opens `seat`'s turn with `memory`; the seat's sight is brought up to
    /// date first.
    pub(super) fn open(sim: &'a mut Simulation, seat: usize, memory: AgentMemory) -> Self {
        sim.flush_deferred_visibility();
        let budget = sim.open_imagining(seat);
        let profiler = sim.trace.profiler();
        Self {
            sim,
            seat,
            memory,
            commands: 0,
            budget,
            profiler,
        }
    }

    /// Ends the turn, handing back the memory. What is left of the imagined
    /// turns goes back to the game for the seat's answers this turn.
    pub(super) fn close(self) -> AgentMemory {
        self.sim.close_imagining(self.seat, &self.budget);
        self.memory
    }

    /// What the seat knows now, its sight current after every command.
    pub fn view(&self) -> SeatView<'_> {
        let planning = Planning {
            budget: &self.budget,
            profiler: &self.profiler,
        };
        SeatView::planning(self.sim, self.seat, planning)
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
        let applied = self.sim.apply_for(self.seat, command);
        self.sim.flush_deferred_visibility();
        applied
    }

    /// The seat's saved notes.
    pub fn memory(&mut self) -> &mut AgentMemory {
        &mut self.memory
    }
}
