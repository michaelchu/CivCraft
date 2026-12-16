//! Turn resolution and campaign rules over the shared [`Simulation`] state.
//!
//! `Simulation` is the authority for gameplay: modules implement focused
//! systems for movement, cities, diplomacy, research, economy, AI, and other
//! rules, while [`Command`] is the player-action boundary used by the client.
//! Most systems mutate the same state directly so a completed action is visible
//! to later systems in the current phase.
//!
//! [`model`] contains the persistent campaign entities and their rule data;
//! [`topology`] defines map geometry shared with map generation and rendering.
//! [`turn`] coordinates phase order. [`save`] serializes persistent state and
//! rebuilds transient caches after loading. Per-player observations and AI
//! memories are kept distinct from live map state to prevent hidden information
//! from leaking into presentation or decisions: a `Tile` records only which
//! players know it (`known_by`); each seat's sight and remembered tiles live in
//! the observed map's `SeatViews` and `ObservedMap`.
//!
//! Preserve deterministic ordering and random-stream boundaries when changing
//! rules: tests and reference fixtures depend on both, and several derived
//! fields are deliberately skipped during save serialization.
//!
//! The modules live in subsystem folders, in this order, lowest first: `state`
//! (entities, ids, caches, the static unit catalog and unit lookups, and the
//! shared campaign kinds such as `Government`, `Pact` and `Base`), the event sinks
//! (`io/trace`, `io/lifecycle`, the military and research observation sinks,
//! and `presentation`), `unit` (unit rules and the combat and movement rule
//! tables), `mobility` (movement and path finding), `military`, `environment`
//! (climate, disasters, borders, observed map), `finance`, `science`, `urban`
//! (cities), `politics` (diplomacy, government, religion, score), `agents`
//! (computer players), the readers of everything (`io/observation`, `io/save`)
//! and this level (commands, the turn pipeline and the client layer). A folder
//! names only what sits at or below it; `layering_tests.rs` enforces that for
//! named paths and lists the remaining exceptions (docs/SIMULATION_STATE.md,
//! "Simulation folder order").

pub use religion::{FaithPolicy, ReligionId};
// Consumer façades: each client crate imports from one of these, and the
// feature gates for what it may see live in that façade, not at this root.
#[cfg(feature = "desktop")]
pub mod client;
#[cfg(any(test, feature = "desktop"))]
#[doc(hidden)]
pub mod review;
pub mod scenario;
// The public interface a computer seat's agent plays through.
pub mod agent_api;

mod brains;
#[cfg(feature = "desktop")]
mod client_api;
#[cfg(any(test, feature = "desktop"))]
mod client_views;
mod commands;
pub use diplomacy::{EspionageMission, EspionageRisk};
pub use disease::Outbreak;
use disease::OutbreakReports;
mod headless;
mod presentation;
pub use crate::random::GameRng;
use crate::rules::game_rules::{GameRules, Handicaps};
use crate::rules::seating::{self, RosterChoice, StartPlace};
use crate::world::Regions;
pub use presentation::VisualEvent;
use score::NationScore;
mod turn;
use climate::ClimateState;
use spaceship::{SpaceRace, Spaceship};
#[cfg(any(test, feature = "scenarios"))]
mod drive;
#[cfg(any(test, feature = "scenarios"))]
mod fixtures;
#[cfg(test)]
mod research_phase_tests;
#[cfg(any(test, feature = "desktop"))]
mod ui_review;
pub use commands::Command;
#[cfg(test)]
mod roster_actions_tests;
pub use verdict::GameResult;
use volcanoes::VolcanoState;
pub use worklist::WorklistEdit;

