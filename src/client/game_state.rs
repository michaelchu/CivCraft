//! Groups of `Game` state that change together.

use super::{
    Building, PresentationEventView, Vec2, celebration, city_manager, era_splash, turn_processing,
    unit_sound,
};

/// Background turn processing and what is waiting on it.
#[derive(Default)]
pub(super) struct TurnFlow {
    pub(super) background: Option<crate::background::Task<crate::sim::CompletedTurn>>,
    pub(super) preparing: Option<turn_processing::TurnPreparation>,
    pub(super) prepared_events: std::collections::VecDeque<PresentationEventView>,
    pub(super) pending_autosave: Option<Vec<u8>>,
    pub(super) pending_notices: Vec<(String, bool)>,
}

/// Which units and city the player has selected, and which are set aside.
pub(super) struct Selection {
    pub(super) unit: Option<u32>,
    pub(super) units: Vec<u32>,
    pub(super) city: Option<u32>,
    /// The city the arrows above the info box last showed.
    pub(super) viewed_city: Option<u32>,
    pub(super) waiting: std::collections::BTreeSet<u32>,
    /// Units dismissed with Skip Turn; they are not offered again until the next turn.
    pub(super) skipped: std::collections::BTreeSet<u32>,
    /// Whether a unit was waiting for orders when last looked at.
    pub(super) had_units_to_order: bool,
}

/// City-screen paging and the sale, worklist and governor drafts in progress.
#[derive(Default)]
pub(super) struct CityPanel {
    pub(super) pending_city_view: Option<u32>,
    pub(super) buildings_page: usize,
    /// The building the player is being asked about selling.
    pub(super) pending_sale: Option<Building>,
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
    pub(super) era_sound_due: bool,
    /// The turn of the last election whose results were closed.
    pub(super) election_seen: Option<i32>,
    /// When the historical ranking came up, and whether it has been closed.
    pub(super) ranking_opened: f64,
    pub(super) ranking_seen: bool,
    pub(super) verdict_seen: bool,
    /// Leaders whose new proposals open the diplomacy screen once the turn
    /// has finished playing out.
    pub(super) proposals: std::collections::VecDeque<usize>,
    pub(super) election_choice: usize,
    pub(super) capture_choice: usize,
    pub(super) outbreak_choice: usize,
    /// Disorder and Great Wonder notices from the Domestic Advisor, oldest first.
    pub(super) city_notices: std::collections::VecDeque<String>,
    /// Cities that finished a unit and are waiting for their build orders to be set.
    pub(super) build_order_cities: std::collections::VecDeque<u32>,
    /// Each city's state when the last turn ended, to tell what has changed since.
    pub(super) city_states: Option<std::collections::BTreeMap<u32, super::city_notices::CityState>>,
}

/// Unit sound cues and the fortify animation clocks.
#[derive(Default)]
pub(super) struct UnitAudio {
    pub(super) sound_requests: std::collections::VecDeque<unit_sound::UnitSoundRequest>,
    pub(super) pending_sound_unit: Option<u32>,
    pub(super) fidget_cycle: Option<(u32, i64)>,
    pub(super) fortify_started_at: std::collections::HashMap<u32, f64>,
}

/// Where the map view is centered and how far it is zoomed.
pub(super) struct MapCamera {
    pub(super) position: Vec2,
    pub(super) zoom: f32,
}
