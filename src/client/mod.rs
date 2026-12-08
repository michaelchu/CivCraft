//! Presentation layer between the simulation and the Macroquad window.
//!
//! [`Game`] owns transient client state such as selection, camera position, and
//! open panels. It reads display projections and submits commands through
//! [`crate::sim::ClientSimulation`], draws map and interface layers, and
//! translates input into [`UiAction`] values. The simulation remains the
//! authority for campaign state and gameplay rules.
//!
//! Rendering is split by screen responsibility: `world` draws map contents,
//! `hud` and the view modules draw controls and dialogs, and `assets` plus
//! `tileset` provide Civ III artwork. Civ III projection helpers and the world
//! painter own map rendering. UI review helpers exercise these same screens
//! through the normal frame path.

mod actions;
mod autosave;
mod turn_processing;
pub(crate) use autosave::AutosaveWriter;
#[cfg(feature = "desktop-audio")]
mod amb;
mod asset_error;
mod assets;
#[cfg(feature = "desktop-audio")]
mod audio;
#[cfg(not(feature = "desktop-audio"))]
#[path = "audio_stub.rs"]
mod audio;
#[cfg(feature = "desktop-audio")]
mod audio_assets;
#[cfg(feature = "desktop-audio")]
mod audio_codecs;
mod media;
mod sprite_metadata;
mod unit_media;
pub(crate) use assets::{AssetContext, Assets, window_conf};
pub(crate) use audio::MusicPlayer;
use sprite_metadata::{minimap_color, player_color};
pub(crate) use unit_sound::UnitSoundPlayer;

mod advisor_tabs;
mod city_bar;
mod city_list;
mod city_manager;
mod city_map;
mod city_screen;
mod culture_list;
mod script_text;
mod trade_list;
use diplomacy_screen::windows_1252;
mod capture;
mod celebration;
mod demographics;
#[allow(dead_code)] // Standalone projection helpers are retained for geometry regression fixtures.
mod diamond_geometry;
mod diamond_projection;
mod diplomacy_screen;
mod disease;
mod election;
mod era_splash;
mod espionage_view;
mod flc;
mod fog;
mod font;
mod foreign_list;
mod leader_clips;
mod main_menu;
mod ranking;
mod saves;
mod standings;
mod verdict;
use foreign_list::ForeignTab;
pub(crate) use main_menu::{AppRequest, MenuPage};
use standings::StandingsPage;
mod government_view;
mod hud;
mod input;
mod map_layers;
mod map_overlays;
mod map_view;
mod modes;
mod new_game;
mod new_game_art;
mod presentation;
mod research_art;
mod research_tree;
mod research_view;
mod rivers;
mod routes;
mod spaceship_view;
mod stack_menu;
mod tileset;
pub(crate) use tileset::Tileset;
mod ui;
mod ui_review;
mod unit_actions;
mod unit_animation_pacing;
mod unit_list;
#[cfg(feature = "desktop-audio")]
mod unit_sound;
#[cfg(not(feature = "desktop-audio"))]
#[path = "unit_sound_stub.rs"]
mod unit_sound;
mod world;
use modes::{Overlay, TargetingMode};
pub(crate) use new_game::{NewGame, choose_new_game};
mod preferences_screen;
mod title_screen;
pub(crate) use preferences_screen::Preferences;
use preferences_screen::Toggle;
pub(crate) use title_screen::{TitleChoice, capture_title_screen, title_screen};
pub(crate) use ui::set_review_pointer;
#[allow(
    clippy::wildcard_imports,
    reason = "screen modules share these UI and topology names"
)]
use ui::*;
pub(crate) use ui_review::{UI_REVIEW_SCENES, UiReviewSequence, UiReviewSources};

use crate::rules::{Building, Requirement, Tech};
use crate::sim::{
    Base, CityManagerView, ClientSimulation, Command, EspionageMission, EspionageRisk, GotoPoint,
    GotoPreview, Government, HUMAN, Pact, PresentationEventView, Production, RenderedCityView,
    RenderedUnitView, Resource, Terrain, TreatyOffer, UnitKind, UnitState, WorkKind, WorklistEdit,
    year_label,
};
#[cfg(test)]
use crate::sim::{CombatVisual, VisualEvent};
#[allow(
    clippy::wildcard_imports,
    reason = "screen modules share these UI and topology names"
)]
use crate::world::topology::*;
use font::draw_text;
use macroquad::prelude::*;
use research_tree::{RESEARCH_AGES, ResearchTree};

const TILE_W: f32 = 96.0;
const TILE_H: f32 = 48.0;
/// Height of the floating button row; the map itself fills the whole window.
const HUD_MARGIN: f32 = 14.0;
const WORLD_ART_SCALE: f32 = 0.75;
const ZOOMED_OUT: f32 = 1.0;
const ZOOMED_IN: f32 = 1.25;
const START_ZOOM: f32 = ZOOMED_IN;
#[cfg(test)]
const MAX_ZOOM: f32 = 1.25;

