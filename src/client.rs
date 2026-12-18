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
//!
//! Modules are grouped into folders by concern: `maps` (world painter, map
//! view, layers, fog and projection), `advisors` (advisor tabs and lists),
//! `reports` (event popups), `menus` (title, main menu, new game,
//! preferences, saves), `screens` (city, diplomacy, espionage, government,
//! research, spaceship and score screens, and the era and wonder splashes),
//! `resources` (asset cache, media, tileset, FLC, font, script text and
//! leader clips) and `sound`. Each group file re-globs this module, and this
//! file re-exports each grouped module, so `super::x` and `crate::client::x`
//! paths are unchanged. Still flat here
//! are the game controller (`actions`, `autosave`, `turn_processing`,
//! `game_state`, `input`, `modes`, `popups`, `unit_actions`, `unit_text`,
//! `view_text`) and `hud`, `presentation`, `ui` and `ui_review`.

mod actions;
pub(crate) use actions::UiAction;
mod autosave;
pub(crate) mod performance;
mod turn_playback;
mod turn_processing;
pub(crate) use autosave::AutosaveWriter;
mod sound;
pub(in crate::client) use sound::audio;
#[cfg(feature = "desktop-audio")]
pub(in crate::client) use sound::audio_assets;
pub(in crate::client) use sound::effects;
pub(in crate::client) use sound::game_sounds;
pub(in crate::client) use sound::mixer;
mod resources;
use crate::sim::{CityId, UnitId};
pub(crate) use assets::{AssetContext, Assets, mesh_is_full, window_conf};
pub(crate) use audio::{MusicCue, MusicPlayer, TalksCue};
pub(crate) use effects::EffectsPlayer;
pub(crate) use game_sounds::GameSound;
pub(crate) use mixer::Mixer;
pub(in crate::client) use resources::asset_error;
pub(in crate::client) use resources::assets;
pub(in crate::client) use resources::flc;
pub(in crate::client) use resources::font;
pub(in crate::client) use resources::leader_art;
pub(in crate::client) use resources::leader_clips;
pub(in crate::client) use resources::media;
pub(in crate::client) use resources::script_text;
pub(in crate::client) use resources::sprite_metadata;
pub(in crate::client) use resources::tileset;
pub(in crate::client) use resources::unit_media;
pub(in crate::client) const FIDGET_PLAY_SECONDS: f32 = 1.5;
pub(in crate::client) const FIDGET_REST_SECONDS: f32 = 6.5;
use sprite_metadata::{minimap_color, player_color};

mod advisors;
pub(in crate::client) use advisors::advisor_tabs;
pub(in crate::client) use advisors::city_list;
pub(in crate::client) use advisors::city_notices;
pub(in crate::client) use advisors::culture_list;
pub(in crate::client) use advisors::foreign_list;
pub(in crate::client) use advisors::list_state;
pub(in crate::client) use advisors::trade_list;
pub(in crate::client) use advisors::unit_list;
mod maps;
use diplomacy_screen::windows_1252;
pub(in crate::client) use maps::city_bar;
pub(in crate::client) use maps::city_map;
pub(in crate::client) use maps::diamond_projection;
pub(in crate::client) use maps::map_overlays;
pub(in crate::client) use maps::map_view;
pub(in crate::client) use maps::rivers;
pub(in crate::client) use maps::world;
mod reports;
pub(in crate::client) use reports::advisor_popup;
pub(in crate::client) use reports::advisor_prompts;
pub(in crate::client) use reports::celebration;
mod game_state;
mod menus;
pub(in crate::client) use menus::main_menu;
pub(in crate::client) use menus::new_game;
pub(in crate::client) use menus::preferences_screen;
pub(in crate::client) use menus::saves;
pub(in crate::client) use menus::title_screen;
mod screens;
use foreign_list::ForeignTab;
pub(crate) use main_menu::{AppRequest, MenuPage};
pub(in crate::client) use screens::city_manager;
pub(in crate::client) use screens::city_screen;
pub(in crate::client) use screens::demographics;
pub(in crate::client) use screens::diplomacy_screen;
pub(in crate::client) use screens::era_splash;
pub(in crate::client) use screens::espionage_view;
pub(in crate::client) use screens::government_view;
pub(in crate::client) use screens::ranking;
pub(in crate::client) use screens::research_art;
pub(in crate::client) use screens::research_tree;
pub(in crate::client) use screens::research_view;
pub(in crate::client) use screens::spaceship_view;
pub(in crate::client) use screens::standings;
pub(in crate::client) use screens::verdict;
pub(in crate::client) use screens::wonder_splash;
use standings::StandingsPage;
mod hud;
mod input;
mod modes;
mod presentation;
pub(crate) use tileset::Tileset;
mod ui;
// The review gallery stages scenes through `ClientSimulation::review_fixture`,
// so only review builds and tests have it.
#[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
mod island;
#[cfg(all(feature = "ui-review", feature = "desktop-audio"))]
pub use island::capture_island;
#[cfg(any(test, feature = "ui-review"))]
mod ui_review;
mod unit_actions;
mod unit_text;
mod view_text;
use modes::{Overlay, TargetingMode};
pub(crate) use new_game::{NewGame, choose_new_game};
mod popups;
pub(crate) use preferences_screen::Preferences;
use preferences_screen::Toggle;
#[cfg(any(test, feature = "ui-review"))]
pub(crate) use title_screen::capture_title_screen;
pub(crate) use title_screen::{TitleChoice, title_screen};
#[cfg(any(test, feature = "ui-review"))]
pub(crate) use ui::set_review_pointer;
#[allow(
    clippy::wildcard_imports,
    reason = "screen modules share these UI and topology names"
)]
use ui::*;
#[cfg(any(test, feature = "ui-review"))]
pub(crate) use ui_review::{UI_REVIEW_SCENES, UiReviewSequence, UiReviewSources, scenes};

