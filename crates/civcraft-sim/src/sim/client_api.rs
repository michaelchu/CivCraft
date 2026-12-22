//! Narrow simulation access for the interactive client.
//!
//! Screen code receives read-only projections and submits gameplay commands
//! through this type. The underlying campaign model stays private to `sim`.

mod revisions;
mod viewport;
use super::client::{
    CaptureDecision, CityManagerView, ConversionOffer, CultureView, DealVerdict, DemographicsView,
    DiplomacyMeetingView, DiplomacyRivalView, DomesticView, Election, ElectionQuestion,
    EspionageAssets, EspionageRivalView, ForeignView, GotoPreview, GovernmentView, MilitaryView,
    MinimapCityView, MinimapTileView, MusicCueView, Notification, PresentationEventView,
    RenderTileView, RenderedCityView, RenderedUnitView, ResearchProgressView, SaveSummary,
    ScienceStandingView, SelectableUnitView, SpaceshipAssemblyView, StandingsView,
    TechnologyResearchView, TileInfoView, TopBarView, TradeView, UnitActionView, UnitContextView,
    UnitFidgetView, VassalTerms, VerdictView,
};
use super::commands::CommandRefusal;
#[cfg(any(test, feature = "desktop"))]
use super::ui_review::{ReviewFixture, ReviewState};
use super::{CityId, Command, Pact, Simulation, Tech, TreatyOffer, UnitId};
use crate::sim::agent_api::AgentRegistry;
use crate::sim::{EspionageMission, EspionageRisk};
use crate::world::topology::MapWrap;
use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::{cell::RefCell, rc::Rc};

/// A bounded cache of the last requested projection, including missing results.
struct CachedProjection<K, V> {
    key: K,
    view: Option<Rc<V>>,
}

type ProjectionCache<K, V> = RefCell<Option<CachedProjection<K, V>>>;

fn cached_projection<K: Eq, V>(
    cache: &ProjectionCache<K, V>,
    key: K,
    build: impl FnOnce() -> Option<V>,
) -> Option<Rc<V>> {
    let mut entry = cache.borrow_mut();
    if let Some(cached) = entry.as_ref()
        && cached.key == key
    {
        return cached.view.clone();
    }
    let view = build().map(Rc::new);
    *entry = Some(CachedProjection {
        key,
        view: view.clone(),
    });
    view
}

fn cached_projection_value<K: Eq, V>(
    cache: &ProjectionCache<K, V>,
    key: K,
    build: impl FnOnce() -> V,
) -> Rc<V> {
    cached_projection(cache, key, || Some(build())).expect("infallible projection")
}

/// Structured result of applying a client command, carrying any newly emitted
/// notification texts tracked by monotonic notification ID rather than slice length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutcome {
    pub accepted: bool,
    /// Present on every rejection. A rejected command can still have effects.
    pub refusal: Option<CommandRefusal>,
    pub notifications: Vec<String>,
}

/// Completed worker-owned campaign. Presentation may be prepared before commit.
pub struct CompletedTurn {
    simulation: Simulation,
    events: VecDeque<PresentationEventView>,
    own_events: usize,
    autosave: Option<Result<Vec<u8>, String>>,
}
impl CompletedTurn {
    pub fn take_events(&mut self) -> VecDeque<PresentationEventView> {
        std::mem::take(&mut self.events)
    }
    /// How many of the events, from the first, are our own units moving as our
    /// turn ended, before anybody else moved.
    pub fn own_event_count(&self) -> usize {
        self.own_events
    }
    pub fn commit(self, client: &mut ClientSimulation) -> Option<Result<Vec<u8>, String>> {
        client.simulation = self.simulation;
        client.invalidate_views();
        self.autosave
    }
}

/// Client-facing simulation session. It exposes projections and commands,
/// keeping screen code independent of campaign entity storage.
pub struct ClientSimulation {
    simulation: Simulation,
    revisions: revisions::Revisions,
    views: ViewCaches,
}

/// All projections are discarded on campaign changes except the viewport
/// parts known to be unaffected by specific commands (see `revisions`).
#[derive(Default)]
struct ViewCaches {
    unit_actions: ProjectionCache<UnitId, UnitActionView>,
    city_manager: ProjectionCache<CityId, CityManagerView>,
    goto_preview: ProjectionCache<(UnitId, i32, i32), GotoPreview>,
    top_bar: ProjectionCache<usize, TopBarView>,
    domestic: ProjectionCache<usize, DomesticView>,
    military: ProjectionCache<usize, MilitaryView>,
    culture: ProjectionCache<usize, CultureView>,
    trade: ProjectionCache<usize, TradeView>,
    foreign: ProjectionCache<usize, ForeignView>,
    standings: ProjectionCache<usize, StandingsView>,
    demographics: ProjectionCache<usize, DemographicsView>,
    spaceship_assembly: ProjectionCache<usize, SpaceshipAssemblyView>,
    diplomacy_overview: ProjectionCache<(), Vec<DiplomacyRivalView>>,
    espionage_rivals: ProjectionCache<(), Vec<EspionageRivalView>>,
    viewport: viewport::Viewport,
}

impl ClientSimulation {
    pub fn city_police(&self, city: CityId) -> Vec<UnitId> {
        self.simulation.city_police(city)
    }
    /// Wraps a campaign built outside the client facade (tests and review
    /// fixtures build theirs through `civcraft_sim::scenario`). Production
    /// client code starts campaigns with [`Self::new`], [`Self::new_chosen`]
    /// or [`Self::load_campaign`] and never names the campaign model itself.
    pub fn from_simulation(mut simulation: Simulation) -> Self {
        simulation.enable_visual_events();
        Self {
            simulation,
            revisions: revisions::Revisions::default(),
            views: ViewCaches::default(),
        }
    }

    /// Starts a new campaign on a generated map with the default roster and rules.
    pub fn new(map: crate::world::GeneratedMap) -> Self {
        Self::from_simulation(Simulation::new(map))
    }

    /// Starts a new campaign with the civilizations and rules the player chose.
    pub fn new_chosen(
        map: crate::world::GeneratedMap,
        choice: &crate::rules::seating::RosterChoice,
        game_rules: crate::rules::game_rules::GameRules,
    ) -> Self {
        Self::from_simulation(Simulation::new_chosen(map, choice, game_rules))
    }

    /// Hands every computer nation of a new campaign to the agent `agents`
    /// registers as `name`. The person's seat and the barbarians stay as they
    /// are.
    pub fn seat_computers(&mut self, agents: AgentRegistry, name: &str) -> Result<(), String> {
        let id = agents
            .by_name(name)
            .ok_or_else(|| format!("no computer player is named {name}"))?
            .id;
        let game = &mut self.simulation;
        game.attach_agents(agents)
            .map_err(|missing| missing.to_string())?;
        for seat in 0..game.civilization_count() {
            if game.is_classic(seat) {
                game.set_agent_seat(seat, id);
                game.configure_agent_profile(seat, None)?;
            }
        }
        Ok(())
    }

