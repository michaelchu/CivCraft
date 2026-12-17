//! Tactical and strategic decisions for computer-controlled units and players.
//!
//! The AI evaluates the same map topology and rule outcomes as the human
//! player, but uses per-player observations and remembered routes where the
//! rules limit knowledge. Specialized child modules handle city defense,
//! invasion planning, barbarian ships, hunting, and unit automation.
//! Economy and advisor decisions live in sibling modules and feed production
//! and research priorities back into the AI turn.
//!
//! Preserve stable candidate ordering and random draw behavior when adjusting
//! scores: ties can determine unit targets, production, and reference parity.

use crate::sim::UnitId;
use crate::sim::normal_paths::GotoTask;
use crate::sim::{BARBARIANS, City, Simulation, Unit, UnitKind, UnitOrder, military_observation};

mod barbarian_ships;
mod city_defense;
mod great_leader;
mod ground_invasion;
pub(in crate::sim) use ground_invasion::SharedInvasionSupport;
mod hunter;
mod planning;
mod unit_dispatch;
pub(in crate::sim) use planning::{MovementConnectivity, PlanningCaches};

/// Everything the AI carries between turns.
#[derive(Clone, Default)]
pub(in crate::sim) struct AiState {
    /// Per-civilization AI plans, targets and diplomatic memory.
    pub(in crate::sim) memory: super::ai_memory::AiMemory,
    /// Reconstructible caches for the planning passes.
    pub(in crate::sim) planning: PlanningCaches,
    /// Per-pass memoization while advisors run.
    pub(in crate::sim) advisor_cache: super::advisors::AdvisorCaches,
    /// Which unit each naval hunter is chasing.
    pub(in crate::sim) hunter_targets: std::collections::HashMap<UnitId, UnitId>,
    /// Where each hunted ship stood last turn.
    pub(in crate::sim) previous_naval_positions: std::collections::HashMap<UnitId, (i32, i32)>,
}
mod unit_automation;

impl Simulation {
    #[cfg(test)]
    pub(in crate::sim) fn run_ai_player(&mut self, owner: usize) {
        if !self.run_ai_player_planning(owner) {
            return;
        }
        self.run_ai_worker_phase(owner);
        self.prune_ai_player_units();
    }

    /// Run the AI's non-worker first-activity unit planning. Campaign turn
    /// orchestration calls this in begin phase after activity and movement
    /// refresh and visibility; end phase runs worker automation before AI
    /// last activities. Tests can use `run_ai_player` as an isolated wrapper.
    pub(in crate::sim) fn run_ai_player_planning(&mut self, owner: usize) -> bool {
        // The first-activity, reinforcement and guard-danger passes of one
        // planning phase route the same enemy units over the same map.
        let shared = self.share_ai_threat_routes();
        let planned = self.run_ai_player_planning_inner(owner);
        if shared {
            self.stop_sharing_ai_threat_routes();
        }
        planned
    }

    /// Military units whose persisted goto order leads back to an owned city:
    /// they keep DEFEND_HOME after rampage spent the prior turn's movement.
    // `goto_orders` is CivCraft's persisted movement order. Reuse an
    // owned-city destination to retain DEFEND_HOME when rampage spent the
    // defender's remaining movement on the prior turn.
    fn returning_ai_defenders(&self, owner: usize) -> Vec<(UnitId, (i32, i32))> {
        self.units
            .iter()
            .filter_map(|unit| {
                if unit.owner != owner
                    || self.is_land_attacker(unit)
                    || !unit.kind.is_military()
                    || unit.kind.is_naval()
                    || unit.kind.is_aircraft()
                    || unit.transport.is_some()
                    || self.ai.memory.guard_targets.contains_key(&unit.id)
                    || self.ai.memory.ground_targets.contains_key(&unit.id)
                    || self.ai.memory.settlement_targets.contains_key(&unit.id)
                    || self.ai.hunter_targets.contains_key(&unit.id)
                {
                    return None;
                }
                let home = self.goto_orders.get(unit.id)?;
                if (unit.x, unit.y) == home
                    || !self
                        .cities
                        .iter()
                        .any(|city| city.owner == owner && (city.x, city.y) == home)
                {
                    return None;
                }
                Some((unit.id, home))
            })
            .collect()
    }