#[derive(Clone, Copy)]
pub(crate) struct TileGeometry {
    pub(crate) center: Vec2,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl TileGeometry {
    /// Creates diamond tile geometry around a screen-space center.
    pub(crate) fn new(center: Vec2, width: f32, height: f32) -> Self {
        Self {
            center,
            width,
            height,
        }
    }

    /// Returns the tile's width and height as a vector.
    pub(crate) fn size(self) -> Vec2 {
        vec2(self.width, self.height)
    }
}

#[derive(Clone)]
pub(crate) enum UiAction {
    BlockMapClick,
    DismissIntro,
    ToggleMenu,
    Preference(preferences_screen::Change),
    /// O keeps the changes, X undoes them.
    ClosePreferences(bool),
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
    Specialist(u32, usize, i32),
    CityGovernorPage,
    /// Opens the City Governor popup's list on a row, or shuts it.
    GovernorList(Option<(usize, bool)>),
    GovernorChoice(Box<city_manager::GovernorDraft>),
    GovernorTab(bool),
    /// Ticks "Default Setting for New Cities".
    GovernorDefault,
    /// The popup's O (true) or X.
    CloseGovernor(bool),
    WorkCityTile(u32, i32, i32),
    HomeCity,
    BoardOrDeboard,
    UnloadAll,
    Disband(Option<u32>),
    BeginNuclearStrike,
    BeginConnect,
    ConnectTo(i32, i32),
    BeginPatrol,
    PatrolTo(i32, i32),
    CompleteProduction(u32),
    FormArmy,
    JoinCity(u32),
    Airlift(u32),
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
    OpenListedCity(u32),
    ToggleUnitList,
    ToggleCultureList,
    ShowCityCulture(u32),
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
    PickEraChoice(usize),
    AcceptEraSplash,
    CloseEraSplash,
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
    SelectListedUnit(u32, i32, i32),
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
    EspionageCity(u32),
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
    AskPrice(usize, TreatyOffer),
    CancelDeal(u32),
    ProposeTreaty(usize, TreatyOffer),
    CancelPact(usize),
    ReleaseVassal(usize),
    DeclineOffer(usize),
    AcceptOffer(usize, TreatyOffer),
    ChangeGovernment(Government),
    Mobilize,
    CloseCity,
    /// The previous or next city's screen.
    ViewCity(i32),
    /// Moves one specialist on to the next job.
    CycleSpecialist(u32, usize),
    AskSellBuilding(Building),
    CloseSaleQuestion,
    SelectUnit(u32),
    FoundCity,
    Road,
    Irrigate,
    TerrainWork(WorkKind),
    Mine,
    Fortify,
    Wait,
    /// Dismiss the unit for the rest of the turn without giving it an order.
    /// Not yet bound to a button or key; remove the allow once it is.
    #[allow(dead_code)]
    Skip,
    Automate,
    Produce(Production),
    RushProduction(u32),
    DraftCitizen(u32),
    SellBuilding(u32, Building),
    CityBuildingsPage(usize),
    WorklistPage(Option<usize>),
    QueuedPage(usize),
    GovernmentChoice(usize),
    Revolt,
    EditWorklist(u32, WorklistEdit),
    OpenResearch,
    CloseResearch,
    ResearchAge(usize),
    ResearchGoal(Tech),
    SelectUnitStack(Vec<u32>),
    SelectSameUnitType(Vec<u32>),
    ShowCityInfo(u32),
}

/// Preserve ascending-ID cycling without allocating and sorting candidate lists.
/// Whether Preferences leaves this event to be played.
fn animated(preferences: Preferences, event: &PresentationEventView, automatic: bool) -> bool {
    let toggle = match event {
        PresentationEventView::Combat(_) | PresentationEventView::Shot(_) => Toggle::AnimateBattles,
        PresentationEventView::Move { unit, .. } if unit.owner != HUMAN => {
            Toggle::AnimateEnemyMoves
        }
        PresentationEventView::Move { .. } if automatic => Toggle::AnimateAutomaticMoves,
        PresentationEventView::Move { .. } => Toggle::AnimateManualMoves,
        _ => return true,
    };
    preferences.is_on(toggle)
}

fn next_unit_id(
    ids: impl Iterator<Item = u32>,
    current: u32,
    waiting: &std::collections::BTreeSet<u32>,
) -> (Option<u32>, bool) {
    let mut first = None;
    let mut after = None;
    let mut available_first = None;
    let mut available_after = None;
    for id in ids {
        first = Some(first.map_or(id, |old: u32| old.min(id)));
        if id > current {
            after = Some(after.map_or(id, |old: u32| old.min(id)));
        }
        if !waiting.contains(&id) {
            available_first = Some(available_first.map_or(id, |old: u32| old.min(id)));
            if id > current {
                available_after = Some(available_after.map_or(id, |old: u32| old.min(id)));
            }
        }
    }
    let available = available_after.or(available_first);
    (available.or(after).or(first), available.is_none())
}

pub(crate) struct Game {
    pub(crate) sim: ClientSimulation,
    background_turn: Option<crate::background::Task<crate::sim::CompletedTurn>>,
    preparing_turn: Option<turn_processing::TurnPreparation>,
    prepared_events: std::collections::VecDeque<PresentationEventView>,
    pending_autosave: Option<Vec<u8>>,
    pending_notices: Vec<(String, bool)>,
    minimap_cache: std::cell::RefCell<hud::MinimapCache>,
    religion_city: usize,
    religion_choice: usize,
    religion_draft: Option<(Option<u32>, crate::sim::FaithPolicy)>,
    religion_feedback: String,
    last_notification_id: u64,
    active_toast: Option<(String, f64)>,
    menu_page: MenuPage,
    pub(crate) preferences: Preferences,
    /// What X on the Preferences screen goes back to.
    preferences_before: Preferences,
    /// Whether a unit was waiting for orders when last looked at.
    had_units_to_order: bool,
    /// Set for the program's loop to act on.
    pub(crate) app_request: Option<AppRequest>,
    pub(crate) selected_unit: Option<u32>,
    pub(crate) selected_units: Vec<u32>,
    selected_city: Option<u32>,
    /// The city the arrows above the info box last showed.
    viewed_city: Option<u32>,
    waiting_units: std::collections::BTreeSet<u32>,
    /// Units dismissed with Skip Turn; they are not offered again until the next turn.
    skipped_units: std::collections::BTreeSet<u32>,
    pending_city_view: Option<u32>,
    action_page: usize,
    city_buildings_page: usize,
    /// The building the player is being asked about selling.
    pending_sale: Option<Building>,
    worklist_page: Option<usize>,
    /// The first queued entry shown in the city screen's queue panel.
    queued_first: usize,
    /// The row picked in "Government Types".
    government_choice: usize,
    governor_draft: Option<city_manager::GovernorDraft>,
    camera: Vec2,
    zoom: f32,
    targeting: TargetingMode,
    overlay: Overlay,
    espionage: espionage_view::Choices,
    /// Whether the spaceship screen is listing the space race.
    space_race_shown: bool,
    /// Components built when last looked, to show each new one.
    spaceship_parts_seen: Option<usize>,
    diplomacy: diplomacy_screen::DiplomacyState,
    research_age: usize,
    research_inspected: Option<Tech>,
    research_tree: &'static ResearchTree,
    /// First city shown in the city list.
    city_list_scroll: usize,
    /// First rows shown on each side of the unit list, and the rival shown.
    unit_list_scroll: [usize; 2],
    /// Rows scrolled past in the city list and the building panel.
    culture_scroll: [usize; 2],
    trade_scroll: [usize; 3],
    culture_city: Option<u32>,
    /// Picked leaders, the latest last; none picked means our own.
    foreign_picked: Vec<usize>,
    /// Rivals seated by swapping; empty to follow the page.
    foreign_seats: Vec<usize>,
    foreign_page: usize,
    /// A switch for each `TreatyKind` of line.
    foreign_filters: [bool; 6],
    foreign_tab: ForeignTab,
    standings_page: StandingsPage,
    standings_menu: bool,
    election_choice: usize,
    capture_choice: usize,
    outbreak_choice: usize,
    /// Starts and ends of We Love the King Day we have yet to report.
    celebrations: std::collections::VecDeque<celebration::Report>,
    /// The latest era whose arrival has been shown, or needs no showing.
    seen_era: crate::rules::TechEra,
    era_splash: Option<era_splash::Splash>,
    era_sound_due: bool,
    /// The turn of the last election whose results were closed.
    election_seen: Option<i32>,
    /// When the historical ranking came up, and whether it has been closed.
    ranking_opened: f64,
    ranking_seen: bool,
    verdict_seen: bool,
    save_dialog: Option<saves::SaveDialog>,
    /// The Trades tab's switch for lines between trading leaders.
    foreign_deal_lines: bool,
    unit_list_rival: usize,
    pub(crate) hud_elements_drawn: usize,
    playback: presentation::Playback,
    unit_sound_requests: std::collections::VecDeque<unit_sound::UnitSoundRequest>,
    pending_sound_unit: Option<u32>,
    fidget_sound_cycle: Option<(u32, i64)>,
    fortify_animation_started_at: std::collections::HashMap<u32, f64>,
    dragging: bool,
    drag_last: Vec2,
    left_map_press: Option<LeftMapPress>,
    /// Where the last map drawn put each espionage shield, and whose it is.
    espionage_badges: std::cell::RefCell<Vec<(Rect, usize)>>,
    goto_drag_unit: Option<u32>,
    stack_menu: Option<StackMenu>,
}

struct LeftMapPress {
    screen: Vec2,
    tile: (i32, i32),
    unit_id: Option<u32>,
}

struct StackMenu {
    position: Vec2,
    units: Vec<u32>,
    city_id: Option<u32>,
    scroll_offset: usize,
}

impl Game {
    /// Creates client state around a simulation.
    #[cfg(test)]
    pub(crate) fn new(sim: crate::sim::Simulation) -> Self {
        Self::from_simulation(sim)
    }

