//! Player actions represented as commands and validated by the simulation.
//!
//! The client constructs a [`Command`] after interpreting a click or keypress;
//! [`Simulation::apply`] checks ownership and game-over state, then delegates
//! to the rule system that owns the requested action. This keeps input code
//! from changing campaign state directly and gives desktop automation the same
//! command path as a human player. AI decisions commonly call the lower-level
//! rule methods after choosing their actions.

use super::CaptureResponse;
use super::{
    CityGovernor, CityId, MoveResult, Production, Simulation, UnitId, UnitKind, UnitState,
    WorkKind, WorklistEdit,
};
use crate::rules::{Building, Tech};
use crate::world::topology::{EightWayDirection, MapOffset, TilePos};

/// Refusals that the issuing seat is allowed to know. Never distinguish a
/// missing entity from one owned by another seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CommandRefusal {
    InvalidDirection,
    Hurry(super::urban::buildings::HurryRefusal),
    /// No public reason, including rules that still return only a boolean.
    Unspecified,
}

pub enum Command {
    /// Moves along Civ III's eight-direction grid.
    MoveByDirection(UnitId, usize),
    /// The requested map offset had no adjacent target at command creation.
    InvalidMoveOffset(UnitId),
    CaptureUnits(UnitId, i32, i32),
    /// A submarine attacks the ship it picked out of a stack; see
    /// `SimulationClient::stealth_targets`.
    StealthAttack(UnitId, UnitId),
    /// A native tile. Bounds and visibility are checked by the bombard rules.
    Bombard(UnitId, TilePos),
    AutoBombard(UnitId, i32, i32),
    PrecisionBombard(UnitId, i32, i32),
    AutoPrecisionBombard(UnitId, i32, i32),
    AirSuperiority(UnitId),
    Rebase(UnitId, i32, i32),
    Recon(UnitId, i32, i32),
    CancelOrder(UnitId),
    /// Sends this side's finished spaceship, winning the space race.
    LaunchSpaceship(usize),
    /// Whether to hold the election the United Nations offers.
    HoldElection(bool),
    /// The vote for Secretary-General; none abstains.
    Vote(Option<usize>),
    Retire,
    /// Legacy flag (true razes). Prefer [`Command::answer_capture`].
    AnswerCapture(bool),
    /// Whether to take in the city that wants to join us.
    AnswerConversion(bool),
    /// Whether our units leave the land of this nation, which demands it.
    AnswerBorderDemand(usize, bool),
    /// "Remove your forces from our territory or declare war!"
    DemandWithdrawal(usize),
    DismissOutbreak,
    GoTo(UnitId, i32, i32),
    GoToGroup(Vec<UnitId>, i32, i32),
    Connect(UnitId, i32, i32),
    Patrol(UnitId, i32, i32),
    FoundCity(UnitId),
    Work(UnitId, WorkKind),
    Fortify(UnitId),
    FormArmy(UnitId),
    /// Spends a Scientific Leader in the capital on an Age of Science.
    StartAgeOfScience(UnitId),
    Sentry(UnitId),
    /// Ends fortifying or sentry duty.
    Wake(UnitId),
    Automate(UnitId),
    Produce(CityId, Production),
    RushProduction(CityId),
    /// Calls up one citizen of this city.
    Draft(CityId),
    EditWorklist {
        city_id: CityId,
        edit: WorklistEdit,
    },
    SellBuilding(CityId, Building),
    AbandonCity(CityId),
    StopWork(UnitId),
    Research(Tech),
    /// Takes the free advance a first discovery (Philosophy) earned, chosen
    /// among the era's available advances; see `Simulation::free_advance_choices`.
    ChooseFreeAdvance(Tech),
    /// Sets the science, tax and luxury split; see `Simulation::set_rates`.
    SetRates([i32; 3]),
    Government(super::Government),
    /// Civ III's revolution: anarchy first, the government chosen after it.
    Revolution,
    Mobilize,
    Espionage(
        usize,
        super::EspionageMission,
        Option<CityId>,
        super::EspionageRisk,
    ),
    #[allow(dead_code)]
    Negotiate(usize, super::Pact),
    /// Offers a treaty. True means accepted, or, from an agent to a person,
    /// that it waits for their answer.
    ProposeTreaty(usize, super::TreatyOffer),
    DemandTreaty(usize, super::TreatyOffer),
    ShareTreatyCityMap(usize, CityId),
    CancelPact(usize),
    CancelDeal(u32),
    ReleaseVassal(usize),
    DeclineOffer(usize),
    /// Turns away a leader's request for an audience; see
    /// `Simulation::refuse_audience`.
    RefuseAudience(usize),
    /// Asks a leader for talks; see `Simulation::request_talks`.
    RequestTalks(usize),
    AcceptOffer(usize, super::TreatyOffer),
    /// Original inquiry and the exact counteroffer shown by the leader.
    AcceptCounter(usize, Box<[super::TreatyOffer; 2]>),
    Specialist {
        city_id: CityId,
        index: usize,
        delta: i32,
    },
    OrderGovernor {
        city_id: CityId,
        values: crate::sim::GovernorSheet,
        scopes: crate::sim::GovernorScopes,
        default_for_new: bool,
    },
    SetCityGovernor {
        city_id: CityId,
        state: CityGovernor,
    },
    WorkCityTile {
        city_id: CityId,
        x: i32,
        y: i32,
    },
    HomeCity(UnitId),
    BoardOrDeboard(UnitId),
    UnloadAll(UnitId),
    Disband {
        unit_id: UnitId,
        city_id: Option<CityId>,
    },
    NuclearStrike(UnitId, i32, i32),
    CompleteProduction {
        unit_id: UnitId,
        city_id: CityId,
    },
    JoinCity {
        unit_id: UnitId,
        city_id: CityId,
    },
    Airlift(UnitId, CityId),
    AirliftToAirfield(UnitId, i32, i32),
    Paradrop(UnitId, i32, i32),
    UpgradeAll {
        unit_id: UnitId,
        kind: UnitKind,
        count: usize,
        total: i64,
    },
    UpgradeUnit {
        unit_id: UnitId,
        target: UnitKind,
        price: i32,
    },
    EndTurn,
}