    /// Living civilizations `owner` is currently at war with.
    fn ai_war_enemies(&self, owner: usize) -> Vec<usize> {
        (0..self.players.len())
            .filter(|&other| {
                other != owner
                    && other != BARBARIANS
                    && self.player_alive(other)
                    && self.diplomatic_at_war(owner, other)
            })
            .collect()
    }

    fn run_ai_player_planning_inner(&mut self, owner: usize) -> bool {
        if owner != BARBARIANS
            && (!self.is_campaign_civilization(owner) || !self.player_alive(owner))
        {
            return false;
        }
        if owner != BARBARIANS {
            self.run_ai_espionage(owner);
        }
        self.begin_ai_planning();
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("ai.registries");
        self.refresh_ai_guards();
        self.refresh_land_targets(owner);
        let mut pass = self.assign_ai_unit_roles(owner);
        let log = self.run_ai_unit_pass(owner, &mut pass);
        self.trace_ai_turn_summary(owner, log);
        self.end_ai_planning();
        true
    }

    /// Decide which units defend, counterattack, reinforce or drop
    /// before the remaining units are dispatched one by one.
    fn assign_ai_unit_roles(&mut self, owner: usize) -> unit_dispatch::UnitPass {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("ai.city_defenders");
        let held = self.held_garrisons(owner);
        let mut city_defenders = self.assign_ai_city_defenders(owner);
        city_defenders.extend(&held);
        // Keep the home city for this pass. A Freeciv DEFEND_HOME unit may
        // rampage and leave its tile before dai_military_defend sends it back.
        let mut city_defender_homes: std::collections::HashMap<_, _> = city_defenders
            .iter()
            .filter_map(|&id| {
                let unit = self.unit_by_id(id)?;
                let city = self
                    .cities
                    .iter()
                    .find(|city| city.owner == owner && (city.x, city.y) == (unit.x, unit.y))?;
                Some((id, (city.x, city.y)))
            })
            .collect();
        let returning_defenders = self.returning_ai_defenders(owner);
        for (id, home) in returning_defenders {
            city_defenders.insert(id);
            city_defender_homes.entry(id).or_insert(home);
        }
        drop(_profile);
        let _profile = profiler.scope("ai.counterattack_and_reinforcement");
        let counterattacks = {
            let _profile = profiler.scope("ai.counterattack");
            self.counterattack_from_ai_cities(owner, &city_defenders)
        };
        let reinforcements = self.reinforce_ai_cities(owner, &city_defenders, &held);
        drop(_profile);
        let _profile = profiler.scope("ai.settlement");
        self.prune_settlement_reservations();
        let reserved = city_defenders
            .iter()
            .chain(&counterattacks)
            .chain(&reinforcements)
            .copied()
            .collect();
        drop(_profile);
        let _profile = profiler.scope("ai.ground_invasions");
        let ground_missions = self.refresh_ground_invasions(owner, &reserved);
        drop(_profile);
        unit_dispatch::UnitPass {
            held,
            city_defender_homes,
            counterattacks,
            reinforcements,
            ground_missions,
            claimed_targets: Default::default(),
            attackers: Default::default(),
            weakest_cities: None,
            fleet: Default::default(),
        }
    }

    pub(in crate::sim) fn prune_ai_player_units(&mut self) {
        let alive: std::collections::HashSet<_> = self.units.iter().map(|u| u.id).collect();
        self.ai
            .memory
            .ground_targets
            .retain(|id, _| alive.contains(id));
    }
}

#[cfg(test)]
mod hunter_tests;