    /// Restores client state around a loaded simulation.
    pub(crate) fn from_simulation(sim: crate::sim::Simulation) -> Self {
        Self::from_client_simulation(ClientSimulation::new(sim))
    }

    pub(super) fn from_client_simulation(sim: ClientSimulation) -> Self {
        let (selected_unit, position) = sim.initial_client_focus_view();
        let seen_election = sim.last_election().map(|election| election.turn);
        let position = position.unwrap_or((0, 0));
        let seen_era = sim
            .music_cue_view(HUMAN)
            .map_or(crate::rules::TechEra::Ancient, |view| view.era);
        let (x, y) = native_to_map(position.0, position.1);
        let last_notification_id = sim
            .campaign_notifications_view()
            .iter()
            .map(|item| item.id)
            .max()
            .unwrap_or(0);
        Self {
            sim,
            background_turn: None,
            preparing_turn: None,
            prepared_events: Default::default(),
            pending_autosave: None,
            pending_notices: Vec::new(),
            minimap_cache: Default::default(),
            religion_city: 0,
            religion_choice: 0,
            religion_draft: None,
            religion_feedback: String::new(),
            last_notification_id,
            active_toast: None,
            menu_page: MenuPage::Main,
            preferences: Preferences::default(),
            preferences_before: Preferences::default(),
            had_units_to_order: false,
            app_request: None,
            selected_unit,
            selected_units: selected_unit.into_iter().collect(),
            selected_city: None,
            viewed_city: None,
            waiting_units: Default::default(),
            skipped_units: Default::default(),
            pending_city_view: None,
            action_page: 0,
            city_buildings_page: 0,
            pending_sale: None,
            worklist_page: None,
            queued_first: 0,
            government_choice: 0,
            governor_draft: None,
            camera: vec2(x as f32, y as f32),
            zoom: START_ZOOM,
            targeting: TargetingMode::None,
            overlay: Overlay::None,
            city_list_scroll: 0,
            unit_list_scroll: [0; 2],
            culture_scroll: [0; 2],
            trade_scroll: [0; 3],
            culture_city: None,
            foreign_picked: Vec::new(),
            foreign_seats: Vec::new(),
            foreign_page: 0,
            foreign_filters: [true; 6],
            foreign_tab: ForeignTab::Treaties,
            standings_page: StandingsPage::Score,
            standings_menu: false,
            election_choice: 0,
            capture_choice: 0,
            outbreak_choice: 1,
            celebrations: Default::default(),
            seen_era,
            era_splash: None,
            era_sound_due: false,
            election_seen: seen_election,
            ranking_opened: 0.0,
            ranking_seen: false,
            verdict_seen: false,
            save_dialog: None,
            foreign_deal_lines: true,
            unit_list_rival: 0,
            espionage: Default::default(),
            space_race_shown: false,
            spaceship_parts_seen: None,
            diplomacy: Default::default(),
            research_age: 0,
            research_inspected: None,
            research_tree: research_tree::shared_tree(),
            hud_elements_drawn: 0,
            playback: Default::default(),
            unit_sound_requests: Default::default(),
            pending_sound_unit: None,
            fidget_sound_cycle: None,
            fortify_animation_started_at: Default::default(),
            dragging: false,
            drag_last: vec2(0.0, 0.0),
            left_map_press: None,
            espionage_badges: Default::default(),
            goto_drag_unit: None,
            stack_menu: None,
        }
    }

