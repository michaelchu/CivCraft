//! Dispatch of UI actions into simulation commands and client state changes.

use super::diplomacy_screen::Said;
use super::{
    AppRequest, Building, Command, EspionageMission, EspionageRisk, ForeignTab, Game, Government,
    HUMAN, MenuPage, Overlay, Pact, Production, StandingsPage, TargetingMode, Tech, TreatyOffer,
    UnitKind, WorkKind, WorklistEdit, city_manager, diplomacy_screen, preferences_screen,
};
use crate::sim::{BorderDemand, DealVerdict};
use crate::sim::{CityId, DealId, EconomicRates, UnitId};

/// How soon a second click on a popup's choice counts as a double click.
const DOUBLE_CLICK_SECONDS: f64 = 0.4;

#[derive(Clone)]
pub(crate) enum UiAction {
    BlockMapClick,
    /// A popup's round-button row: one click picks `pick`, a second click on
    /// the same `row` soon after also does `accept`.
    Choice {
        row: usize,
        pick: Box<UiAction>,
        accept: Box<UiAction>,
    },
    DismissIntro,
    ToggleMenu,
    Preference(preferences_screen::Change),
    /// O keeps the changes, X undoes them.
    ClosePreferences(bool),
    /// Opens or closes the Map Scroll Speed list, and picks from it.
    ToggleScrollSpeeds,
    PickScrollSpeed(preferences_screen::Change),
    MenuPage(MenuPage),
    Confirmed(AppRequest),
    SaveGame,
    LoadGame,
    ActionPage(usize),
    /// Arms the go-to order.
    BeginGoto,
    Sentry,
    /// Selects the units on this tile that can march together, or only
    /// those of the selected type, and arms the go-to order.
    SelectStack(bool),
    /// The previous or next of the player's cities; 0 shows the current one.
    CycleCity(i32),
    /// The previous or next unit; 0 centres on the selected one.
    CycleUnit(i32),
    EndTurn,
    ToggleSpaceship,
    ToggleSpaceRace,
    LaunchSpaceship,
    /// Sets the science, tax and luxury split from a rate slider.
    SetRates([i32; 3]),
    /// A rate slider's track: the same order as `SetRates`, but it also follows
    /// the pointer while the button is held (see `follows_held_pointer`).
    DragRates([i32; 3]),
    CityGovernorPage,
    /// Opens the City Governor popup's list on a row, or shuts it.
    GovernorList(Option<(crate::sim::GovernorSetting, bool)>),
    GovernorChoice(Box<city_manager::GovernorDraft>),
    GovernorTab(bool),
    /// Ticks "Default Setting for New Cities".
    GovernorDefault,
    /// The popup's O (true) or X.
    CloseGovernor(bool),
    WorkCityTile(CityId, i32, i32),
    HomeCity,
    BoardOrDeboard,
    UnloadAll,
    Disband(Option<CityId>),
    BeginNuclearStrike,
    BeginConnect,
    ConnectTo(i32, i32),
    BeginPatrol,
    PatrolTo(i32, i32),
    CompleteProduction(CityId),
    FormArmy,
    StartAgeOfScience,
    JoinCity(CityId),
    Airlift(CityId),
    AirliftToAirfield(i32, i32),
    BeginParadrop,
    ParadropTo(i32, i32),
    BeginCaptureUnits,
    CaptureUnitsTo(i32, i32),
    BeginBombard,
    BeginAutoBombard,
    BeginPrecisionBombard,
    BeginAutoPrecisionBombard,
    AirSuperiority,
    BeginRebase,
    RebaseTo(i32, i32),
    BeginRecon,
    ReconTo(i32, i32),
    CancelUnitOrder,
    BombardTo(i32, i32),
    NuclearStrikeTo(i32, i32),
    UpgradeUnit(UnitKind, i32),
    ToggleGovernment,
    ToggleCityList,
    OpenListedCity(CityId),
    ToggleUnitList,
    ToggleCultureList,
    ShowCityCulture(CityId),
    ToggleForeignList,
    ToggleDemographics,
    CloseVerdict,
    CloseRanking,
    SavesPick(usize),
    SavesStep(i32),
    SavesScroll(i32),
    SavesAccept,
    SavesCancel,
    ToggleStandings,
    ShowStandings(StandingsPage),
    ToggleStandingsMenu,
    ElectionChoice(usize),
    CaptureChoice(usize),
    AnswerCapture(bool),
    OutbreakChoice(usize),
    /// Close the disease report, going to the city when true.
    AnswerOutbreak(bool),
    CloseCelebration,
    /// Close the popup that ends a game, going on to its picture.
    CloseEndGame,
    CloseCityNotice,
    /// The round button picked in a city notice that offers a choice.
    CityNoticeChoice(usize),
    /// Picks an answer in the open question before an action.
    ConfirmChoice(usize),
    /// Answers the open question before an action.
    AnswerConfirm,
    /// The round button picked in an advisor's question.
    PromptChoice(usize),
    /// Open or close the question's pull-down.
    TogglePromptList,
    /// Pick an entry of the question's pull-down.
    PickPromptOption(usize),
    AnswerPrompt,
    PickEraChoice(usize),
    AcceptEraSplash,
    CloseEraSplash,
    CloseWonderSplash,
    ZoomToWonderCity,
    HoldElection(bool),
    CastVote(Option<usize>),
    CloseElection,
    ToggleTradeList,
    TradeScroll(usize, bool),
    /// A plain click on a portrait: talks with a rival who will hold them.
    ForeignClick(usize),
    /// Shift-click: add or drop a leader whose lines are shown.
    PickForeignLeader(usize),
    /// Shift-right-click: seat another leader in this one's place.
    SwapForeignSeat(usize),
    ForeignPage(usize),
    ToggleForeignFilter(usize),
    SetForeignFilters(bool),
    ForeignTab(ForeignTab),
    ToggleForeignDeals,
    SelectListedUnit(UnitId, i32, i32),
    ShowRivalArmy(usize),
    /// Puts this row first in one side of the Military Advisor.
    ScrollUnitList(usize, usize),
    ToggleReligion,
    ReligionCity(usize),
    ReligionFoundingChoice,
    ReligionFaith,
    ReligionPolicy(crate::sim::FaithPolicy),
    FoundReligion,
    ConfirmReligion,

