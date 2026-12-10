//! Player actions represented as commands and validated by the simulation.
//!
//! The client constructs a [`Command`] after interpreting a click or keypress;
//! [`Simulation::apply`] checks ownership and game-over state, then delegates
//! to the rule system that owns the requested action. This keeps input code
//! from changing campaign state directly and gives desktop automation the same
//! command path as a human player. AI decisions commonly call the lower-level
//! rule methods after choosing their actions.

use super::{
    CityGovernor, CityId, HUMAN, MoveResult, Production, Simulation, UnitId, UnitKind, UnitState,
    WorkKind, WorklistEdit,
};
use crate::rules::{Building, Tech};

pub enum Command {
    /// Moves along Civ III's eight-direction grid.
    MoveByDirection(UnitId, usize),
    CaptureUnits(UnitId, i32, i32),
    Bombard(UnitId, i32, i32),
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
    /// Whether to raze the city just captured.
    AnswerCapture(bool),
    DismissOutbreak,
    GoTo(UnitId, i32, i32),
    GoToGroup(Vec<UnitId>, i32, i32),
    Connect(UnitId, i32, i32),
    Patrol(UnitId, i32, i32),
    FoundCity(UnitId),
    Work(UnitId, WorkKind),
    Fortify(UnitId),
    FormArmy(UnitId),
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
    Research(Tech),
    /// Sets the science, tax and luxury split; see `Simulation::set_rates`.
    SetRates([i32; 3]),
    Government(super::Government),
    /// Civ III's revolution: anarchy first, the government chosen after it.
    Revolution,
    Mobilize,
    FoundReligion(CityId, u32),
    DeclareFaith(Option<u32>, super::FaithPolicy),
    Espionage(
        usize,
        super::EspionageMission,
        Option<CityId>,
        super::EspionageRisk,
    ),
    #[allow(dead_code)]
    Negotiate(usize, super::Pact),
    ProposeTreaty(usize, super::TreatyOffer),
    DemandTreaty(usize, super::TreatyOffer),
    ShareTreatyCityMap(usize, CityId),
    CancelPact(usize),
    // Sent by the diplomacy screen from stage 2.
    #[allow(dead_code)]
    CancelDeal(u32),
    ReleaseVassal(usize),
    DeclineOffer(usize),
    /// Turns away a leader's request for an audience; see
    /// `Simulation::refuse_audience`.
    RefuseAudience(usize),
    AcceptOffer(usize, super::TreatyOffer),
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
    Paradrop(UnitId, i32, i32),
    UpgradeUnit {
        unit_id: UnitId,
        target: UnitKind,
        price: i32,
    },
    EndTurn,
}

impl Command {
    /// Build a Civ III direction command for an adjacent map-space offset.
    /// This keeps coordinate-based fixtures on the eight-direction command path.
    ///
    /// Moves along Civ III's eight-direction grid.
    pub fn move_by_offset(simulation: &Simulation, unit_id: UnitId, dx: i32, dy: i32) -> Self {
        let direction = simulation
            .direction_for_unit_offset(unit_id.get(), dx, dy)
            .unwrap_or(usize::MAX);
        Self::MoveByDirection(unit_id, direction)
    }
}