impl Command {
    /// Answers a pending conquest using the existing public command representation.
    pub fn answer_capture(response: CaptureResponse) -> Self {
        Self::AnswerCapture(response == CaptureResponse::Raze)
    }

    /// Typed constructors preserve the original command payloads for raw clients.
    pub fn set_rates(rates: crate::sim::economy::EconomicRates) -> Self {
        Self::SetRates(rates.as_array())
    }

    pub fn cancel_deal(id: crate::sim::DealId) -> Self {
        Self::CancelDeal(id.get())
    }

    /// Build a Civ III direction command for an adjacent map-space offset.
    /// This keeps coordinate-based fixtures on the eight-direction command path.
    ///
    /// Moves along Civ III's eight-direction grid.
    pub fn move_by_offset(simulation: &Simulation, unit_id: UnitId, dx: i32, dy: i32) -> Self {
        match simulation.step_for_offset(unit_id, MapOffset::new(dx, dy)) {
            Some(direction) => Self::MoveByDirection(unit_id, direction.index()),
            None => Self::InvalidMoveOffset(unit_id),
        }
    }
}

/// Commands an agent seat may not send (spec, "Commands for any seat"):
/// `EndTurn` would recurse (returning from `take_turn` ends the turn),
/// `DemandTreaty` takes terms without consent, `Retire` and `DismissOutbreak`
/// belong to the person at the screen, and automation and the city governor
/// would hand the agent's own job to the game's helpers. Refused here, so no
/// path for an agent's command reaches them. An imagined game refuses them
/// for every seat it moves (`agent_api/imagined.rs`).
pub(in crate::sim) fn refused_for_agents(command: &Command) -> bool {
    use Command::*;
    matches!(
        command,
        EndTurn
            | DemandTreaty(..)
            | Automate(_)
            | SetCityGovernor { .. }
            | OrderGovernor { .. }
            | Retire
            | DismissOutbreak
    )
}