    pub(crate) fn world_seed(&self) -> u64 {
        self.sim.world_seed()
    }

    pub(crate) fn turn_for_smoke_test(&self) -> i32 {
        self.sim.turn_view()
    }

    pub(crate) fn map_wrap(&self) -> MapWrap {
        self.sim.map_wrap()
    }

    pub(crate) fn ui_review_sources(&self) -> UiReviewSources {
        UiReviewSources::new(&self.sim)
    }

    pub(super) fn notify(&mut self, message: impl Into<String>) {
        if self.turn_busy() {
            self.pending_notices.push((message.into(), false));
        } else {
            self.sim.notify(message);
        }
    }

    pub(super) fn notify_important(&mut self, message: impl Into<String>) {
        if self.turn_busy() {
            self.pending_notices.push((message.into(), true));
        } else {
            self.sim.notify_important(message);
        }
    }

    fn found_city(&mut self, id: u32) -> bool {
        if self.sim.apply(Command::FoundCity(id)) {
            if self.selected_unit == Some(id) {
                self.pending_sound_unit = Some(id);
            }
            self.set_unit_selection(Vec::new(), None);
            self.city_buildings_page = 0;
            self.pending_sale = None;
            self.worklist_page = None;
            self.queued_first = 0;
            self.governor_draft = None;
            self.selected_city = None;
            self.pending_city_view = self.sim.newest_city_id_view();
            true
        } else {
            false
        }
    }

    fn move_selected(&mut self, command: Command, id: u32) -> bool {
        let previous = self.sim.unit_position_view(id);
        if !self.sim.apply(command) {
            return false;
        }
        if let Some((x, y)) = self.sim.unit_position_view(id) {
            if Some((x, y)) != previous {
                self.focus_camera_on(x, y);
            }
        } else if self.selected_unit == Some(id) {
            let active = self.selected_unit;
            let remaining = self
                .selected_units
                .iter()
                .copied()
                .filter(|selected| *selected != id)
                .collect();
            self.set_unit_selection(remaining, active.filter(|selected| *selected != id));
        }
        true
    }

    pub(super) fn set_unit_selection(&mut self, ids: Vec<u32>, active: Option<u32>) {
        let mut unique = Vec::new();
        for id in ids {
            if !unique.contains(&id) && self.sim.is_human_unit(id) {
                unique.push(id);
            }
        }
        self.selected_unit = active
            .filter(|id| unique.contains(id))
            .or_else(|| unique.first().copied());
        self.selected_units = unique;
    }

    pub(super) fn select_unit_group(&mut self, ids: Vec<u32>, active: Option<u32>) {
        self.set_unit_selection(ids, active);
        for id in &self.selected_units {
            self.waiting_units.remove(id);
            self.skipped_units.remove(id);
        }
        self.action_page = 0;
        self.selected_city = None;
        self.stack_menu = None;
    }

    pub(super) fn show_city_info(&mut self, city_id: u32) {
        if let Some(unit_id) = self.selected_unit.take() {
            self.waiting_units.insert(unit_id);
        }
        self.city_buildings_page = 0;
        self.pending_sale = None;
        self.worklist_page = None;
        self.queued_first = 0;
        self.governor_draft = None;
        self.action_page = 0;
        self.selected_city = Some(city_id);
        self.set_unit_selection(Vec::new(), None);
        self.stack_menu = None;
    }

    fn sync_unit_selection(&mut self) {
        self.selected_units.retain(|id| self.sim.is_human_unit(*id));
        if let Some(active) = self.selected_unit {
            if !self.selected_units.contains(&active) {
                if self.sim.is_human_unit(active) {
                    self.selected_units = vec![active];
                } else {
                    self.selected_unit = self.selected_units.first().copied();
                }
            }
        } else {
            self.selected_unit = self.selected_units.first().copied();
        }
    }

    fn selected_city_index(&self) -> Option<usize> {
        let id = self.selected_city?;
        self.sim.city_exists(id).then_some(0)
    }

    /// True once, when the last unit has its orders and the player has not
    /// asked the turn to wait.
    fn turn_ends_itself(&mut self) -> bool {
        // Whatever is up holds the turn open until it is closed.
        if self.turn_busy()
            || self.overlay != Overlay::None
            || self.selected_city.is_some()
            || !self.playback.is_idle()
            || self.sim.is_over()
            || self.sim.capture_decision().is_some()
            || self.sim.outbreak().is_some()
        {
            return false;
        }
        let has_units = self.sim.selectable_unit_ids_view().next().is_some();
        let had_units = std::mem::replace(&mut self.had_units_to_order, has_units);
        had_units && !has_units && !self.preferences.is_on(Toggle::AlwaysWait)
    }