impl Simulation {
    /// Apply an action from the human player. AI calls the same rule methods
    /// after choosing actions for its own units.
    pub fn apply(&mut self, command: Command) -> bool {
        use Command::*;
        if self.game_over.is_some() {
            return false;
        }
        let unit_id = match command {
            MoveByDirection(id, _)
            | CaptureUnits(id, ..)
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
            | Fortify(id)
            | FormArmy(id)
            | Sentry(id)
            | Wake(id)
            | Automate(id)
            | HomeCity(id)
            | UpgradeUnit { unit_id: id, .. }
            | Disband { unit_id: id, .. }
            | BoardOrDeboard(id)
            | UnloadAll(id)
            | NuclearStrike(id, ..)
            | CompleteProduction { unit_id: id, .. }
            | JoinCity { unit_id: id, .. }
            | Paradrop(id, ..)
            | Airlift(id, _) => Some(id.get()),
            _ => None,
        };
        let unit_index = unit_id.and_then(|id| {
            self.units
                .iter()
                .position(|unit| unit.id == id && unit.owner == HUMAN)
        });
        if unit_id.is_some() && unit_index.is_none() {
            return false;
        }
        if unit_index.is_some_and(|index| self.is_army_member(&self.units[index])) {
            return false;
        }
        let applied = match command {
            LaunchSpaceship(owner) => self.launch_spaceship(owner),
            HoldElection(hold) => self.answer_election_offer(hold),
            Vote(choice) => self.cast_vote(choice),
            Retire => self.retire(),
            AnswerCapture(raze) => self.answer_capture(raze),
            DismissOutbreak => self.dismiss_outbreak(),
            MoveByDirection(id, direction) => {
                self.try_move_unit(id.get(), direction) != MoveResult::Blocked
            }
            CaptureUnits(id, x, y) => self.try_capture_units_by_id(id.get(), x, y),
            Bombard(id, x, y) => {
                let succeeded = self.try_ranged_bombard(id.get(), x, y) != MoveResult::Blocked;
                if succeeded {
                    self.cancel_unit_order(id.get());
                }
                succeeded
            }
            AutoBombard(id, x, y) => self.start_repeated_bombard(id.get(), x, y),
            PrecisionBombard(id, x, y) => {
                let succeeded = self.try_precision_bombard(id.get(), x, y) != MoveResult::Blocked;
                if succeeded {
                    self.cancel_unit_order(id.get());
                }
                succeeded
            }
            AutoPrecisionBombard(id, x, y) => self.start_repeated_precision_bombard(id.get(), x, y),
            AirSuperiority(id) => self.start_air_superiority(id.get()),
            Rebase(id, x, y) => self.rebase_aircraft(id.get(), x, y),
            Recon(id, x, y) => self.recon_aircraft(id.get(), x, y),
            CancelOrder(id) => self.cancel_unit_order(id.get()),
            GoTo(id, x, y) => self.issue_player_goto(id.get(), x, y),
            GoToGroup(ids, x, y) => {
                self.issue_player_goto_group(ids.into_iter().map(UnitId::get).collect(), x, y)
            }
            Connect(id, x, y) => self.start_connect_order(id.get(), x, y),
            Patrol(id, x, y) => self.start_patrol_order(id.get(), x, y),
            FoundCity(id) => self.found_city(id.get()),
            Disband { unit_id, city_id } => {
                self.disband_unit(unit_id.get(), city_id.map(CityId::get))
            }
            NuclearStrike(id, x, y) => self.launch_nuclear_strike(id.get(), x, y),
            CompleteProduction { unit_id, city_id } => {
                self.complete_production(unit_id.get(), city_id.get())
            }
            JoinCity { unit_id, city_id } => self.join_city(unit_id.get(), city_id.get()),
            Paradrop(id, x, y) => self.paradrop(id.get(), x, y),
            Airlift(id, city) => self.airlift(id.get(), city.get()),
            Work(id, kind) => self.begin_work(id.get(), kind),
            Fortify(id) => self.fortify_unit(id.get()),
            FormArmy(id) => self.form_army(id.get()),
            Sentry(id) => self.set_unit_sentry(id.get()),
            Wake(id) => self.wake_unit(id.get()),
            Automate(id) => {
                let unit = &mut self.units[unit_index.unwrap()];
                if !unit.automated && !unit.kind.can_automate() {
                    return false;
                }
                unit.automated = !unit.automated;
                let now_automated = unit.automated;
                let has_moves = unit.moves_left > 0;
                if now_automated && !unit.kind.is_worker() {
                    unit.clear_work();
                    unit.state = UnitState::Idle;
                }
                if now_automated && has_moves {
                    super::agents::turn::run_automated_unit(self, id.get());
                }
                true
            }
            EditWorklist { city_id, edit } => self.edit_worklist(city_id.get(), edit),
            RushProduction(id) => self.rush_production(HUMAN, id.get()),
            Draft(id) => self.draft(HUMAN, id.get()),
            SellBuilding(id, building) => self.sell_building(HUMAN, id.get(), building),
            Produce(id, kind) => {
                let Some(city) = self
                    .cities
                    .iter()
                    .find(|city| city.id == id.get() && city.owner == HUMAN)
                else {
                    return false;
                };
                let name = city.name.clone();
                if !self.change_production(id.get(), kind) {
                    return false;
                }
                self.add_event(format!("{name} now produces {}.", kind.name()));
                true
            }
            Negotiate(other, pact) => self.negotiate(other, pact),
            ProposeTreaty(other, offer) => self.propose_treaty(other, offer),
            DemandTreaty(other, offer) => self.demand_treaty(other, offer),
            ShareTreatyCityMap(other, city) => self.share_treaty_city_map(other, city.get()),
            ReleaseVassal(other) => self.release_vassal(HUMAN, other),
            CancelPact(other) => self.cancel_pact(HUMAN, other),
            CancelDeal(id) => self.cancel_deal(HUMAN, id),
            AcceptOffer(other, offer) => self.accept_offer(other, offer),
            DeclineOffer(other) => self.decline_offer(other),
            RefuseAudience(other) => self.refuse_audience(other),
            FoundReligion(city, faith) => self.found_religion(HUMAN, city.get(), faith),
            DeclareFaith(faith, policy) => self.declare_faith(HUMAN, faith, policy),
            Government(target) => self.change_government(HUMAN, target),
            Revolution => self.begin_revolution(HUMAN),
            Mobilize => self.mobilize(HUMAN),
            Espionage(owner, mission, city, risk) => {
                self.perform_espionage(owner, mission, city.map(CityId::get), risk)
            }
            SetRates(rates) => self.set_rates(HUMAN, rates),
            SetCityGovernor { city_id, state } => self.set_city_governor(city_id.get(), state),
            OrderGovernor {
                city_id,
                values,
                scopes,
                default_for_new,
            } => self.order_governor(city_id.get(), values, scopes, default_for_new),
            WorkCityTile { city_id, x, y } => self.toggle_city_tile(city_id.get(), x, y),
            Specialist {
                city_id,
                index,
                delta,
            } => self.assign_specialist(city_id.get(), index, delta),
            BoardOrDeboard(id) => self.board_or_deboard(id.get()),
            UnloadAll(id) => self.unload_all(id.get()),
            UpgradeUnit {
                unit_id,
                target,
                price,
            } => self.upgrade_unit(unit_id.get(), target, price),
            HomeCity(_) => self.change_home_city(unit_index.unwrap()),
            Research(goal) => {
                if ((goal.data().is_none() || !goal.is_researchable_advance())
                    && goal != Tech::FUTURE)
                    || self.has_tech(HUMAN, goal)
                {
                    return false;
                }
                self.players[HUMAN].research_goal = goal;
                let next = self.choose_research_target(HUMAN);
                // The overflow of a discovery made this turn moves for free.
                let free = self.ai.memory.free_bulbs.get(&HUMAN).copied().unwrap_or(0);
                self.choose_research_tech(HUMAN, next, free);
                true
            }
            EndTurn => {
                self.end_turn();
                return true;
            }
        };
        if applied {
            self.refresh_city_governors();
        }
        applied
    }
}
