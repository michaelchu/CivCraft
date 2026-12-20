//! AI decisions scheduled by the interturn and standing orders.

use crate::sim::UnitId;
use crate::sim::{BARBARIANS, Simulation};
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

/// The classic seat reviews government after its workers move.
pub(in crate::sim) fn review_government(sim: &mut Simulation, owner: usize) {
    if sim.is_campaign_civilization(owner) && sim.player_alive(owner) {
        sim.review_ai_government(owner);
    }
}

/// Conquests sets rates once, before this nation's commerce (0x446ac0).
/// Agents and people control their own budgets.
pub(in crate::sim) fn prepare_commerce(sim: &mut Simulation, owner: usize) {
    if owner == BARBARIANS || !sim.is_classic(owner) {
        return;
    }
    sim.begin_ai_advisor_cache();
    sim.manage_ai_taxes(owner);
    sim.arrange_ai_emergency_workers(owner);
    sim.end_ai_advisor_cache();
}

/// Forgets AI records of units that no longer exist or changed owner.
pub(in crate::sim) fn prune_player_units(sim: &mut Simulation) {
    sim.prune_ai_player_units();
}

/// Run one nation's orders after its units refresh.
pub(in crate::sim) fn plan_player(sim: &mut Simulation, owner: usize) -> bool {
    sim.run_ai_player_planning(owner)
}
