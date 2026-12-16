//! Scenario-facing entry points to private simulation rules.
//!
//! The wrapped methods are scoped to `crate::sim`. Scenarios import [`Drive`]
//! to invoke a rule step directly, so the production crate cannot reach them
//! by accident. Read-only queries stay `pub` on `Simulation`; only
//! state-mutating internals belong here. Prefer `Command` or a normal turn when
//! a scenario can use one.
//!
//! Unit, city and religion ids are typed on both the trait and the inherent methods
//! behind it, so the impl forwards them unchanged. The
//! trait methods share names with those inherent methods: inside
//! `civcraft-sim`, a plain `game.found_city(id)` resolves to the inherent
//! method, and only callers that go through the trait (the scenarios crate,
//! or `Drive::found_city(..)`) use the trait.

use super::{Pact, Simulation, TreatyOffer, lifecycle};
use crate::{
    rules::Tech,
    sim::{CityId, MoveResult, Unit, UnitId},
};

pub trait Drive {
    /// `faith` is a religion id, which stays raw until AD-5 pass 4.
    fn found_religion(&mut self, owner: usize, city: CityId, faith: super::ReligionId) -> bool;
    fn declare_faith(
        &mut self,
        owner: usize,
        faith: Option<super::ReligionId>,
        policy: super::FaithPolicy,
    ) -> bool;
    fn advance_diplomacy(&mut self);
    fn advance_diplomatic_offers_for(&mut self, owner: usize);
    fn advance_proactive_trades_for(&mut self, owner: usize);
    fn pay_unit_upkeep(&mut self, owner: usize);
    fn cancel_pact(&mut self, owner: usize, other: usize) -> bool;
    fn capture_city_if_needed(&mut self, unit_id: UnitId, x: i32, y: i32);
    fn declare_ai_war_now(&mut self, owner: usize, target: usize);
    fn disband_unit(&mut self, id: UnitId, city_id: Option<CityId>) -> bool;
    fn execute_offer(&mut self, a: usize, b: usize, offer: &TreatyOffer) -> bool;
    fn found_city(&mut self, unit_id: UnitId) -> bool;
    fn make_diplomatic_contact(&mut self, a: usize, b: usize);
    /// Checks for first contact around `(x, y)` as a unit of `owner` arriving there would.
    fn refresh_diplomatic_contact_at(&mut self, owner: usize, x: i32, y: i32);
    fn manage_ai_taxes(&mut self, owner: usize);
    /// Science income and the gold upkeep paid per unit.
    fn process_player_cities(&mut self, owner: usize) -> i32;
    fn propose_treaty(&mut self, other: usize, offer: TreatyOffer) -> bool;
    fn demand_treaty(&mut self, other: usize, offer: TreatyOffer) -> bool;
    fn reconcile_city_workers(&mut self);
    fn remove_city_because(
        &mut self,
        city_id: CityId,
        reason: lifecycle::CityRemoval,
        by_owner: Option<usize>,
    );
    fn remove_units_with_cargo_because(
        &mut self,
        losses: Vec<UnitId>,
        reason: lifecycle::UnitRemoval,
    );
    fn resolve_research_turn(&mut self, owner: usize, science: i32);
    fn restore_player_units(&mut self, owner: usize);
    fn run_ai_great_leader(&mut self, unit: &Unit) -> bool;
    fn select_ai_research(&mut self, owner: usize) -> (Tech, i32, i32);
    fn sign_pact(&mut self, a: usize, b: usize, proposed: Pact);
    fn upgrade_ai_units(&mut self, owner: usize);
    fn stage_city_culture(&mut self, city_id: CityId, history: i32);
    /// `city_index` is a row in the city list, not a city id.
    fn transfer_traded_city(&mut self, city_index: usize, buyer: usize);
    fn transfer_treaty_technology(&mut self, donor: usize, receiver: usize, tech: Tech) -> bool;
    /// Moves along Civ III's eight-direction grid.
    fn try_move_unit(&mut self, unit_id: UnitId, direction: usize) -> MoveResult;
}

