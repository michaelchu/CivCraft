//! Scenario-facing entry points to private simulation rules.
//!
//! The wrapped methods are scoped to `crate::sim`. Scenarios import [`Drive`]
//! to invoke a rule step directly, so the production crate cannot reach them
//! by accident. Read-only queries stay `pub` on `Simulation`; only
//! state-mutating internals belong here. Prefer `Command` or a normal turn when
//! a scenario can use one.
//!
//! Unit and city ids are typed here (AD-5 pass 2) while the inherent methods
//! behind them still take raw `u32`, so the impl converts with `::new` and
//! `.get()`. The trait methods share names with those inherent methods: inside
//! `civcraft-sim`, a plain `game.found_city(id)` still resolves to the raw
//! inherent method, and only callers that go through the trait (the scenarios
//! crate, or `Drive::found_city(..)`) see the typed signatures.

use super::advisors::AiBuildChoice;
use super::{Pact, Simulation, TreatyOffer, lifecycle};
use crate::{
    rules::Tech,
    sim::{City, CityId, MoveResult, Unit, UnitId},
};

pub trait Drive {
    /// `faith` is a religion id, which stays raw until AD-5 pass 4.
    fn found_religion(&mut self, owner: usize, city: CityId, faith: u32) -> bool;
    fn declare_faith(
        &mut self,
        owner: usize,
        faith: Option<u32>,
        policy: super::FaithPolicy,
    ) -> bool;
    fn advance_diplomacy(&mut self);
    fn advance_diplomatic_offers_for(&mut self, owner: usize);
    fn advance_proactive_trades_for(&mut self, owner: usize);
    fn apply_research_upkeep(&mut self, owner: usize, income: i32);
    fn balance_unit_gold_upkeep(&mut self, owner: usize, paid: &[(UnitId, i32)]);
    fn cancel_pact(&mut self, owner: usize, other: usize) -> bool;
    fn capture_city_if_needed(&mut self, unit_id: UnitId, x: i32, y: i32);
    /// The AI's settlement advice for `city`, refreshing its advice cache.
    fn cached_settlement_choice(
        &mut self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> Option<AiBuildChoice>;
    fn declare_ai_war_now(&mut self, owner: usize, target: usize);
    fn disband_unit(&mut self, id: UnitId, city_id: Option<CityId>) -> bool;
    fn execute_offer(&mut self, a: usize, b: usize, offer: &TreatyOffer) -> bool;
    fn found_city(&mut self, unit_id: UnitId) -> bool;
    fn make_diplomatic_contact(&mut self, a: usize, b: usize);
    /// Checks for first contact around `(x, y)` as a unit of `owner` arriving there would.
    fn refresh_diplomatic_contact_at(&mut self, owner: usize, x: i32, y: i32);
    fn manage_ai_taxes(&mut self, owner: usize);
    /// Science income and the gold upkeep paid per unit.
    fn process_player_cities(&mut self, owner: usize) -> (i32, Vec<(UnitId, i32)>);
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
    fn spend_ai_defense_gold_with_choices(
        &mut self,
        owner: usize,
        choices: &std::collections::BTreeMap<CityId, AiBuildChoice>,
    );
    fn stage_city_culture(&mut self, city_id: CityId, history: i32);
    /// `city_index` is a row in the city list, not a city id.
    fn transfer_traded_city(&mut self, city_index: usize, buyer: usize);
    fn transfer_treaty_technology(&mut self, donor: usize, receiver: usize, tech: Tech) -> bool;
    /// Moves along Civ III's eight-direction grid.
    fn try_move_unit(&mut self, unit_id: UnitId, direction: usize) -> MoveResult;
}

impl Drive for Simulation {
    fn found_religion(&mut self, owner: usize, city: CityId, faith: u32) -> bool {
        Simulation::found_religion(self, owner, city.get(), faith)
    }
    fn declare_faith(
        &mut self,
        owner: usize,
        faith: Option<u32>,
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
    fn apply_research_upkeep(&mut self, owner: usize, income: i32) {
        Simulation::apply_research_upkeep(self, owner, income)
    }
    fn balance_unit_gold_upkeep(&mut self, owner: usize, paid: &[(UnitId, i32)]) {
        let paid: Vec<(u32, i32)> = paid.iter().map(|&(id, cost)| (id.get(), cost)).collect();
        Simulation::balance_unit_gold_upkeep(self, owner, &paid)
    }
    fn cancel_pact(&mut self, owner: usize, other: usize) -> bool {
        Simulation::cancel_pact(self, owner, other)
    }
    fn capture_city_if_needed(&mut self, unit_id: UnitId, x: i32, y: i32) {
        Simulation::capture_city_if_needed(self, unit_id.get(), x, y)
    }
    fn cached_settlement_choice(
        &mut self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> Option<AiBuildChoice> {
        Simulation::cached_settlement_choice(self, city, wonder_city.map(CityId::get))
    }
    fn declare_ai_war_now(&mut self, owner: usize, target: usize) {
        Simulation::declare_ai_war_now(self, owner, target)
    }
    fn disband_unit(&mut self, id: UnitId, city_id: Option<CityId>) -> bool {
        Simulation::disband_unit(self, id.get(), city_id.map(CityId::get))
    }
    fn execute_offer(&mut self, a: usize, b: usize, offer: &TreatyOffer) -> bool {
        Simulation::execute_offer(self, a, b, offer)
    }
    fn found_city(&mut self, unit_id: UnitId) -> bool {
        Simulation::found_city(self, unit_id.get())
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
    fn process_player_cities(&mut self, owner: usize) -> (i32, Vec<(UnitId, i32)>) {
        let (science, paid) = Simulation::process_player_cities(self, owner);
        let paid = paid
            .into_iter()
            .map(|(id, cost)| (UnitId::new(id), cost))
            .collect();
        (science, paid)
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
        Simulation::remove_city_because(self, city_id.get(), reason, by_owner)
    }
    fn remove_units_with_cargo_because(
        &mut self,
        losses: Vec<UnitId>,
        reason: lifecycle::UnitRemoval,
    ) {
        let losses = losses.into_iter().map(UnitId::get).collect();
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
    fn spend_ai_defense_gold_with_choices(
        &mut self,
        owner: usize,
        choices: &std::collections::BTreeMap<CityId, AiBuildChoice>,
    ) {
        // CityId orders like its raw id, so the re-keyed map iterates the same.
        let choices = choices
            .iter()
            .map(|(&city, &choice)| (city.get(), choice))
            .collect();
        Simulation::spend_ai_defense_gold_with_choices(self, owner, &choices)
    }
    fn stage_city_culture(&mut self, city_id: CityId, history: i32) {
        Simulation::stage_city_culture(self, city_id.get(), history)
    }
    fn transfer_traded_city(&mut self, city_index: usize, buyer: usize) {
        Simulation::transfer_traded_city(self, city_index, buyer)
    }
    fn transfer_treaty_technology(&mut self, donor: usize, receiver: usize, tech: Tech) -> bool {
        Simulation::transfer_treaty_technology(self, donor, receiver, tech)
    }
    /// Moves along Civ III's eight-direction grid.
    fn try_move_unit(&mut self, unit_id: UnitId, direction: usize) -> MoveResult {
        Simulation::try_move_unit(self, unit_id.get(), direction)
    }
}

#[cfg(test)]
mod tests {
    use super::Drive;
    use crate::sim::{Government, Simulation, fixtures::WorldBuilder};

    /// B2: the settlement-advice mutator is reached through `Drive` (it is
    /// `pub(in crate::sim)` on `Simulation`), and calling it fills the city's
    /// advice cache exactly as the AI's own production pass does.
    #[test]
    fn drive_cached_settlement_choice_fills_the_advice_cache() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let mut world = WorldBuilder::new(&mut game);
        world.clear_units_and_cities();
        world.fertile_tiles(Some(1), Some(1));
        world.government_state(1, Government::DESPOTISM);
        let city_id = world.founding_city(1, (10, 24));
        world.city_population(city_id, 4, Some([0; 3]));
        Drive::reconcile_city_workers(&mut game);
        let city = game.cities()[0].clone();
        assert_eq!(game.settlement_advice_cache(city.id).1, None);

        let choice = Drive::cached_settlement_choice(&mut game, &city, None);
        assert!(choice.is_some(), "a young empire wants another city");
        let (next, cached) = game.settlement_advice_cache(city.id);
        assert!(next > game.turn, "the advice is cached for later turns");
        assert_eq!(
            cached.map(|(production, _)| production),
            choice.map(|choice| choice.production)
        );
        let again = Drive::cached_settlement_choice(&mut game, &city, None);
        assert_eq!(
            again.map(|choice| choice.want),
            choice.map(|choice| choice.want)
        );
    }
}