// Subsystem folders. Each declares its modules and `sim.rs` re-exports them
// below, so `super::movement`-style paths and the public `civcraft_sim::...`
// paths do not depend on which folder a module lives in. See
// `docs/SIM_SPLIT_PLAN.md` ("Step 2 layout").
mod agents;
mod environment;
mod finance;
mod io;
mod military;
mod mobility;
mod politics;
mod science;
mod state;
mod unit;
mod urban;
use crate::rules::engine_rules::EffectKind;
use crate::rules::{Building, Tech};
pub(in crate::sim) use agents::advisors;
pub(in crate::sim) use agents::ai;
pub(in crate::sim) use agents::ai_memory;
pub(in crate::sim) use agents::ai_strategy;
pub(in crate::sim) use agents::ai_traits;
use agents::attackers;
use agents::escorts;
pub(in crate::sim) use agents::ferries;
pub(in crate::sim) use agents::guards;
pub(in crate::sim) use agents::offense;
pub(in crate::sim) use agents::settlement_ferries;
pub(in crate::sim) use environment::climate;
pub(in crate::sim) use environment::disease;
pub(in crate::sim) use environment::harbor_network;
pub(in crate::sim) use environment::observed_map;
#[cfg(test)]
pub(in crate::sim) use environment::pollution;
pub(in crate::sim) use environment::terrain_work;
pub(in crate::sim) use environment::volcanoes;
pub(in crate::sim) use finance::economy;
pub(in crate::sim) use finance::trade_routes;
pub use governor::{CityGovernor, GovernorOrders};
pub use governor_production::{GovernorScopes, GovernorSheet, ProductionOrders};
// Only the desktop client facade re-exports these governor settings.
#[cfg(feature = "desktop")]
pub use governor_production::{Frequency, GeneralOrder, GovernorSetting, ProductionKind, Scope};
pub use io::lifecycle;
pub use io::military_observation;
pub use io::observation;
pub use io::research_observation;
#[cfg(any(test, feature = "desktop"))]
pub(in crate::sim) use io::save;
pub use io::trace;
pub(in crate::sim) use military::raze;
pub(in crate::sim) use mobility::movement;
pub(in crate::sim) use mobility::normal_paths;
pub(in crate::sim) use mobility::pathfinding;
pub(in crate::sim) use mobility::pf_actions;
#[cfg(any(test, feature = "desktop"))]
pub(in crate::sim) use mobility::route_preview;
pub(in crate::sim) use mobility::search_queue;
pub use model::*;
pub(in crate::sim) use politics::diplomacy;
pub(in crate::sim) use politics::government;
pub use politics::religion;
pub(in crate::sim) use politics::score;
pub(in crate::sim) use politics::united_nations;
pub(in crate::sim) use politics::verdict;
pub(in crate::sim) use science::research;
pub(in crate::sim) use state::brains::{Brain, BrainTable, StubBrain};
pub(in crate::sim) use state::caches;
pub use state::entity_ids::{CityId, DealId, PlayerSlot, UnitId};
pub(in crate::sim) use state::fast_hash;
pub(in crate::sim) use state::goto_orders;
pub(in crate::sim) use state::ids;
pub(in crate::sim) use state::list_order;
pub(in crate::sim) use state::model;
pub(in crate::sim) use state::native_unit_rules;
pub(in crate::sim) use state::notifications;
pub(in crate::sim) use state::random_state;
pub use state::topology;
pub(in crate::sim) use state::unit_catalog;
pub(in crate::sim) use state::unit_catalog_data;
pub(in crate::sim) use state::unit_lookups;
pub(in crate::sim) use state::unit_rules;
#[allow(
    clippy::wildcard_imports,
    reason = "the topology vocabulary is the sim-wide shared coordinate API"
)]
use topology::*;
pub(in crate::sim) use unit::action_rules;
pub(in crate::sim) use unit::civilization_start_rules;
pub(in crate::sim) use unit::combat_rules;
pub(in crate::sim) use unit::disband_choice;
pub(in crate::sim) use unit::movement_rules;
pub(in crate::sim) use unit::upkeep;
pub(in crate::sim) use unit::veterancy;
pub(in crate::sim) use urban::buildings;
pub(in crate::sim) use urban::cities;
pub(in crate::sim) use urban::city_records;
pub(in crate::sim) use urban::culture;
pub(in crate::sim) use urban::governor;
pub(in crate::sim) use urban::governor_production;
pub(in crate::sim) use urban::migration;
pub(in crate::sim) use urban::settlement;
pub(in crate::sim) use urban::settler_danger;
pub(in crate::sim) use urban::site_score;
pub(in crate::sim) use urban::spaceship;
pub(in crate::sim) use urban::statue_of_zeus;
pub(in crate::sim) use urban::worklist;

pub const PLAYER_COUNT: usize = crate::world::DEFAULT_CIVILIZATION_COUNT;
pub use crate::world::MAX_CIVILIZATIONS;
/// Viewer seat; use `is_viewer` / `is_interactive_viewer` in sim code (AD-6).
pub const HUMAN: usize = 0;
pub const PLAYER_SLOTS: usize = 512;
pub const BARBARIANS: usize = MAX_CIVILIZATIONS;
const PERCENT_SCALE: i32 = crate::world::PERCENT_SCALE;
use combat_rules::{POWER_FACTOR, unit_rating};
use movement_rules::campaign_move_fragments;
use random_state::{apply_game_identifier_randomness, apply_player_shuffle_randomness};
// Movement fixtures are written in the campaign's move-fragment scale.
#[cfg(test)]
use crate::rules::engine_rules::MOVE_FRAGMENTS;
const ACTIVITY_FACTOR: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveResult {
    Moved,
    Fought,
    Blocked,
}

