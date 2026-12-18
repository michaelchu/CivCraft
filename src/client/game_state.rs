//! Groups of `Game` state that change together.

use super::{
    AppRequest, MenuPage, Overlay, Preferences, PresentationEventView, ResearchTree, StackMenu,
    StandingsPage, TargetingMode, Vec2, celebration, city_manager, diplomacy_screen, effects,
    era_splash, espionage_view, foreign_list, hud, input, list_state, presentation, research_tree,
    research_view, saves, turn_processing, wonder_splash,
};
use crate::sim::{CityId, UnitId};

/// The application shell: menus, settings, the save dialog, the request the
/// program's loop acts on, and the client's transient messages.
pub(crate) struct Shell {
    pub(super) menu_page: MenuPage,
    pub(crate) preferences: Preferences,
    /// What X on the Preferences screen goes back to.
    pub(super) preferences_before: Preferences,
    /// Whether the Map Scroll Speed list is open.
    pub(super) scroll_speeds_open: bool,
    /// Set for the program's loop to act on.
    pub(crate) app_request: Option<AppRequest>,
    pub(super) save_dialog: Option<saves::SaveDialog>,
    pub(super) toast: Toast,
    /// The client's own messages, kept out of the campaign's notifications.
    pub(super) notices: ClientNotices,
}

impl Shell {
    /// A closed shell whose toasts start after the campaign's newest notification.
    pub(super) fn starting_after(last_notification_id: u64) -> Self {
        Self {
            menu_page: MenuPage::Main,
            preferences: Preferences::default(),
            preferences_before: Preferences::default(),
            scroll_speeds_open: false,
            app_request: None,
            save_dialog: None,
            toast: Toast::starting_after(last_notification_id),
            notices: ClientNotices::default(),
        }
    }
}

/// Which full-screen overlay is open, and each overlay's own scroll, tab and
/// pick state.
pub(super) struct Screens {
    pub(super) overlay: Overlay,
    pub(super) espionage: espionage_view::Choices,
    pub(super) spaceship: SpaceshipScreen,
    pub(super) diplomacy: diplomacy_screen::DiplomacyState,
    pub(super) research_screen: research_view::ResearchScreen,
    pub(super) research_tree: &'static ResearchTree,
    pub(super) foreign: foreign_list::ForeignScreen,
    pub(super) standings_page: StandingsPage,
    pub(super) standings_menu: bool,
    /// Scroll positions and picks of the city, unit, culture and trade lists.
    pub(super) lists: list_state::ListState,
    /// The row picked in "Government Types".
    pub(super) government_choice: usize,
}

impl Screens {
    /// No overlay open, every list at its top.
    pub(super) fn new() -> Self {
        Self {
            overlay: Overlay::None,
            espionage: Default::default(),
            spaceship: Default::default(),
            diplomacy: Default::default(),
            research_screen: Default::default(),
            research_tree: research_tree::shared_tree(),
            foreign: Default::default(),
            standings_page: StandingsPage::Score,
            standings_menu: false,
            lists: Default::default(),
            government_choice: 0,
        }
    }
}

/// In-play interaction: what is selected, what the next click means, where
/// the camera looks, and the city screen's drafts.
pub(super) struct Interaction {
    pub(super) selection: Selection,
    pub(super) targeting: TargetingMode,
    pub(super) stack_menu: Option<StackMenu>,
    pub(super) pointer: input::PointerState,
    pub(super) map_camera: MapCamera,
    pub(super) city_panel: CityPanel,
    /// The page of unit actions the info box shows.
    pub(super) action_page: usize,
}

impl Interaction {
    /// Starts with `unit` selected and the camera centered on `camera`.
    pub(super) fn new(unit: Option<UnitId>, camera: Vec2, zoom: f32) -> Self {
        Self {
            selection: Selection {
                unit,
                units: unit.into_iter().collect(),
                city: None,
                viewed_city: None,
                waiting: Default::default(),
                skipped: Default::default(),
                had_units_to_order: false,
            },
            targeting: TargetingMode::None,
            stack_menu: None,
            pointer: Default::default(),
            map_camera: MapCamera {
                position: camera,
                zoom,
                glide: None,
            },
            city_panel: Default::default(),
            action_page: 0,
        }
    }
}