    /// Where this turn's autosave goes.
    pub(crate) fn autosave_path(&self) -> std::path::PathBuf {
        saves::autosave_path(&self.sim.save_summary().date)
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.overlay == Overlay::Menu
    }

    pub(crate) fn end_turn_if_done(&mut self) {
        if self.turn_ends_itself() {
            self.perform_action(UiAction::EndTurn);
        }
    }

    fn select_next_unit(&mut self) {
        let current = self.selected_unit.unwrap_or(0);
        let (next, reset_waiting) = next_unit_id(
            self.sim
                .selectable_unit_ids_view()
                .filter(|id| !self.skipped_units.contains(id)),
            current,
            &self.waiting_units,
        );
        if reset_waiting {
            self.waiting_units.clear();
        }
        self.action_page = 0;
        self.set_unit_selection(next.into_iter().collect(), next);
        self.selected_city = None;
        if let Some(id) = next
            && let Some((x, y)) = self.sim.unit_position_view(id)
        {
            self.focus_camera_on(x, y);
        }
    }

    fn toggle_goto(&mut self) {
        let on = self.targeting != TargetingMode::Goto;
        self.targeting = if on {
            TargetingMode::Goto
        } else {
            TargetingMode::None
        };
        self.notify(if on {
            "Go-to active: choose a destination tile."
        } else {
            "Go-to cancelled."
        });
    }

    fn sentry_selected_unit(&mut self) {
        if let Some(id) = self.selected_unit
            && let Some(view) = self.sim.unit_action_view(id)
            && self.sim.apply(Command::Sentry(id))
        {
            self.notify(format!("{} is now on sentry duty.", view.unit_name));
            self.select_next_unit();
        }
    }

    /// Fortified, working and carried units stay behind.
    fn select_stack(&mut self, same_type: bool) {
        let Some(active) = self.selected_unit else {
            return;
        };
        let Some((x, y)) = self.sim.unit_position_view(active) else {
            return;
        };
        let kind_of = |id| self.sim.unit_context_view_by_id(id).map(|view| view.kind);
        let kind = kind_of(active);
        let ids: Vec<u32> = self
            .sim
            .human_units_at_view(x, y)
            .iter()
            .map(|unit| unit.id)
            .filter(|&id| {
                self.sim
                    .unit_context_view_by_id(id)
                    .is_some_and(|view| view.can_march)
                    && (!same_type || kind_of(id) == kind)
            })
            .collect();
        if ids.is_empty() {
            self.notify("No unit here is free to move.");
            return;
        }
        self.select_unit_group(ids, Some(active));
        self.targeting = TargetingMode::None;
        self.toggle_goto();
    }

    fn cycle_city(&mut self, step: i32) {
        let cities: Vec<_> = self
            .sim
            .minimap_city_views()
            .into_iter()
            .filter(|city| city.owner == HUMAN)
            .collect();
        if cities.is_empty() {
            return;
        }
        let current = self
            .viewed_city
            .and_then(|id| cities.iter().position(|city| city.id == id));
        let next = match current {
            Some(index) => (index as i32 + step).rem_euclid(cities.len() as i32) as usize,
            None => 0,
        };
        let city = &cities[next];
        self.viewed_city = Some(city.id);
        self.focus_camera_on(city.x, city.y);
        if step == 0 {
            self.show_city_info(city.id);
        }
    }

    fn cycle_unit(&mut self, step: i32) {
        let ids: Vec<u32> = self
            .sim
            .selectable_unit_ids_view()
            .filter(|id| !self.skipped_units.contains(id))
            .collect();
        let current = self
            .selected_unit
            .and_then(|id| ids.iter().position(|&other| other == id));
        let next = match current {
            Some(index) => ids[(index as i32 + step).rem_euclid(ids.len() as i32) as usize],
            None => match ids.first() {
                Some(&first) => first,
                None => return,
            },
        };
        self.action_page = 0;
        self.set_unit_selection(vec![next], Some(next));
        if let Some((x, y)) = self.sim.unit_position_view(next) {
            self.focus_camera_on(x, y);
        }
    }

    fn skip_selected_unit(&mut self) {
        if let Some(id) = self.selected_unit {
            self.skipped_units.insert(id);
            self.waiting_units.remove(&id);
            self.select_next_unit();
        }
    }