/// Preferences the client passes in for our own cities and units; all are
/// off by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HumanBuildPreferences {
    /// New cities copy the capital's governor orders.
    pub capital_governor_default: bool,
    /// A finished unit stays in production while it can still be built.
    pub repeat_units: bool,
    /// Our units on orders stop when an enemy combat unit comes near.
    pub cancel_for_enemy: bool,
    /// The same for the combat units of owners we are not at war with.
    pub cancel_for_friendly: bool,
}

/// One of our cities finishing a unit, reported to the client once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltUnit {
    /// The city that built it.
    pub city: CityId,
    /// The unit it built.
    pub unit: UnitId,
}

/// One of our cities finishing a building and needing its next build chosen,
/// reported to the client once. A city that went on to its worklist or whose
/// governor picked the next build needs no choice and is not reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltImprovement {
    /// The city that built it.
    pub city: CityId,
    /// The building's catalog name.
    pub building: &'static str,
}

/// One of our cities whose food box is full but whose size cap stops it
/// growing, with the building that lifts the cap (Civ III's Aqueduct or
/// Hospital), for the Domestic Advisor's POPULATION_LIMIT question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopulationLimit {
    pub city: CityId,
    pub building: Building,
}

/// An advance we gained other than by our own research, for the Science
/// Advisor's notice: Civ III's `TECH_FREE` when `from` is empty, else
/// `TECH_ACQUIRED_ONE_SOURCE` or, with two civilizations, `_TWO_SOURCES`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GainedAdvance {
    pub tech: crate::rules::Tech,
    /// The civilizations it came from, at most two.
    pub from: Vec<usize>,
}

/// One of our cities finishing a Great or Small Wonder, reported to the client once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltWonder {
    /// The city that built it.
    pub city: CityId,
    /// The wonder's catalog name.
    pub wonder: &'static str,
}