/// What the player is shown or hears over time: event playback, one-shot
/// ceremonies, unit sounds, the turn pipeline and per-frame caches.
pub(crate) struct Presentation {
    pub(super) playback: presentation::Playback,
    pub(super) stage_clock: presentation::pacing::StageClock,
    pub(super) ceremonies: Ceremonies,
    pub(super) unit_audio: UnitAudio,
    pub(super) ambience: presentation::ambience::Ambience,
    pub(super) game_sounds: presentation::screen_sounds::GameSounds,
    pub(super) turn_flow: TurnFlow,
    pub(super) overlay_cache: std::cell::RefCell<super::tileset::OverlayCache>,
    pub(super) ground_pattern: std::cell::RefCell<super::tileset::GroundPattern>,
    pub(super) minimap_cache: std::cell::RefCell<hud::MinimapCache>,
    pub(super) fog_snapshot: Option<super::maps::fog::FogSnapshot>,
    pub(crate) hud_elements_drawn: usize,
    /// Notices said above their tiles on the map.
    pub(super) captions: Vec<presentation::captions::MapCaption>,
    /// A fixed time for captions to be drawn at, for UI review.
    pub(super) caption_clock: Option<f64>,
    /// When the play clock last ran, and the part of a second not yet added.
    pub(super) play_clock: (Option<f64>, f64),
}

impl Presentation {
    /// Nothing playing; `seen_era` and `seen_election` are already shown.
    pub(super) fn new(seen_era: crate::rules::TechEra, seen_election: Option<i32>) -> Self {
        Self {
            playback: Default::default(),
            stage_clock: Default::default(),
            ceremonies: Ceremonies {
                celebrations: Default::default(),
                seen_era,
                era_splash: None,
                ruler_title: String::new(),
                wonder_splashes: Default::default(),
                election_seen: seen_election,
                ranking_opened: 0.0,
                ranking_seen: false,
                verdict_seen: false,
                end_game_seen: false,
                proposals: Default::default(),
                election_choice: 0,
                capture_choice: 0,
                outbreak_choice: 1,
                city_notices: Default::default(),
                city_notice_choice: 0,
                confirm: None,
                confirm_choice: 0,
                build_order_cities: Default::default(),
                prompts: Default::default(),
                prompt: Default::default(),
                population_asked: Default::default(),
                population_quiet: Default::default(),
                governments_open: None,
                knew_writing: None,
                last_choice: None,
                news_seen: None,
                city_states: None,
                #[cfg(any(test, feature = "ui-review"))]
                fixed_rolls: false,
            },
            unit_audio: Default::default(),
            ambience: Default::default(),
            game_sounds: Default::default(),
            turn_flow: Default::default(),
            overlay_cache: Default::default(),
            ground_pattern: Default::default(),
            minimap_cache: Default::default(),
            fog_snapshot: None,
            hud_elements_drawn: 0,
            captions: Vec::new(),
            caption_clock: None,
            play_clock: (None, 0.0),
        }
    }
}

/// Background turn processing and what is waiting on it.
#[derive(Default)]
pub(super) struct TurnFlow {
    pub(super) background: Option<crate::background::Task<turn_processing::WorkerResult>>,
    pub(super) timing: Option<turn_processing::TurnTiming>,
    pub(super) preparing: Option<turn_processing::TurnPreparation>,
    /// Our own units' moves as the turn ended, shown before the rest.
    pub(super) own_events: std::collections::VecDeque<PresentationEventView>,
    pub(super) prepared_events: std::collections::VecDeque<PresentationEventView>,
    pub(super) pending_autosave: Option<Vec<u8>>,
    pub(super) pending_notices: Vec<(String, bool)>,
    /// The finished turn is still being shown.
    pub(super) playing: bool,
    /// The unit to activate once the finished turn has been shown.
    pub(super) opening_unit: Option<UnitId>,
    /// Something was shown too recently for the next popup.
    pub(super) unsettled: bool,
    /// When the map last had something playing or open over it.
    pub(super) quiet_since: f64,
    /// Where the view goes once playback has finished.
    pub(super) pending_focus: Option<(i32, i32)>,
}

/// Which units and city the player has selected, and which are set aside.
pub(super) struct Selection {
    unit: Option<UnitId>,
    units: Vec<UnitId>,
    // The deferred city view after founding keeps the next unit selected.
    // Opening a city manually clears the unit group instead.
    pub(super) city: Option<CityId>,
    /// The city the arrows above the info box last showed.
    pub(super) viewed_city: Option<CityId>,
    pub(super) waiting: std::collections::BTreeSet<UnitId>,
    /// Units dismissed with Skip Turn; they are not offered again until the next turn.
    pub(super) skipped: std::collections::BTreeSet<UnitId>,
    /// Whether a unit was waiting for orders when last looked at.
    pub(super) had_units_to_order: bool,
}