impl Drive for Simulation {
    fn found_religion(&mut self, owner: usize, city: CityId, faith: super::ReligionId) -> bool {
        Simulation::found_religion(self, owner, city, faith)
    }
    fn declare_faith(
        &mut self,
        owner: usize,
        faith: Option<super::ReligionId>,
        policy: super::FaithPolicy,
    ) -> bool {
        Simulation::declare_faith(self, owner, faith, policy)
    }
    fn advance_diplomacy(&mut self) {
        Simulation::advance_diplomacy(self)
    }
    fn advance_diplomatic_offers_for(&mut self, owner: usize) {
        Simulation::advance_diplomatic_offers_for(self, owner)
    }
    fn advance_proactive_trades_for(&mut self, owner: usize) {
        Simulation::advance_proactive_trades_for(self, owner)
    }
    fn pay_unit_upkeep(&mut self, owner: usize) {
        Simulation::pay_unit_upkeep(self, owner)
    }
    fn cancel_pact(&mut self, owner: usize, other: usize) -> bool {
        Simulation::cancel_pact(self, owner, other)
    }
    fn capture_city_if_needed(&mut self, unit_id: UnitId, x: i32, y: i32) {
        Simulation::capture_city_if_needed(self, unit_id, x, y)
    }
    fn declare_ai_war_now(&mut self, owner: usize, target: usize) {
        Simulation::declare_ai_war_now(self, owner, target)
    }
    fn disband_unit(&mut self, id: UnitId, city_id: Option<CityId>) -> bool {
        Simulation::disband_unit(self, id, city_id)
    }
    fn execute_offer(&mut self, a: usize, b: usize, offer: &TreatyOffer) -> bool {
        Simulation::execute_offer(self, a, b, offer)
    }
    fn found_city(&mut self, unit_id: UnitId) -> bool {
        Simulation::found_city(self, unit_id)
    }
    fn make_diplomatic_contact(&mut self, a: usize, b: usize) {
        Simulation::make_diplomatic_contact(self, a, b)
    }
    fn refresh_diplomatic_contact_at(&mut self, owner: usize, x: i32, y: i32) {
        Simulation::refresh_diplomatic_contact_at(self, owner, x, y)
    }
    fn manage_ai_taxes(&mut self, owner: usize) {
        Simulation::manage_ai_taxes(self, owner)
    }
    fn process_player_cities(&mut self, owner: usize) -> i32 {
        Simulation::process_player_cities(self, owner)
    }
    fn propose_treaty(&mut self, other: usize, offer: TreatyOffer) -> bool {
        Simulation::propose_treaty(self, other, offer)
    }
    fn demand_treaty(&mut self, other: usize, offer: TreatyOffer) -> bool {
        Simulation::demand_treaty(self, other, offer)
    }
    fn reconcile_city_workers(&mut self) {
        Simulation::reconcile_city_workers(self)
    }
    fn remove_city_because(
        &mut self,
        city_id: CityId,
        reason: lifecycle::CityRemoval,
        by_owner: Option<usize>,
    ) {
        Simulation::remove_city_because(self, city_id, reason, by_owner)
    }
    fn remove_units_with_cargo_because(
        &mut self,
        losses: Vec<UnitId>,
        reason: lifecycle::UnitRemoval,
    ) {
        Simulation::remove_units_with_cargo_because(self, losses, reason)
    }
    fn resolve_research_turn(&mut self, owner: usize, science: i32) {
        Simulation::resolve_research_turn(self, owner, science)
    }
    fn restore_player_units(&mut self, owner: usize) {
        Simulation::restore_player_units(self, owner)
    }
    fn run_ai_great_leader(&mut self, unit: &Unit) -> bool {
        Simulation::run_ai_great_leader(self, unit)
    }
    fn select_ai_research(&mut self, owner: usize) -> (Tech, i32, i32) {
        Simulation::select_ai_research(self, owner)
    }
    fn sign_pact(&mut self, a: usize, b: usize, proposed: Pact) {
        Simulation::sign_pact(self, a, b, proposed)
    }
    fn upgrade_ai_units(&mut self, owner: usize) {
        Simulation::upgrade_ai_units(self, owner)
    }
    fn stage_city_culture(&mut self, city_id: CityId, history: i32) {
        Simulation::stage_city_culture(self, city_id, history)
    }
    fn transfer_traded_city(&mut self, city_index: usize, buyer: usize) {
        Simulation::transfer_traded_city(self, city_index, buyer)
    }
    fn transfer_treaty_technology(&mut self, donor: usize, receiver: usize, tech: Tech) -> bool {
        Simulation::transfer_treaty_technology(self, donor, receiver, tech)
    }
    /// Moves along Civ III's eight-direction grid.
    fn try_move_unit(&mut self, unit_id: UnitId, direction: usize) -> MoveResult {
        Simulation::try_move_unit(self, unit_id, direction)
    }
}