/// Complete mutable campaign state and the operations that advance its rules.
///
/// The save module defines the disk representation and initializes derived state on load.
#[derive(Clone, Default)]
pub struct Simulation {
    trace: trace::Collector,
    /// Full caller-provided campaign/game seed used as the reproducible world ID.
    world_seed: u64,
    /// 32-bit map seed drawn from the initialized Freeciv gameplay stream.
    map_seed: u32,
    civilization_count: usize,
    /// Settings chosen at the start of the campaign.
    game_rules: GameRules,
    map_wrap: MapWrap,
    tiles: Vec<Tile>,
    units: Vec<Unit>,
    cities: Vec<City>,
    /// Reconstructible entity indexes; private storage and key validation live in `caches`.
    caches: caches::QueryCaches,
    /// Reconstructible research era and path memos, owned by `science/research`.
    research_cache: research::ResearchCache,
    trade_routes: Vec<trade_routes::TradeRoute>,
    completed_wonders: Vec<Building>,
    /// Our cities that finished a unit since the client last took the list. Not saved.
    built_units_for_human: Vec<BuiltUnit>,
    /// Our cities that finished a wonder since the client last took the list. Not saved.
    built_wonders_for_human: Vec<BuiltWonder>,
    /// Our cities that finished a building and await their next order. Not saved.
    built_improvements_for_human: Vec<BuiltImprovement>,
    /// Our cities held at their size cap this turn. Not saved.
    population_limits_for_human: Vec<PopulationLimit>,
    advances_gained_for_human: Vec<GainedAdvance>,
    /// The foreign combat units near each of our ordered units when its
    /// orders were last checked; a new one stops it. Not saved.
    order_threats: std::collections::BTreeMap<UnitId, std::collections::BTreeSet<UnitId>>,
    /// Client preferences that change how our cities pick their orders. Not saved;
    /// the client sets them before each action and turn.
    human_build_preferences: HumanBuildPreferences,
    space_race: SpaceRace,
    nation_scores: Vec<NationScore>,
    diplomacy: diplomacy::DiplomacyState,
    /// Technologies ever discovered by any civilization, including advances
    /// later lost to upkeep. Freeciv's `survives=true, range=World` checks use
    /// this monotonic campaign history.
    global_advances: Vec<Tech>,
    players: Vec<Player>,
    government_adoptions: Vec<i32>,
    turn: i32,
    year: i32,
    /// Freeciv's one-turn state after skipping year zero.
    year_0_hack: bool,
    ids: ids::Ids,
    random: random_state::RandomState,
    /// Text-only mirror retained for source-adjacent legacy assertions.
    #[cfg(test)]
    events: Vec<String>,
    notifications: Vec<notifications::Notification>,
    religion: religion::ReligionState,
    visual_events: presentation::VisualEvents,
    game_over: Option<String>,
    game_result: Option<GameResult>,
    conquests: raze::Conquests,
    /// Cities changing sides by culture. Saved.
    conversions: urban::conversion::Conversions,
    outbreaks: OutbreakReports,
    /// Turn the Statue of Zeus was completed; its free cavalry clock.
    zeus_completed_turn: Option<i32>,
    /// Turn the Knights Templar was completed; its free Crusader clock.
    templar_completed_turn: Option<i32>,
    climate: ClimateState,
    observed_map: observed_map::ObservedMap,
    /// The seat the client presents and commands (AD-6). Saved.
    viewer: usize,
    /// Seconds spent playing this game, counted by the client (it is the one
    /// with a clock) and shown when the game ends. Saved; no rule reads it.
    play_seconds: u64,
    /// The colonies on resource tiles outside every border. Saved.
    colonies: Vec<urban::colonies::Colony>,
    forests: terrain_work::ForestHistory,
    /// The owner of every Radar Tower, by its tile. Saved.
    structures: std::collections::BTreeMap<(i32, i32), usize>,
    /// The Airfields that have sent an airlift this turn. Saved.
    airfields_used: std::collections::BTreeSet<(i32, i32)>,
    /// Persistent aggressive barbarian camps. Saved.
    camps: Vec<environment::camps::Camp>,
    /// Each seat's current sight (only the viewer's is live) and
    /// remembered border owners (AD-8).
    seat_views: observed_map::SeatViews,
    /// Founders and celebration history per city.
    city_records: city_records::CityRecords,
    recon_revealed_tiles: std::collections::BTreeMap<usize, Vec<(i32, i32)>>,
    governors: governor::Governors,
    volcanoes: VolcanoState,
    goto_orders: goto_orders::GotoOrders,
    list_order: list_order::ListOrder,
    /// What the AI remembers, plans and has cached.
    ai: ai::AiState,
    visibility_refresh: observed_map::VisibilityRefresh,
    /// The brain each kind of computer seat runs (`state/brains.rs`). Not
    /// saved: the constructor and the loader set it.
    brains: &'static BrainTable,
    /// The seat a command is being applied for, while `apply_for` runs; see
    /// `Simulation::actor`. Not saved.
    acting_seat: Option<usize>,
    /// The agents the binary running this game offers (`agent_api`). Not
    /// saved: `attach_agents` and `load_campaign_with_agents` set it.
    agents: agent_api::AgentRegistry,
    /// The agent seat whose turn session is open; see
    /// `Simulation::is_agent_turn_open`. Not saved.
    agent_turn: Option<usize>,
    /// Whether agents may imagine games, and the imagined turns each agent
    /// seat has spent this turn (`agent_api/imagined.rs`). Not saved: a
    /// loaded game imagines, until switched off.
    imagining: agent_api::Imagining,
}

fn percent_of(value: i32, percent: i32) -> i32 {
    value * percent / PERCENT_SCALE
}

/// Campaign setup and the trace stream, read through narrow accessors so the
/// fields stay private to the simulation.
impl Simulation {
    /// Full caller-provided campaign seed, the reproducible world ID.
    pub fn world_seed(&self) -> u64 {
        self.world_seed
    }
    /// Regular civilizations in this campaign (barbarians excluded).
    pub fn civilization_count(&self) -> usize {
        self.civilization_count
    }
    /// Settings chosen at the start of the campaign.
    pub fn game_rules(&self) -> &GameRules {
        &self.game_rules
    }
    pub fn map_wrap(&self) -> MapWrap {
        self.map_wrap
    }
    /// The trace and profiling stream, for reading recorded events.
    pub fn trace(&self) -> &trace::Collector {
        &self.trace
    }
    /// The trace stream, for draining events and configuring profiling.
    pub fn trace_mut(&mut self) -> &mut trace::Collector {
        &mut self.trace
    }
    /// Replaces the trace stream, e.g. to enable tracing for a run.
    pub fn set_trace(&mut self, trace: trace::Collector) {
        self.trace = trace;
    }
}