    fn wait_selected_unit(&mut self) {
        if let Some(id) = self.selected_unit {
            self.waiting_units.insert(id);
            self.select_next_unit();
        }
    }
}

impl Game {
    /// Draws the current frame and returns the interactive control hit boxes.
    pub(crate) fn draw(&mut self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        self.sync_unit_selection();
        self.normalize_camera();
        let sound_unit = if self.turn_busy() {
            self.selected_unit
        } else {
            self.pending_sound_unit.take().or(self.selected_unit)
        };
        // What the turn prepared moved by itself; the rest the player ordered.
        let mut events = std::mem::take(&mut self.prepared_events);
        let preferences = self.preferences;
        events.retain(|event| animated(preferences, event, true));
        if !self.turn_busy() {
            let mut incoming = self.sim.take_presentation_event_views();
            presentation::configure_combat_timing(&mut incoming, &assets.art_tileset);
            incoming.retain(|event| animated(preferences, event, false));
            events.extend(incoming);
        }
        self.queue_celebrations(&events);
        let now = get_time();
        for event in &events {
            if let PresentationEventView::Fortify { unit, .. } = event {
                self.fortify_animation_started_at.insert(unit.id, now);
            }
        }
        self.playback.update(events, now, sound_unit);
        self.unit_sound_requests
            .extend(self.playback.take_sound_requests());
        self.open_era_splash(now);
        self.open_celebration();
        if std::mem::take(&mut self.era_sound_due) {
            // The effects player takes unit cues; this one names no real unit.
            self.unit_sound_requests
                .push_back(unit_sound::UnitSoundRequest {
                    #[cfg(test)]
                    unit_id: 0,
                    kind: crate::sim::UnitKind::Settler,
                    dress: crate::sim::UnitDress {
                        era: 0,
                        look: Default::default(),
                    },
                    action: assets::ERA_CHANGE.to_owned(),
                    delay_seconds: 0.0,
                });
        }
        // A captured city waits for its fate once the fight has played out.
        if self.overlay == Overlay::None
            && !self.turn_busy()
            && !self.playback.pending()
            && self.sim.capture_decision().is_some()
        {
            self.overlay = Overlay::Capture;
            self.capture_choice = 0;
        }
        if self.overlay == Overlay::None
            && self.selected_city.is_none()
            && !self.turn_busy()
            && !self.playback.pending()
            && self.sim.outbreak().is_some()
        {
            self.overlay = Overlay::Outbreak;
            // Civ III starts on "Continue".
            self.outbreak_choice = 1;
        }
        if self.overlay == Overlay::None
            && self.selected_city.is_none()
            && !self.turn_busy()
            && self.election_due()
        {
            self.overlay = Overlay::Election;
            self.election_choice = 0;
        }
        // A finished game closes with its picture and then history's verdict,
        // after any vote.
        if self.overlay == Overlay::None
            && !self.ranking_seen
            && !self.turn_busy()
            && !self.playback.pending()
            && !self.election_due()
            && self.sim.is_over()
        {
            if self.verdict_seen {
                self.overlay = Overlay::Ranking;
                self.ranking_opened = get_time();
            } else {
                self.overlay = Overlay::Verdict;
            }
        }
        // As in Civ III, the choice comes up by itself when the anarchy ends.
        if self.overlay == Overlay::None
            && self.selected_city.is_none()
            && !self.turn_busy()
            && self
                .sim
                .government_view(HUMAN)
                .is_some_and(|view| view.choice_due)
        {
            self.overlay = Overlay::Government;
        }
        if !self.turn_busy() && !self.overlay.hides_map() && self.overlay != Overlay::Intro {
            self.queue_fidget_sound(assets);
        } else {
            self.fidget_sound_cycle = None;
        }
        if !self.playback.pending()
            && let Some(city) = self.pending_city_view.take()
        {
            self.selected_city = Some(city);
        }
        self.show_new_spaceship_parts();
        clear_background(Color::from_rgba(7, 20, 31, 255));
        self.hud_elements_drawn = 0;
        match self.overlay {
            Overlay::Spaceship => return self.draw_spaceship(assets),
            Overlay::Standings => return self.draw_standings(assets),
            Overlay::Demographics => return self.draw_demographics(assets),
            Overlay::Verdict => return self.draw_verdict_screen(assets),
            Overlay::Ranking => return self.draw_ranking_screen(assets),
            Overlay::Research => {
                return self.with_advisor_tabs(assets, self.draw_research(&assets.research));
            }
            Overlay::Cities => return self.with_advisor_tabs(assets, self.draw_city_list(assets)),
            Overlay::Units => return self.with_advisor_tabs(assets, self.draw_unit_list(assets)),
            Overlay::Culture => {
                return self.with_advisor_tabs(assets, self.draw_culture_list(assets));
            }
            Overlay::Trade => return self.with_advisor_tabs(assets, self.draw_trade_list(assets)),
            Overlay::Foreign => {
                return self.with_advisor_tabs(assets, self.draw_foreign_list(assets));
            }
            _ => {}
        }
        self.draw_world_map(assets);
        let mut actions = self.draw_hud(assets);
        if self.overlay == Overlay::Intro {
            actions.clear();
            actions.extend(self.draw_intro());
            return actions;
        }
        if self.overlay.is_council() {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::from_rgba(4, 9, 12, 178),
            );
        }
        match self.overlay {
            Overlay::Religion => return self.draw_religion(),
            Overlay::Government => return self.draw_government(assets),
            Overlay::Election => return self.draw_election(assets),
            Overlay::Capture => return self.draw_capture(assets),
            Overlay::Outbreak => return self.draw_outbreak(assets),
            Overlay::Celebration => return self.draw_celebration(assets),
            Overlay::EraSplash => return self.draw_era_splash(assets),
            Overlay::Diplomacy => return self.draw_diplomacy(assets),
            Overlay::Espionage => return self.draw_espionage(assets),
            Overlay::Menu => return self.draw_main_menu(&assets.menu),
            Overlay::Saves => {
                return self
                    .save_dialog
                    .as_ref()
                    .map_or_else(Vec::new, |dialog| dialog.draw(&assets.menu));
            }
            _ => {}
        }
        if self.selected_city_index().is_some() {
            actions.clear();
            self.draw_city_manager(assets, &mut actions);
        }
        actions.extend(self.draw_stack_menu());
        if let Some(text) = self.targeting.banner() {
            let viewport = Self::viewport_rect();
            let width = measure_cached(text, 22).width;
            draw_rectangle(
                viewport.x + viewport.w * 0.5 - width * 0.5 - 14.0,
                viewport.y + 66.0,
                width + 28.0,
                34.0,
                Color::from_rgba(25, 23, 18, 230),
            );
            draw_rectangle_lines(
                viewport.x + viewport.w * 0.5 - width * 0.5 - 14.0,
                viewport.y + 66.0,
                width + 28.0,
                34.0,
                2.0,
                Color::from_rgba(237, 203, 89, 255),
            );
            draw_text(
                text,
                viewport.x + viewport.w * 0.5 - width * 0.5,
                viewport.y + 90.0,
                22.0,
                Color::from_rgba(255, 237, 170, 255),
            );
        }
        actions
    }