    ToggleDiplomacy,
    ToggleEspionage,
    /// The shield on a city's banner: that civilization is already chosen.
    OpenEspionageFor(usize),
    EspionageOpponent(usize),
    /// Spy missions rather than diplomatic ones.
    EspionageType(bool),
    EspionageMission(EspionageMission),
    EspionageCity(CityId),
    EspionageRisk(EspionageRisk),
    /// The first row shown of the civilizations, or of the cities.
    EspionageRivalsFrom(usize),
    EspionageCitiesFrom(usize),
    ExecuteEspionage,
    CancelEspionage,
    OpenDiplomacyWith(usize),
    DiplomacyPage(diplomacy_screen::DiplomacyPage),
    DiplomacyGroup(usize, usize),
    DiplomacyScroll(usize, usize),
    DiplomacyAmount(Option<diplomacy_screen::Amount>),
    EditTreatyDraft(usize, TreatyOffer),
    ClearTable(usize),
    /// The foreign advisor's next remark on this leader.
    NextRemark(usize),
    AskPrice(usize, TreatyOffer),
    CancelDeal(DealId),
    ProposeTreaty(usize, TreatyOffer),
    DemandTreaty(usize, TreatyOffer),
    CancelPact(usize),
    ReleaseVassal(usize),
    DeclineOffer(usize),
    /// Whether our units leave this leader's land, as it demands.
    AnswerBorderDemand(usize, bool),
    /// Tells this leader to take its units off our land.
    DemandWithdrawal(usize),
    AcceptOffer(usize, TreatyOffer),
    ChangeGovernment(Government),
    Mobilize,
    CloseCity,
    /// The previous or next city's screen.
    ViewCity(i32),
    /// Moves one specialist on to the next job.
    CycleSpecialist(CityId, usize),
    AskSellBuilding(Building),
    SelectUnit(UnitId),
    FoundCity,
    Road,
    Irrigate,
    TerrainWork(WorkKind),
    Mine,
    Colony,
    Fortify,
    Wait,
    /// Dismiss the unit for the rest of the turn without giving it an order.
    /// Not yet bound to a button or key; remove the allow once it is.
    #[allow(dead_code)]
    Skip,
    Automate,
    Produce(Production),
    RushProduction(CityId),
    DraftCitizen(CityId),
    CityBuildingsPage(usize),
    WorklistPage(Option<usize>),
    QueuedPage(usize),
    GovernmentChoice(usize),
    Revolt,
    EditWorklist(CityId, WorklistEdit),
    OpenResearch,
    CloseResearch,
    ResearchAge(usize),
    ResearchGoal(Tech),
    SelectUnitStack(Vec<UnitId>),
    SelectSameUnitType(Vec<UnitId>),
    ShowCityInfo(CityId),
    AbandonCity(CityId),
    ShowTerrainInfo,
    /// Opens the map menu's Change production submenu.
    OpenBuildMenu,
    ChangeProduction(CityId, Production),
    WakeUnit(UnitId),
    FortifyUnits(Vec<UnitId>),
}

impl UiAction {
    /// Whether holding the mouse button over this control keeps repeating it.
    /// Only a slider's track does, since it names a place rather than a step:
    /// a plus or minus button held down would otherwise step every frame.
    pub(super) fn follows_held_pointer(&self) -> bool {
        matches!(self, UiAction::DragRates(_))
    }
}

impl UiAction {
    /// The menu and sound stay usable while a turn runs or plays out, or the
    /// game is over.
    pub(super) fn stays_usable(&self) -> bool {
        matches!(
            self,
            UiAction::ToggleMenu
                | UiAction::MenuPage(_)
                | UiAction::Confirmed(_)
                | UiAction::Preference(_)
                | UiAction::ClosePreferences(_)
                | UiAction::ToggleScrollSpeeds
                | UiAction::PickScrollSpeed(_)
                | UiAction::ElectionChoice(_)
                | UiAction::CloseElection
                | UiAction::CloseEndGame
                | UiAction::CloseVerdict
                | UiAction::CloseRanking
                | UiAction::SavesPick(_)
                | UiAction::SavesStep(_)
                | UiAction::SavesScroll(_)
                | UiAction::SavesAccept
                | UiAction::SavesCancel
        )
    }
}

impl Game {
    /// The screen as it opens on `target`: at the table if they have an offer.
    pub(super) fn meeting_with(&self, target: Option<usize>) -> diplomacy_screen::DiplomacyState {
        let offering = target.is_some_and(|owner| {
            self.sim
                .diplomacy_meeting_view(owner, None)
                .is_some_and(|view| view.ai_offer.is_some())
        });
        let page = if offering {
            diplomacy_screen::DiplomacyPage::Table
        } else {
            Default::default()
        };
        diplomacy_screen::DiplomacyState::opened(target, page)
    }

    /// Leaving the talk answers a demand about our borders. A warning costs
    /// nothing; to the last one it means war, which is asked first (`0x517a25`).
    /// A demand for tribute is refused. Returns whether that question keeps the talk open.
    pub(super) fn answering_demand(&mut self) -> bool {
        if self.screens.overlay != Overlay::Diplomacy {
            return false;
        }
        let Some(owner) = self.screens.diplomacy.target else {
            return false;
        };
        if self.sim.demands_tribute(owner) {
            self.sim.apply(Command::DeclineOffer(owner));
        }
        match self.sim.border_demand(owner) {
            Some(BorderDemand::Final) => {
                self.ask_to_refuse_border_demand(owner);
                true
            }
            Some(BorderDemand::Warning) => {
                self.sim.apply(Command::AnswerBorderDemand(owner, false));
                false
            }
            None => false,
        }
    }

    /// Puts `offer` on the table and asks the advisor about it.
    pub(super) fn set_table(&mut self, owner: usize, offer: TreatyOffer) {
        self.screens.diplomacy.target = Some(owner);
        self.screens.diplomacy.amount = None;
        self.screens.diplomacy.feedback = None;
        self.screens.diplomacy.verdict = (offer.pact.is_some() || offer.bundled())
            .then(|| self.sim.deal_verdict_view(owner, &offer));
        self.screens.diplomacy.draft = Some((owner, offer));
    }