impl Simulation {
    /// Apply an action from the human player. AI calls the same rule methods
    /// after choosing actions for its own units.
    pub fn apply(&mut self, command: Command) -> bool {
        self.apply_for(self.viewer(), command)
    }

    /// Apply an action for `seat`, which need not be the viewer. `seat` is the
    /// actor (`Simulation::actor`) while the command runs; the previous actor
    /// is restored afterwards.
    pub(in crate::sim) fn apply_for(&mut self, seat: usize, command: Command) -> bool {
        self.apply_for_result(seat, command).is_ok()
    }

    pub(in crate::sim) fn apply_for_result(
        &mut self,
        seat: usize,
        command: Command,
    ) -> Result<(), CommandRefusal> {
        let previous = self.acting_seat.replace(seat);
        let applied = self.apply_as(seat, command);
        self.acting_seat = previous;
        applied
    }

    fn apply_as(&mut self, seat: usize, command: Command) -> Result<(), CommandRefusal> {
        use Command::*;
        let Some(actor) = self.player_slot(seat) else {
            return Err(CommandRefusal::Unspecified);
        };
        if self.game_over.is_some() || self.turnless.as_ref().is_some_and(|c| c.blocks_orders()) {
            return Err(CommandRefusal::Unspecified);
        }
        if self.is_agent(seat) && refused_for_agents(&command) {
            return Err(CommandRefusal::Unspecified);
        }
        let unit_id = match command {
            MoveByDirection(id, _)
            | InvalidMoveOffset(id)
            | CaptureUnits(id, ..)
            | StealthAttack(id, _)
            | Bombard(id, ..)
            | AutoBombard(id, ..)
            | PrecisionBombard(id, ..)
            | AutoPrecisionBombard(id, ..)
            | AirSuperiority(id)
            | Rebase(id, ..)
            | Recon(id, ..)
            | CancelOrder(id)
            | GoTo(id, ..)
            | Connect(id, ..)
            | Patrol(id, ..)
            | FoundCity(id)
            | Work(id, ..)
            | StopWork(id)
            | Fortify(id)
            | FormArmy(id)
            | StartAgeOfScience(id)
            | Sentry(id)
            | Wake(id)
            | Automate(id)
            | HomeCity(id)
            | UpgradeAll { unit_id: id, .. }
            | UpgradeUnit { unit_id: id, .. }
            | Disband { unit_id: id, .. }
            | BoardOrDeboard(id)
            | UnloadAll(id)
            | NuclearStrike(id, ..)
            | CompleteProduction { unit_id: id, .. }
            | JoinCity { unit_id: id, .. }
            | Paradrop(id, ..)
            | AirliftToAirfield(id, ..)
            | Airlift(id, _) => Some(id),
            _ => None,
        };
        let unit_index = unit_id.and_then(|id| {
            self.units
                .iter()
                .position(|unit| unit.id == id && unit.owner == seat)
        });
        if unit_id.is_some() && unit_index.is_none() {
            return Err(CommandRefusal::Unspecified);
        }
        if unit_index.is_some_and(|index| self.is_army_member(&self.units[index])) {
            return Err(CommandRefusal::Unspecified);
        }
        let timed = self
            .turnless
            .as_ref()
            .and(unit_index)
            .map(|i| self.units[i].clone());
        let applied = match command {
            LaunchSpaceship(owner) => self.launch_spaceship(owner),
            HoldElection(hold) => self.answer_election_offer(hold),
            Vote(choice) => self.cast_vote(choice),
            Retire => self.retire(),
            AnswerCapture(raze) => self.answer_capture(CaptureResponse::from_raze_flag(raze)),
            AnswerConversion(accept) => self.answer_conversion(accept),
            AnswerBorderDemand(other, leave) => self.answer_border_demand(other, leave),
            DemandWithdrawal(other) => self.demand_withdrawal(other),
            DismissOutbreak => self.dismiss_outbreak(),
            InvalidMoveOffset(_) => return Err(CommandRefusal::InvalidDirection),
            MoveByDirection(id, direction) => {
                let direction =
                    EightWayDirection::new(direction).ok_or(CommandRefusal::InvalidDirection)?;
                let moved = self.try_step(id, direction) != MoveResult::Blocked;
                if !moved {
                    self.explain_refused_move(id, direction);
                }
                moved
            }
            CaptureUnits(id, x, y) => self.try_capture_units_by_id(id, x, y),
            StealthAttack(id, target) => self.try_stealth_attack(id, target),
            Bombard(id, target) => {
                let succeeded =
                    self.try_ranged_bombard(id, target.x, target.y) != MoveResult::Blocked;
                if succeeded {
                    self.cancel_unit_order(id);
                }
                succeeded
            }
            AutoBombard(id, x, y) => self.start_repeated_bombard(id, x, y),
            PrecisionBombard(id, x, y) => {
                let succeeded = self.try_precision_bombard(id, x, y) != MoveResult::Blocked;
                if succeeded {
                    self.cancel_unit_order(id);
                }
                succeeded
            }
            AutoPrecisionBombard(id, x, y) => self.start_repeated_precision_bombard(id, x, y),
            AirSuperiority(id) => self.start_air_superiority(id),
            Rebase(id, x, y) => self.rebase_aircraft(id, x, y),
            Recon(id, x, y) => self.recon_aircraft(id, x, y),
            CancelOrder(id) => self.cancel_unit_order(id),
            GoTo(id, x, y) => self.issue_player_goto(id, x, y),
            GoToGroup(ids, x, y) => self.issue_player_goto_group(ids, x, y),
            Connect(id, x, y) => self.start_connect_order(id, x, y),
            Patrol(id, x, y) => self.start_patrol_order(id, x, y),
            FoundCity(id) => self.found_city(id),
            Disband { unit_id, city_id } => self.disband_unit(unit_id, city_id),
            NuclearStrike(id, x, y) => self.launch_nuclear_strike(id, x, y),
            CompleteProduction { unit_id, city_id } => self.complete_production(unit_id, city_id),
            JoinCity { unit_id, city_id } => self.join_city(unit_id, city_id),
            Paradrop(id, x, y) => self.paradrop(id, x, y),
            Airlift(id, city) => self.airlift(id, city),
            AirliftToAirfield(id, x, y) => self.airlift_to_airfield(id, (x, y)),
            Work(id, kind) => self.begin_work(id, kind),
            Fortify(id) => self.fortify_unit(id),
            FormArmy(id) => self.form_army(id),
            StartAgeOfScience(id) => self.start_age_of_science(id),
            Sentry(id) => self.set_unit_sentry(id),
            Wake(id) => self.wake_unit(id),
            Automate(id) => {
                let unit = &mut self.units[unit_index.unwrap()];
                if !unit.automated && !unit.kind.can_automate() {
                    return Err(CommandRefusal::Unspecified);
                }
                self.explorer_paths.remove(&id);
                unit.automated = !unit.automated;
                let now_automated = unit.automated;
                let has_moves = unit.moves_left > 0;
                if now_automated && !unit.kind.is_worker() {
                    unit.clear_work();
                    unit.state = UnitState::Idle;
                }
                if now_automated && has_moves {
                    super::agents::turn::run_automated_unit(self, id);
                }
                true
            }
            EditWorklist { city_id, edit } => self.edit_worklist(city_id, edit),
            RushProduction(id) => {
                self.try_rush_production(seat, id).map_err(|reason| {
                    reason.map_or(CommandRefusal::Unspecified, CommandRefusal::Hurry)
                })?;
                true
            }
            Draft(id) => self.draft(seat, id),
            SellBuilding(id, building) => self.sell_building(seat, id, building),
            AbandonCity(id) => self.abandon_city(seat, id),
            StopWork(id) => self.stop_work(id),
            Produce(id, kind) => {
                if !self
                    .cities
                    .iter()
                    .any(|city| city.id == id && city.owner == seat)
                {
                    return Err(CommandRefusal::Unspecified);
                }
                self.change_production(id, kind)
            }
            Negotiate(other, pact) => self.negotiate(other, pact),
            ProposeTreaty(other, offer) => self.propose_treaty(other, offer),
            DemandTreaty(other, offer) => self.demand_treaty(other, offer),
            ShareTreatyCityMap(other, city) => self.share_treaty_city_map(other, city),
            ReleaseVassal(other) => self.release_vassal(seat, other),
            CancelPact(other) => self.cancel_pact(seat, other),
            CancelDeal(id) => self.cancel_deal_for(actor, crate::sim::DealId::new(id)),
            AcceptOffer(other, offer) => self.accept_offer(other, offer),
            AcceptCounter(other, exchange) => {
                self.accept_counter(other, &exchange[0], &exchange[1])
            }
            DeclineOffer(other) => self.decline_offer(other),
            RefuseAudience(other) => self.refuse_audience(other),
            RequestTalks(other) => self.request_talks(other),
            Government(target) => self.change_government(seat, target),
            Revolution => self.begin_revolution(seat),
            Mobilize => self.mobilize(seat),
            Espionage(owner, mission, city, risk) => {
                self.perform_espionage(owner, mission, city, risk)
            }
            SetRates(rates) => self.set_rates(seat, rates),
            SetCityGovernor { city_id, state } => self.set_city_governor(city_id, state),
            OrderGovernor {
                city_id,
                values,
                scopes,
                default_for_new,
            } => self.order_governor(city_id, values, scopes, default_for_new),
            WorkCityTile { city_id, x, y } => self.toggle_city_tile(city_id, x, y),
            Specialist {
                city_id,
                index,
                delta,
            } => self.assign_specialist(city_id, index, delta),
            BoardOrDeboard(id) => self.board_or_deboard(id),
            UnloadAll(id) => self.unload_all(id),
            UpgradeAll {
                unit_id,
                kind,
                count,
                total,
            } => self.upgrade_all(unit_id, kind, count, total),
            UpgradeUnit {
                unit_id,
                target,
                price,
            } => self.upgrade_unit(unit_id, target, price),
            HomeCity(_) => self.change_home_city(unit_index.unwrap()),
            Research(goal) => {
                if ((goal.data().is_none() || !goal.is_researchable_advance())
                    && goal != Tech::FUTURE)
                    || self.has_tech(seat, goal)
                {
                    return Err(CommandRefusal::Unspecified);
                }
                self.players[seat].research_goal = goal;
                let next = self.choose_research_target(seat);
                self.choose_research_tech(seat, next);
                true
            }
            ChooseFreeAdvance(tech) => self.choose_free_advance(seat, tech),
            EndTurn => {
                if self.turnless.is_some() {
                    return Err(CommandRefusal::Unspecified);
                }
                self.end_turn();
                return Ok(());
            }
        };
        if !applied {
            return Err(CommandRefusal::Unspecified);
        }
        if let Some(before) = timed {
            self.schedule_after_order(&before);
        }
        self.refresh_city_governors();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Command;
    use crate::sim::Simulation;

    #[test]
    fn apply_for_restores_the_actor() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let viewer = sim.viewer();
        let theirs = sim.units_owned_by(viewer).next().unwrap().id;
        // Seat 1 may not order the viewer's unit: the command acts for seat 1.
        assert!(!sim.apply_for(1, Command::Sentry(theirs)));
        assert_eq!(sim.actor(), viewer);
        // A nested call puts back the actor it found, not the viewer.
        sim.acting_seat = Some(2);
        assert!(!sim.apply_for(1, Command::Sentry(theirs)));
        assert_eq!(sim.actor(), 2);
        sim.acting_seat = None;
        assert!(sim.apply(Command::Sentry(theirs)));
        assert_eq!(sim.actor(), viewer);
    }
}
