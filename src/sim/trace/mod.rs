//! Passive runtime instrumentation. No callbacks or gameplay decisions live here.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;
use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    #[default]
    Initial,
    ScenarioActions,
    EndActivities,
    CityProcessing,
    WorldEvents,
    UnitActivities,
    AiPlanning,
    TurnEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub(crate) enum Entity {
    City(u32),
    Unit(u32),
    Civilization(usize),
}

pub(crate) trait Payload: Serialize {
    const KIND: &'static str;
    const VERSION: u16 = 1;
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Event {
    pub sequence: u64,
    pub turn: i32,
    pub phase: Phase,
    pub source: String,
    pub kind: String,
    pub schema_version: u16,
    pub entities: Vec<Entity>,
    pub cause: Option<u64>,
    pub payload: serde_json::Value,
}

#[derive(Default)]
pub(crate) struct Collector {
    lifecycle: Option<super::lifecycle::Ledger>,
    pub(super) research: Option<super::research_observation::ResearchLedger>,
    enabled: bool,
    kinds: BTreeSet<String>,
    capacity: usize,
    next_sequence: u64,
    dropped: u64,
    phase: Phase,
    pending: Vec<Event>,
    profile_enabled: bool,
    profile_selection: Arc<ProfileSelection>,
    profile_details_active: bool,
    profile_turn: Option<TurnProfileInProgress>,
    profiles: Vec<TurnProfile>,
    operations: RefCell<BTreeMap<&'static str, u64>>,
    span_recorder: Arc<Mutex<SpanRecorder>>,
}

struct TurnProfileInProgress {
    turn: i32,
    city_count: usize,
    unit_count: usize,
    started: Instant,
    phase_started: Instant,
    phase: Phase,
    phases: Vec<PhaseProfile>,
}

/// Selection is immutable while a campaign runs; reject unmatched scopes before locking.
#[derive(Default)]
pub(crate) struct ProfileSelection {
    pub timing_only: bool,
    pub start_turn: Option<i32>,
    pub end_turn: Option<i32>,
    pub prefixes: Vec<String>,
}
impl ProfileSelection {
    fn includes_turn(&self, turn: i32) -> bool {
        !self.timing_only
            && self.start_turn.is_none_or(|start| turn >= start)
            && self.end_turn.is_none_or(|end| turn <= end)
    }
    fn includes_name(&self, name: &str) -> bool {
        self.prefixes.is_empty()
            || self.prefixes.iter().any(|prefix| {
                name == prefix
                    || name
                        .strip_prefix(prefix.as_str())
                        .is_some_and(|tail| tail.starts_with('.'))
            })
    }
}

#[derive(Default)]
struct SpanRecorder {
    enabled: bool,
    active: Vec<ActiveSpan>,
    completed: BTreeMap<&'static str, SpanAggregate>,
}

struct ActiveSpan {
    id: u64,
    name: &'static str,
    started: Instant,
    child_elapsed: std::time::Duration,
}

#[derive(Clone, Copy, Default)]
struct SpanAggregate {
    calls: u64,
    inclusive_seconds: f64,
    exclusive_seconds: f64,
}

#[derive(Clone)]
pub(crate) struct ProfileHandle {
    recorder: Option<Arc<Mutex<SpanRecorder>>>,
    selection: Option<Arc<ProfileSelection>>,
}

pub(crate) struct ProfileSpan {
    recorder: Arc<Mutex<SpanRecorder>>,
    id: u64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct PhaseProfile {
    pub phase: Phase,
    pub elapsed_seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct TurnProfile {
    pub turn: i32,
    pub details_recorded: bool,
    pub city_count: usize,
    pub unit_count: usize,
    pub elapsed_seconds: f64,
    pub phases: Vec<PhaseProfile>,
    pub spans: Vec<SpanProfile>,
    pub operations: BTreeMap<&'static str, u64>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SpanProfile {
    pub name: &'static str,
    pub calls: u64,
    pub inclusive_seconds: f64,
    pub exclusive_seconds: f64,
}

// Simulation clones are used for speculation. They must not share or duplicate traces.
impl Clone for Collector {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl Collector {
    pub(super) fn current_phase(&self) -> Phase {
        self.phase
    }
    pub(super) fn enable_lifecycle(
        &mut self,
        turn: i32,
        units: Vec<super::lifecycle::UnitRecord>,
        cities: Vec<super::lifecycle::CityRecord>,
    ) {
        self.lifecycle = Some(super::lifecycle::Ledger::new(turn, units, cities));
    }
    pub(super) fn lifecycle(&self) -> Option<&super::lifecycle::Ledger> {
        self.lifecycle.as_ref()
    }
    pub(crate) fn clear_lifecycle_changes(&mut self) {
        if let Some(ledger) = &mut self.lifecycle {
            ledger.clear_changes();
        }
    }
    pub(super) fn lifecycle_change(
        &mut self,
        turn: i32,
        make: impl FnOnce() -> super::lifecycle::Change,
    ) {
        if self.lifecycle.is_none() && !self.wants::<super::lifecycle::Change>() {
            return;
        }
        if self.lifecycle.is_none() && self.pending.len() >= self.capacity {
            // Keep normal sequence/drop accounting without constructing a
            // payload when only the bounded event stream requested it.
            self.emit(turn, Vec::new, make);
            return;
        }
        let change = make();
        if let Some(ledger) = &mut self.lifecycle {
            ledger.record(turn, self.phase, change.clone());
        }
        let entities = change.entities();
        self.emit(turn, || entities, || change);
    }
    pub(super) fn reconcile_lifecycle(
        &mut self,
        turn: i32,
        units: Vec<super::lifecycle::UnitRecord>,
        cities: Vec<super::lifecycle::CityRecord>,
    ) {
        if let Some(ledger) = &self.lifecycle {
            for change in ledger.differences(&units, &cities) {
                self.lifecycle_change(turn, || change);
            }
        }
        if let Some(ledger) = &mut self.lifecycle {
            ledger.refresh_rosters(units, cities);
        }
    }
    pub fn enabled(kinds: BTreeSet<String>, capacity: usize) -> Self {
        Self {
            enabled: true,
            kinds,
            capacity,
            next_sequence: 1,
            ..Self::default()
        }
    }
    #[cfg(test)]
    pub fn enable_profiling(&mut self) {
        self.configure_profiling(ProfileSelection::default());
    }
    pub fn configure_profiling(&mut self, selection: ProfileSelection) {
        self.profile_enabled = true;
        self.profile_selection = Arc::new(selection);
    }
    /// A cheap cloned handle lets profiling scopes coexist with mutable access
    /// to the simulation while a module performs its work.
    pub fn profiler(&self) -> ProfileHandle {
        ProfileHandle {
            recorder: self
                .profile_details_active
                .then(|| self.span_recorder.clone()),
            selection: self
                .profile_details_active
                .then(|| self.profile_selection.clone()),
        }
    }
    pub fn begin_turn_profile(&mut self, turn: i32, city_count: usize, unit_count: usize) {
        if !self.profile_enabled {
            return;
        }
        let now = Instant::now();
        self.profile_details_active = self.profile_selection.includes_turn(turn);
        self.operations.get_mut().clear();
        {
            let mut recorder = self.span_recorder.lock().unwrap_or_else(|e| e.into_inner());
            recorder.enabled = self.profile_details_active;
            recorder.active.clear();
            recorder.completed.clear();
        }
        self.profile_turn = Some(TurnProfileInProgress {
            turn,
            city_count,
            unit_count,
            started: now,
            phase_started: now,
            phase: self.phase,
            phases: Vec::new(),
        });
    }
    #[inline]
    pub fn count_operation(&self, operation: &'static str, count: u64) {
        if self.profile_details_active {
            self.count_selected_operation(operation, count);
        }
    }
    #[cold]
    fn count_selected_operation(&self, operation: &'static str, count: u64) {
        if !self.profile_selection.includes_name(operation) {
            return;
        }
        *self.operations.borrow_mut().entry(operation).or_default() += count;
    }
    pub fn finish_turn_profile(&mut self) {
        let Some(mut current) = self.profile_turn.take() else {
            return;
        };
        debug_assert!(
            self.span_recorder
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .active
                .is_empty(),
            "all profiling scopes must close before the turn profile is finished"
        );
        let now = Instant::now();
        current.phases.push(PhaseProfile {
            phase: current.phase,
            elapsed_seconds: now.duration_since(current.phase_started).as_secs_f64(),
        });
        let spans = std::mem::take(
            &mut self
                .span_recorder
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .completed,
        )
        .into_iter()
        .map(|(name, aggregate)| SpanProfile {
            name,
            calls: aggregate.calls,
            inclusive_seconds: aggregate.inclusive_seconds,
            exclusive_seconds: aggregate.exclusive_seconds,
        })
        .collect();
        self.profiles.push(TurnProfile {
            turn: current.turn,
            details_recorded: self.profile_details_active,
            city_count: current.city_count,
            unit_count: current.unit_count,
            elapsed_seconds: now.duration_since(current.started).as_secs_f64(),
            phases: current.phases,
            spans,
            operations: std::mem::take(self.operations.get_mut()),
        });
        self.profile_details_active = false;
        self.span_recorder
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .enabled = false;
    }
    pub fn drain_profiles(&mut self) -> Vec<TurnProfile> {
        std::mem::take(&mut self.profiles)
    }
    pub fn wants<P: Payload>(&self) -> bool {
        self.enabled
            && (self.kinds.contains("*")
                || self.kinds.contains(P::KIND)
                || self.kinds.contains(&format!(
                    "{}.*",
                    P::KIND.split('.').next().unwrap_or(P::KIND)
                )))
    }
    /// Payload construction is lazy. Return the sequence only when retained.
    pub fn emit<P: Payload>(
        &mut self,
        turn: i32,
        entities: impl FnOnce() -> Vec<Entity>,
        payload: impl FnOnce() -> P,
    ) -> Option<u64> {
        self.emit_caused(turn, None, entities, payload)
    }
    pub fn emit_caused<P: Payload>(
        &mut self,
        turn: i32,
        cause: Option<u64>,
        entities: impl FnOnce() -> Vec<Entity>,
        payload: impl FnOnce() -> P,
    ) -> Option<u64> {
        if !self.wants::<P>() {
            return None;
        }
        let sequence = self.next_sequence;
        self.next_sequence += 1;
        if self.pending.len() >= self.capacity {
            self.dropped += 1;
            return None;
        }
        self.pending.push(Event {
            sequence,
            turn,
            phase: self.phase,
            source: P::KIND.split('.').next().unwrap_or(P::KIND).to_owned(),
            kind: P::KIND.into(),
            schema_version: P::VERSION,
            entities: entities(),
            cause,
            payload: serde_json::to_value(payload()).expect("typed trace payload must serialize"),
        });
        Some(sequence)
    }
    pub fn phase(&mut self, phase: Phase) {
        if let Some(current) = &mut self.profile_turn {
            let now = Instant::now();
            current.phases.push(PhaseProfile {
                phase: current.phase,
                elapsed_seconds: now.duration_since(current.phase_started).as_secs_f64(),
            });
            current.phase_started = now;
            current.phase = phase;
        }
        self.phase = phase;
    }
    #[cfg(any(test, feature = "scenarios"))]
    pub(crate) fn pending_events(&self) -> &[Event] {
        &self.pending
    }

    pub fn drain(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.pending)
    }
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}

impl ProfileHandle {
    /// Start a named timing scope. Scopes nest and aggregate by stable name for
    /// the current turn; when profiling is disabled this returns immediately.
    pub fn scope(&self, name: &'static str) -> Option<ProfileSpan> {
        let shared = self.recorder.as_ref()?;
        if !self.selection.as_ref()?.includes_name(name) {
            return None;
        }
        let mut recorder = shared.lock().unwrap_or_else(|e| e.into_inner());
        if !recorder.enabled {
            return None;
        }
        let id = recorder.active.last().map_or(1, |span| span.id + 1);
        recorder.active.push(ActiveSpan {
            id,
            name,
            started: Instant::now(),
            child_elapsed: std::time::Duration::ZERO,
        });
        Some(ProfileSpan {
            recorder: shared.clone(),
            id,
        })
    }
}

impl Drop for ProfileSpan {
    fn drop(&mut self) {
        let now = Instant::now();
        let mut recorder = self.recorder.lock().unwrap_or_else(|e| e.into_inner());
        let Some(active) = recorder.active.pop() else {
            return;
        };
        debug_assert_eq!(
            active.id, self.id,
            "profiling scopes must drop in stack order"
        );
        let elapsed = now.duration_since(active.started);
        let outermost = !recorder.active.iter().any(|open| open.name == active.name);
        let aggregate = recorder.completed.entry(active.name).or_default();
        aggregate.calls += 1;
        // A recursive call sits inside its outer span, which already covers its
        // time. Count inclusive time only for the outermost open span of a name.
        if outermost {
            aggregate.inclusive_seconds += elapsed.as_secs_f64();
        }
        aggregate.exclusive_seconds += elapsed.saturating_sub(active.child_elapsed).as_secs_f64();
        if let Some(parent) = recorder.active.last_mut() {
            parent.child_elapsed += elapsed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Serialize)]
    struct Example;
    impl Payload for Example {
        const KIND: &'static str = "example.observed";
    }
    #[test]
    fn disabled_and_full_collectors_do_not_build_payloads() {
        let mut collector = Collector::default();
        collector.emit::<Example>(1, || panic!("disabled"), || panic!("disabled"));
        let mut collector = Collector::enabled(BTreeSet::from(["*".to_owned()]), 0);
        collector.emit::<Example>(1, || panic!("full"), || panic!("full"));
        assert_eq!(collector.dropped(), 1);
        assert!(collector.clone().drain().is_empty());
        assert!(!collector.clone().enabled);
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::{
        random::GameRng,
        sim::Simulation,
        world::{GeneratedMap, GeneratedTile, Terrain, TerrainBase, topology::MapWrap},
    };
    #[derive(Serialize)]
    struct Example {
        value: i32,
    }
    impl Payload for Example {
        const KIND: &'static str = "example.changed";
    }
    #[test]
    fn subscriptions_order_causes_and_overflow_are_observable() {
        let mut collector = Collector::enabled(BTreeSet::from(["example.*".into()]), 2);
        collector.phase(Phase::CityProcessing);
        let first = collector.emit(1, || vec![Entity::City(1)], || Example { value: 1 });
        collector.emit_caused(1, first, || vec![Entity::City(1)], || Example { value: 2 });
        collector.emit(1, Vec::new, || Example { value: 3 });
        let events = collector.drain();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].sequence, 2);
        assert_eq!(events[1].cause, Some(1));
        assert_eq!(events[0].phase, Phase::CityProcessing);
        assert_eq!(collector.dropped(), 1);
    }
    #[test]
    fn tracing_and_observation_leave_campaign_and_random_state_unchanged() {
        // Two civilizations on a small, deterministic world exercise the real
        // turn orchestrator without a 3,600-tile campaign's AI search cost.
        let map_wrap = MapWrap::with_dimensions(16, 16).unwrap();
        let map = GeneratedMap {
            seed: 42,
            map_seed: 42,
            map_wrap,
            game_random: GameRng::new(42),
            tiles: vec![
                GeneratedTile {
                    terrain: Terrain::Grassland,
                    base_terrain: TerrainBase::Grassland,
                    altitude: 100,
                    hut: false,
                    river: false,
                    river_edges: 0,
                    resource: None,
                };
                map_wrap.tile_count()
            ],
            starts: vec![(3, 4), (11, 12)],
            civilization_count: 2,
        };
        let mut plain = Simulation::new(map);
        plain.enable_all_civilizations_as_ai();
        let mut traced = plain.clone();
        traced.trace = Collector::enabled(BTreeSet::from(["*".into()]), 10000);
        traced.start_lifecycle_observation();
        traced.start_research_observation();
        let mut profiled = plain.clone();
        profiled.trace.enable_profiling();
        let mut timing = plain.clone();
        timing.trace.configure_profiling(ProfileSelection {
            timing_only: true,
            ..Default::default()
        });
        let mut filtered = plain.clone();
        filtered.trace.configure_profiling(ProfileSelection {
            start_turn: Some(2),
            end_turn: Some(2),
            prefixes: vec!["ai".into()],
            ..Default::default()
        });
        let mut event_count = 0;
        let mut event_kinds = BTreeSet::new();
        for _ in 0..3 {
            plain.simulate_turn();
            traced.simulate_turn();
            traced.reconcile_lifecycle_observation();
            traced.reconcile_research_observation();
            profiled.simulate_turn();
            timing.simulate_turn();
            filtered.simulate_turn();
            for observed in [&timing, &filtered] {
                assert_eq!(
                    plain.encode_campaign().unwrap(),
                    observed.encode_campaign().unwrap()
                );
                assert_eq!(
                    bincode::serialize(&plain.random.native).unwrap(),
                    bincode::serialize(&observed.random.native).unwrap()
                );
            }
            let _ = traced.observe_cities();
            let _ = traced.observe_units();
            let _ = traced.observe_civilizations();
            #[cfg(feature = "minimap-png")]
            let _ = traced.observe_minimap();
            assert!(traced.observe_lifecycle().complete_since_start);
            assert!(traced.observe_research().complete_since_start);
            traced.trace.clear_research_changes();
            traced.trace.clear_lifecycle_changes();
            assert_eq!(
                plain.encode_campaign().unwrap(),
                traced.encode_campaign().unwrap()
            );
            assert_eq!(
                bincode::serialize(&plain.random.native).unwrap(),
                bincode::serialize(&traced.random.native).unwrap()
            );
            assert_eq!(
                plain.encode_campaign().unwrap(),
                profiled.encode_campaign().unwrap()
            );
            assert_eq!(
                bincode::serialize(&plain.random.native).unwrap(),
                bincode::serialize(&profiled.random.native).unwrap()
            );
            let events = traced.trace.drain();
            event_count += events.len();
            event_kinds.extend(events.into_iter().map(|event| event.kind));
        }
        assert!(event_count > 0);
        assert!(event_kinds.contains("settlement.city_founded"));
        assert!(event_kinds.contains("cities.growth_applied"));
        assert_eq!(profiled.trace.drain_profiles().len(), 3);
        let path = crate::sim::save::tests::temporary_save("trace-reset");
        traced.save_campaign(&path).unwrap();
        let mut loaded = Simulation::load_campaign(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(!loaded.trace.wants::<Example>());
        assert!(loaded.trace.drain().is_empty());
        assert!(!loaded.observe_lifecycle().history_available);
        assert!(!loaded.observe_research().history_available);
        let mut cloned = traced.clone();
        assert!(!cloned.trace.wants::<Example>());
        assert!(cloned.trace.drain().is_empty());
        assert!(!cloned.observe_lifecycle().history_available);
    }

    #[test]
    fn opt_in_turn_profiles_record_phases_scopes_entities_and_operations() {
        let mut collector = Collector::default();
        collector.enable_profiling();
        collector.begin_turn_profile(7, 3, 11);
        collector.phase(Phase::EndActivities);
        let profiler = collector.profiler();
        {
            let _scope = profiler.scope("workers");
            std::thread::sleep(std::time::Duration::from_millis(1));
            let _nested = profiler.scope("workers.pathfinding");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        collector.count_operation("routes", 4);
        collector.phase(Phase::CityProcessing);
        collector.finish_turn_profile();
        let profiles = collector.drain_profiles();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].turn, 7);
        assert_eq!((profiles[0].city_count, profiles[0].unit_count), (3, 11));
        assert!(
            profiles[0]
                .phases
                .iter()
                .any(|phase| phase.phase == Phase::EndActivities)
        );
        let workers = profiles[0]
            .spans
            .iter()
            .find(|span| span.name == "workers")
            .unwrap();
        let nested = profiles[0]
            .spans
            .iter()
            .find(|span| span.name == "workers.pathfinding")
            .unwrap();
        assert_eq!(workers.calls, 1);
        assert!(workers.inclusive_seconds >= workers.exclusive_seconds);
        assert!(workers.inclusive_seconds >= nested.inclusive_seconds);
        assert_eq!(nested.calls, 1);
        assert_eq!(profiles[0].operations["routes"], 4);
    }

    #[test]
    fn timing_only_profiles_keep_phases_without_details() {
        let mut collector = Collector::default();
        collector.configure_profiling(ProfileSelection {
            timing_only: true,
            ..Default::default()
        });
        collector.begin_turn_profile(42, 3, 7);
        collector.phase(Phase::AiPlanning);
        assert!(collector.profiler().scope("ai.workers").is_none());
        collector.count_operation("ai.workers.calls", 1);
        collector.finish_turn_profile();
        let profiles = collector.drain_profiles();
        assert_eq!(profiles.len(), 1);
        assert!(!profiles[0].details_recorded);
        assert!(profiles[0].spans.is_empty());
        assert!(profiles[0].operations.is_empty());
        assert!(
            profiles[0]
                .phases
                .iter()
                .any(|phase| phase.phase == Phase::AiPlanning)
        );
    }

    #[test]
    fn profile_selection_filters_names_and_inclusive_campaign_turns() {
        let mut collector = Collector::default();
        collector.configure_profiling(ProfileSelection {
            start_turn: Some(8),
            end_turn: Some(9),
            prefixes: vec!["workers".into()],
            ..Default::default()
        });
        for turn in 7..=10 {
            collector.begin_turn_profile(turn, 1, 2);
            let profiler = collector.profiler();
            assert!(profiler.scope("workers_extra").is_none());
            assert!(profiler.scope("ai").is_none());
            {
                let scope = profiler.scope("workers");
                assert_eq!(scope.is_some(), (8..=9).contains(&turn));
                let _excluded = profiler.scope("unrelated");
                let _child = profiler.scope("workers.path");
            }
            collector.count_operation("workers.routes", 2);
            collector.count_operation("workers_extra.routes", 99);
            collector.finish_turn_profile();
            assert!(profiler.scope("workers").is_none());
        }
        for profile in collector.drain_profiles() {
            let selected = (8..=9).contains(&profile.turn);
            assert_eq!(profile.details_recorded, selected);
            assert_eq!(profile.spans.len(), if selected { 2 } else { 0 });
            assert_eq!(profile.operations.len(), usize::from(selected));
            if selected {
                assert_eq!(profile.operations["workers.routes"], 2);
                let parent = profile.spans.iter().find(|s| s.name == "workers").unwrap();
                let child = profile
                    .spans
                    .iter()
                    .find(|s| s.name == "workers.path")
                    .unwrap();
                assert!(parent.inclusive_seconds >= child.inclusive_seconds);
                assert!(
                    (parent.inclusive_seconds - parent.exclusive_seconds - child.inclusive_seconds)
                        .abs()
                        < 1e-9
                );
            }
        }
    }

    #[test]
    fn profiling_scopes_are_absent_when_profiling_is_disabled() {
        let collector = Collector::default();
        assert!(collector.profiler().scope("unused.operation").is_none());
    }
}