    /// Restores a saved campaign. A save with a seat played by an agent that
    /// `agents` does not offer is refused.
    pub fn load_campaign(path: &Path, agents: AgentRegistry) -> io::Result<Self> {
        Simulation::load_campaign_with_agents(path, agents).map(Self::from_simulation)
    }

    /// What the load popup shows about a save, without keeping the campaign.
    pub fn load_save_summary(path: &Path, agents: AgentRegistry) -> io::Result<SaveSummary> {
        Simulation::load_campaign_with_agents(path, agents).map(|campaign| campaign.save_summary())
    }

    /// Writes an encoded snapshot (an autosave payload); safe to call from a
    /// save worker thread.
    pub fn write_campaign_payload(path: &Path, payload: &[u8]) -> io::Result<()> {
        Simulation::write_campaign_payload(path, payload)
    }

    pub fn save_campaign(&self, path: &Path) -> io::Result<()> {
        self.simulation.save_campaign(path)
    }

    pub fn research_unit_unlocks(tech: Tech) -> Vec<&'static str> {
        Simulation::research_unit_unlocks(tech)
    }

    /// The goal and every advance that must be known before it.
    pub fn research_goal_branch(goal: Tech) -> Vec<Tech> {
        Simulation::research_goal_branch(goal)
    }

    pub fn map_wrap(&self) -> MapWrap {
        self.simulation.map_wrap
    }

    pub fn turn_view(&self) -> i32 {
        self.simulation.turn()
    }

    pub fn world_seed(&self) -> u64 {
        self.simulation.world_seed
    }

    /// Freezes the UI copy and hands the authoritative simulation to the returned
    /// job, which advances the turn. The caller chooses where to run it, so the
    /// engine stays free of threading policy.
    pub fn begin_background_turn(
        &mut self,
        autosave: bool,
    ) -> impl FnOnce() -> Result<CompletedTurn, String> + Send + 'static {
        // The UI copy is frozen for the job's lifetime. Only the job owns and
        // mutates the authoritative simulation; no graphics objects cross threads.
        let mut frozen = self.simulation.clone();
        frozen.take_visual_events();
        let mut simulation = std::mem::replace(&mut self.simulation, frozen);
        move || {
            if !simulation.apply(Command::EndTurn) {
                return Err("The turn could not be advanced.".to_owned());
            }
            let autosave = autosave.then(|| {
                simulation
                    .encode_campaign()
                    .map_err(|error| error.to_string())
            });
            let own_events = simulation.own_phase_event_count();
            let events = simulation.take_presentation_event_views();
            Ok(CompletedTurn {
                simulation,
                events,
                own_events,
                autosave,
            })
        }
    }

    /// Adds `seconds` of play to the game's clock, which stops when the game
    /// is over. The client counts them: the simulation has no clock.
    pub fn add_play_seconds(&mut self, seconds: u64) {
        if self.simulation.game_over.is_none() {
            self.simulation.play_seconds += seconds;
        }
    }

    pub fn set_human_build_preferences(&mut self, preferences: super::HumanBuildPreferences) {
        self.simulation.human_build_preferences = preferences;
    }

    /// Our cities that finished a unit since the last call, in the order they finished.
    pub fn take_built_units(&mut self) -> Vec<super::BuiltUnit> {
        std::mem::take(&mut self.simulation.human_notifications.built_units)
    }

    /// Our cities that finished a Great or Small Wonder since the last call, in
    /// the order they finished.
    pub fn take_built_wonders(&mut self) -> Vec<super::BuiltWonder> {
        std::mem::take(&mut self.simulation.human_notifications.built_wonders)
    }

    /// Our cities that finished a building since the last call and now need
    /// their next build chosen, in the order they finished.
    pub fn take_built_improvements(&mut self) -> Vec<super::BuiltImprovement> {
        std::mem::take(&mut self.simulation.human_notifications.built_improvements)
    }

    /// Our cities whose growth their size cap stopped this turn.
    pub fn take_population_limits(&mut self) -> Vec<super::PopulationLimit> {
        std::mem::take(&mut self.simulation.human_notifications.population_limits)
    }

    /// Advances we gained since the last call other than by research.
    pub fn take_gained_advances(&mut self) -> Vec<super::GainedAdvance> {
        std::mem::take(&mut self.simulation.human_notifications.gained_advances)
    }

    pub fn apply(&mut self, command: Command) -> bool {
        self.apply_command(command).is_ok()
    }

    fn apply_command(&mut self, command: Command) -> Result<(), CommandRefusal> {
        // Failed commands can also emit feedback or partially update client state.
        self.invalidate_for_command(&command);
        self.simulation.apply_for_result(self.viewer(), command)
    }

    pub fn apply_with_outcome(&mut self, command: Command) -> CommandOutcome {
        let last_id = self.simulation.last_notification_id();
        let result = self.apply_command(command);
        CommandOutcome {
            accepted: result.is_ok(),
            refusal: result.err(),
            notifications: self.simulation.notification_texts_since(last_id),
        }
    }

    /// The seat this client presents and commands (AD-6). A new campaign
    /// presents `HUMAN`; a loaded one presents the seat it was saved with.
    pub fn viewer(&self) -> usize {
        self.simulation.viewer()
    }

    /// Present and command another campaign seat, recomputing live sight for
    /// it. Returns false, changing nothing, for a seat that is not a campaign
    /// civilization.
    pub fn set_viewer(&mut self, seat: usize) -> bool {
        self.invalidate_views();
        self.simulation.set_viewer(seat)
    }

    pub fn is_human_unit(&self, id: UnitId) -> bool {
        self.simulation
            .unit(id)
            .is_some_and(|unit| self.simulation.is_viewer(unit.owner))
    }

    /// Selected type, eligible count, total price and whether the viewer can pay.
    pub fn upgrade_all_view(&self, id: UnitId) -> Option<(super::UnitKind, usize, i64, bool)> {
        let unit = self.simulation.unit(id)?;
        if !self.simulation.is_viewer(unit.owner) {
            return None;
        }
        let (count, total) = self.simulation.upgrade_all_quote(unit.owner, unit.kind);
        Some((
            unit.kind,
            count,
            total,
            total <= i64::from(self.simulation.players[unit.owner].gold),
        ))
    }

    pub fn unit_kind_view(&self, id: UnitId) -> Option<super::UnitKind> {
        self.simulation.unit(id).map(|unit| unit.kind)
    }

    pub fn unit_moves_left_view(&self, id: UnitId) -> Option<i32> {
        self.simulation.unit(id).map(|unit| unit.moves_left)
    }

    pub fn city_exists(&self, id: CityId) -> bool {
        self.simulation.city(id).is_some()
    }

    /// Whether something has happened that the client has not taken in yet.
    pub fn has_visual_events(&self) -> bool {
        self.simulation.has_visual_events()
    }

    pub fn take_presentation_event_views(&mut self) -> VecDeque<PresentationEventView> {
        self.simulation.take_presentation_event_views()
    }

    pub fn initial_client_focus_view(&self) -> (Option<UnitId>, Option<(i32, i32)>) {
        self.simulation.initial_client_focus_view()
    }

    pub fn campaign_notifications_view(&self) -> &[Notification] {
        self.simulation.campaign_notifications_view()
    }

    /// The newest campaign notification's ID, or 0 before the first.
    pub fn last_notification_id(&self) -> u64 {
        self.simulation.last_notification_id()
    }

    pub fn unit_action_view(&self, id: UnitId) -> Option<Rc<UnitActionView>> {
        cached_projection(&self.views.unit_actions, id, || {
            self.simulation.unit_action_view(id)
        })
    }

    pub fn bombardable_targets_in_range(&self, id: UnitId) -> Vec<(i32, i32)> {
        self.simulation.bombardable_targets_in_range(id)
    }

    pub fn precision_bombardable_targets_in_range(&self, id: UnitId) -> Vec<(i32, i32)> {
        self.simulation.precision_bombardable_targets_in_range(id)
    }

    pub fn rebaseable_bases_in_range(&self, id: UnitId) -> Vec<(i32, i32)> {
        self.simulation.rebaseable_bases_in_range(id)
    }

    pub fn recon_targets_in_range(&self, id: UnitId) -> Vec<(i32, i32)> {
        self.simulation.recon_targets_in_range(id)
    }

    pub fn unit_context_view_by_id(&self, id: UnitId) -> Option<UnitContextView> {
        self.simulation.unit_context_view_by_id(id)
    }

    pub fn unit_context_view_for_rendered(
        &self,
        unit: &RenderedUnitView,
    ) -> Option<UnitContextView> {
        self.simulation.unit_context_view_for_rendered(unit)
    }

    pub fn city_has_resource_view(
        &self,
        city_id: CityId,
        resource: crate::world::Resource,
    ) -> bool {
        self.simulation.city_has_resource_view(city_id, resource)
    }

    pub fn city_pollution_view(&self, city_id: CityId) -> i32 {
        self.simulation.city_pollution_view(city_id)
    }

    pub fn city_manager_view(&self, city_id: CityId) -> Option<Rc<CityManagerView>> {
        cached_projection(&self.views.city_manager, city_id, || {
            self.simulation.city_manager_view(city_id)
        })
    }

    pub fn has_diplomacy_rivals(&self) -> bool {
        if let Some(cached) = self.views.diplomacy_overview.borrow().as_ref() {
            return cached
                .view
                .as_ref()
                .is_some_and(|rivals| !rivals.is_empty());
        }
        self.simulation.has_diplomacy_rivals()
    }

    pub fn diplomacy_overview_view(&self) -> Rc<Vec<DiplomacyRivalView>> {
        cached_projection_value(&self.views.diplomacy_overview, (), || {
            self.simulation.diplomacy_overview_view()
        })
    }

    pub fn has_espionage_rivals(&self) -> bool {
        if let Some(cached) = self.views.espionage_rivals.borrow().as_ref() {
            return cached
                .view
                .as_ref()
                .is_some_and(|rivals| !rivals.is_empty());
        }
        self.simulation.has_espionage_rivals()
    }

    pub fn espionage_rivals_view(&self) -> Rc<Vec<EspionageRivalView>> {
        cached_projection_value(&self.views.espionage_rivals, (), || {
            self.simulation.espionage_rivals_view()
        })
    }

    pub fn espionage_assets_view(&self) -> EspionageAssets {
        self.simulation.espionage_assets_view()
    }

    pub fn espionage_quote(
        &self,
        opponent: usize,
        mission: EspionageMission,
        city: Option<CityId>,
        risk: EspionageRisk,
    ) -> i32 {
        self.simulation
            .espionage_quote(opponent, mission, city, risk)
    }

    pub fn diplomacy_meeting_view(
        &self,
        owner: usize,
        draft: Option<TreatyOffer>,
    ) -> Option<DiplomacyMeetingView> {
        self.simulation.diplomacy_meeting_view(owner, draft)
    }

    pub fn vassal_offer_label(&self, terms: VassalTerms) -> String {
        self.simulation.vassal_offer_label(terms)
    }

    pub fn vassal_war_preview(&self, a: usize, b: usize, terms: VassalTerms) -> String {
        self.simulation.vassal_war_preview(a, b, terms)
    }

    pub fn asking_price_view(&self, other: usize, wanted: &TreatyOffer) -> Option<TreatyOffer> {
        self.simulation.asking_price(other, wanted)
    }

    /// What `other` has to say about our units on its land.
    pub fn demands_tribute(&self, other: usize) -> bool {
        self.simulation.demands_tribute(other)
    }

    /// Refusing this peace-only proposal would start a war.
    pub fn renewing_peace(&self, other: usize) -> bool {
        self.simulation.renewing_peace(other)
    }

    pub fn border_demand(&self, other: usize) -> Option<super::diplomacy::borders::BorderDemand> {
        self.simulation.border_demand(other)
    }

    /// The first leader waiting to speak about its borders.
    pub fn border_demand_due(&self) -> Option<usize> {
        self.simulation.border_demand_due()
    }

    /// What we may say to `other` about its units on our land.
    pub fn border_complaint(
        &self,
        other: usize,
    ) -> Option<super::diplomacy::borders::BorderDemand> {
        self.simulation.border_complaint(other)
    }

    pub fn deal_verdict_view(&self, other: usize, offer: &TreatyOffer) -> DealVerdict {
        self.simulation.deal_verdict(other, offer)
    }

    pub fn treasury_view(&self, owner: usize) -> Option<i32> {
        self.simulation.treasury_view(owner)
    }

    pub fn city_name_view(&self, city_id: CityId) -> Option<String> {
        self.simulation.city_name_view(city_id)
    }

    pub fn player_name_view(&self, owner: usize) -> Option<String> {
        self.simulation.player_name_view(owner)
    }

    pub fn worker_view(&self, unit_id: UnitId) -> Option<(super::UnitKind, i32, i32)> {
        self.simulation.worker_view(unit_id)
    }

    pub fn goto_preview_view(&self, unit_id: UnitId, x: i32, y: i32) -> Option<Rc<GotoPreview>> {
        cached_projection(&self.views.goto_preview, (unit_id, x, y), || {
            self.simulation.goto_preview_view(unit_id, x, y)
        })
    }

    pub fn territory_border_owner_view(&self, x: i32, y: i32) -> Option<usize> {
        self.simulation.territory_border_owner_view(x, y)
    }

    pub fn territory_geometry_owner_view(&self, x: i32, y: i32) -> Option<usize> {
        self.simulation.territory_geometry_owner_view(x, y)
    }

    pub fn tile_info_view(&self, x: i32, y: i32) -> Option<TileInfoView> {
        self.simulation.tile_info_view(x, y)
    }

    pub fn minimap_tile_view(&self, x: i32, y: i32) -> MinimapTileView {
        self.simulation.minimap_tile_view(x, y)
    }

    pub fn human_city_at_view(&self, x: i32, y: i32) -> Option<CityId> {
        self.simulation.human_city_at_view(x, y)
    }

    pub fn human_units_at_view(&self, x: i32, y: i32) -> Vec<SelectableUnitView> {
        self.simulation.human_units_at_view(x, y)
    }

    pub fn visible_unit_ids_at_view(&self, x: i32, y: i32) -> Vec<UnitId> {
        self.simulation.visible_unit_ids_at_view(x, y)
    }

    pub fn selectable_unit_ids_view(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.simulation.selectable_unit_ids_view()
    }

    pub fn unit_position_view(&self, id: UnitId) -> Option<(i32, i32)> {
        self.simulation.unit_position_view(id)
    }

    pub fn newest_city_id_view(&self) -> Option<CityId> {
        self.simulation.newest_city_id_view()
    }

    pub fn unit_fidget_view(&self, id: UnitId) -> Option<UnitFidgetView> {
        self.simulation.unit_fidget_view(id)
    }

    pub fn structure_era(&self, x: i32, y: i32) -> Option<crate::rules::TechEra> {
        self.simulation.structure_era(x, y)
    }

    pub fn music_cue_view(&self, owner: usize) -> Option<MusicCueView> {
        self.simulation.music_cue_view(owner)
    }

    pub fn outbreak(&self) -> Option<super::Outbreak> {
        self.simulation.outbreak()
    }

    pub fn capture_decision(&self) -> Option<CaptureDecision> {
        self.simulation.capture_decision()
    }

    pub fn conversion_offer(&self) -> Option<ConversionOffer> {
        self.simulation.conversion_offer()
    }

    /// A captured city's name and its first great wonder.
    pub fn captured_city_view(&self, city_id: CityId) -> Option<(String, Option<String>)> {
        self.simulation.captured_city_view(city_id)
    }

    pub fn verdict_view(&self) -> Option<VerdictView> {
        self.simulation.verdict_view()
    }

    pub fn is_over(&self) -> bool {
        self.simulation.game_over().is_some()
    }

    pub fn player_team_palette_view(&self, owner: usize) -> Option<u8> {
        self.simulation.player_team_palette_view(owner)
    }

    pub fn spaceship_assembly_view(&self, owner: usize) -> Rc<SpaceshipAssemblyView> {
        cached_projection_value(&self.views.spaceship_assembly, owner, || {
            self.simulation.spaceship_assembly_view(owner)
        })
    }

    pub fn foreign_view(&self, owner: usize) -> Rc<ForeignView> {
        cached_projection_value(&self.views.foreign, owner, || {
            self.simulation.foreign_view(owner)
        })
    }

    pub fn demographics_view(&self, owner: usize) -> Rc<DemographicsView> {
        cached_projection_value(&self.views.demographics, owner, || {
            self.simulation.demographics_view(owner)
        })
    }

    pub fn save_summary(&self) -> SaveSummary {
        self.simulation.save_summary()
    }

    pub fn historical_title(&self, owner: usize) -> usize {
        self.simulation.historical_title(owner)
    }

    pub fn standings_view(&self, owner: usize) -> Rc<StandingsView> {
        cached_projection_value(&self.views.standings, owner, || {
            self.simulation.standings_view(owner)
        })
    }

    pub fn election_question(&self) -> Option<&ElectionQuestion> {
        self.simulation.election_question()
    }

    pub fn last_election(&self) -> Option<&Election> {
        self.simulation.last_election()
    }

    pub fn nation_name(&self, owner: usize) -> String {
        self.simulation.nation_name(owner)
    }

    /// What `owner`'s people are called, "Romans".
    pub fn civilization_noun(&self, owner: usize) -> String {
        if owner >= self.simulation.players.len() {
            return String::new();
        }
        self.simulation.civilization_noun(owner)
    }

    /// The civilization at peace with us that moving `unit_id` onto the next
    /// tile (`x`, `y`) would attack, if any.
    pub fn peace_broken_by_move(&self, unit_id: UnitId, x: i32, y: i32) -> Option<usize> {
        self.simulation.peace_broken_by_move(unit_id, x, y)
    }

    /// The civilization at peace with us that founding or pillaging where
    /// `unit_id` stands would be a declaration of war on, if any.
    pub fn peace_broken_on_land(&self, unit_id: UnitId) -> Option<usize> {
        let sim = &self.simulation;
        sim.peace_broken_on_land(sim.unit_by_id(unit_id)?)
    }

    /// The ships next to our submarine on (x, y) it may pick from, as the
    /// list names them, the one that would defend first. Empty when an
    /// attack there leaves nothing to pick.
    pub fn stealth_targets(&self, unit_id: UnitId, x: i32, y: i32) -> Vec<(UnitId, String)> {
        let sim = &self.simulation;
        let Some(unit) = sim.unit_by_id(unit_id).filter(|unit| {
            sim.is_viewer(unit.owner)
                && sim.map_distance(unit.x, unit.y, x, y) == 1
                && unit.moves_left > 0
                && Simulation::may_attack_again(unit)
        }) else {
            return Vec::new();
        };
        sim.stealth_targets(unit, x, y)
            .into_iter()
            .map(|ship| {
                let name = ship.kind.name();
                (
                    ship.id,
                    format!("{name} ({}/{})", ship.hp, ship.max_hit_points()),
                )
            })
            .collect()
    }

    /// The job our unit `unit_id` is part-way through, and the turns left.
    pub fn unit_work_view(&self, unit_id: UnitId) -> Option<(super::WorkKind, i32)> {
        let unit = self.simulation.unit_by_id(unit_id)?;
        let kind = unit.work_kind.filter(|_| unit.work_left > 0)?;
        self.simulation
            .is_viewer(unit.owner)
            .then(|| (kind, self.simulation.work_turns_left(unit).max(1)))
    }

    /// What our unit's job `kind` would replace on its tile: "mine" for
    /// irrigation, "irrigation" for a mine.
    pub fn work_replaces(&self, unit_id: UnitId, kind: super::WorkKind) -> Option<&'static str> {
        use super::WorkKind;
        let unit = self.simulation.unit_by_id(unit_id)?;
        if !self.simulation.is_viewer(unit.owner) {
            return None;
        }
        let tile = self.simulation.tile(unit.x, unit.y);
        match kind {
            WorkKind::Mine if tile.irrigation => Some("irrigation"),
            WorkKind::Irrigation if tile.mine => Some("mine"),
            _ => None,
        }
    }

    /// Whether we may abandon `city_id` (ours, and not our last city).
    pub fn can_abandon_city(&self, city_id: CityId) -> bool {
        self.simulation.can_abandon_city(super::HUMAN, city_id)
    }

    /// Shields our city `city_id` would lose by switching to `target` now.
    pub fn production_switch_waste(&self, city_id: CityId, target: super::Production) -> i32 {
        self.simulation
            .city_by_id(city_id)
            .filter(|city| self.simulation.is_viewer(city.owner) && city.production != target)
            .map_or(0, |city| {
                city.shields - self.simulation.shields_after_switch(city, target)
            })
    }

    /// The job a specialist in job `index` takes next: the following one in
    /// `Specialist::ALL` that `owner` knows the technology for.
    pub fn next_specialist(&self, owner: usize, index: usize) -> usize {
        super::Specialist::ALL
            .iter()
            .cycle()
            .skip(index + 1)
            .find(|&&specialist| self.simulation.specialist_available(owner, specialist))
            .map_or(index, |specialist| specialist.index())
    }

    /// Where moving `unit_id` one step in `direction` leads.
    pub fn step_target(&self, unit_id: UnitId, direction: usize) -> Option<(i32, i32)> {
        let unit = self.simulation.unit_by_id(unit_id)?;
        self.simulation
            .map_wrap
            .eight_way_neighbor(unit.x, unit.y, direction)
    }

    /// `owner`'s adjective, "Roman".
    pub fn civilization_adjective(&self, owner: usize) -> String {
        if owner >= self.simulation.players.len() {
            return String::new();
        }
        self.simulation.civilization_adjective(owner)
    }

    pub fn ruler_name(&self, owner: usize) -> String {
        self.simulation.ruler_name(owner)
    }

    /// The forms of address `owner`'s government gives its ruler, in the
    /// leader's gender.
    pub fn ruler_titles(&self, owner: usize) -> Vec<&'static str> {
        self.simulation.ruler_titles(owner)
    }

    pub fn trade_view(&self, owner: usize) -> Rc<TradeView> {
        cached_projection_value(&self.views.trade, owner, || {
            self.simulation.trade_view(owner)
        })
    }

    pub fn culture_view(&self, owner: usize) -> Rc<CultureView> {
        cached_projection_value(&self.views.culture, owner, || {
            self.simulation.culture_view(owner)
        })
    }

    pub fn military_view(&self, owner: usize) -> Rc<MilitaryView> {
        cached_projection_value(&self.views.military, owner, || {
            self.simulation.military_view(owner)
        })
    }

    pub fn domestic_view(&self, owner: usize) -> Rc<DomesticView> {
        cached_projection_value(&self.views.domestic, owner, || {
            self.simulation.domestic_view(owner)
        })
    }

    pub fn government_view(&self, owner: usize) -> Option<GovernmentView> {
        self.simulation.government_view(owner)
    }

    pub fn top_bar_view(&self, owner: usize) -> Option<Rc<TopBarView>> {
        cached_projection(&self.views.top_bar, owner, || {
            self.simulation.top_bar_view(owner)
        })
    }

    pub fn minimap_city_override_view(&self, city: &RenderedCityView) -> MinimapCityView {
        self.simulation.minimap_city_override_view(city)
    }

    pub fn rendered_city_views(&self) -> Vec<RenderedCityView> {
        self.simulation.rendered_city_views()
    }

    pub fn rendered_city_views_in(
        &self,
        tiles: &std::collections::HashSet<(i32, i32)>,
    ) -> Vec<RenderedCityView> {
        self.viewport_cities(tiles).into_iter().cloned().collect()
    }

    pub fn rendered_unit_views_in(
        &self,
        tiles: &std::collections::HashSet<(i32, i32)>,
    ) -> Vec<RenderedUnitView> {
        self.viewport_units(tiles).into_iter().cloned().collect()
    }

    pub fn rendered_unit_views(&self) -> Vec<RenderedUnitView> {
        self.simulation.rendered_unit_views()
    }

    pub fn research_progress_view(&self, owner: usize) -> Option<ResearchProgressView> {
        self.simulation.research_progress_view(owner)
    }

    /// The advances `owner` may take as the free advance of a first discovery;
    /// empty when none is waiting for a choice.
    pub fn free_advance_choices(&self, owner: usize) -> Vec<crate::rules::Tech> {
        self.simulation.free_advance_choices(owner)
    }

    pub fn research_rate_view(&self, owner: usize) -> i32 {
        self.simulation.research_rate_view(owner)
    }

    /// Turns until `owner` learns `tech` with `science` beakers a turn, from
    /// nothing unless it is the project under way; `None` with no science.
    pub fn research_turns_left(&self, owner: usize, tech: Tech, science: i32) -> Option<i32> {
        self.simulation.research_turns_left(owner, tech, science)
    }

    pub fn science_standing_view(&self, owner: usize) -> Option<ScienceStandingView> {
        self.simulation.science_standing_view(owner)
    }

    pub fn civilization_unit_unlocks_view(&self, owner: usize, tech: Tech) -> Vec<&'static str> {
        self.simulation.civilization_unit_unlocks_view(owner, tech)
    }

    pub fn technology_research_view(
        &self,
        owner: usize,
        tech: Tech,
    ) -> Option<TechnologyResearchView> {
        self.simulation.technology_research_view(owner, tech)
    }

    pub fn pact(&self, first: usize, second: usize) -> Pact {
        self.simulation.pact(first, second)
    }

    /// Whether two owners have a running Military Alliance: Civ III's
    /// "friends", whose moves the Preferences screen treats apart.
    pub fn allied(&self, first: usize, second: usize) -> bool {
        self.simulation.allied(first, second)
    }

    #[cfg(any(test, feature = "desktop"))]
    #[doc(hidden)]
    pub fn fork_for_review(&self) -> Self {
        Self::from_simulation(self.simulation.clone())
    }

    /// Edits the campaign directly to stage a UI review scene, outside
    /// `Command`. Compiled into every desktop build of this crate, but only the
    /// `ui-review` build and tests of the `civcraft` crate may call it (see `clippy.toml`).
    #[cfg(any(test, feature = "desktop"))]
    #[doc(hidden)]
    pub fn review_fixture(&mut self) -> ReviewFixture<'_> {
        self.invalidate_views();
        ReviewFixture(&mut self.simulation)
    }

    #[cfg(any(test, feature = "desktop"))]
    #[doc(hidden)]
    pub fn review_state(&self) -> ReviewState<'_> {
        ReviewState(&self.simulation)
    }

    #[doc(hidden)]
    pub fn review_simulation(&self) -> &Simulation {
        &self.simulation
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    /// The cached grid must show exactly what the simulation would.
    fn assert_render_tiles_match(client: &ClientSimulation) {
        let wrap = client.simulation.map_wrap;
        for y in 0..wrap.height() {
            for x in 0..wrap.width() {
                assert_eq!(
                    client.render_tile_view(x, y),
                    client.simulation.render_tile_view(x, y),
                    "tile ({x},{y})"
                );
            }
        }
        // Columns wrap horizontally, as the painter's neighbor lookups expect.
        assert_eq!(
            client.render_tile_view(-1, 3),
            client.simulation.render_tile_view(wrap.width() - 1, 3)
        );
    }

    /// Run with `--ignored --nocapture` to compare a cached tile read with
    /// building the tile from the simulation, over a painter-sized view.
    #[test]
    #[ignore]
    fn render_tile_timing_probe() {
        use std::time::Instant;
        let client = ClientSimulation::new(crate::test_support::seeded_map());
        // Mostly unexplored: unseen tiles go through the observed map.
        let wrap = client.simulation.map_wrap;
        let tiles: Vec<(i32, i32)> = (0..40)
            .flat_map(|y| (0..60).map(move |x| (x, y % wrap.height())))
            .collect();
        let reps = 200u32;
        let time = |name: &str, f: &dyn Fn()| {
            let started = Instant::now();
            for _ in 0..reps {
                f();
            }
            println!(
                "{name:24} {:>9.1} us per 60x40 view",
                started.elapsed().as_secs_f64() * 1e6 / f64::from(reps)
            );
        };
        time("simulation", &|| {
            for &(x, y) in &tiles {
                std::hint::black_box(client.simulation.render_tile_view(x, y));
            }
        });
        time("cached", &|| {
            for &(x, y) in &tiles {
                std::hint::black_box(client.render_tile_view(x, y));
            }
        });
        let rebuild = Instant::now();
        std::hint::black_box(client.simulation.render_tile_grid());
        println!(
            "{:24} {:>9.1} us",
            "grid rebuild",
            rebuild.elapsed().as_secs_f64() * 1e6
        );
    }

    #[test]
    fn cached_render_tiles_follow_every_change_to_the_campaign() {
        let mut client = ClientSimulation::new(crate::test_support::seeded_map());
        assert_render_tiles_match(&client);
        let hidden = (0..client.simulation.tiles.len())
            .filter(|&index| !client.simulation.viewer_has_seen(index))
            .count();
        assert!(hidden > 0);
        client.review_fixture().reveal_all_tiles();
        assert_render_tiles_match(&client);
        assert!(client.render_tile_view(0, 0).seen);
        assert!(client.apply(Command::EndTurn));
        assert_render_tiles_match(&client);
    }

    #[test]
    fn background_turn_preserves_frozen_state_events_rng_and_autosave() {
        let mut client = ClientSimulation::new(crate::test_support::seeded_map());
        let before = client.simulation.encode_campaign().unwrap();
        let mut expected = client.simulation.clone();
        let foreground_started = std::time::Instant::now();
        assert!(expected.apply(Command::EndTurn));
        let expected_events: Vec<_> = expected
            .take_presentation_event_views()
            .iter()
            .flat_map(|event| {
                event
                    .actors()
                    .map(|unit| (unit.id, unit.x, unit.y))
                    .collect::<Vec<_>>()
            })
            .collect();
        let expected_bytes = expected.encode_campaign().unwrap();
        let foreground_ms = foreground_started.elapsed().as_secs_f64() * 1000.0;
        let started = std::time::Instant::now();
        let job = client.begin_background_turn(true);
        let handoff_ms = started.elapsed().as_secs_f64() * 1000.0;
        let mut outcome = job().unwrap();
        println!(
            "Turn pipeline {}x{}: foreground={foreground_ms:.3} ms, UI handoff={handoff_ms:.3} ms, background total={:.3} ms",
            client.map_wrap().width(),
            client.map_wrap().height(),
            started.elapsed().as_secs_f64() * 1000.0
        );
        assert!(
            client.simulation.encode_campaign().unwrap() == before,
            "background turn changed campaign bytes"
        );
        let actual_events: Vec<_> = outcome
            .take_events()
            .iter()
            .flat_map(|event| {
                event
                    .actors()
                    .map(|unit| (unit.id, unit.x, unit.y))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(actual_events, expected_events);
        let payload = outcome.commit(&mut client).unwrap().unwrap();
        assert!(
            payload == expected_bytes,
            "background turn changed campaign bytes"
        );
        assert!(
            client.simulation.encode_campaign().unwrap() == expected_bytes,
            "background turn changed campaign bytes"
        );
        let path = std::env::temp_dir().join(format!(
            "civcraft-background-turn-{}.save",
            std::process::id()
        ));
        Simulation::write_campaign_payload(&path, &payload).unwrap();
        let loaded = Simulation::load_campaign(&path).unwrap();
        assert!(std::fs::read(&path).unwrap().ends_with(&payload));
        assert_eq!(loaded.turn, expected.turn);
        assert_eq!(loaded.random.legacy, expected.random.legacy);
        assert!(
            bincode::serialize(&loaded.units).unwrap()
                == bincode::serialize(&expected.units).unwrap()
        );
        assert!(
            bincode::serialize(&loaded.cities).unwrap()
                == bincode::serialize(&expected.cities).unwrap()
        );
        std::fs::remove_file(path).unwrap();
    }

    /// Our own moves lead the turn's events, set apart from the rest so the
    /// client can show them first.
    #[test]
    fn our_end_of_turn_moves_are_counted_apart_from_the_rest() {
        let mut simulation = Simulation::flat_world(crate::sim::Terrain::Grassland);
        let human = super::super::HUMAN;
        let start = (20, 20);
        simulation.create_city(human, 2, 2);
        let id = simulation.spawn_unit(human, crate::sim::UnitKind::Warrior, start.0, start.1);
        simulation.create_city(1, 50, 40);
        simulation.refresh_visibility();
        let goal = simulation.east_by(start, 6);
        simulation.set_goto_order(id, goal);
        let mut client = ClientSimulation::from_simulation(simulation);
        let mut outcome = client.begin_background_turn(false)().unwrap();
        let own = outcome.own_event_count();
        let events = outcome.take_events();
        let ours = |event: &PresentationEventView| event.actors().any(|unit| unit.id == id);
        assert!(events.iter().take(own).any(ours));
        assert!(!events.iter().skip(own).any(ours));
    }

    #[test]
    fn background_turn_without_autosave_returns_no_save_payload() {
        let mut client = ClientSimulation::new(crate::test_support::seeded_map());
        let outcome = client.begin_background_turn(false)().unwrap();
        assert!(outcome.commit(&mut client).is_none());
    }

    #[test]
    fn city_manager_cache_reuses_views_and_refreshes_treasury_and_removed_cities() {
        let mut simulation = Simulation::new(crate::test_support::seeded_map());
        simulation.create_city(super::super::HUMAN, 20, 24);
        let id = simulation.cities.last().unwrap().city_id();
        let mut client = ClientSimulation::from_simulation(simulation);
        let original = client.city_manager_view(id).unwrap();
        assert!(Rc::ptr_eq(
            &original,
            &client.city_manager_view(id).unwrap()
        ));
        let old_gold = original.treasury;
        client.review_fixture().0.players[super::super::HUMAN].gold += 123;
        let changed = client.city_manager_view(id).unwrap();
        assert!(!Rc::ptr_eq(&original, &changed));
        assert_eq!(changed.treasury, old_gold + 123);
        client
            .review_fixture()
            .0
            .cities
            .retain(|city| city.city_id() != id);
        assert!(client.city_manager_view(id).is_none());
    }

    #[test]
    fn goto_cache_tracks_actor_destination_and_movement_changes() {
        let mut simulation = Simulation::new(crate::test_support::seeded_map());
        simulation.units.clear();
        for tile in &mut simulation.tiles {
            tile.terrain = super::super::Terrain::Grassland;
            tile.road = false;
            tile.railroad = false;
        }
        simulation.set_viewer_view_everywhere(true, true);
        simulation.create_city(super::super::HUMAN, 2, 2);
        simulation.create_city(1, 50, 40);
        let id =
            simulation.spawn_unit(super::super::HUMAN, super::super::UnitKind::Warrior, 10, 24);
        simulation.remember_visible_viewer_tiles();
        let mut client = ClientSimulation::from_simulation(simulation);
        let original = client.goto_preview_view(id, 12, 24).unwrap();
        assert!(Rc::ptr_eq(
            &original,
            &client.goto_preview_view(id, 12, 24).unwrap()
        ));
        let other = client.goto_preview_view(id, 13, 24).unwrap();
        assert_eq!(
            (
                other.points.last().unwrap().x,
                other.points.last().unwrap().y
            ),
            (13, 24)
        );
        assert!(
            client
                .goto_preview_view(UnitId::new(u32::MAX), 12, 24)
                .is_none()
        );
        assert!(
            client
                .goto_preview_view(id, 12, client.map_wrap().height())
                .is_none()
        );
        client.review_fixture().0.units[0].moves_left = 0;
        let changed = client.goto_preview_view(id, 12, 24).unwrap();
        assert_eq!(changed.points[0].moves_left, 0);
        assert_eq!(
            changed.as_ref(),
            &client.simulation.goto_preview_view(id, 12, 24).unwrap()
        );
        client.apply(Command::EndTurn);
        let changed = client.goto_preview_view(id, 12, 24).unwrap();
        assert_eq!(
            changed.as_ref(),
            &client.simulation.goto_preview_view(id, 12, 24).unwrap()
        );
    }

    #[test]
    fn missing_projections_are_cached_until_the_key_changes() {
        let cache = RefCell::new(None);
        let calls = std::cell::Cell::new(0);
        let build = || {
            calls.set(calls.get() + 1);
            None::<u32>
        };
        assert!(cached_projection(&cache, 1, build).is_none());
        assert!(cached_projection(&cache, 1, build).is_none());
        assert_eq!(calls.get(), 1);
        assert!(cached_projection(&cache, 2, build).is_none());
        assert_eq!(calls.get(), 2);
    }

    /// The facade presents the stored viewer seat and can move it (AD-6).
    #[test]
    fn the_client_presents_and_commands_the_stored_viewer() {
        let mut client = ClientSimulation::new(crate::test_support::seeded_map());
        assert_eq!(client.viewer(), super::super::HUMAN);
        let theirs = client
            .simulation
            .units
            .iter()
            .find(|unit| unit.owner == 1)
            .unwrap()
            .unit_id();
        assert!(!client.is_human_unit(theirs));
        assert!(!client.set_viewer(super::super::BARBARIANS));
        let revision = client.view_revision();
        assert!(client.set_viewer(1));
        assert_ne!(client.view_revision(), revision);
        assert_eq!(client.viewer(), 1);
        assert!(client.is_human_unit(theirs));
        assert!(client.unit_action_view(theirs).is_some());
    }

    #[test]
    fn cached_actions_refresh_after_commands_and_fixture_mutations() {
        let mut client = ClientSimulation::new(crate::test_support::seeded_map());
        let id = client
            .simulation
            .units
            .iter()
            .find(|unit| unit.owner == super::super::HUMAN)
            .unwrap()
            .unit_id();
        let first = client.unit_action_view(id).unwrap();
        assert_eq!(client.unit_action_view(id).unwrap().fortify, first.fortify);
        let revision = client.view_revision();
        assert!(client.apply(Command::EndTurn));
        assert_ne!(client.view_revision(), revision);
        assert!(client.views.unit_actions.borrow().is_none());
        let current = client.unit_action_view(id).unwrap();
        assert_eq!(
            current.work_left,
            client.simulation.unit(id).unwrap().work_left
        );
        assert!(client.views.unit_actions.borrow().is_some());
        let revision = client.view_revision();
        client
            .review_fixture()
            .0
            .units
            .retain(|unit| unit.unit_id() != id);
        assert_ne!(client.view_revision(), revision);
        assert!(client.unit_action_view(id).is_none());
        assert!(!client.is_human_unit(id));
    }

    #[test]
    fn cached_screen_views_reuse_rc_and_match_fast_rival_checks() {
        let mut client = ClientSimulation::new(crate::test_support::seeded_map());
        let top1 = client.top_bar_view(super::super::HUMAN).unwrap();
        let top2 = client.top_bar_view(super::super::HUMAN).unwrap();
        assert!(Rc::ptr_eq(&top1, &top2));
        let dom1 = client.domestic_view(super::super::HUMAN);
        let dom2 = client.domestic_view(super::super::HUMAN);
        assert!(Rc::ptr_eq(&dom1, &dom2));
        assert_eq!(
            client.has_diplomacy_rivals(),
            !client.diplomacy_overview_view().is_empty()
        );
        assert_eq!(
            client.has_espionage_rivals(),
            !client.espionage_rivals_view().is_empty()
        );
        assert!(client.apply(Command::EndTurn));
        let top3 = client.top_bar_view(super::super::HUMAN).unwrap();
        assert!(!Rc::ptr_eq(&top1, &top3));
    }

    #[test]
    fn command_outcome_only_quotes_the_viewers_own_hurry() {
        use crate::sim::{Government, HUMAN, client::HurryRefusal};

        let mut game = Simulation::empty_grassland_world();
        let ours = game.create_city(HUMAN, 10, 10);
        let theirs = game.create_city(1, 20, 20);
        game.players[HUMAN].government = Government::MONARCHY;
        game.players[HUMAN].gold = 0;
        let cost = game.rush_cost(&game.cities[0]).unwrap();
        let mut client = ClientSimulation::from_simulation(game);
        let before = client.top_bar_view(HUMAN).unwrap();
        let outcome = client.apply_with_outcome(Command::RushProduction(ours));
        assert!(!outcome.accepted);
        assert_eq!(
            outcome.refusal,
            Some(CommandRefusal::Hurry(HurryRefusal::NotEnoughGold(cost)))
        );
        assert!(outcome.notifications.is_empty());
        assert!(!Rc::ptr_eq(&before, &client.top_bar_view(HUMAN).unwrap()));
        let foreign = client.apply_with_outcome(Command::RushProduction(theirs));
        let missing = client.apply_with_outcome(Command::RushProduction(CityId::new(999_999)));
        assert_eq!(foreign, missing);
        assert_eq!(foreign.refusal, Some(CommandRefusal::Unspecified));

        client.simulation.players[HUMAN].gold = cost;
        let outcome = client.apply_with_outcome(Command::RushProduction(ours));
        assert!(outcome.accepted);
        assert_eq!(outcome.refusal, None);
        assert_eq!(client.simulation.players[HUMAN].gold, 0);
        assert_eq!(outcome.notifications.len(), 1);
        let again = client.apply_with_outcome(Command::RushProduction(ours));
        assert_eq!(
            again.refusal,
            Some(CommandRefusal::Hurry(HurryRefusal::NotNecessary))
        );
    }

    #[test]
    fn command_outcome_keeps_refused_move_feedback_and_hides_foreign_units() {
        use crate::sim::{HUMAN, UnitKind};

        let mut game = Simulation::empty_grassland_world();
        let ours = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 10);
        let theirs = game.spawn_unit(1, UnitKind::Warrior, 20, 20);
        game.units
            .iter_mut()
            .find(|u| u.id == ours)
            .unwrap()
            .moves_left = 0;
        let mut client = ClientSimulation::from_simulation(game);
        let invalid = |unit| Command::MoveByDirection(unit, usize::MAX);
        let foreign = client.apply_with_outcome(invalid(theirs));
        assert_eq!(foreign, client.apply_with_outcome(invalid(UnitId::VIRTUAL)));
        assert_eq!(foreign.refusal, Some(CommandRefusal::Unspecified));
        let malformed = client.apply_with_outcome(invalid(ours));
        assert_eq!(malformed.refusal, Some(CommandRefusal::InvalidDirection));
        assert!(malformed.notifications.is_empty());
        let seen = client.last_notification_id();
        let blocked = client.apply_with_outcome(Command::MoveByDirection(ours, 2));
        assert!(!blocked.accepted);
        assert_eq!(blocked.notifications, ["This unit has already moved."]);
        assert_eq!(client.simulation.script_tags_since(seen), ["ALREADYMOVED"]);
    }

    #[test]
    fn command_outcome_reports_notifications_after_five_hundred_cap() {
        let mut client = ClientSimulation::from_simulation(Simulation::espionage_ready_game(
            crate::test_support::seeded_map(),
            true,
            true,
        ));
        for i in 0..520 {
            client.simulation.add_event(format!("history {i}"));
        }
        assert_eq!(client.campaign_notifications_view().len(), 500);
        let outcome = client.apply_with_outcome(Command::Espionage(
            1,
            EspionageMission::StealWorldMap,
            None,
            EspionageRisk::Safely,
        ));
        assert!(outcome.accepted);
        assert!(
            !outcome.notifications.is_empty(),
            "notifications emitted after the 500-entry ring cap must not be truncated"
        );
    }

    /// B1: the desktop client starts, loads, previews and autosaves campaigns
    /// through these facade entry points instead of naming `Simulation`.
    #[test]
    fn facade_entry_points_round_trip_a_campaign_without_the_model() {
        let started = ClientSimulation::new(crate::test_support::seeded_map());
        let chosen = ClientSimulation::new_chosen(
            crate::test_support::seeded_map(),
            &Default::default(),
            Default::default(),
        );
        assert_eq!(started.world_seed(), chosen.world_seed());
        assert!(
            started.simulation.encode_campaign().unwrap()
                == chosen.simulation.encode_campaign().unwrap(),
            "new is new_chosen with the default roster and rules"
        );

        let path = std::env::temp_dir().join(format!(
            "civcraft-client-facade-{}.save",
            std::process::id()
        ));
        let payload = started.simulation.encode_campaign().unwrap();
        ClientSimulation::write_campaign_payload(&path, &payload).unwrap();

        let summary = ClientSimulation::load_save_summary(&path, AgentRegistry::EMPTY).unwrap();
        let expected = started.save_summary();
        assert_eq!(summary.leader, expected.leader);
        assert_eq!(summary.noun, expected.noun);
        assert_eq!(summary.date, expected.date);
        assert_eq!(summary.difficulty, expected.difficulty);

        let loaded = ClientSimulation::load_campaign(&path, AgentRegistry::EMPTY).unwrap();
        assert_eq!(loaded.world_seed(), started.world_seed());
        assert_eq!(loaded.turn_view(), started.turn_view());
        assert!(loaded.simulation.encode_campaign().unwrap() == payload);
        std::fs::remove_file(&path).unwrap();
        assert!(ClientSimulation::load_campaign(&path, AgentRegistry::EMPTY).is_err());
        assert!(ClientSimulation::load_save_summary(&path, AgentRegistry::EMPTY).is_err());
    }

    /// The desktop registers no agents, so it refuses a save with an agent
    /// seat, naming the agent id, both to load and to preview.
    #[test]
    fn the_desktop_refuses_a_save_with_an_agent_seat() {
        let mut campaign = Simulation::new(crate::test_support::seeded_map());
        campaign.players[1].control = crate::sim::ControlMode::Agent(crate::sim::AgentId(9));
        let path = std::env::temp_dir().join(format!(
            "civcraft-client-agent-seat-{}.save",
            std::process::id()
        ));
        campaign.save_campaign(&path).unwrap();
        let refused = ClientSimulation::load_campaign(&path, AgentRegistry::EMPTY)
            .err()
            .unwrap();
        assert!(refused.to_string().contains("agent id 9"), "{refused}");
        assert!(ClientSimulation::load_save_summary(&path, AgentRegistry::EMPTY).is_err());
        std::fs::remove_file(&path).unwrap();
    }
}

#[cfg(test)]
mod notification_tests {
    use super::*;
    use crate::sim::{
        Building, BuiltImprovement, BuiltUnit, BuiltWonder, GainedAdvance, PopulationLimit,
        io::save::tests::temporary_save,
    };

    #[test]
    fn human_notifications_drain_independently_in_order_and_do_not_survive_reload() {
        let mut client = ClientSimulation::new(crate::test_support::seeded_map());
        let initial = client.simulation.encode_campaign().unwrap();
        let city = CityId::new(1);
        let units = [2, 1].map(|id| BuiltUnit {
            city,
            unit: UnitId::new(id),
        });
        let wonder = BuiltWonder {
            city,
            wonder: "Oracle",
        };
        let improvement = BuiltImprovement {
            city,
            building: "Granary",
        };
        let limit = PopulationLimit {
            city,
            building: Building::AQUEDUCT,
        };
        let advance = GainedAdvance {
            tech: Tech::POTTERY,
            from: vec![2],
        };
        let pending = &mut client.simulation.human_notifications;
        pending.built_units.push(units[0]);
        pending.built_wonders.push(wonder);
        pending.built_improvements.push(improvement);
        pending.built_units.push(units[1]);
        pending.population_limits.push(limit);
        pending.gained_advances.push(advance.clone());

        assert_eq!(client.simulation.encode_campaign().unwrap(), initial);
        let path = temporary_save("human-notifications");
        client.save_campaign(&path).unwrap();
        let mut loaded = ClientSimulation::load_campaign(&path, AgentRegistry::EMPTY).unwrap();
        std::fs::remove_file(path).unwrap();

        assert_eq!(client.take_built_units(), units);
        assert!(client.take_built_units().is_empty());
        assert_eq!(client.take_population_limits(), [limit]);
        assert_eq!(client.take_gained_advances(), [advance]);
        assert_eq!(client.take_built_improvements(), [improvement]);
        assert_eq!(client.take_built_wonders(), [wonder]);

        assert!(loaded.take_built_units().is_empty());
        assert!(loaded.take_built_wonders().is_empty());
        assert!(loaded.take_built_improvements().is_empty());
        assert!(loaded.take_population_limits().is_empty());
        assert!(loaded.take_gained_advances().is_empty());
    }
}