impl Selection {
    pub(super) fn active_unit(&self) -> Option<UnitId> {
        self.unit
    }

    pub(super) fn units(&self) -> &[UnitId] {
        &self.units
    }

    pub(super) fn replace_units(
        &mut self,
        ids: Vec<UnitId>,
        active: Option<UnitId>,
        mut is_human: impl FnMut(UnitId) -> bool,
    ) {
        self.units.clear();
        for id in ids {
            if !self.units.contains(&id) && is_human(id) {
                self.units.push(id);
            }
        }
        self.unit = active
            .filter(|id| self.units.contains(id))
            .or_else(|| self.units.first().copied());
    }

    pub(super) fn resume_group(&mut self) {
        for id in &self.units {
            self.waiting.remove(id);
            self.skipped.remove(id);
        }
    }

    /// Clicking away suspends the active unit until a replacement is selected
    /// or the next sync restores the first surviving group member.
    pub(super) fn wait_active(&mut self) -> bool {
        if let Some(id) = self.unit.take() {
            self.waiting.insert(id);
            true
        } else {
            false
        }
    }

    pub(super) fn reconcile_units(&mut self, mut is_human: impl FnMut(UnitId) -> bool) {
        self.units.retain(|id| is_human(*id));
        if self.unit.is_none_or(|id| !self.units.contains(&id)) {
            self.unit = self.units.first().copied();
        }
    }
}

/// City-screen paging and the sale, worklist and governor drafts in progress.
#[derive(Default)]
pub(super) struct CityPanel {
    pub(super) pending_city_view: Option<CityId>,
    pub(super) buildings_page: usize,
    pub(super) worklist_page: Option<usize>,
    /// The first queued entry shown in the city screen's queue panel.
    pub(super) queued_first: usize,
    pub(super) governor_draft: Option<city_manager::GovernorDraft>,
}

/// Announcements, splashes and picks that are shown once and then closed.
pub(super) struct Ceremonies {
    /// Starts and ends of We Love the King Day we have yet to report.
    pub(super) celebrations: std::collections::VecDeque<celebration::Report>,
    /// The latest era whose arrival has been shown, or needs no showing.
    pub(super) seen_era: crate::rules::TechEra,
    pub(super) era_splash: Option<era_splash::Splash>,
    /// How the open popup addresses the ruler, drawn when it opened.
    pub(super) ruler_title: String,
    /// Wonders our cities completed, oldest first, waiting for their splash.
    pub(super) wonder_splashes: std::collections::VecDeque<wonder_splash::Completion>,
    /// The turn of the last election whose results were closed.
    pub(super) election_seen: Option<i32>,
    /// When the historical ranking came up, and whether it has been closed.
    pub(super) ranking_opened: f64,
    pub(super) ranking_seen: bool,
    pub(super) verdict_seen: bool,
    /// Whether the popup before the picture has been closed.
    pub(super) end_game_seen: bool,
    /// Leaders whose new proposals open the diplomacy screen once the turn
    /// has finished playing out.
    pub(super) proposals: std::collections::VecDeque<usize>,
    pub(super) election_choice: usize,
    pub(super) capture_choice: usize,
    pub(super) outbreak_choice: usize,
    /// Disorder and Great Wonder notices from the Domestic Advisor, oldest first.
    pub(super) city_notices: std::collections::VecDeque<super::city_notices::CityNotice>,
    /// The round button picked in the open city notice.
    pub(super) city_notice_choice: usize,
    /// A question before an action, or a line saying why it cannot be taken.
    pub(super) confirm: Option<crate::client::reports::confirm::Confirmation>,
    /// The answer picked in the open question.
    pub(super) confirm_choice: usize,
    /// Cities that finished a unit and are waiting for their build orders to be set.
    pub(super) build_order_cities: std::collections::VecDeque<CityId>,
    /// The advisors' questions about research and production, oldest first.
    pub(super) prompts: std::collections::VecDeque<super::advisor_prompts::Prompt>,
    /// The open question's answers so far.
    pub(super) prompt: super::advisor_prompts::PromptState,
    /// The size caps already asked about, so each is asked once, and the
    /// cities whose answer was "don't ask me again".
    pub(super) population_asked: std::collections::BTreeSet<(CityId, &'static str)>,
    pub(super) population_quiet: std::collections::BTreeSet<CityId>,
    /// The governments we could adopt at the last look, so that a new one is
    /// asked about once; unset until the first look.
    pub(super) governments_open: Option<Vec<crate::sim::Government>>,
    /// Whether we knew Writing at the last look; unset until the first.
    pub(super) knew_writing: Option<bool>,
    /// When, and on which row, a popup's choice was last clicked, to tell a
    /// double click.
    pub(super) last_choice: Option<(f64, usize)>,
    /// The newest notice already looked at for an advisor's news popup; unset
    /// until the first look, so older news stays quiet.
    pub(super) news_seen: Option<u64>,
    /// Each city's state when the last turn ended, to tell what has changed since.
    pub(super) city_states:
        Option<std::collections::BTreeMap<CityId, super::city_notices::CityState>>,
    /// A UI review draws every random pick as 0, so its captures repeat.
    #[cfg(any(test, feature = "ui-review"))]
    pub(super) fixed_rolls: bool,
}

/// Unit sound cues and the fortify animation clocks.
#[derive(Default)]
pub(super) struct UnitAudio {
    pub(super) sound_requests: std::collections::VecDeque<effects::SoundRequest>,
    pub(super) pending_sound_unit: Option<UnitId>,
    pub(super) fidget_cycle: Option<(UnitId, i64)>,
    pub(super) fortify_started_at: std::collections::HashMap<UnitId, f64>,
    /// Events were skipped, so their later sounds should not play.
    pub(super) cancel_scheduled: bool,
}

/// Where the map view is centered and how far it is zoomed.
pub(super) struct MapCamera {
    pub(super) position: Vec2,
    pub(super) zoom: f32,
    pub(super) glide: Option<super::turn_playback::Glide>,
}

/// Messages the client raises itself, such as save and load failures. They
/// are shown with the campaign's notifications but never enter the campaign,
/// so they are not saved and do not use up its bounded notification history.
/// Only failures are shown; routine client messages ("Campaign saved.") are
/// our own wording and are dropped.
#[derive(Default)]
pub(super) struct ClientNotices {
    /// Important notices not yet shown as a toast.
    toasts: Vec<String>,
}

impl ClientNotices {
    pub(super) fn post(&mut self, _after_notification: u64, text: String, important: bool) {
        if important {
            self.toasts.push(text);
        }
    }

