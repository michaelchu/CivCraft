//! The narrow seam between turn processing and the computer players.
//!
//! `turn.rs`, `commands.rs` and city production reach the AI only through the
//! functions below, so the turn-to-AI calls are one list instead of scattered
//! `self.run_ai_*` and `self.ai.*` accesses (the step 5 boundary in
//! `docs/SIM_SPLIT_PLAN.md`). Each function does exactly what the call it
//! replaced did; the call order stays in `turn.rs`, where it is gameplay behavior.

use super::advisors::AiBuildChoice;
use crate::sim::UnitId;
use crate::sim::{BARBARIANS, City, Simulation};
use std::collections::HashSet;

/// Shares danger route maps across this turn's advisor passes and previews.
pub(in crate::sim) fn share_threat_routes(sim: &Simulation) -> bool {
    sim.share_ai_threat_routes()
}

/// Runs one automated human unit (auto-explore, auto-work) through the AI unit code.
pub(in crate::sim) fn run_automated_unit(sim: &mut Simulation, unit_id: UnitId) {
    sim.run_automated_unit(unit_id);
}

/// Runs a nation's worker phase; the units it kept busy are returned.
pub(in crate::sim) fn run_worker_phase(sim: &mut Simulation, owner: usize) -> HashSet<UnitId> {
    sim.run_ai_worker_phase(owner)
}

/// Freeciv's `dai_do_last_activities`: government, taxes, city management,
/// spending and research for one AI nation.
pub(in crate::sim) fn run_last_activities(sim: &mut Simulation, owner: usize) {
    sim.run_ai_last_activities(owner);
}

/// Drops the free bulbs the advisors recorded this turn.
pub(in crate::sim) fn forget_free_bulbs(sim: &mut Simulation) {
    sim.ai.memory.free_bulbs.clear();
}

/// Forgets AI records of units that no longer exist or changed owner.
pub(in crate::sim) fn prune_player_units(sim: &mut Simulation) {
    sim.prune_ai_player_units();
}

/// Freeciv's `ai_start_phase()` for one nation (barbarians included); true
/// when the planning pass ran.
pub(in crate::sim) fn plan_player(sim: &mut Simulation, owner: usize) -> bool {
    sim.run_ai_player_planning(owner)
}

/// Records where every unit stands, for the next turn's hunter interception,
/// and drops hunter targets that vanished. Runs once at the end of a turn's
/// begin phase.
pub(in crate::sim) fn record_unit_positions(sim: &mut Simulation) {
    // Historical field name is retained for save compatibility; hunter
    // interception needs previous positions of land and sea units alike.
    sim.ai.previous_naval_positions = sim
        .units
        .iter()
        .map(|unit| (unit.id, (unit.x, unit.y)))
        .collect();
    sim.ai.hunter_targets.retain(|hunter, target| {
        sim.ai.previous_naval_positions.contains_key(hunter)
            && sim.ai.previous_naval_positions.contains_key(target)
    });
}

/// Production advice for a city during city processing, evaluated in place and
/// restored afterwards (see `ai_build_choice_mut`).
pub(in crate::sim) fn build_advice(sim: &mut Simulation, city: &City) -> Option<AiBuildChoice> {
    sim.ai_build_choice_mut(city)
}

impl Simulation {
    pub(in crate::sim) fn run_ai_last_activities(&mut self, owner: usize) {
        if owner != BARBARIANS
            && (!self.is_campaign_civilization(owner) || !self.player_alive(owner))
        {
            return;
        }
        // Worker movement can change threat routes between owners. Cache only
        // within this owner's read-heavy advisor pass, then discard it.
        self.begin_ai_advisor_cache();
        let profiler = self.trace.profiler();
        // ai/default/aihand.c:dai_do_last_activities runs government and
        // taxes before city management and spending, then research.
        self.clear_ai_tech_wants(owner);
        let _profile = profiler.scope("ai.last.government");
        self.choose_ai_government(owner);
        self.draft_ai_defenders(owner);
        if let Some((tech, want)) = self.government_research_want(owner) {
            self.add_ai_tech_want(owner, tech, want as f32);
        }
        self.choose_ai_rates(owner);
        drop(_profile);
        let _profile = profiler.scope("ai.last.emergency_workers");
        self.arrange_ai_emergency_workers(owner);
        drop(_profile);
        let _profile = profiler.scope("ai.last.city_sales");
        self.manage_ai_city_sales(owner);
        drop(_profile);
        let _profile = profiler.scope("ai.last.domestic_tech_wants");
        let cities = &self.cities;
        self.ai
            .memory
            .city_advice
            .retain_cities(|id| cities.iter().any(|city| city.id == id));
        self.record_ai_domestic_tech_wants(owner);
        drop(_profile);
        let _profile = profiler.scope("ai.last.city_defenses");
        let mut build_choices = self.prepare_ai_city_defenses(owner);
        self.fund_ai_upkeep_with_coinage(owner, &mut build_choices);
        drop(_profile);
        let _profile = profiler.scope("ai.last.defense_spending");
        self.spend_ai_defense_gold_with_choices(owner, &build_choices);
        drop(_profile);
        let _profile = profiler.scope("ai.last.tech_effect_wants");
        self.record_ai_tech_effect_wants(owner);
        drop(_profile);
        let _profile = profiler.scope("ai.last.research_and_spaceship");
        self.manage_ai_research(owner);
        drop(_profile);
        self.end_ai_advisor_cache();
    }
}