    fn queue_fidget_sound(&mut self, assets: &Assets) {
        let Some(id) = self.selected_unit else {
            self.fidget_sound_cycle = None;
            return;
        };
        let Some(unit) = self.sim.unit_fidget_view(id) else {
            self.fidget_sound_cycle = None;
            return;
        };
        if self.playback.is_active(id)
            || unit.working
            || !matches!(unit.state, UnitState::Idle | UnitState::Sentry)
        {
            self.fidget_sound_cycle = None;
            return;
        }
        let pacing = assets.art_tileset.fidget_pacing(unit.kind);
        let period = pacing.play_seconds + pacing.rest_seconds;
        if period <= 0.0 {
            return;
        }
        let now = get_time() as f32;
        let cycle = (now / period).floor() as i64;
        let phase = now.rem_euclid(period);
        let cycle_key = (unit.id, cycle);
        if phase < pacing.play_seconds && self.fidget_sound_cycle != Some(cycle_key) {
            self.unit_sound_requests
                .push_back(unit_sound::UnitSoundRequest {
                    #[cfg(test)]
                    unit_id: unit.id,
                    kind: unit.kind,
                    dress: unit.dress,
                    action: "FIDGET".to_owned(),
                    delay_seconds: 0.0,
                });
            self.fidget_sound_cycle = Some(cycle_key);
        }
    }

    pub(crate) fn take_unit_sound_requests(&mut self) -> Vec<unit_sound::UnitSoundRequest> {
        self.unit_sound_requests.drain(..).collect()
    }
}

fn draw_diamond(center: Vec2, width: f32, height: f32, color: Color) {
    let top = vec2(center.x, center.y - height * 0.5);
    let right = vec2(center.x + width * 0.5, center.y);
    let bottom = vec2(center.x, center.y + height * 0.5);
    let left = vec2(center.x - width * 0.5, center.y);
    draw_triangle(top, right, bottom, color);
    draw_triangle(top, bottom, left, color);
}

fn draw_diamond_lines(center: Vec2, width: f32, height: f32, thickness: f32, color: Color) {
    let points = [
        vec2(center.x, center.y - height * 0.5),
        vec2(center.x + width * 0.5, center.y),
        vec2(center.x, center.y + height * 0.5),
        vec2(center.x - width * 0.5, center.y),
    ];
    for i in 0..4 {
        draw_line(
            points[i].x,
            points[i].y,
            points[(i + 1) % 4].x,
            points[(i + 1) % 4].y,
            thickness,
            color,
        );
    }
}

fn darken(color: Color, factor: f32) -> Color {
    Color::new(
        color.r * factor,
        color.g * factor,
        color.b * factor,
        color.a,
    )
}

fn draw_ui_button(rect: Rect, label: &str, enabled: bool, accent: bool) {
    let mouse = ui_pointer();
    let hovered = enabled && rect.contains(mouse);
    let fill = if !enabled {
        Color::from_rgba(51, 53, 50, 255)
    } else if accent && hovered {
        Color::from_rgba(183, 133, 44, 255)
    } else if accent {
        Color::from_rgba(142, 98, 34, 255)
    } else if hovered {
        Color::from_rgba(86, 100, 91, 255)
    } else {
        Color::from_rgba(61, 68, 63, 255)
    };
    let border = if accent {
        Color::from_rgba(236, 201, 105, 255)
    } else if enabled {
        Color::from_rgba(131, 137, 122, 255)
    } else {
        Color::from_rgba(75, 77, 72, 255)
    };
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.0, border);
    let mut font_size = if rect.h > 38.0 { 19.0 } else { 15.0 };
    while font_size > 13.0 && measure_cached(label, font_size as u16).width > rect.w - 10.0 {
        font_size -= 1.0;
    }
    let fitted = fit_text(
        label,
        font_size,
        rect.w - if rect.w < 40.0 { 6.0 } else { 16.0 },
    );
    let label = fitted.as_str();
    let size = measure_cached(label, font_size as u16);
    draw_text(
        label,
        rect.x + (rect.w - size.width) * 0.5,
        // draw_text uses a baseline; center the measured glyph bounds, not an
        // estimate based on font size (which places symbols such as + too low).
        rect.y + (rect.h - size.height) * 0.5 + size.offset_y,
        font_size,
        if enabled {
            Color::from_rgba(241, 238, 218, 255)
        } else {
            Color::from_rgba(112, 115, 108, 255)
        },
    );
}