    #[cfg(test)]
    pub(super) fn pending_toasts(&self) -> &[String] {
        &self.toasts
    }
}

/// The important notifications, shown one after another above the routine ones.
#[derive(Default)]
pub(super) struct Toast {
    /// The text and the time it came up.
    active: Option<(String, f64)>,
    waiting: std::collections::VecDeque<String>,
    /// The newest notification already looked at.
    last_notification_id: u64,
}

impl Toast {
    /// Seeds the seen mark so notifications that predate the client stay quiet.
    pub(super) fn starting_after(last_notification_id: u64) -> Self {
        Self {
            active: None,
            waiting: Default::default(),
            last_notification_id,
        }
    }

    /// Takes in new campaign notifications and the client's own important
    /// notices at `now`, and moves on from a toast that has run out.
    pub(super) fn refresh(
        &mut self,
        notifications: &[crate::sim::Notification],
        notices: &mut ClientNotices,
        now: f64,
        say: &dyn Fn(&crate::sim::Notification) -> String,
    ) {
        self.waiting.extend(notices.toasts.drain(..));
        let (newest_seen, news) =
            super::hud::new_important_toasts(notifications, self.last_notification_id, say);
        self.last_notification_id = newest_seen;
        self.waiting.extend(news);
        // The last one stays longer than one with more behind it.
        let time = if self.waiting.is_empty() { 6.0 } else { 2.5 };
        if self
            .active
            .as_ref()
            .is_none_or(|(_, since)| now - since > time)
        {
            self.active = self.waiting.pop_front().map(|message| (message, now));
        }
    }

    pub(super) fn message(&self) -> Option<&str> {
        self.active.as_ref().map(|(message, _)| message.as_str())
    }
}

/// What the spaceship screen is listing, and how many parts it has announced.
#[derive(Default)]
pub(super) struct SpaceshipScreen {
    /// Whether the screen is listing the space race.
    pub(super) race_shown: bool,
    /// Components built when last looked, to show each new one.
    parts_seen: Option<usize>,
}

impl SpaceshipScreen {
    /// Records `built` parts. Returns whether a new one should bring the screen
    /// up: only when nothing else is in the way (`clear`).
    pub(super) fn note_built(&mut self, built: usize, clear: bool) -> bool {
        let new = self.parts_seen.is_some_and(|seen| built > seen);
        if !new {
            self.parts_seen = Some(built);
            false
        } else if clear {
            self.parts_seen = Some(built);
            self.race_shown = false;
            true
        } else {
            false
        }
    }
}
