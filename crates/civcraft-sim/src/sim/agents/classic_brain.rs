//! The classic computer player as a [`Brain`]: each method forwards to the
//! function rule code called before brains existed, and adds no logic.

use super::turn;
use crate::rules::Tech;
use crate::sim::Brain;
use crate::sim::{CityId, Production, Simulation, TreatyOffer};

pub(in crate::sim) struct ClassicBrain;

impl Brain for ClassicBrain {
    fn plan_turn(&self, sim: &mut Simulation, owner: usize) -> bool {
        turn::plan_player(sim, owner)
    }

    fn last_activities(&self, sim: &mut Simulation, owner: usize) {
        turn::run_last_activities(sim, owner);
    }

    fn choose_production(&self, sim: &mut Simulation, owner: usize, city: CityId) -> Production {
        sim.choose_ai_production_mut(owner, city)
    }

    fn choose_government(&self, sim: &mut Simulation, owner: usize) {
        sim.choose_ai_government(owner);
    }

    fn choose_research(&self, sim: &mut Simulation, owner: usize) -> Tech {
        sim.choose_research_target(owner)
    }

    fn choose_free_advance(&self, sim: &mut Simulation, owner: usize) {
        sim.grant_first_discovery_bonus(owner);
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

    fn raze_captured(&self, sim: &mut Simulation, owner: usize, city: CityId) -> bool {
        sim.classic_razes(city, owner)
    }

    /// Always: a computer owner of the United Nations holds every election
    /// it is offered.
    fn hold_election(&self, _sim: &mut Simulation, _owner: usize) -> bool {
        true
    }

    fn vote(&self, sim: &mut Simulation, owner: usize, candidates: &[usize]) -> Option<usize> {
        sim.computer_vote(owner, candidates)
    }
}