    /// Enters `mode` when the selected unit offers it, replacing any other
    /// targeting mode; an unavailable action leaves plain tile selection.
    fn begin_targeting(
        &mut self,
        mode: TargetingMode,
        available: impl FnOnce(&crate::sim::UnitActionView) -> bool,
    ) {
        let available = self
            .play
            .selection
            .unit
            .and_then(|id| self.sim.unit_action_view(id))
            .is_some_and(|view| available(&view));
        self.play.targeting = mode.when(available);
    }

    /// Leaves `mode` once its target was chosen; another active mode stays.
    fn end_targeting(&mut self, mode: TargetingMode) {
        if self.play.targeting == mode {
            self.play.targeting = TargetingMode::None;
        }
    }

    /// Whether `action` does anything just now.
    pub(super) fn accepts(&self, action: &UiAction) -> bool {
        let always = action.stays_usable();
        if (self.turn_busy() && !always) || self.play.city_panel.pending_city_view.is_some() {
            return false;
        }
        !self.sim.is_over() || always || matches!(action, UiAction::EndTurn | UiAction::LoadGame)
    }

    pub(crate) fn perform_action(&mut self, action: UiAction) {
        if let UiAction::Choice { row, pick, accept } = action {
            let now = macroquad::prelude::get_time();
            let again = self
                .presentation
                .ceremonies
                .last_choice
                .is_some_and(|(at, last)| last == row && now - at < DOUBLE_CLICK_SECONDS);
            self.perform_action(*pick);
            if again {
                self.presentation.ceremonies.last_choice = None;
                self.perform_action(*accept);
            } else {
                self.presentation.ceremonies.last_choice = Some((now, row));
            }
            return;
        }
        self.sync_build_preferences();
        if !self.accepts(&action) {
            return;
        }
        let active = self.play.selection.unit;
        let had_moves = active.is_some_and(|id| self.has_moves_left(id));
        self.dispatch_action(action);
        // An order that spent the active unit's last move hands the focus on.
        if had_moves
            && let Some(id) = active
            && self.play.selection.unit == Some(id)
            && !self.has_moves_left(id)
        {
            self.select_next_unit();
        }
    }