use crate::rules::{Building, Requirement, Tech};
#[cfg(test)]
use crate::sim::VisualEvent;
use crate::sim::{
    Base, CityManagerView, ClientSimulation, Command, EspionageMission, EspionageRisk, GotoPoint,
    GotoPreview, Government, HUMAN, Pact, PresentationEventView, Production, RenderedCityView,
    RenderedUnitView, Resource, Terrain, TreatyOffer, UnitKind, UnitState, WorkKind, WorklistEdit,
    year_label,
};
#[allow(
    clippy::wildcard_imports,
    reason = "screen modules share these UI and topology names"
)]
use crate::world::topology::*;
#[cfg(test)]
use civcraft_sim::review::CombatVisual;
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

/// Preserve ascending-ID cycling without allocating and sorting candidate lists.
/// Whether Preferences leaves this event to be played.
/// Whether the Preferences let `event` play out. Allies are Civ III's
/// "friends"; every other foreign owner counts as an enemy.
fn animated(
    preferences: Preferences,
    event: &PresentationEventView,
    automatic: bool,
    allied: impl Fn(usize) -> bool,
) -> bool {
    let toggle = match event {
        PresentationEventView::Shot(_) => Toggle::AnimateBattles,
        PresentationEventView::Move { unit, .. } if unit.owner != HUMAN && allied(unit.owner) => {
            Toggle::AnimateFriendMoves
        }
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
    ids: impl Iterator<Item = UnitId>,
    current: UnitId,
    waiting: &std::collections::BTreeSet<UnitId>,
) -> (Option<UnitId>, bool) {
    let mut first = None;
    let mut after = None;
    let mut available_first = None;
    let mut available_after = None;
    for id in ids {
        first = Some(first.map_or(id, |old: UnitId| old.min(id)));
        if id > current {
            after = Some(after.map_or(id, |old: UnitId| old.min(id)));
        }
        if !waiting.contains(&id) {
            available_first = Some(available_first.map_or(id, |old: UnitId| old.min(id)));
            if id > current {
                available_after = Some(available_after.map_or(id, |old: UnitId| old.min(id)));
            }
        }
    }
    let available = available_after.or(available_first);
    (available.or(after).or(first), available.is_none())
}

pub(crate) struct Game {
    profile: Option<performance::Sink>,
    pub(crate) sim: ClientSimulation,
    pub(crate) shell: game_state::Shell,
    screens: game_state::Screens,
    play: game_state::Interaction,
    pub(crate) presentation: game_state::Presentation,
}

struct LeftMapPress {
    screen: Vec2,
    tile: (i32, i32),
    unit_id: Option<UnitId>,
}

struct StackMenu {
    position: Vec2,
    tile: (i32, i32),
    /// The menu has been swapped for what Terrain Info says.
    terrain_info: bool,
    units: Vec<UnitId>,
    city_id: Option<CityId>,
    scroll_offset: usize,
    /// The first row shown of the Change production submenu, while it is open.
    builds: Option<usize>,
    /// When the pointer moved from that submenu to another entry.
    left_builds: Option<f64>,
}

impl Game {
    /// Creates client state around a simulation.
    #[cfg(test)]
    pub(crate) fn new(sim: crate::sim::Simulation) -> Self {
        Self::from_simulation(sim)
    }

    /// Creates client state around a campaign a test staged on the model.
    #[cfg(test)]
    pub(crate) fn from_simulation(sim: crate::sim::Simulation) -> Self {
        Self::from_client_simulation(ClientSimulation::from_simulation(sim))
    }

    /// Creates client state around a new or loaded campaign.
    pub(crate) fn from_client_simulation(sim: ClientSimulation) -> Self {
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
            profile: None,
            sim,
            shell: game_state::Shell::starting_after(last_notification_id),
            screens: game_state::Screens::new(),
            play: game_state::Interaction::new(selected_unit, vec2(x as f32, y as f32), START_ZOOM),
            presentation: game_state::Presentation::new(seen_era, seen_election),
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

    #[cfg(any(test, feature = "ui-review"))]
    pub(crate) fn ui_review_sources(&self) -> UiReviewSources {
        UiReviewSources::new(&self.sim)
    }

    pub(super) fn notify(&mut self, message: impl Into<String>) {
        self.post_notice(message.into(), false);
    }

    pub(super) fn notify_important(&mut self, message: impl Into<String>) {
        self.post_notice(message.into(), true);
    }

    /// Shows a client message with the campaign's notifications without
    /// adding it to them. While a turn runs it waits, so it lands after the
    /// turn's own news.
    pub(super) fn post_notice(&mut self, message: String, important: bool) {
        if self.turn_busy() {
            self.presentation
                .turn_flow
                .pending_notices
                .push((message, important));
        } else {
            let after = self.sim.last_notification_id();
            self.shell.notices.post(after, message, important);
        }
    }

    fn found_city(&mut self, id: UnitId) -> bool {
        if self.sim.apply(Command::FoundCity(id)) {
            if self.play.selection.active_unit() == Some(id) {
                self.presentation.unit_audio.pending_sound_unit = Some(id);
            }
            // The settler is gone; the next unit in turn takes the focus.
            self.select_next_unit();
            self.play.city_panel.buildings_page = 0;
            self.play.city_panel.worklist_page = None;
            self.play.city_panel.queued_first = 0;
            self.play.city_panel.governor_draft = None;
            self.play.selection.city = None;
            self.play.city_panel.pending_city_view = self.sim.newest_city_id_view();
            // The advisors ask what to research once the first city stands.
            if self
                .sim
                .research_progress_view(crate::sim::HUMAN)
                .is_some_and(|progress| progress.researching == crate::rules::Tech::UNSET)
            {
                self.ask_first_research();
            }
            true
        } else {
            false
        }
    }

    pub(in crate::client) fn move_selected(&mut self, command: Command, id: UnitId) -> bool {
        // Moving a worker off its job asks first.
        let Some(command) = self.ask_to_stop_work(command, id) else {
            return false;
        };
        self.move_selected_at_peace(command, id)
    }

    /// The move, once no job is left unfinished: one that would break a
    /// peace still asks.
    pub(in crate::client) fn move_selected_at_peace(
        &mut self,
        command: Command,
        id: UnitId,
    ) -> bool {
        let Some(command) = self
            .ask_to_attack(command, id)
            .and_then(|command| self.ask_stealth_target(command, id))
        else {
            return false;
        };
        self.move_selected_now(command, id)
    }

    /// The move, with nothing left to ask.
    pub(in crate::client) fn move_selected_now(&mut self, command: Command, id: UnitId) -> bool {
        let previous = self.sim.unit_position_view(id);
        if !self.sim.apply(command) {
            return false;
        }
        if let Some((x, y)) = self.sim.unit_position_view(id) {
            // Show our Manual Moves keeps the map on the unit as it goes.
            if Some((x, y)) != previous && self.shell.preferences.is_on(Toggle::ShowManualMoves) {
                self.focus_camera_on(x, y);
            }
        } else if self.play.selection.active_unit() == Some(id) {
            let active = self.play.selection.active_unit();
            let remaining = self
                .play
                .selection
                .units()
                .iter()
                .copied()
                .filter(|selected| *selected != id)
                .collect();
            self.set_unit_selection(remaining, active.filter(|selected| *selected != id));
        }
        // A unit that has spent its last move is no longer active.
        if self.play.selection.active_unit() == Some(id)
            && self
                .sim
                .unit_moves_left_view(id)
                .is_some_and(|moves_left| moves_left <= 0)
        {
            self.select_next_unit();
        }
        true
    }

    pub(super) fn set_unit_selection(&mut self, ids: Vec<UnitId>, active: Option<UnitId>) {
        self.play
            .selection
            .replace_units(ids, active, |id| self.sim.is_human_unit(id));
    }

    pub(super) fn select_unit_group(&mut self, ids: Vec<UnitId>, active: Option<UnitId>) {
        self.set_unit_selection(ids, active);
        self.play.selection.resume_group();
        self.play.action_page = 0;
        self.play.selection.city = None;
        self.play.stack_menu = None;
    }

    /// Passes the build preferences to the simulation, which reads them for our cities.
    pub(super) fn sync_build_preferences(&mut self) {
        self.sim
            .set_human_build_preferences(crate::sim::HumanBuildPreferences {
                capital_governor_default: self
                    .shell
                    .preferences
                    .is_on(Toggle::CapitalGovernorDefault),
                repeat_units: self.shell.preferences.is_on(Toggle::RepeatUnits),
                cancel_for_enemy: self.shell.preferences.is_on(Toggle::CancelForEnemy),
                cancel_for_friendly: self.shell.preferences.is_on(Toggle::CancelForFriendly),
            });
    }

    pub(super) fn show_city_info(&mut self, city_id: CityId) {
        self.play.selection.wait_active();
        self.play.city_panel.buildings_page = 0;
        self.play.city_panel.worklist_page = None;
        self.play.city_panel.queued_first = 0;
        self.play.city_panel.governor_draft = None;
        self.play.action_page = 0;
        self.play.selection.city = Some(city_id);
        self.set_unit_selection(Vec::new(), None);
        self.play.stack_menu = None;
    }

    fn sync_unit_selection(&mut self) {
        self.play
            .selection
            .reconcile_units(|id| self.sim.is_human_unit(id));
    }

    fn has_selected_city(&self) -> bool {
        self.play
            .selection
            .city
            .is_some_and(|id| self.sim.city_exists(id))
    }

    /// True once, when the last unit has its orders and the player has not
    /// asked the turn to wait.
    fn turn_ends_itself(&mut self) -> bool {
        // Whatever is up holds the turn open until it is closed.
        if self.turn_busy()
            || self.screens.overlay != Overlay::None
            || self.play.selection.city.is_some()
            || !self.presentation.playback.is_idle()
            || self.settling()
            || self.sim.is_over()
            || self.sim.capture_decision().is_some()
            || self.sim.conversion_offer().is_some()
            || self.sim.outbreak().is_some()
        {
            return false;
        }
        let has_units = self.sim.selectable_unit_ids_view().next().is_some();
        let had_units = std::mem::replace(&mut self.play.selection.had_units_to_order, has_units);
        had_units && !has_units && !self.shell.preferences.is_on(Toggle::AlwaysWait)
    }

    /// Where this turn's autosave goes.
    pub(crate) fn autosave_path(&self) -> std::path::PathBuf {
        saves::autosave_path(&self.sim.save_summary().date)
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.screens.overlay == Overlay::Menu
    }

    pub(crate) fn end_turn_if_done(&mut self) {
        if self.turn_ends_itself() {
            self.perform_action(UiAction::EndTurn);
        }
    }

    fn select_next_unit(&mut self) {
        let current = self.play.selection.active_unit().unwrap_or(UnitId::VIRTUAL);
        let (next, reset_waiting) = next_unit_id(
            self.sim
                .selectable_unit_ids_view()
                .filter(|id| !self.play.selection.skipped.contains(id)),
            current,
            &self.play.selection.waiting,
        );
        if reset_waiting {
            self.play.selection.waiting.clear();
        }
        self.play.action_page = 0;
        self.set_unit_selection(next.into_iter().collect(), next);
        self.play.selection.city = None;
        if let Some(id) = next
            && let Some((x, y)) = self.sim.unit_position_view(id)
        {
            self.focus_after_playback(x, y);
        }
    }

    fn has_moves_left(&self, id: UnitId) -> bool {
        self.sim
            .unit_moves_left_view(id)
            .is_some_and(|moves_left| moves_left > 0)
    }

    /// Selects `id` as the active unit and brings it into view, as for the next unit in turn.
    fn activate_unit(&mut self, id: UnitId) {
        if !self.sim.selectable_unit_ids_view().any(|unit| unit == id) {
            return self.select_next_unit();
        }
        self.play.action_page = 0;
        self.set_unit_selection(vec![id], Some(id));
        self.play.selection.city = None;
        if let Some((x, y)) = self.sim.unit_position_view(id) {
            self.focus_after_playback(x, y);
        }
    }

    fn toggle_goto(&mut self) {
        let on = self.play.targeting != TargetingMode::Goto;
        self.play.targeting = if on {
            TargetingMode::Goto
        } else {
            TargetingMode::None
        };
    }

    fn sentry_selected_unit(&mut self) {
        if let Some(id) = self.play.selection.active_unit()
            && let Some(view) = self.sim.unit_action_view(id)
            && self.sim.apply(Command::Sentry(id))
        {
            self.notify(format!(
                "{} is now on sentry duty.",
                view.leader_name
                    .unwrap_or_else(|| view_text::unit_label(view.unit_kind, view.scientific))
            ));
            self.select_next_unit();
        }
    }

    /// Fortified, working and carried units stay behind.
    fn select_stack(&mut self, same_type: bool) {
        let Some(active) = self.play.selection.active_unit() else {
            return;
        };
        let Some((x, y)) = self.sim.unit_position_view(active) else {
            return;
        };
        let kind_of = |id| self.sim.unit_context_view_by_id(id).map(|view| view.kind);
        let kind = kind_of(active);
        let ids: Vec<UnitId> = self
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
        self.play.targeting = TargetingMode::None;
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
            .play
            .selection
            .viewed_city
            .and_then(|id| cities.iter().position(|city| city.id == id));
        let next = match current {
            Some(index) => (index as i32 + step).rem_euclid(cities.len() as i32) as usize,
            None => 0,
        };
        let city = &cities[next];
        self.play.selection.viewed_city = Some(city.id);
        self.focus_camera_on(city.x, city.y);
        if step == 0 {
            self.show_city_info(city.id);
        }
    }

    fn cycle_unit(&mut self, step: i32) {
        let ids: Vec<UnitId> = self
            .sim
            .selectable_unit_ids_view()
            .filter(|id| !self.play.selection.skipped.contains(id))
            .collect();
        let current = self
            .play
            .selection
            .active_unit()
            .and_then(|id| ids.iter().position(|&other| other == id));
        let next = match current {
            Some(index) => ids[(index as i32 + step).rem_euclid(ids.len() as i32) as usize],
            None => match ids.first() {
                Some(&first) => first,
                None => return,
            },
        };
        self.play.action_page = 0;
        self.set_unit_selection(vec![next], Some(next));
        if let Some((x, y)) = self.sim.unit_position_view(next) {
            self.focus_camera_on(x, y);
        }
    }

    fn skip_selected_unit(&mut self) {
        if let Some(id) = self.play.selection.active_unit() {
            self.play.selection.skipped.insert(id);
            self.play.selection.waiting.remove(&id);
            self.select_next_unit();
        }
    }

    fn wait_selected_unit(&mut self) {
        if let Some(id) = self.play.selection.active_unit() {
            self.play.selection.waiting.insert(id);
            self.select_next_unit();
        }
    }
}

impl Game {
    /// Advances the screen by one frame before it is drawn: takes in what
    /// happened, queues its sounds and opens whatever is due.
    /// Counts the seconds spent playing. A gap longer than a few seconds (the
    /// window was asleep) adds nothing.
    fn tick_play_clock(&mut self, now: f64) {
        let (last, fraction) = &mut self.presentation.play_clock;
        let gap = last.replace(now).map_or(0.0, |last| now - last);
        if (0.0..=5.0).contains(&gap) {
            *fraction += gap;
        }
        if *fraction >= 1.0 {
            let whole = fraction.floor();
            *fraction -= whole;
            self.sim.add_play_seconds(whole as u64);
        }
    }

    pub(crate) fn update(&mut self, assets: &Assets) {
        self.sync_unit_selection();
        self.normalize_camera();
        let sound_unit = if self.turn_busy() {
            self.play.selection.active_unit()
        } else {
            self.presentation
                .unit_audio
                .pending_sound_unit
                .take()
                .or(self.play.selection.active_unit())
        };
        // What the turn prepared moved by itself; the rest the player ordered.
        let mut turn = std::mem::take(&mut self.presentation.turn_flow.prepared_events);
        let mut own = std::mem::take(&mut self.presentation.turn_flow.own_events);
        let mut events = std::collections::VecDeque::new();
        let preferences = self.shell.preferences;
        let animate_battles = preferences.is_on(Toggle::AnimateBattles);
        let sim = &self.sim;
        for moved in [&mut own, &mut turn] {
            moved.retain(|event| {
                animated(preferences, event, true, |owner| sim.allied(HUMAN, owner))
            });
            for event in moved.iter_mut() {
                presentation::apply_battle_animation_preference(event, animate_battles);
            }
        }
        if !self.turn_busy() {
            let mut incoming = self.sim.take_presentation_event_views();
            presentation::configure_combat_timing(&mut incoming, &assets.art_tileset);
            let sim = &self.sim;
            incoming.retain(|event| {
                animated(preferences, event, false, |owner| sim.allied(HUMAN, owner))
            });
            for event in incoming.iter_mut() {
                presentation::apply_battle_animation_preference(event, animate_battles);
            }
            events.extend(incoming);
        }
        self.queue_celebrations(&events);
        let now = get_time();
        for event in own.iter().chain(&turn).chain(&events) {
            if let PresentationEventView::Fortify { unit, .. } = event {
                self.presentation
                    .unit_audio
                    .fortify_started_at
                    .insert(unit.id, now);
            }
        }
        self.play_events(own, turn, events, now, sound_unit, assets);
        self.presentation
            .unit_audio
            .sound_requests
            .extend(self.presentation.playback.take_sound_requests());
        self.take_in_captions(assets, self.presentation.stage_clock.time());
        self.tick_play_clock(now);
        if !self.presentation.ceremonies.wonder_splashes.is_empty() {
            let art = assets.wonders();
            self.drop_wonders_without_splash(|wonder| art.has_splash(wonder));
        }
        let quiet = self.follow_up(now);
        self.refresh_fog_snapshot();
        self.hear_the_map(now);
        if !self.turn_busy()
            && !self.screens.overlay.hides_map()
            && self.screens.overlay != Overlay::Intro
        {
            self.queue_fidget_sound();
        } else {
            self.presentation.unit_audio.fidget_cycle = None;
        }
        if quiet {
            self.open_pending_city_view();
        }
    }

    /// Founding already advanced the unit selection. Keep it behind the city.
    fn open_pending_city_view(&mut self) {
        if let Some(city) = self.play.city_panel.pending_city_view.take() {
            self.play.selection.city = Some(city);
        }
    }

    /// A question before an action, drawn over the screen it was asked from:
    /// only its own answers can be clicked.
    fn draw_confirm_over(&mut self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let behind = self
            .presentation
            .ceremonies
            .confirm
            .as_ref()
            .map_or(Overlay::None, |question| question.behind());
        if self.has_selected_city() && behind == Overlay::None {
            self.draw_city_manager(assets, &mut Vec::new());
        } else {
            self.draw_world_map(assets);
            self.draw_hud(assets);
            if behind == Overlay::Diplomacy {
                draw_rectangle(
                    0.0,
                    0.0,
                    screen_width(),
                    screen_height(),
                    Color::from_rgba(4, 9, 12, 178),
                );
                self.draw_diplomacy(assets);
            }
        }
        self.draw_confirm(assets)
    }

    /// Draws the current frame and returns the interactive control hit boxes.
    pub(crate) fn draw(&mut self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        clear_background(Color::from_rgba(7, 20, 31, 255));
        self.presentation.hud_elements_drawn = 0;
        match self.screens.overlay {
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
            Overlay::Espionage => {
                return espionage_view::draw_espionage(&self.sim, &self.screens.espionage, assets);
            }
            Overlay::Menu if self.shell.menu_page == MenuPage::Preferences => {
                return self.draw_main_menu(&assets.menu, assets.standings());
            }
            _ => {}
        }
        if self.screens.overlay == Overlay::Confirm {
            return self.draw_confirm_over(assets);
        }
        if self.screens.overlay == Overlay::None && self.has_selected_city() {
            let mut actions = Vec::new();
            self.draw_city_manager(assets, &mut actions);
            actions.extend(self.draw_stack_menu(assets));
            return actions;
        }
        self.draw_world_map(assets);
        let mut actions = self.draw_hud(assets);
        if self.screens.overlay == Overlay::Intro {
            actions.clear();
            actions.extend(self.draw_intro());
            return actions;
        }
        if self.screens.overlay.dims_map() {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::from_rgba(4, 9, 12, 178),
            );
        }
        match self.screens.overlay {
            Overlay::Government => return self.draw_government(assets),
            Overlay::Election => return self.draw_election(assets),
            Overlay::Capture => return self.draw_capture(assets),
            Overlay::Outbreak => return self.draw_outbreak(assets),
            Overlay::Celebration => return self.draw_celebration(assets),
            Overlay::EndGame => return self.draw_end_game(assets),
            Overlay::CityNotice => return self.draw_city_notice(assets),
            Overlay::AdvisorPrompt => return self.draw_advisor_prompt(assets),
            Overlay::EraSplash => return self.draw_era_splash(assets),
            Overlay::WonderSplash => return self.draw_wonder_splash(assets),
            Overlay::Diplomacy => return self.draw_diplomacy(assets),
            Overlay::Menu => return self.draw_main_menu(&assets.menu, assets.standings()),
            Overlay::Saves => {
                return self
                    .shell
                    .save_dialog
                    .as_ref()
                    .map_or_else(Vec::new, |dialog| dialog.draw(&assets.menu));
            }
            _ => {}
        }
        if self.has_selected_city() {
            actions.clear();
            self.draw_city_manager(assets, &mut actions);
        }
        actions.extend(self.draw_stack_menu(assets));
        if let Some(text) = self.play.targeting.banner() {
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

    fn queue_fidget_sound(&mut self) {
        let Some(id) = self.play.selection.active_unit() else {
            self.presentation.unit_audio.fidget_cycle = None;
            return;
        };
        let Some(unit) = self.sim.unit_fidget_view(id) else {
            self.presentation.unit_audio.fidget_cycle = None;
            return;
        };
        if self.presentation.playback.is_active(id)
            || unit.working
            || !matches!(unit.state, UnitState::Idle | UnitState::Sentry)
        {
            self.presentation.unit_audio.fidget_cycle = None;
            return;
        }
        let period = FIDGET_PLAY_SECONDS + FIDGET_REST_SECONDS;
        if period <= 0.0 {
            return;
        }
        let now = get_time() as f32;
        let cycle = (now / period).floor() as i64;
        let phase = now.rem_euclid(period);
        let cycle_key = (unit.id, cycle);
        if phase < FIDGET_PLAY_SECONDS
            && self.presentation.unit_audio.fidget_cycle != Some(cycle_key)
        {
            self.presentation
                .unit_audio
                .sound_requests
                .push_back(effects::SoundRequest::unit(
                    unit.id,
                    (unit.kind, unit.dress),
                    "FIDGET",
                    0.0,
                ));
            self.presentation.unit_audio.fidget_cycle = Some(cycle_key);
        }
    }

    /// Hands this frame's sounds to the effects player.
    pub(crate) fn play_sounds(&mut self, assets: &Assets, player: &mut EffectsPlayer) {
        if std::mem::take(&mut self.presentation.unit_audio.cancel_scheduled) {
            player.cancel_scheduled();
        }
        for sound in self.take_game_sounds() {
            player.play(sound);
        }
        let mut units = Vec::new();
        for request in self.presentation.unit_audio.sound_requests.drain(..) {
            let delay = request.delay_seconds;
            match request.sound {
                effects::Sound::Game(sound) => player.play_after(sound, delay),
                effects::Sound::Unit {
                    kind,
                    dress,
                    action,
                    ..
                } => units.extend(
                    assets
                        .unit_sound_path(kind, dress, action)
                        .map(|path| (path, delay)),
                ),
            }
        }
        let (muted, volume) = self.shell.preferences.effects();
        player.update(units, muted, volume);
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
    let label: &str = &fitted;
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
    use crate::sim::UnitId;

    #[test]
    fn the_turn_ends_itself_only_when_asked_once_the_last_unit_has_orders() {
        for wait in [true, false] {
            let mut game = Game::from_simulation(crate::sim::Simulation::new(
                crate::test_support::seeded_map(),
            ));
            if !wait {
                game.shell
                    .preferences
                    .apply(preferences_screen::Change::Toggle(Toggle::AlwaysWait));
            }
            assert!(!game.turn_ends_itself());
            let ids: Vec<UnitId> = game.sim.selectable_unit_ids_view().collect();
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
            let ids: Vec<UnitId> = ids.into_iter().map(UnitId::new).collect();
            for mask in 0..(1 << ids.len()) {
                let waiting: std::collections::BTreeSet<_> = ids
                    .iter()
                    .copied()
                    .enumerate()
                    .filter_map(|(index, id)| (mask & (1 << index) != 0).then_some(id))
                    .collect();
                for current in [0, 2, 3, 4, 7, 10, 99].map(UnitId::new) {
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
    fn client_notices_stay_out_of_the_campaign() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let before = game.sim.campaign_notifications_view().to_vec();
        let saved = game.sim.review_simulation().encode_campaign().unwrap();
        for index in 0..11 {
            game.notify(format!("notice {index}"));
        }
        game.notify_important("Save failed.");
        // Nothing reached the campaign or its saved form.
        assert_eq!(game.sim.campaign_notifications_view(), before.as_slice());
        assert_eq!(
            game.sim.review_simulation().encode_campaign().unwrap(),
            saved
        );
        // Only the failure is shown; routine client lines are our own words.
        assert_eq!(game.shell.notices.pending_toasts(), ["Save failed."]);
    }

    #[test]
    fn selection_switches_between_city_and_ordered_human_group() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let units: Vec<_> = game.sim.selectable_unit_ids_view().collect();
        let (a, b) = (units[0], units[1]);
        let foreign = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.owner != HUMAN)
            .unwrap()
            .unit_id();
        let city = CityId::new(1);
        game.show_city_info(city);
        game.play.selection.skipped.insert(a);
        game.play.selection.waiting.insert(b);
        game.play.action_page = 2;
        game.select_unit_group(vec![b, foreign, a, b, a], Some(foreign));
        assert_eq!(game.play.selection.city, None);
        assert_eq!(game.play.selection.units(), &[b, a]);
        assert_eq!(game.play.selection.active_unit(), Some(b));
        assert!(!game.play.selection.skipped.contains(&a));
        assert!(!game.play.selection.waiting.contains(&b));
        assert_eq!(game.play.action_page, 0);

        game.select_unit_group(vec![b, a], Some(a));
        assert_eq!(game.play.selection.active_unit(), Some(a));
        game.show_city_info(city);
        assert_eq!(game.play.selection.city, Some(city));
        assert!(game.play.selection.units().is_empty());
        assert_eq!(game.play.selection.active_unit(), None);
        assert!(game.play.selection.waiting.contains(&a));
    }

    #[test]
    fn selection_reconciles_suspended_and_lost_group_members() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let units: Vec<_> = game.sim.selectable_unit_ids_view().collect();
        let (a, b) = (units[0], units[1]);
        game.select_unit_group(vec![a, b], Some(b));
        assert!(game.play.selection.wait_active());
        assert_eq!(game.play.selection.active_unit(), None);
        game.sync_unit_selection();
        assert_eq!(game.play.selection.active_unit(), Some(a));
        game.play.selection.reconcile_units(|id| id != a);
        assert_eq!(game.play.selection.units(), &[b]);
        assert_eq!(game.play.selection.active_unit(), Some(b));
        game.play.selection.reconcile_units(|_| false);
        assert!(game.play.selection.units().is_empty());
        assert_eq!(game.play.selection.active_unit(), None);
    }

    #[test]
    fn founding_a_city_hands_the_focus_to_the_next_unit() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let settler = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Settler)
            .map(|unit| unit.unit_id())
            .expect("human settler");
        game.set_unit_selection(vec![settler], Some(settler));
        game.perform_action(UiAction::FoundCity);
        let next = game
            .play
            .selection
            .active_unit()
            .expect("next unit is active");
        assert_ne!(next, settler);
        game.open_pending_city_view();
        assert!(game.play.selection.city.is_some());
        assert_eq!(game.play.selection.active_unit(), Some(next));
        game.perform_action(UiAction::CloseCity);
        assert_eq!(game.play.selection.city, None);
        assert_eq!(game.play.selection.units(), &[next]);
        assert_eq!(game.play.selection.active_unit(), Some(next));
        assert!(game.sim.selectable_unit_ids_view().any(|id| id == next));
    }

    #[test]
    fn selected_city_requires_a_live_city() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        assert!(!game.has_selected_city());
        let settler = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Settler)
            .unwrap()
            .unit_id();
        assert!(game.found_city(settler));
        let city = game.sim.review_simulation().cities()[0].city_id();
        game.show_city_info(city);
        assert!(game.has_selected_city());
        game.play.selection.city = Some(CityId::new(999_999));
        assert!(!game.has_selected_city());
    }

    #[test]
    fn clicking_a_garrisoned_city_selects_its_unit() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let settler = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Settler)
            .map(|unit| unit.unit_id())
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
            .map(|unit| unit.unit_id())
            .expect("garrisoned unit");

        game.play.selection.city = None;
        game.set_unit_selection(vec![garrison], Some(garrison));
        assert!(
            game.sim
                .review_simulation()
                .units()
                .iter()
                .find(|unit| unit.unit_id() == garrison)
                .unwrap()
                .moves_left
                > 0
        );
        game.select_at(city.x, city.y);

        assert_eq!(game.play.selection.city, None);
        assert_eq!(game.play.selection.active_unit(), Some(garrison));
        let waited = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.unit_id() == garrison)
            .unwrap();
        assert!(waited.moves_left > 0);
        assert_eq!(waited.state, UnitState::Idle);
    }

    #[test]
    fn a_unit_that_spends_its_last_move_is_no_longer_selected() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let id = game
            .sim
            .selectable_unit_ids_view()
            .next()
            .expect("human unit with movement remaining");
        game.set_unit_selection(vec![id], Some(id));
        let mut exhausted = false;
        for direction in 0..8 {
            if game.move_selected(Command::MoveByDirection(id, direction), id)
                && game.sim.unit_moves_left_view(id) == Some(0)
            {
                exhausted = true;
                break;
            }
        }
        assert!(exhausted, "no direction used up the unit's moves");
        assert_ne!(game.play.selection.active_unit(), Some(id));
    }

    #[test]
    fn a_grouped_unit_that_spends_its_last_move_is_no_longer_active() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let mut units: Vec<_> = game.sim.selectable_unit_ids_view().collect();
        units.sort_unstable();
        assert!(units.len() >= 2);
        let id = units[0];
        game.set_unit_selection(vec![units[0], units[1]], Some(id));
        let mut exhausted = false;
        for direction in 0..8 {
            if game.move_selected(Command::MoveByDirection(id, direction), id)
                && game.sim.unit_moves_left_view(id) == Some(0)
            {
                exhausted = true;
                break;
            }
        }
        assert!(exhausted, "no direction used up the unit's moves");
        assert_ne!(game.play.selection.active_unit(), Some(id));
    }

    #[test]
    fn a_group_go_to_hands_the_focus_to_the_next_unit() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let mut units: Vec<_> = game.sim.selectable_unit_ids_view().collect();
        units.sort_unstable();
        assert!(units.len() >= 2);
        let (active, mate) = (units[0], units[1]);
        game.set_unit_selection(vec![active, mate], Some(active));
        let (x, y) = game.sim.unit_position_view(active).unwrap();
        game.play.targeting = TargetingMode::Goto;
        game.click_map_tile(Vec2::ZERO, x + 2, y);
        assert_ne!(game.play.selection.active_unit(), Some(active));
        assert!(game.play.selection.units().len() <= 1);
    }

    #[test]
    fn automating_the_active_unit_deselects_it() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let id = game
            .sim
            .selectable_unit_ids_view()
            .find(|&id| {
                game.sim
                    .unit_action_view(id)
                    .is_some_and(|view| view.automate)
            })
            .expect("human unit that can be automated");
        game.set_unit_selection(vec![id], Some(id));
        game.perform_action(UiAction::Automate);
        assert_ne!(game.play.selection.active_unit(), Some(id));
    }

    #[test]
    fn clicking_an_empty_map_tile_waits_and_deselects_the_active_unit() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let unit_id = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.owner == HUMAN && unit.moves_left > 0)
            .map(|unit| unit.unit_id())
            .expect("human unit with movement remaining");
        game.set_unit_selection(vec![unit_id], Some(unit_id));

        let wrap = game.map_wrap();
        let empty = (0..wrap.height())
            .flat_map(|y| (0..wrap.width()).map(move |x| (x, y)))
            .find(|&(x, y)| {
                game.sim.human_city_at_view(x, y).is_none()
                    && game.sim.human_units_at_view(x, y).is_empty()
            })
            .expect("empty map tile");

        game.select_at(empty.0, empty.1);

        assert_eq!(game.play.selection.active_unit(), None);
        let waited = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.unit_id() == unit_id)
            .unwrap();
        assert!(waited.moves_left > 0);
        assert_eq!(waited.state, UnitState::Idle);
        assert!(game.play.selection.waiting.contains(&unit_id));
    }

    #[test]
    fn waiting_defers_focus_until_other_active_units_are_handled() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let mut units: Vec<_> = game.sim.selectable_unit_ids_view().collect();
        units.sort_unstable();
        assert!(units.len() >= 2);
        game.set_unit_selection(vec![units[0]], Some(units[0]));

        game.wait_selected_unit();
        assert_eq!(game.play.selection.active_unit(), Some(units[1]));
        assert!(game.play.selection.waiting.contains(&units[0]));
        assert!(
            game.sim
                .unit_moves_left_view(units[0])
                .is_some_and(|moves_left| moves_left > 0)
        );

        game.wait_selected_unit();
        assert_eq!(game.play.selection.active_unit(), Some(units[0]));
        assert!(game.play.selection.waiting.is_empty());
    }

    #[test]
    fn skipping_dismisses_a_unit_until_the_next_turn() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let mut units: Vec<_> = game.sim.selectable_unit_ids_view().collect();
        units.sort_unstable();
        assert!(units.len() >= 2);
        game.set_unit_selection(vec![units[0]], Some(units[0]));

        game.skip_selected_unit();
        assert!(game.play.selection.skipped.contains(&units[0]));
        assert_eq!(game.play.selection.active_unit(), Some(units[1]));

        // Cycling never brings the skipped unit back, even when it is the only
        // one left that Wait would have offered again.
        for unit in &units[1..] {
            game.set_unit_selection(vec![*unit], Some(*unit));
            game.skip_selected_unit();
        }
        assert_eq!(game.play.selection.active_unit(), None);
        game.cycle_unit(1);
        assert_eq!(game.play.selection.active_unit(), None);

        // Choosing a skipped unit by hand takes it back.
        game.select_unit_group(vec![units[0]], Some(units[0]));
        assert!(!game.play.selection.skipped.contains(&units[0]));
        assert_eq!(game.play.selection.active_unit(), Some(units[0]));
    }
}
