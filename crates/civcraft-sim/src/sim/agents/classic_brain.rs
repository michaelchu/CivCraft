//! The classic computer player as a [`Brain`]: each method forwards to the
//! function rule code called before brains existed, and adds no logic.

use super::turn;
use crate::rules::Tech;
use crate::sim::Brain;
use crate::sim::{CaptureResponse, CityId, Production, Simulation, TreatyOffer};

pub(in crate::sim) struct ClassicBrain;

impl Brain for ClassicBrain {
    fn open_turn(&self, sim: &mut Simulation, owner: usize) {
        sim.disband_costly_unit(owner);
        sim.disband_outdated_units(owner);
        sim.upgrade_ai_units(owner);
    }

    fn plan_turn(&self, sim: &mut Simulation, owner: usize) -> bool {
        turn::plan_player(sim, owner)
    }

    fn last_activities(&self, sim: &mut Simulation, owner: usize) {
        turn::run_last_activities(sim, owner);
    }

    fn choose_production(&self, sim: &mut Simulation, owner: usize, city: CityId) -> Production {
        sim.choose_ai_production_mut(owner, city)
    }

    fn manage_city(&self, sim: &mut Simulation, city: CityId) {
        sim.manage_city_order(city);
    }

    fn lost_wonder(&self, sim: &mut Simulation, _owner: usize, city: CityId) {
        sim.replace_lost_wonder(city);
    }

    fn war_declared(&self, sim: &mut Simulation, owner: usize) {
        sim.rearm_cities(owner);
    }

    fn choose_government(&self, sim: &mut Simulation, owner: usize) {
        sim.choose_ai_government(owner);
    }

    fn choose_research(&self, sim: &mut Simulation, owner: usize) -> Tech {
        sim.best_research(owner)
    }

    fn choose_free_advance(&self, sim: &mut Simulation, owner: usize) {
        let advance = sim.best_research(owner);
        sim.give_first_discovery_advance(owner, advance);
    }

    /// Always: the classic valuation already runs inside the offer checks.
    fn consents(
        &self,
        _sim: &mut Simulation,
        _owner: usize,
        _from: usize,
        _offer: &TreatyOffer,
    ) -> bool {
        true
    }

    fn capture_response(
        &self,
        sim: &mut Simulation,
        owner: usize,
        city: CityId,
    ) -> CaptureResponse {
        sim.classic_capture_response(city, owner)
    }

    fn hold_election(&self, sim: &mut Simulation, owner: usize) -> bool {
        sim.expects_to_win_election(owner)
    }

    fn vote(&self, sim: &mut Simulation, owner: usize, candidates: &[usize]) -> Option<usize> {
        sim.computer_vote(owner, candidates)
    }
}