fn short_unit_name(kind: UnitKind) -> &'static str {
    kind.name()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_turn_ends_itself_only_when_asked_once_the_last_unit_has_orders() {
        for wait in [true, false] {
            let mut game =
                Game::from_simulation(crate::sim::Simulation::new(crate::mapgen::generate(42)));
            if !wait {
                game.preferences
                    .apply(preferences_screen::Change::Toggle(Toggle::AlwaysWait));
            }
            assert!(!game.turn_ends_itself());
            let ids: Vec<u32> = game.sim.selectable_unit_ids_view().collect();
            assert!(!ids.is_empty());
            for id in ids {
                assert!(game.sim.apply(Command::Sentry(id)));
            }
            assert_eq!(game.turn_ends_itself(), !wait);
            assert!(!game.turn_ends_itself());
        }
    }

    #[test]
    fn next_unit_selection_preserves_id_order_waiting_and_wraparound() {
        for ids in [vec![], vec![7], vec![7, 2, 10, 4], vec![10, 7, 4, 2]] {
            for mask in 0..(1 << ids.len()) {
                let waiting: std::collections::BTreeSet<_> = ids
                    .iter()
                    .copied()
                    .enumerate()
                    .filter_map(|(index, id)| (mask & (1 << index) != 0).then_some(id))
                    .collect();
                for current in [0, 2, 3, 4, 7, 10, 99] {
                    let mut ordered = ids.clone();
                    ordered.sort_unstable();
                    let available: Vec<_> = ordered
                        .iter()
                        .copied()
                        .filter(|id| !waiting.contains(id))
                        .collect();
                    let reset_waiting = available.is_empty();
                    let candidates = if reset_waiting { &ordered } else { &available };
                    let expected = candidates
                        .iter()
                        .copied()
                        .find(|id| *id > current)
                        .or_else(|| candidates.first().copied());
                    assert_eq!(
                        next_unit_id(ids.iter().copied(), current, &waiting),
                        (expected, reset_waiting)
                    );
                }
            }
        }
    }

    #[test]
    fn client_notices_are_campaign_notifications() {
        let mut game = Game::new(crate::sim::Simulation::new(crate::mapgen::generate(42)));
        let before = game.sim.campaign_notifications_view().len();
        for index in 0..11 {
            game.notify(format!("notice {index}"));
        }
        let notifications = game.sim.campaign_notifications_view();
        assert_eq!(notifications.len(), before + 11);
        assert_eq!(
            notifications.last().map(|item| item.text.as_str()),
            Some("notice 10")
        );
    }

    #[test]
    fn clicking_a_garrisoned_city_selects_its_unit() {
        let mut game = Game::new(crate::sim::Simulation::new(crate::mapgen::generate(42)));
        let settler = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Settler)
            .map(|unit| unit.id)
            .expect("human settler");
        assert!(game.found_city(settler));
        let city = game
            .sim
            .review_simulation()
            .cities()
            .iter()
            .find(|city| city.owner == HUMAN)
            .cloned()
            .expect("human city");
        let garrison = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.owner == HUMAN && unit.x == city.x && unit.y == city.y)
            .map(|unit| unit.id)
            .expect("garrisoned unit");

        game.selected_city = None;
        game.selected_unit = Some(garrison);
        assert!(
            game.sim
                .review_simulation()
                .units()
                .iter()
                .find(|unit| unit.id == garrison)
                .unwrap()
                .moves_left
                > 0
        );
        game.select_at(city.x, city.y);

        assert_eq!(game.selected_city, None);
        assert_eq!(game.selected_unit, Some(garrison));
        let waited = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.id == garrison)
            .unwrap();
        assert!(waited.moves_left > 0);
        assert_eq!(waited.state, UnitState::Idle);
    }

    #[test]
    fn clicking_an_empty_map_tile_waits_and_deselects_the_active_unit() {
        let mut game = Game::new(crate::sim::Simulation::new(crate::mapgen::generate(42)));
        let unit_id = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.owner == HUMAN && unit.moves_left > 0)
            .map(|unit| unit.id)
            .expect("human unit with movement remaining");
        game.selected_unit = Some(unit_id);

        let wrap = game.map_wrap();
        let empty = (0..wrap.height())
            .flat_map(|y| (0..wrap.width()).map(move |x| (x, y)))
            .find(|&(x, y)| {
                game.sim.human_city_at_view(x, y).is_none()
                    && game.sim.human_units_at_view(x, y).is_empty()
            })
            .expect("empty map tile");

        game.select_at(empty.0, empty.1);

        assert_eq!(game.selected_unit, None);
        let waited = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.id == unit_id)
            .unwrap();
        assert!(waited.moves_left > 0);
        assert_eq!(waited.state, UnitState::Idle);
        assert!(game.waiting_units.contains(&unit_id));
    }

    #[test]
    fn waiting_defers_focus_until_other_active_units_are_handled() {
        let mut game = Game::new(crate::sim::Simulation::new(crate::mapgen::generate(42)));
        let mut units: Vec<_> = game.sim.selectable_unit_ids_view().collect();
        units.sort_unstable();
        assert!(units.len() >= 2);
        game.selected_unit = Some(units[0]);

        game.wait_selected_unit();
        assert_eq!(game.selected_unit, Some(units[1]));
        assert!(game.waiting_units.contains(&units[0]));
        assert!(
            game.sim
                .unit_moves_left_view(units[0])
                .is_some_and(|moves_left| moves_left > 0)
        );

        game.wait_selected_unit();
        assert_eq!(game.selected_unit, Some(units[0]));
        assert!(game.waiting_units.is_empty());
    }

    #[test]
    fn skipping_dismisses_a_unit_until_the_next_turn() {
        let mut game = Game::new(crate::sim::Simulation::new(crate::mapgen::generate(42)));
        let mut units: Vec<_> = game.sim.selectable_unit_ids_view().collect();
        units.sort_unstable();
        assert!(units.len() >= 2);
        game.selected_unit = Some(units[0]);

        game.skip_selected_unit();
        assert!(game.skipped_units.contains(&units[0]));
        assert_eq!(game.selected_unit, Some(units[1]));

        // Cycling never brings the skipped unit back, even when it is the only
        // one left that Wait would have offered again.
        for unit in &units[1..] {
            game.selected_unit = Some(*unit);
            game.skip_selected_unit();
        }
        assert_eq!(game.selected_unit, None);
        game.cycle_unit(1);
        assert_eq!(game.selected_unit, None);

        // Choosing a skipped unit by hand takes it back.
        game.select_unit_group(vec![units[0]], Some(units[0]));
        assert!(!game.skipped_units.contains(&units[0]));
        assert_eq!(game.selected_unit, Some(units[0]));
    }
}