impl Simulation {
    /// Returns all live units in their stable simulation order.
    pub fn units(&self) -> &[Unit] {
        &self.units
    }
    /// Iterates live units owned by one player.
    pub fn units_owned_by(&self, owner: usize) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(move |unit| unit.owner == owner)
    }
    /// Finds a live unit by its persistent identifier.
    pub fn unit_by_id(&self, id: UnitId) -> Option<&Unit> {
        self.unit_index_by_id(id).map(|index| &self.units[index])
    }
    /// Finds a live unit's position in the stable unit collection.
    pub(crate) fn unit_index_by_id(&self, id: UnitId) -> Option<usize> {
        self.caches.unit_index(&self.units, id)
    }
    /// Discards the reconstructible query caches (entity indexes and research
    /// memos) after restoration; authoritative state is untouched.
    pub(in crate::sim) fn clear_query_caches(&mut self) {
        self.caches.clear();
        self.research_cache = Default::default();
    }
    /// Finds a live unit by its id; the same lookup as [`Self::unit_by_id`].
    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.unit_by_id(id)
    }
    /// Returns all cities in their stable simulation order.
    pub fn cities(&self) -> &[City] {
        &self.cities
    }
    /// Iterates cities owned by one player.
    pub fn cities_owned_by(&self, owner: usize) -> impl Iterator<Item = &City> {
        self.cities.iter().filter(move |city| city.owner == owner)
    }
    /// Finds a city by its persistent identifier.
    pub fn city_by_id(&self, id: CityId) -> Option<&City> {
        self.city_index_by_id(id).map(|index| &self.cities[index])
    }
    /// Finds the city occupying the given map coordinate.
    pub fn city_at(&self, x: i32, y: i32) -> Option<&City> {
        if self.list_order.planning_active() {
            return self
                .list_order
                .city_id_at(x, y)
                .and_then(|id| self.city_by_id(id));
        }
        self.cities.iter().find(|city| (city.x, city.y) == (x, y))
    }
    /// Finds the index of the city occupying the given map coordinate.
    pub(crate) fn city_index_at(&self, x: i32, y: i32) -> Option<usize> {
        self.cities
            .iter()
            .position(|city| (city.x, city.y) == (x, y))
    }
    /// Finds a city's index by its persistent identifier.
    pub fn city_index_by_id(&self, id: CityId) -> Option<usize> {
        self.caches.city_index(&self.cities, id)
    }
    /// Finds a city by its id; the same lookup as [`Self::city_by_id`].
    pub fn city(&self, id: CityId) -> Option<&City> {
        self.city_by_id(id)
    }
    /// Returns players in their stable slot order.
    pub fn players(&self) -> &[Player] {
        &self.players
    }

    pub(super) fn is_campaign_civilization(&self, owner: usize) -> bool {
        owner < self.players.len() && (owner < self.civilization_count || owner > BARBARIANS)
    }

    /// The starting roster is followed by reserved slots, barbarians, and
    /// any civilizations created during play.
    pub(super) fn campaign_civilizations(&self) -> impl Iterator<Item = usize> + use<> {
        (0..self.civilization_count).chain(BARBARIANS + 1..self.players.len())
    }
    /// Returns the current campaign turn number.
    pub fn turn(&self) -> i32 {
        self.turn
    }
    /// Returns the game-over message, if the campaign has ended.
    pub fn game_over(&self) -> Option<&str> {
        self.game_over.as_deref()
    }

    /// Builds a new campaign from a generated map and initializes player state.
    pub fn new(map: crate::world::GeneratedMap) -> Self {
        Self::new_chosen(map, &Default::default(), GameRules::default())
    }

    /// Builds a new campaign with the civilizations the player asked for.
    pub fn new_chosen(
        mut map: crate::world::GeneratedMap,
        choice: &RosterChoice,
        game_rules: GameRules,
    ) -> Self {
        let regions = Regions::new(map.map_wrap, |tile| map.tiles[tile].terrain.is_water());
        let mut places: Vec<_> = map
            .starts
            .iter()
            .map(|&at| {
                let tile = map.map_wrap.index(at.0, at.1);
                StartPlace {
                    at,
                    landmass: regions.id(tile),
                    by_sea: regions.by_sea(tile),
                }
            })
            .collect();
        let roster = seating::seat_nations(map.map_seed, MAX_CIVILIZATIONS, choice, &mut places);
        map.starts = places.into_iter().map(|place| place.at).collect();
        Self::new_with_roster(
            map,
            game_rules,
            roster
                .into_iter()
                .map(|civ| (civ, civ.starting_techs.as_slice())),
        )
    }

    fn new_with_roster<'a>(
        map: crate::world::GeneratedMap,
        game_rules: GameRules,
        roster: impl IntoIterator<Item = (&'a crate::rules::civilizations::Civilization, &'a [Tech])>,
    ) -> Self {
        let crate::world::GeneratedMap {
            seed,
            map_seed,
            map_wrap,
            tiles: generated_tiles,
            starts,
            civilization_count,
            mut game_random,
        } = map;

        apply_player_shuffle_randomness(&mut game_random);

        let tiles = generated_tiles.into_iter().map(Tile::from).collect();

        let mut players = Vec::new();
        for (i, (civilization, known)) in roster.into_iter().enumerate() {
            players.push(Player {
                name: civilization.name.clone(),
                civilization_id: Some(civilization.id.clone()),
                gold: 50,
                rates: [60, 40, 0],
                government: Government::DESPOTISM,
                history: 0,
                revolution_target: None,
                revolution_turn: None,
                mobilized: false,
                resources_reached: None,
                treasury_warned: false,
                upkeep_loss_turn: None,
                golden_age_ends: None,
                had_golden_age: false,
                small_wonders_open: None,
                destroyed: Some(false),
                wonders_heard_of: None,
                known: known.to_vec(),
                researching: Tech::UNSET,
                retired_researching_saved: None,
                research_turns: 0,
                research_goal: Tech::UNSET,
                future_techs: 0,
                pending_free_advance: None,
                research: 0,
                last_science: 0,
                control: if i == HUMAN {
                    ControlMode::Human
                } else {
                    ControlMode::Ai
                },
                agent_memory: Vec::new(),
                diplomatic_news: Vec::new(),
                leadership: Default::default(),
            });
        }

        assert_eq!(players.len(), MAX_CIVILIZATIONS);
        players.push(Player {
            name: "Barbarians".to_owned(),
            civilization_id: None,
            gold: 0,
            rates: [60, 40, 0],
            government: Government::DESPOTISM,
            history: 0,
            revolution_target: None,
            revolution_turn: None,
            mobilized: false,
            resources_reached: None,
            treasury_warned: false,
            upkeep_loss_turn: None,
            golden_age_ends: None,
            had_golden_age: false,
            small_wonders_open: None,
            destroyed: Some(false),
            wonders_heard_of: None,
            known: Vec::new(),
            researching: Tech::FUTURE,
            retired_researching_saved: None,
            research_turns: 0,
            research_goal: Tech::FUTURE,
            future_techs: 0,
            pending_free_advance: None,
            research: 0,
            last_science: 0,
            control: ControlMode::Ai,
            agent_memory: Vec::new(),
            diplomatic_news: Vec::new(),
            leadership: Default::default(),
        });

        let mut global_advances = Vec::new();
        for tech in players
            .iter()
            .flat_map(|player| player.known.iter().copied())
        {
            if !global_advances.contains(&tech) {
                global_advances.push(tech);
            }
        }

        let calendar = crate::rules::engine_rules::CalendarSettings::campaign();
        let start_year = calendar.start_year;

        let mut game = Self {
            trace: Default::default(),
            world_seed: seed,
            map_seed,
            civilization_count,
            game_rules,
            map_wrap,
            tiles,
            units: Vec::new(),
            cities: Vec::new(),
            caches: Default::default(),
            research_cache: Default::default(),
            trade_routes: Vec::new(),
            completed_wonders: Vec::new(),
            built_units_for_human: Vec::new(),
            built_wonders_for_human: Vec::new(),
            built_improvements_for_human: Vec::new(),
            population_limits_for_human: Vec::new(),
            advances_gained_for_human: Vec::new(),
            order_threats: Default::default(),
            human_build_preferences: Default::default(),
            space_race: SpaceRace::new(players.len()),
            nation_scores: vec![NationScore::default(); players.len()],
            diplomacy: Default::default(),
            global_advances,
            players,
            government_adoptions: vec![0; Government::count()],
            turn: 1,
            year: start_year,
            year_0_hack: false,
            ids: ids::Ids::new(),
            random: random_state::RandomState {
                legacy: 0x9e37_79b9_7f4a_7c15,
                native: Some(game_random),
            },
            visual_events: Default::default(),
            #[cfg(test)]
            events: Vec::new(),
            notifications: Vec::new(),
            religion: Default::default(),
            game_over: None,
            game_result: None,
            conquests: Default::default(),
            conversions: Default::default(),
            outbreaks: Default::default(),
            zeus_completed_turn: None,
            templar_completed_turn: None,
            climate: ClimateState::default(),
            observed_map: Default::default(),
            viewer: HUMAN,
            play_seconds: 0,
            colonies: Vec::new(),
            forests: Default::default(),
            structures: Default::default(),
            airfields_used: Default::default(),
            camps: Vec::new(),
            seat_views: Default::default(),
            city_records: Default::default(),
            recon_revealed_tiles: Default::default(),
            governors: Default::default(),
            volcanoes: Default::default(),
            goto_orders: Default::default(),
            list_order: Default::default(),
            ai: Default::default(),
            visibility_refresh: Default::default(),
            brains: Default::default(),
            acting_seat: None,
            agents: Default::default(),
            agent_turn: None,
            imagining: Default::default(),
        };
        for owner in 0..civilization_count {
            game.players[owner].researching = game.choose_research_target(owner);
        }
        let mut game_random = game
            .random
            .native
            .take()
            .expect("new campaign has an initialized Freeciv random stream");
        apply_game_identifier_randomness(&mut game_random);
        game.random.native = Some(game_random);

        for (owner, start) in starts.iter().take(civilization_count).enumerate() {
            let profile = game.players[owner]
                .civilization_id
                .as_deref()
                .and_then(civilization_start_rules::get)
                .unwrap_or_else(|| {
                    panic!(
                        "missing Civ III start profile for {}",
                        game.players[owner].name
                    )
                });
            for (name, count) in profile.units() {
                let kind = UnitKind::from_catalog_name(name).unwrap_or_else(|| {
                    panic!(
                        "unsupported Civ III starting unit {name} for {}",
                        game.players[owner].name
                    )
                });
                for _ in 0..count {
                    let id = game.ids.next_unit_id();
                    let mut unit = Unit::new(id, owner, kind, start.0, start.1);
                    unit.moves_left = kind.stats().moves * campaign_move_fragments();
                    game.units.push(unit);
                }
            }
        }
        let initial_contacts: Vec<_> = game
            .units
            .iter()
            .map(|unit| (unit.owner, unit.x, unit.y))
            .collect();
        for (owner, x, y) in initial_contacts {
            game.refresh_diplomatic_contact_at(owner, x, y);
        }
        game.sync_list_order();
        game.refresh_visibility();
        // Freeciv's initial begin_turn() calculates score before any player
        // or AI activity, just as every later turn does.
        game.refresh_score_snapshot();
        game
    }

    /// The difficulty settings that apply to a computer player.
    pub(super) fn ai_handicaps(&self, owner: usize) -> Option<Handicaps> {
        (owner != BARBARIANS && self.is_computer_controlled(owner))
            .then(|| self.game_rules.difficulty.handicaps())
    }

    /// Shields `owner` needs to finish `production`.
    pub fn production_cost(&self, owner: usize, production: Production) -> i32 {
        let cost = self.trait_production_cost(owner, production);
        match self.ai_handicaps(owner) {
            Some(handicaps) if cost > 0 => (cost * handicaps.ai_cost_percent / 100).max(1),
            _ => cost,
        }
    }

    /// Shields `owner` pays for `production` before the difficulty handicap.
    /// Civ III: a trait's flagged regular improvements are easier to build
    /// (Civilopedia `GCON_Strengths`; flags from the `BLDG` records).
    pub(crate) fn trait_production_cost(&self, owner: usize, production: Production) -> i32 {
        let cost = production.cost();
        let Production::Building(building) = production else {
            return cost;
        };
        let data = building.data();
        if data.genus == crate::rules::Genus::Improvement
            && self
                .ai_civilization(owner)
                .is_some_and(|civ| civ.builds_cheaply(data.traits))
        {
            (cost * crate::rules::native::TRAIT_ADVANTAGES.building_cost_percent / 100).max(1)
        } else {
            cost
        }
    }

    /// Units higher difficulties give a computer nation with its first city.
    /// Which kinds Civ III picks is not known; these are ours.
    pub(super) fn first_city_units(&self, owner: usize) -> Vec<(&'static str, usize)> {
        let Some(handicaps) = self.ai_handicaps(owner) else {
            return Vec::new();
        };
        let attacker = if self.has_tech(owner, Tech::WARRIOR_CODE) {
            "Archer"
        } else {
            "Warrior"
        };
        [
            ("Warrior", handicaps.ai_defenders),
            (attacker, handicaps.ai_attackers),
            ("Settler", handicaps.ai_settlers),
            ("Worker", handicaps.ai_workers),
        ]
        .into_iter()
        .filter(|&(_, count)| count > 0)
        .collect()
    }

    #[cfg(test)]
    pub(super) fn idx(x: i32, y: i32) -> usize {
        let wx = x.rem_euclid(MAP_W);
        let wy = y.rem_euclid(MAP_H);
        (wy * MAP_W + wx) as usize
    }

    /// Returns the tile at a valid map coordinate.
    pub fn tile(&self, x: i32, y: i32) -> &Tile {
        debug_assert!(
            (0..self.map_wrap.height()).contains(&y),
            "off-map cylinder tile ({x},{y})"
        );
        &self.tiles[self.map_wrap.index(x, y)]
    }

    fn tile_mut(&mut self, x: i32, y: i32) -> &mut Tile {
        debug_assert!(
            (0..self.map_wrap.height()).contains(&y),
            "off-map cylinder tile ({x},{y})"
        );
        let idx = self.map_wrap.index(x, y);
        &mut self.tiles[idx]
    }

    fn rand_below(&mut self, max: i32) -> i32 {
        if max <= 1 {
            return 0;
        }
        if let Some(random) = &mut self.random.native {
            return random.draw(max as u32) as i32;
        }
        self.random.legacy ^= self.random.legacy << 13;
        self.random.legacy ^= self.random.legacy >> 7;
        self.random.legacy ^= self.random.legacy << 17;
        (self.random.legacy % max as u64) as i32
    }

    #[cfg(test)]
    fn set_random_seed(&mut self, seed: u32) {
        self.random.native = Some(GameRng::new(seed));
    }

    #[cfg(test)]
    fn random_snapshot(&self) -> (u64, Option<GameRng>) {
        (self.random.legacy, self.random.native.clone())
    }

    /// Checks the native random stream is seeded per world and matches the
    /// fc_srand/fc_rand oracle.
    #[cfg(test)]
    pub(crate) fn native_random_stream_test(&mut self) {
        let same = Self::new(crate::mapgen::generate_with_wrap(
            self.world_seed,
            self.map_wrap,
        ));
        let reproducible =
            self.random.native.is_some() && self.random_snapshot() == same.random_snapshot();
        let other = Self::new(crate::mapgen::generate_with_wrap(
            self.world_seed.wrapping_add(1),
            self.map_wrap,
        ));
        let seed_matters = self.random_snapshot() != other.random_snapshot();
        self.set_random_seed(42);
        // Literal fc_srand/fc_rand oracle values, independent of this wrapper.
        let oracle = [
            (0, 0),
            (1, 0),
            (2, 0),
            (3, 2),
            (7, 4),
            (56, 41),
            (100, 4),
            (1000, 186),
        ];
        let equal = oracle
            .into_iter()
            .all(|(bound, value)| self.rand_below(bound) == value);
        let before = self.random_snapshot();
        let trivial =
            self.rand_below(0) == 0 && self.rand_below(1) == 0 && self.random_snapshot() == before;
        assert!(reproducible);
        assert!(seed_matters);
        assert!(equal);
        assert!(trivial);
    }

    /// Checks whether a player has unlocked a unit kind.
    /// Whether `owner` could build `kind` by its advances and civilization
    /// alone (`0x576c60`): what a captor needs to keep one.
    pub(crate) fn unit_within_reach(&self, owner: usize, kind: UnitKind) -> bool {
        kind.required_tech()
            .is_none_or(|tech| self.has_tech(owner, tech))
            && (owner >= self.civilization_count
                || self.players[owner]
                    .civilization_id
                    .as_deref()
                    .is_some_and(|id| kind.conquests_rule().available_to(id)))
    }

    pub(crate) fn unit_available(&self, owner: usize, kind: UnitKind) -> bool {
        // Cheap flag and technology tests run before the civilization lookup,
        // which compares rule names.
        !kind.has_no_build()
            && kind
                .required_tech()
                .is_none_or(|tech| self.has_tech(owner, tech))
            && kind
                .required_government()
                .is_none_or(|government| self.players[owner].government == government)
            && (!kind.is_nuclear_weapon() || self.manhattan_project_completed())
            // Armies need the owner's Military Academy (small wonder, one city).
            && (kind != UnitKind::Army
                || self.cities.iter().any(|city| {
                    city.owner == owner && city.has_building(Building::MILITARY_ACADEMY)
                }))
            && (owner >= self.civilization_count
                || kind
                    .conquests_id()
                    .and_then(unit_rules::get)
                    .is_some_and(|rule| {
                        self.players[owner]
                            .civilization_id
                            .as_deref()
                            .is_some_and(|id| rule.available_to(id))
                    }))
    }

    /// Measures Civ III graph distance between wrapped map coordinates.
    pub fn map_distance(&self, ax: i32, ay: i32, bx: i32, by: i32) -> i32 {
        self.map_wrap.step_distance(ax, ay, bx, by)
    }

    /// Civ III's own distance between two places (0x439480): the longer
    /// diagonal span plus half the shorter, dropping the remainder.
    pub(in crate::sim) fn civ3_distance(&self, ax: i32, ay: i32, bx: i32, by: i32) -> i32 {
        self.map_wrap.culture_rank_distance(ax, ay, bx, by) / 2
    }
}

/// Formats an in-game year using the selected ruleset's calendar labels.
pub fn year_label(year: i32) -> String {
    let calendar = crate::rules::engine_rules::CalendarSettings::campaign();
    if year < 0 {
        format!("{} {}", -year, calendar.negative_label)
    } else {
        format!("{} {}", year, calendar.positive_label)
    }
}

#[cfg(test)]
mod layering_tests;
#[cfg(test)]
mod tests;