    fn dispatch_action(&mut self, action: UiAction) {
        match action {
            // Menus, preferences, saves, and the city governor.
            // `perform_action` unpacks a choice before it gets here.
            UiAction::BlockMapClick | UiAction::Choice { .. } => {}
            UiAction::DismissIntro => self.screens.overlay.close(Overlay::Intro),
            UiAction::ToggleMenu => {
                self.screens.overlay.toggle(Overlay::Menu);
                self.shell.menu_page = MenuPage::Main;
            }
            UiAction::MenuPage(page) => {
                if page == MenuPage::Preferences {
                    self.shell.preferences_before = self.shell.preferences;
                }
                self.screens.overlay = Overlay::Menu;
                self.shell.menu_page = page;
            }
            UiAction::Confirmed(request) => {
                self.screens.overlay.close(Overlay::Menu);
                if request == AppRequest::Retire {
                    self.sim.apply(Command::Retire);
                } else {
                    self.shell.app_request = Some(request);
                }
            }
            UiAction::SaveGame => self.open_save_dialog(),
            UiAction::LoadGame => self.open_load_dialog(),
            UiAction::SavesPick(_)
            | UiAction::SavesStep(_)
            | UiAction::SavesScroll(_)
            | UiAction::SavesAccept
            | UiAction::SavesCancel => self.use_save_dialog(action),
            UiAction::Preference(change) => self.shell.preferences.apply(change),
            UiAction::ToggleScrollSpeeds => {
                self.shell.scroll_speeds_open = !self.shell.scroll_speeds_open;
            }
            UiAction::PickScrollSpeed(change) => {
                self.shell.preferences.apply(change);
                self.shell.scroll_speeds_open = false;
            }
            UiAction::ClosePreferences(keep) => {
                self.shell.scroll_speeds_open = false;
                if !keep {
                    self.shell.preferences = self.shell.preferences_before;
                }
                self.screens.overlay.close(Overlay::Menu);
            }
            UiAction::SetRates(rates) | UiAction::DragRates(rates) => {
                if let Some(split) = EconomicRates::from_array(rates) {
                    self.sim.apply(Command::set_rates(split));
                }
            }
            UiAction::CityGovernorPage => {
                self.play.city_panel.governor_draft = self
                    .play
                    .selection
                    .city
                    .and_then(|id| self.sim.city_manager_view(id))
                    .map(|city| city_manager::GovernorDraft::new(city.sheet));
            }
            UiAction::GovernorList(row) => {
                if let Some(draft) = &mut self.play.city_panel.governor_draft {
                    draft.open = row;
                }
            }
            UiAction::GovernorChoice(draft) => self.play.city_panel.governor_draft = Some(*draft),
            UiAction::GovernorTab(production) => {
                if let Some(draft) = &mut self.play.city_panel.governor_draft {
                    draft.production_page = production;
                    draft.open = None;
                }
            }
            UiAction::GovernorDefault => {
                if let Some(draft) = &mut self.play.city_panel.governor_draft {
                    draft.default_for_new = !draft.default_for_new;
                }
            }
            UiAction::CloseGovernor(accept) => {
                if let Some(draft) = self.play.city_panel.governor_draft.take()
                    && accept
                    && let Some(city_id) = self.play.selection.city
                {
                    self.sim.apply(Command::OrderGovernor {
                        city_id,
                        values: draft.values,
                        scopes: draft.scopes,
                        default_for_new: draft.default_for_new,
                    });
                }
            }

            // Unit orders and terrain work.
            UiAction::WorkCityTile(city, x, y) => {
                let change = Command::WorkCityTile {
                    city_id: city,
                    x,
                    y,
                };
                self.citizens_by_hand(city, vec![change]);
            }
            UiAction::Disband(city) => {
                if let Some(id) = self.play.selection.unit {
                    self.ask_to_disband(id, city);
                }
            }
            UiAction::UpgradeUnit(target, price) => {
                if let Some(id) = self.play.selection.unit {
                    self.ask_to_upgrade(id, target, price);
                }
            }
            UiAction::FormArmy => {
                if let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::FormArmy(id))
                {
                    self.select_next_unit();
                }
            }
            UiAction::StartAgeOfScience => {
                if let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::StartAgeOfScience(id))
                {
                    self.select_next_unit();
                }
            }
            UiAction::CompleteProduction(city) => {
                if let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::CompleteProduction {
                        unit_id: id,
                        city_id: city,
                    })
                {
                    self.select_next_unit();
                }
            }
            UiAction::CancelUnitOrder => {
                if let Some(id) = self.play.selection.unit {
                    self.sim.apply(Command::CancelOrder(id));
                }
            }
            UiAction::AirSuperiority => {
                if let Some(id) = self.play.selection.unit {
                    self.sim.apply(Command::AirSuperiority(id));
                }
            }
            UiAction::Airlift(city) => {
                if let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::Airlift(id, city))
                    && let Some(unit) = self.sim.unit_action_view(id)
                {
                    self.focus_camera_on(unit.x, unit.y);
                }
            }
            UiAction::AirliftToAirfield(x, y) => {
                if let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::AirliftToAirfield(id, x, y))
                {
                    self.focus_camera_on(x, y);
                }
            }
            UiAction::JoinCity(city) => {
                if let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::JoinCity {
                        unit_id: id,
                        city_id: city,
                    })
                {
                    self.select_next_unit();
                }
            }
            UiAction::BoardOrDeboard => {
                if let Some(id) = self.play.selection.unit {
                    self.sim.apply(Command::BoardOrDeboard(id));
                }
            }
            UiAction::UnloadAll => {
                if let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::UnloadAll(id))
                {
                    self.select_next_unit();
                }
            }
            UiAction::HomeCity => {
                if let Some(id) = self.play.selection.unit {
                    self.sim.apply(Command::HomeCity(id));
                }
            }
            UiAction::FoundCity => {
                if let Some(id) = self.play.selection.unit {
                    self.found_city(id);
                }
            }
            UiAction::Road => {
                if let Some(id) = self.play.selection.unit
                    && let Some(view) = self.sim.unit_action_view(id)
                {
                    self.order_work(id, view.road_work);
                }
            }
            UiAction::Irrigate => {
                if let Some(id) = self.play.selection.unit
                    && let Some(view) = self.sim.unit_action_view(id)
                {
                    self.order_work(id, view.irrigation_work);
                }
            }
            UiAction::TerrainWork(kind) => {
                if let Some(id) = self.play.selection.unit {
                    self.order_work(id, kind);
                }
            }
            UiAction::Colony => {
                if let Some(id) = self.play.selection.unit {
                    self.order_work(id, WorkKind::Colony);
                }
            }
            UiAction::Mine => {
                if let Some(id) = self.play.selection.unit
                    && let Some(view) = self.sim.unit_action_view(id)
                {
                    self.order_work(id, view.mine_work);
                }
            }
            UiAction::Fortify => {
                if let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::Fortify(id))
                {
                    self.select_next_unit();
                }
            }
            UiAction::Automate => {
                if let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::Automate(id))
                    // Automation acts at once and takes the unit out of the cycle.
                    && !self.sim.selectable_unit_ids_view().any(|unit| unit == id)
                {
                    self.select_next_unit();
                }
            }

            // Targeted orders: begin a targeting mode and apply it to the clicked tile.
            UiAction::BeginParadrop => {
                self.begin_targeting(TargetingMode::Paradrop, |view| view.paradrop);
            }
            UiAction::ParadropTo(x, y) => {
                if self.play.targeting == TargetingMode::Paradrop
                    && let Some(id) = self.play.selection.unit
                {
                    self.move_selected(Command::Paradrop(id, x, y), id);
                }
                self.end_targeting(TargetingMode::Paradrop);
            }
            UiAction::BeginCaptureUnits => {
                self.begin_targeting(TargetingMode::CaptureUnits, |view| view.capture_units);
            }
            UiAction::CaptureUnitsTo(x, y) => {
                if self.play.targeting == TargetingMode::CaptureUnits
                    && let Some(id) = self.play.selection.unit
                {
                    self.move_selected(Command::CaptureUnits(id, x, y), id);
                }
                self.end_targeting(TargetingMode::CaptureUnits);
            }
            UiAction::BeginBombard => self.begin_bombard(false, false),
            UiAction::BeginAutoBombard => self.begin_bombard(false, true),
            UiAction::BeginPrecisionBombard => self.begin_bombard(true, false),
            UiAction::BeginAutoPrecisionBombard => self.begin_bombard(true, true),
            UiAction::BombardTo(x, y) => self.bombard_to(x, y),
            UiAction::BeginRebase => {
                self.begin_targeting(TargetingMode::Rebase, |view| view.rebase);
            }
            UiAction::RebaseTo(x, y) => {
                if self.play.targeting == TargetingMode::Rebase
                    && let Some(id) = self.play.selection.unit
                    && self.move_selected(Command::Rebase(id, x, y), id)
                {
                    self.focus_camera_on(x, y);
                }
                self.end_targeting(TargetingMode::Rebase);
            }
            UiAction::BeginRecon => {
                self.begin_targeting(TargetingMode::Recon, |view| view.recon);
            }
            UiAction::ReconTo(x, y) => {
                if self.play.targeting == TargetingMode::Recon
                    && let Some(id) = self.play.selection.unit
                {
                    self.move_selected(Command::Recon(id, x, y), id);
                }
                self.end_targeting(TargetingMode::Recon);
            }
            UiAction::NuclearStrikeTo(x, y) => {
                if self.play.targeting == TargetingMode::NuclearStrike
                    && let Some(id) = self.play.selection.unit
                    && self.sim.apply(Command::NuclearStrike(id, x, y))
                {
                    self.select_next_unit();
                }
                self.end_targeting(TargetingMode::NuclearStrike);
            }
            UiAction::BeginNuclearStrike => {
                self.begin_targeting(TargetingMode::NuclearStrike, |view| view.nuclear_strike);
            }
            UiAction::BeginConnect => {
                self.begin_targeting(TargetingMode::Connect, |view| view.can_connect);
            }
            UiAction::ConnectTo(x, y) => {
                if self.play.targeting == TargetingMode::Connect
                    && let Some(id) = self.play.selection.unit
                    && self.move_selected(Command::Connect(id, x, y), id)
                {
                    self.select_next_unit();
                }
                self.end_targeting(TargetingMode::Connect);
            }
            UiAction::BeginPatrol => {
                self.begin_targeting(TargetingMode::Patrol, |view| view.can_patrol);
            }
            UiAction::PatrolTo(x, y) => {
                if self.play.targeting == TargetingMode::Patrol
                    && let Some(id) = self.play.selection.unit
                    && self.move_selected(Command::Patrol(id, x, y), id)
                {
                    self.select_next_unit();
                }
                self.end_targeting(TargetingMode::Patrol);
            }

            // Unit selection, cycling, the spaceship, and turn end.
            UiAction::ToggleSpaceship => {
                self.screens.spaceship.race_shown = false;
                self.screens.overlay.toggle(Overlay::Spaceship);
            }
            UiAction::ToggleSpaceRace => {
                self.screens.spaceship.race_shown = !self.screens.spaceship.race_shown
            }
            UiAction::LaunchSpaceship => {
                if self.sim.apply(Command::LaunchSpaceship(HUMAN)) {
                    self.screens.overlay = Overlay::None;
                }
            }
            UiAction::EndTurn => self.start_background_turn(),
            UiAction::CloseCity => {
                self.play.selection.city = None;
            }
            UiAction::SelectUnit(id) => {
                if self
                    .sim
                    .unit_action_view(id)
                    .is_some_and(|unit| unit.owner == HUMAN)
                {
                    self.select_unit_group(vec![id], Some(id));
                }
            }
            UiAction::ShowTerrainInfo => {
                if let Some(menu) = &mut self.play.stack_menu {
                    menu.terrain_info = true;
                }
            }
            UiAction::OpenBuildMenu => {
                if let Some(menu) = &mut self.play.stack_menu {
                    menu.builds.get_or_insert(0);
                }
            }
            UiAction::ChangeProduction(city_id, target) => {
                self.play.stack_menu = None;
                self.ask_to_switch(city_id, target);
            }
            UiAction::WakeUnit(id) => {
                self.sim.apply(Command::Wake(id));
                self.select_unit_group(vec![id], Some(id));
            }
            UiAction::FortifyUnits(ids) => {
                for id in ids {
                    self.sim.apply(Command::Fortify(id));
                }
                self.play.stack_menu = None;
                self.select_next_unit();
            }
            UiAction::ShowCityInfo(city_id) => {
                self.show_city_info(city_id);
            }
            UiAction::AbandonCity(city_id) => {
                self.play.stack_menu = None;
                self.ask_to_abandon(city_id);
            }
            UiAction::SelectUnitStack(ids) => {
                self.select_unit_group(ids, None);
            }
            UiAction::SelectSameUnitType(ids) => {
                let active = self.play.selection.unit.filter(|id| ids.contains(id));
                self.select_unit_group(ids, active);
            }
            UiAction::BeginGoto => self.toggle_goto(),
            UiAction::Sentry => self.sentry_selected_unit(),
            UiAction::SelectStack(same_type) => self.select_stack(same_type),
            UiAction::CycleCity(step) => self.cycle_city(step),
            UiAction::CycleUnit(step) => self.cycle_unit(step),
            UiAction::Wait => {
                self.wait_selected_unit();
            }
            UiAction::Skip => self.skip_selected_unit(),

            // The city screen, worklists, and purchases.
            UiAction::DraftCitizen(id) => {
                self.sim.apply(Command::Draft(id));
            }
            UiAction::RushProduction(id) => {
                self.ask_to_rush(id);
            }
            UiAction::Produce(kind) => {
                if let Some(id) = self.play.selection.city {
                    self.ask_to_switch(id, kind);
                }
            }
            UiAction::ActionPage(page) => self.play.action_page = page,
            UiAction::CityBuildingsPage(page) => self.play.city_panel.buildings_page = page,
            UiAction::ViewCity(step) => {
                self.play.city_panel.queued_first = 0;
                self.play.selection.viewed_city = self.play.selection.city;
                self.cycle_city(step);
                if let Some(id) = self.play.selection.viewed_city {
                    self.show_city_info(id);
                }
            }
            UiAction::CycleSpecialist(id, job) => {
                // Back to the land first, so that the new job takes them off it.
                let next = self.sim.next_specialist(HUMAN, job);
                let change = [(job, -1), (next, 1)]
                    .into_iter()
                    .map(|(index, delta)| Command::Specialist {
                        city_id: id,
                        index,
                        delta,
                    })
                    .collect();
                self.citizens_by_hand(id, change);
            }
            UiAction::AskSellBuilding(building) => {
                if let Some(city) = self.play.selection.city {
                    self.ask_to_sell(city, building);
                }
            }
            UiAction::WorklistPage(page) => self.play.city_panel.worklist_page = page,
            UiAction::QueuedPage(first) => self.play.city_panel.queued_first = first,
            UiAction::EditWorklist(id, edit) => {
                // Show what was just added.
                if matches!(edit, crate::sim::WorklistEdit::Append(_)) {
                    self.play.city_panel.queued_first = usize::MAX;
                }
                self.sim.apply(Command::EditWorklist { city_id: id, edit });
            }

            // Espionage and the diplomacy screen.
            UiAction::ToggleDiplomacy if self.answering_demand() => {}
            UiAction::ToggleDiplomacy => {
                self.screens.overlay.toggle(Overlay::Diplomacy);
                let target = self.first_leader();
                self.screens.diplomacy = self.meeting_with(target);
            }
            UiAction::ToggleEspionage => {
                self.screens.overlay.toggle(Overlay::Espionage);
                self.screens.espionage.reset();
            }
            UiAction::OpenEspionageFor(owner) => {
                self.screens.overlay = Overlay::Espionage;
                self.screens.espionage.reset();
                if owner != HUMAN {
                    self.screens.espionage.pick(owner);
                }
            }
            UiAction::EspionageOpponent(owner) => self.screens.espionage.pick(owner),
            UiAction::EspionageType(spy) => {
                self.screens.espionage.spy = spy;
                self.screens.espionage.drop_mission();
            }
            UiAction::EspionageMission(mission) => {
                self.screens.espionage.drop_mission();
                self.screens.espionage.mission = Some(mission);
            }
            UiAction::EspionageCity(city) => self.screens.espionage.city = Some(city),
            UiAction::EspionageRisk(risk) => self.screens.espionage.risk = Some(risk),
            UiAction::EspionageRivalsFrom(row) => self.screens.espionage.rivals_from = row,
            UiAction::EspionageCitiesFrom(row) => self.screens.espionage.cities_from = row,
            UiAction::ExecuteEspionage => self.execute_espionage(),
            UiAction::CancelEspionage => self.screens.espionage.drop_mission(),
            UiAction::OpenDiplomacyWith(owner) => {
                self.screens.overlay = Overlay::Diplomacy;
                self.screens.diplomacy = self.meeting_with(Some(owner));
            }
            UiAction::DiplomacyPage(page) => {
                self.screens.diplomacy.page = page;
                self.screens.diplomacy.amount = None;
                self.screens.diplomacy.scroll = [0; 4];
            }
            UiAction::DiplomacyGroup(side, group) => {
                let open = &mut self.screens.diplomacy.open[side];
                *open = (*open != Some(group)).then_some(group);
                self.screens.diplomacy.scroll[side] = 0;
            }
            UiAction::DiplomacyScroll(list, first) => self.screens.diplomacy.scroll[list] = first,
            UiAction::DiplomacyAmount(amount) => self.screens.diplomacy.amount = amount,
            UiAction::EditTreatyDraft(owner, offer) => self.edit_treaty_draft(owner, offer),
            UiAction::NextRemark(owner) => {
                let remark = &mut self.screens.diplomacy.remark;
                *remark = Some(match *remark {
                    Some((shown, step)) if shown == owner => (owner, step + 1),
                    _ => (owner, 1),
                });
            }
            UiAction::ClearTable(owner) => {
                self.screens.diplomacy.page = diplomacy_screen::DiplomacyPage::Table;
                self.set_table(owner, TreatyOffer::default());
            }
            UiAction::AskPrice(owner, wanted) => {
                let war = self.sim.pact(HUMAN, owner) == Pact::War;
                match self.sim.asking_price_view(owner, &wanted) {
                    Some(price) => {
                        self.set_table(owner, price);
                        self.screens.diplomacy.say(owner, Said::Price { war });
                    }
                    None => self.screens.diplomacy.say(owner, Said::NoPrice { war }),
                }
            }
            UiAction::CancelDeal(id) => {
                self.sim.apply(Command::cancel_deal(id));
                self.screens.diplomacy.scroll = [0; 4];
            }
            UiAction::ProposeTreaty(owner, offer) => self.propose_treaty(owner, offer),
            UiAction::DemandTreaty(owner, offer) => self.demand_treaty(owner, offer),
            UiAction::ReleaseVassal(other) => {
                self.sim.apply(Command::ReleaseVassal(other));
            }
            UiAction::CancelPact(other) => self.ask_to_declare_war(other),
            UiAction::AcceptOffer(other, offer) => {
                let accepted = self.sim.apply(Command::AcceptOffer(other, offer));
                self.screens.diplomacy.draft = None;
                self.screens.diplomacy.page = diplomacy_screen::DiplomacyPage::Talk;
                if accepted {
                    self.screens.diplomacy.say(other, Said::Thanks);
                }
            }
            UiAction::AnswerBorderDemand(other, leave) => {
                let last = self.sim.border_demand(other) == Some(BorderDemand::Final);
                self.sim.apply(Command::AnswerBorderDemand(other, leave));
                self.screens
                    .diplomacy
                    .say(other, if last { Said::Overlooks } else { Said::Trusts });
            }
            UiAction::DemandWithdrawal(other) => {
                let said = if self.sim.border_complaint(other) != Some(BorderDemand::Final) {
                    // A first request gets a promise, and nothing more.
                    self.screens.diplomacy.warned = Some(other);
                    Some(Said::WillRetreat)
                } else {
                    let left = self.sim.apply(Command::DemandWithdrawal(other));
                    left.then_some(Said::Returned)
                };
                match said {
                    Some(said) => self.screens.diplomacy.say(other, said),
                    // They chose war, and greet us as enemies do.
                    None => self.screens.diplomacy.feedback = None,
                }
            }
            UiAction::DeclineOffer(other) => {
                self.sim.apply(Command::DeclineOffer(other));
                self.screens.diplomacy.draft = None;
                self.screens.diplomacy.page = diplomacy_screen::DiplomacyPage::Talk;
                self.screens.diplomacy.say(other, Said::Declined);
            }

            // Religion, government, and advisor lists.
            UiAction::ToggleReligion => {
                self.screens.overlay.toggle(Overlay::Religion);
                self.screens.religion.draft = None;
                self.screens.religion.feedback.clear();
            }
            UiAction::ReligionCity(index) => self.screens.religion.city = index,
            UiAction::ReligionFoundingChoice => {
                self.screens.religion.choice = (self.screens.religion.choice + 1)
                    % self.sim.religion_management_view().founding.len()
            }
            UiAction::ReligionFaith => self.cycle_religion_faith(),
            UiAction::ReligionPolicy(policy) => {
                let view = self.sim.religion_management_view();
                self.screens.religion.draft = Some((
                    self.screens
                        .religion
                        .draft
                        .map_or(view.current.declared, |x| x.0),
                    policy,
                ));
            }
            UiAction::FoundReligion => self.found_religion(),
            UiAction::ConfirmReligion => self.confirm_religion(),
            UiAction::ToggleGovernment => self.screens.overlay.toggle(Overlay::Government),
            UiAction::GovernmentChoice(index) => self.screens.government_choice = index,
            UiAction::Revolt => {
                self.sim.apply(Command::Revolution);
                self.screens.overlay = Overlay::None;
            }
            UiAction::ToggleCityList => {
                self.screens.overlay.toggle(Overlay::Cities);
                self.play.pointer.dragging = false;
                self.screens.lists.city_scroll = 0;
            }
            UiAction::ToggleUnitList => {
                self.screens.overlay.toggle(Overlay::Units);
                self.play.pointer.dragging = false;
                self.screens.lists.unit_scroll = [0; 2];
            }
            UiAction::ToggleCultureList => {
                self.screens.overlay.toggle(Overlay::Culture);
                self.play.pointer.dragging = false;
                self.screens.lists.culture_scroll = [0; 2];
            }
            UiAction::ToggleTradeList => {
                self.screens.overlay.toggle(Overlay::Trade);
                self.play.pointer.dragging = false;
                self.screens.lists.trade_scroll = [0; 3];
            }

            // Dialogs, rankings, foreign lists, and research.
            UiAction::TradeScroll(column, up) => self.step_trade_list(column, up),
            UiAction::ElectionChoice(index) => self.presentation.ceremonies.election_choice = index,
            UiAction::CaptureChoice(index) => self.presentation.ceremonies.capture_choice = index,
            UiAction::OutbreakChoice(index) => self.presentation.ceremonies.outbreak_choice = index,
            UiAction::PickEraChoice(choice) => self.pick_era_choice(choice),
            UiAction::AcceptEraSplash => self.close_era_splash(true),
            UiAction::CloseEraSplash => self.close_era_splash(false),
            UiAction::CloseWonderSplash => self.close_wonder_splash(false),
            UiAction::ZoomToWonderCity => self.close_wonder_splash(true),
            UiAction::CloseCelebration => {
                self.presentation.ceremonies.celebrations.pop_front();
                self.screens.overlay.close(Overlay::Celebration);
            }
            UiAction::PromptChoice(index) => self.presentation.ceremonies.prompt.choice = index,
            UiAction::TogglePromptList => self.toggle_prompt_list(),
            UiAction::PickPromptOption(index) => self.pick_prompt_option(index),
            UiAction::AnswerPrompt => self.answer_prompt(),
            UiAction::CloseCityNotice => self.close_city_notice(),
            UiAction::CityNoticeChoice(index) => {
                self.presentation.ceremonies.city_notice_choice = index;
            }
            UiAction::ConfirmChoice(index) => self.presentation.ceremonies.confirm_choice = index,
            UiAction::AnswerConfirm => self.answer_confirm(),
            UiAction::AnswerOutbreak(zoom) => {
                let outbreak = self.sim.outbreak();
                self.sim.apply(Command::DismissOutbreak);
                self.screens.overlay.close(Overlay::Outbreak);
                if zoom && let Some(outbreak) = outbreak {
                    self.show_city_info(outbreak.city_id);
                }
            }
            UiAction::AnswerCapture(raze) => {
                // The second choice razes a captured city and rebuffs one that
                // wants to join us.
                let captured = self.sim.capture_decision().is_some();
                self.sim.apply(if captured {
                    Command::AnswerCapture(raze)
                } else {
                    Command::AnswerConversion(!raze)
                });
                self.screens.overlay.close(Overlay::Capture);
            }
            UiAction::HoldElection(hold) => {
                self.sim.apply(Command::HoldElection(hold));
                self.screens.overlay.close(Overlay::Election);
            }
            UiAction::CastVote(choice) => {
                self.sim.apply(Command::Vote(choice));
                self.screens.overlay.close(Overlay::Election);
            }
            UiAction::CloseElection => {
                self.presentation.ceremonies.election_seen =
                    self.sim.last_election().map(|election| election.turn);
                self.screens.overlay.close(Overlay::Election);
            }
            UiAction::CloseEndGame => {
                self.screens.overlay.close(Overlay::EndGame);
                self.presentation.ceremonies.end_game_seen = true;
            }
            UiAction::CloseVerdict => {
                self.screens.overlay.close(Overlay::Verdict);
                self.presentation.ceremonies.verdict_seen = true;
            }
            UiAction::CloseRanking => {
                self.screens.overlay.close(Overlay::Ranking);
                self.presentation.ceremonies.ranking_seen = true;
                self.shell.app_request = Some(AppRequest::MainMenu);
            }
            UiAction::ToggleDemographics => self.screens.overlay.toggle(Overlay::Demographics),
            UiAction::ToggleStandings => {
                self.screens.overlay.toggle(Overlay::Standings);
                self.play.pointer.dragging = false;
                self.screens.standings_page = StandingsPage::Score;
                self.screens.standings_menu = false;
            }
            UiAction::ShowStandings(page) => {
                self.screens.standings_page = page;
                self.screens.standings_menu = false;
            }
            UiAction::ToggleStandingsMenu => {
                self.screens.standings_menu = !self.screens.standings_menu
            }
            UiAction::ToggleForeignList => {
                self.screens.overlay.toggle(Overlay::Foreign);
                self.play.pointer.dragging = false;
                self.screens.foreign.picked.clear();
                self.screens.foreign.seats.clear();
                self.screens.foreign.page = 0;
                self.screens.foreign.tab = ForeignTab::Treaties;
            }
            UiAction::ForeignClick(owner) => self.click_foreign_leader(owner),
            UiAction::PickForeignLeader(owner) => self.pick_foreign_leader(owner),
            UiAction::SwapForeignSeat(owner) => self.swap_foreign_seat(owner),
            UiAction::ForeignPage(page) => {
                self.screens.foreign.page = page;
                self.screens.foreign.seats.clear();
            }
            UiAction::ToggleForeignFilter(kind) => {
                self.screens.foreign.filters[kind] = !self.screens.foreign.filters[kind];
            }
            UiAction::SetForeignFilters(on) => self.screens.foreign.filters = [on; 6],
            UiAction::ForeignTab(tab) => self.screens.foreign.tab = tab,
            UiAction::ToggleForeignDeals => {
                self.screens.foreign.deal_lines = !self.screens.foreign.deal_lines
            }
            UiAction::ShowCityCulture(city_id) => {
                self.screens.lists.culture_city = Some(city_id);
                self.screens.lists.culture_scroll[1] = 0;
            }
            UiAction::SelectListedUnit(id, x, y) => {
                self.screens.overlay = Overlay::None;
                // An order waiting for a target belongs to the unit left behind.
                self.play.targeting = TargetingMode::None;
                self.select_unit_group(vec![id], Some(id));
                self.focus_camera_on(x, y);
            }
            UiAction::ScrollUnitList(side, first) => self.screens.lists.unit_scroll[side] = first,
            UiAction::ShowRivalArmy(index) => {
                self.screens.lists.unit_rival = index;
                self.screens.lists.unit_scroll[1] = 0;
            }
            UiAction::OpenListedCity(city_id) => {
                self.screens.overlay = Overlay::None;
                self.show_city_info(city_id);
            }
            UiAction::ChangeGovernment(target) => {
                self.sim.apply(Command::Government(target));
                self.screens.government_choice = 0;
                self.screens.overlay = Overlay::None;
            }
            UiAction::Mobilize => {
                self.sim.apply(Command::Mobilize);
            }
            UiAction::OpenResearch => {
                self.screens.overlay = Overlay::Research;
                self.play.pointer.dragging = false;
                self.center_research();
            }
            UiAction::CloseResearch => self.screens.overlay.close(Overlay::Research),
            UiAction::ResearchAge(age) => {
                self.screens.research_screen.age = age;
                self.screens.research_screen.inspected = None;
            }
            UiAction::ResearchGoal(goal) => {
                self.screens.research_screen.inspected = Some(goal);
                self.sim.apply(Command::Research(goal));
            }
        }
    }

    fn begin_bombard(&mut self, precision: bool, auto: bool) {
        self.begin_targeting(TargetingMode::Bombard { precision, auto }, |view| {
            if precision {
                view.precision_bombard
            } else {
                view.bombard
            }
        });
    }

    fn bombard_to(&mut self, x: i32, y: i32) {
        if let TargetingMode::Bombard { precision, auto } = self.play.targeting {
            if let Some(id) = self.play.selection.unit {
                let command = match (precision, auto) {
                    (true, true) => Command::AutoPrecisionBombard(id, x, y),
                    (true, false) => Command::PrecisionBombard(id, x, y),
                    (false, true) => Command::AutoBombard(id, x, y),
                    (false, false) => Command::Bombard(id, x, y),
                };
                self.move_selected(command, id);
            }
            self.play.targeting = TargetingMode::None;
        }
    }

    fn execute_espionage(&mut self) {
        if let Some((owner, mission, city, risk)) = self
            .screens
            .espionage
            .order(&self.sim.espionage_rivals_view())
        {
            let outcome = self
                .sim
                .apply_with_outcome(Command::Espionage(owner, mission, city, risk));
            self.screens.espionage.report = outcome.notifications;
            self.screens.espionage.drop_mission();
        }
    }

    fn edit_treaty_draft(&mut self, owner: usize, offer: TreatyOffer) {
        let previous = self
            .screens
            .diplomacy
            .draft
            .as_ref()
            .filter(|(target, _)| *target == owner)
            .map(|(_, draft)| draft.clone())
            .or_else(|| {
                self.sim
                    .diplomacy_meeting_view(owner, None)
                    .map(|view| view.offer)
            });
        if let Some(previous) = previous {
            for side in 0..offer.terms.len() {
                for &city in offer.terms[side].cities() {
                    if !previous.terms[side].cities().contains(&city) {
                        self.sim.apply(Command::ShareTreatyCityMap(owner, city));
                    }
                }
            }
        }
        self.set_table(owner, offer);
    }

    fn demand_treaty(&mut self, owner: usize, offer: TreatyOffer) {
        let outcome = self
            .sim
            .apply_with_outcome(Command::DemandTreaty(owner, offer));
        if outcome.accepted {
            self.set_table(owner, TreatyOffer::default());
        }
        let said = if outcome.accepted {
            Said::Yielded
        } else {
            Said::Defied
        };
        self.screens.diplomacy.say(owner, said);
    }

    fn propose_treaty(&mut self, owner: usize, offer: TreatyOffer) {
        let war = self.sim.pact(HUMAN, owner) == Pact::War;
        let view = self.sim.diplomacy_meeting_view(owner, None);
        let distrusted =
            view.is_some_and(|view| view.distrusts_us) && offer.terms[HUMAN].has_per_turn();
        let verdict = self.sim.deal_verdict_view(owner, &offer);
        let vassalage = offer.vassalage.is_some();
        let gift = offer.pact.is_none() && offer.terms[1] == Default::default();
        let outcome = self
            .sim
            .apply_with_outcome(Command::ProposeTreaty(owner, offer));
        let accepted = outcome.accepted;
        let said = if vassalage {
            Said::Words(
                outcome
                    .notifications
                    .into_iter()
                    .last()
                    .unwrap_or_else(|| "The proposal could not be delivered.".to_owned()),
            )
        } else if accepted && gift {
            Said::Gift
        } else if accepted {
            Said::Accepted { war }
        } else if distrusted {
            Said::BrokenWord
        } else if verdict == DealVerdict::Never {
            Said::Never
        } else {
            Said::Short
        };
        if accepted {
            self.set_table(owner, TreatyOffer::default());
        }
        self.screens.diplomacy.say(owner, said);
    }

    fn cycle_religion_faith(&mut self) {
        let view = self.sim.religion_management_view();
        let (faith, policy) = self
            .screens
            .religion
            .draft
            .unwrap_or((view.current.declared, view.current.policy));
        let choices: Vec<_> = std::iter::once(None)
            .chain(view.faiths.iter().map(|(id, _)| Some(*id)))
            .collect();
        let i = choices.iter().position(|f| *f == faith).unwrap_or(0);
        self.screens.religion.draft = Some((choices[(i + 1) % choices.len()], policy));
    }

    fn found_religion(&mut self) {
        let view = self.sim.religion_management_view();
        if let Some((id, _)) = view.cities.get(
            self.screens
                .religion
                .city
                .min(view.cities.len().saturating_sub(1)),
        ) {
            let ok = self.sim.apply(Command::FoundReligion(
                *id,
                view.founding[self.screens.religion.choice % view.founding.len()].id,
            ));
            self.screens.religion.feedback = if ok {
                "Religion founded. You can now declare it below."
            } else {
                "Cannot found: check required technology, founding city and availability."
            }
            .into();
        }
    }

    fn confirm_religion(&mut self) {
        if let Some((faith, policy)) = self.screens.religion.draft {
            let ok = self.sim.apply(Command::DeclareFaith(faith, policy));
            self.screens.religion.feedback = if ok {
                "Declared faith and policy updated."
            } else {
                "No change applied. Check cooldown and faith presence."
            }
            .into();
            if ok {
                self.screens.religion.draft = None;
            }
        }
    }
}

#[cfg(test)]
mod rate_control_tests {
    use super::UiAction;

    #[test]
    fn only_a_slider_track_follows_a_held_pointer() {
        assert!(UiAction::DragRates([30, 60, 10]).follows_held_pointer());
        // The plus and minus buttons step once per click, however long it is held.
        assert!(!UiAction::SetRates([30, 60, 10]).follows_held_pointer());
    }
}
