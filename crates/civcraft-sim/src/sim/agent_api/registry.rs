//! Which agents a binary offers, and how a game is bound to them.
//!
//! A seat stores only its agent's [`AgentId`]; the binary that runs the game
//! supplies the implementations. A game is checked against the registry when
//! it is attached or loaded, so a save that names an agent the binary does
//! not offer fails with an error naming the id, and a game never holds an
//! agent seat it cannot run.

use super::SeatAgent;
use crate::sim::{AgentId, ControlMode, Simulation, Tech};
use std::{fmt, io, path::Path};

/// One registered agent.
pub struct AgentEntry {
    /// Its stable number, saved with every seat it plays; never reused.
    pub id: AgentId,
    /// The name a run picks it by.
    pub name: &'static str,
    pub agent: &'static dyn SeatAgent,
}

/// The agents a binary offers. `Simulation` is cloned often, so it holds the
/// registry by reference.
#[derive(Clone, Copy)]
pub struct AgentRegistry(&'static [AgentEntry]);

impl AgentRegistry {
    /// No agents: a game with an agent seat is refused (the desktop client).
    pub const EMPTY: Self = Self(&[]);

    /// A registry of `entries`. Panics (at compile time in a `const`) when
    /// two entries share an id or a name.
    pub const fn new(entries: &'static [AgentEntry]) -> Self {
        let mut i = 0;
        while i < entries.len() {
            let mut j = i + 1;
            while j < entries.len() {
                assert!(entries[i].id.0 != entries[j].id.0, "two agents share an id");
                assert!(
                    !same_name(entries[i].name, entries[j].name),
                    "two agents share a name"
                );
                j += 1;
            }
            i += 1;
        }
        Self(entries)
    }

    pub fn entries(&self) -> &'static [AgentEntry] {
        self.0
    }

    /// The agent registered under `id`.
    pub fn get(&self, id: AgentId) -> Option<&'static AgentEntry> {
        self.0.iter().find(|entry| entry.id == id)
    }

    /// The agent registered under `name`.
    pub fn by_name(&self, name: &str) -> Option<&'static AgentEntry> {
        self.0.iter().find(|entry| entry.name == name)
    }
}

impl Default for AgentRegistry {
    fn default() -> Self {
        Self::EMPTY
    }
}

const fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// A seat names an agent the registry does not offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingAgent {
    pub seat: usize,
    pub id: AgentId,
}

impl fmt::Display for MissingAgent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "seat {} is played by agent id {}, which is not registered",
            self.seat, self.id.0
        )
    }
}

impl std::error::Error for MissingAgent {}

impl Simulation {
    /// Binds the game to `registry`. Fails, changing nothing, when a seat is
    /// played by an agent the registry does not offer.
    pub fn attach_agents(&mut self, registry: AgentRegistry) -> Result<(), MissingAgent> {
        for seat in 0..self.players.len() {
            if let Some(id) = self.agent_id(seat)
                && registry.get(id).is_none()
            {
                return Err(MissingAgent { seat, id });
            }
        }
        self.agents = registry;
        Ok(())
    }

    /// Restores a saved campaign with no agents registered: a save with an
    /// agent seat is refused, as `load_campaign_with_agents` refuses it.
    pub fn load_campaign(path: &Path) -> io::Result<Self> {
        Self::load_campaign_with_agents(path, AgentRegistry::EMPTY)
    }

    /// Restores a saved campaign and binds it to `registry`. A save whose
    /// seat names an agent `registry` does not offer is refused, with an
    /// error naming the id.
    pub fn load_campaign_with_agents(path: &Path, registry: AgentRegistry) -> io::Result<Self> {
        let mut game = Self::decode_campaign_file(path)?;
        game.attach_agents(registry)
            .map_err(|missing| io::Error::new(io::ErrorKind::InvalidData, missing.to_string()))?;
        Ok(game)
    }

    /// Hands `seat`, a campaign civilization, to the agent registered as
    /// `id`. False, changing nothing, for another seat or an unregistered id.
    /// The seat keeps its state, but nothing the classic AI or a person left
    /// running for it: its research goal is cleared and its units leave
    /// automation, both of which the agent manages itself. Its saved agent
    /// memory is cleared too, unless the same agent already plays it.
    pub fn set_agent_seat(&mut self, seat: usize, id: AgentId) -> bool {
        if seat >= self.civilization_count || self.agents.get(id).is_none() {
            return false;
        }
        let changed = self.agent_id(seat) != Some(id);
        let player = &mut self.players[seat];
        if changed {
            player.agent_memory.clear();
        }
        player.control = ControlMode::Agent(id);
        player.research_goal = Tech::UNSET;
        for unit in self.units.iter_mut().filter(|unit| unit.owner == seat) {
            self.explorer_paths.remove(&unit.id);
            self.ai.memory.explorers.remove(&unit.id);
            unit.automated = false;
        }
        true
    }

    /// The registered name of the agent that plays `seat`; `None` for any
    /// other seat.
    pub fn seat_agent_name(&self, seat: usize) -> Option<&'static str> {
        let id = self.agent_id(seat)?;
        self.agents.get(id).map(|entry| entry.name)
    }

    /// Apply an optional profile to an agent seat and return its effective
    /// settings. Keep the previous memory intact on any failure.
    pub fn configure_agent_profile(
        &mut self,
        seat: usize,
        source: Option<&str>,
    ) -> Result<Option<serde_json::Value>, String> {
        let agent = self
            .seat_agent(seat)
            .ok_or_else(|| format!("seat {seat} has no registered agent"))?;
        let mut memory = self.players[seat].agent_memory.clone();
        let settings = agent.configure_profile(&mut memory, source)?;
        if memory.len() > super::MAX_MEMORY_BYTES {
            return Err("profile exceeds the agent memory limit".into());
        }
        self.players[seat].agent_memory = memory;
        Ok(settings)
    }

    /// The agent that plays `owner`, when it is an agent seat bound to a
    /// registered agent.
    pub(in crate::sim) fn seat_agent(&self, owner: usize) -> Option<&'static dyn SeatAgent> {
        let id = self.agent_id(owner)?;
        self.agents.get(id).map(|entry| entry.agent)
    }
}
