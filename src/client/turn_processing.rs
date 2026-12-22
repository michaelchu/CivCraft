//! Turn ownership, nonblocking completion polling, and bounded presentation setup.
#[cfg(test)]
use super::preferences_screen;
use super::preferences_screen::Toggle;
use super::{Assets, Game, PresentationEventView, performance::ms, presentation};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub(super) struct WorkerResult {
    outcome: crate::sim::CompletedTurn,
    timing: Option<(Instant, Instant)>,
}

pub(super) struct TurnTiming {
    start: Instant,
    submitted: Instant,
    snapshot: Duration,
    worker: Duration,
    poll_delay: Duration,
    preparation: Duration,
    batches: usize,
    events: usize,
}

pub(super) struct TurnPreparation {
    outcome: crate::sim::CompletedTurn,
    pending: VecDeque<PresentationEventView>,
    ready: VecDeque<PresentationEventView>,
}

fn prepare_batch<T>(
    pending: &mut VecDeque<T>,
    ready: &mut VecDeque<T>,
    limit: usize,
    budget: Duration,
    mut prepare: impl FnMut(&mut T),
) {
    let started = Instant::now();
    for count in 0..limit {
        if count > 0 && started.elapsed() >= budget {
            break;
        }
        let Some(mut event) = pending.pop_front() else {
            break;
        };
        prepare(&mut event);
        ready.push_back(event);
    }
}

impl Game {
    pub(crate) fn turn_busy(&self) -> bool {
        self.presentation.turn_flow.background.is_some()
            || self.presentation.turn_flow.preparing.is_some()
    }

    pub(super) fn start_background_turn(&mut self) {
        if self.turn_busy() || self.sim.is_over() {
            return;
        }
        let start = self.profile.as_ref().map(|_| Instant::now());
        self.sync_build_preferences();
        let snapshot_start = start.map(|_| Instant::now());
        let job = self
            .sim
            .begin_background_turn(self.shell.preferences.autosave);
        let snapshot = snapshot_start.map(|at| at.elapsed()).unwrap_or_default();
        let task = crate::background::Task::spawn("civcraft-turn", move || {
            let worker_start = start.map(|_| Instant::now());
            let outcome = job()?;
            Ok(WorkerResult {
                outcome,
                timing: worker_start.map(|at| (at, Instant::now())),
            })
        });
        match task {
            Ok(task) => {
                self.presentation.turn_flow.background = Some(task);
                self.presentation.turn_flow.timing = start.map(|start| TurnTiming {
                    start,
                    submitted: Instant::now(),
                    snapshot,
                    worker: Duration::ZERO,
                    poll_delay: Duration::ZERO,
                    preparation: Duration::ZERO,
                    batches: 0,
                    events: 0,
                });
            }
            Err(error) => self.notify_important(format!("Could not start turn. {error}")),
        }
    }

    pub(crate) fn poll_background_turn(&mut self, assets: &Assets) -> Result<bool, String> {
        self.poll_background_turn_with(|event| {
            presentation::configure_event_combat_timing(event, &assets.art_tileset)
        })
    }

    fn poll_background_turn_with(
        &mut self,
        prepare: impl FnMut(&mut PresentationEventView),
    ) -> Result<bool, String> {
        if let Some(result) = self
            .presentation
            .turn_flow
            .background
            .as_ref()
            .and_then(|task| task.poll())
        {
            self.presentation.turn_flow.background = None;
            let WorkerResult {
                mut outcome,
                timing,
            } = match result {
                Ok(outcome) => outcome,
                Err(error) => {
                    self.presentation.turn_flow.timing = None;
                    self.flush_pending_notices();
                    return Err(error);
                }
            };
            let pending = outcome.take_events();
            if let (Some(stats), Some((begin, end))) =
                (&mut self.presentation.turn_flow.timing, timing)
            {
                stats.worker = end - begin;
                stats.poll_delay = end.elapsed();
                stats.events = pending.len();
            }
            self.presentation.turn_flow.preparing = Some(TurnPreparation {
                pending,
                outcome,
                ready: VecDeque::new(),
            });
        }
        let Some(preparing) = self.presentation.turn_flow.preparing.as_mut() else {
            return Ok(false);
        };
        let batch_start = self
            .presentation
            .turn_flow
            .timing
            .as_ref()
            .map(|_| Instant::now());
        prepare_batch(
            &mut preparing.pending,
            &mut preparing.ready,
            64,
            Duration::from_millis(2),
            prepare,
        );
        if let (Some(stats), Some(at)) = (&mut self.presentation.turn_flow.timing, batch_start) {
            stats.preparation += at.elapsed();
            stats.batches += 1;
        }
        if !preparing.pending.is_empty() {
            return Ok(false);
        }
        let timing = self
            .presentation
            .turn_flow
            .timing
            .take()
            .map(|stats| (stats, Instant::now()));
        let prepared = self.presentation.turn_flow.preparing.take().unwrap();
        // Notices for what the player changed since the turn before, then for
        // what the turn itself changed.
        let before = self.city_states_now();
        if let Some(previous) = self.presentation.ceremonies.city_states.take() {
            self.queue_city_notices(&previous, &before);
        }
        let offering_before = self.offering_leaders();
        let researching_before = self
            .sim
            .research_progress_view(crate::sim::HUMAN)
            .map(|progress| progress.researching);
        let own_events = prepared.outcome.own_event_count();
        let has_rival_city_capture_or_combat = prepared.ready.iter().any(|event| {
            matches!(
                event,
                PresentationEventView::Capture { unit, .. } if unit.owner != super::HUMAN
            ) || matches!(
                event,
                PresentationEventView::Combat(combat)
                    if combat.attacker.owner != super::HUMAN
                        && combat
                            .city
                            .as_ref()
                            .is_some_and(|city| city.owner == super::HUMAN)
            )
        });
        if has_rival_city_capture_or_combat {
            let wrap = self.sim.map_wrap();
            let (width, height) = (wrap.width(), wrap.height());
            let mut owners = vec![None; (width * height) as usize];
            for y in 0..height {
                for x in 0..width {
                    owners[wrap.index(x, y)] = self.sim.territory_geometry_owner_view(x, y);
                }
            }
            self.presentation.playback.set_border_snapshot(owners);
        }
        let autosave = prepared.outcome.commit(&mut self.sim);
        // A proposal that arrived this turn opens the diplomacy screen at the
        // table once the turn has played out (see `open_due_popup`); one
        // already waiting (and left pending) does not reopen it.
        let arrived: Vec<usize> = self
            .offering_leaders()
            .into_iter()
            .filter(|owner| !offering_before.contains(owner))
            .collect();
        self.presentation.ceremonies.proposals.extend(arrived);
        let after = self.city_states_now();
        self.queue_city_notices(&before, &after);
        self.presentation.ceremonies.city_states = Some(after);
        self.queue_wonder_splashes();
        self.queue_turn_prompts(researching_before);
        let built = self.sim.take_built_units();
        let new_unit = built.first().map(|built| built.unit);
        if self.shell.preferences.is_on(Toggle::BuildOrders) {
            self.presentation
                .ceremonies
                .build_order_cities
                .extend(built.into_iter().map(|built| built.city));
        }
        self.flush_pending_notices();
        // A celebration is a popup, so it comes up with the others.
        self.queue_celebrations(&prepared.ready);
        let mut own = prepared.ready;
        let mut rest = own.split_off(own_events.min(own.len()));
        for events in [&mut own, &mut rest] {
            events.retain(|event| !matches!(event, PresentationEventView::Celebration { .. }));
        }
        self.presentation.turn_flow.own_events.extend(own);
        self.presentation.turn_flow.prepared_events.extend(rest);
        self.presentation.turn_flow.playing = true;
        self.play.selection.waiting.clear();
        self.play.selection.skipped.clear();
        // A freshly built unit takes the focus; the city screen only opens for
        // those who asked for build orders.
        match new_unit.filter(|_| !self.shell.preferences.is_on(Toggle::BuildOrders)) {
            Some(unit) => self.activate_unit(unit),
            None => self.select_next_unit(),
        }
        // It becomes active once the turn has played out and it can take
        // orders (see `follow_up`).
        self.presentation.turn_flow.opening_unit = self.play.selection.active_unit();
        self.presentation.turn_flow.pending_focus = None;
        self.set_unit_selection(Vec::new(), None);
        let autosave_requested = autosave.is_some();
        match autosave {
            Some(Ok(payload)) => self.presentation.turn_flow.pending_autosave = Some(payload),
            Some(Err(error)) => self.notify_important(format!("Autosave failed. {error}")),
            None => {}
        }
        if let (Some(sink), Some((stats, commit))) = (&self.profile, timing) {
            let end = Instant::now();
            sink.record(serde_json::json!({
                "kind": "turn", "seed": self.world_seed(), "turn": self.sim.turn_view(),
                "submit_ms": ms(stats.submitted - stats.start), "snapshot_ms": ms(stats.snapshot),
                "worker_ms": ms(stats.worker),
                "poll_delay_ms": ms(stats.poll_delay), "prepare_ms": ms(stats.preparation),
                "commit_ms": ms(end - commit), "total_ms": ms(end - stats.start),
                "batches": stats.batches, "events": stats.events, "autosave": autosave_requested
            }));
        }
        Ok(true)
    }

    /// Leaders with a treaty proposal waiting for the player.
    fn offering_leaders(&self) -> Vec<usize> {
        self.sim
            .diplomacy_overview_view()
            .iter()
            .filter(|rival| rival.treaty_offer.is_some())
            .map(|rival| rival.owner)
            .collect()
    }

    fn flush_pending_notices(&mut self) {
        for (message, important) in std::mem::take(&mut self.presentation.turn_flow.pending_notices)
        {
            self.post_notice(message, important);
        }
    }

    pub(crate) fn take_autosave_payload(&mut self) -> Option<Vec<u8>> {
        self.presentation.turn_flow.pending_autosave.take()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HUMAN, UiAction};
    use super::*;
    #[test]
    fn profiling_preserves_campaign_bytes_and_drains_autosave_timings() {
        use crate::client::{AutosaveWriter, performance::Session};
        use std::fs;
        fn play(game: &mut Game, mut session: Option<&mut Session>) -> Vec<u8> {
            game.shell.preferences.autosave = true;
            if let Some(profile) = session.as_deref_mut() {
                profile.frame(game, None);
            }
            game.perform_action(UiAction::EndTurn);
            assert!(game.turn_busy());
            if let Some(profile) = session.as_deref_mut() {
                profile.frame(game, None);
            }
            let deadline = Instant::now() + Duration::from_secs(30);
            while !game.poll_background_turn_with(|_| {}).unwrap() {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            if let Some(profile) = session {
                profile.frame(game, None);
            }
            game.take_autosave_payload().unwrap()
        }
        let dir = std::env::temp_dir().join(format!("civ-desktop-profile-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("timing.jsonl");
        let mut session = Session::start(&path).unwrap();
        assert!(Session::start(&path).is_err());
        let make = || {
            Game::from_simulation(crate::sim::Simulation::new(
                crate::test_support::seeded_map(),
            ))
        };
        let mut game = make();
        let payload = play(&mut game, Some(&mut session));
        let expected = play(&mut make(), None);
        assert!(payload == expected, "instrumentation changed the autosave");
        let mut saves = AutosaveWriter::new().unwrap();
        saves
            .enqueue(dir.join("turn.save"), payload, game.autosave_timing())
            .unwrap();
        drop(saves);
        drop(session);
        let rows: Vec<serde_json::Value> = fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let row = |kind: &str| rows.iter().find(|row| row["kind"] == kind).unwrap();
        assert_eq!(row("end")["dropped_samples"], 0);
        assert_eq!(row("autosave")["ok"], true);
        assert_eq!(row("autosave")["turn"], game.sim.turn_view());
        assert!(row("autosave")["queue_ms"].is_number());
        assert_eq!(row("frames")["processing"]["count"], 1);
        assert_eq!(row("frames")["interactive"]["count"], 1);
        let turn = row("turn");
        assert_eq!(turn["turn"], game.sim.turn_view());
        for field in [
            "submit_ms",
            "snapshot_ms",
            "worker_ms",
            "prepare_ms",
            "commit_ms",
            "poll_delay_ms",
        ] {
            assert!(turn[field].as_f64().unwrap() <= turn["total_ms"].as_f64().unwrap());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn game_freezes_gameplay_until_all_turn_events_are_ready() {
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.shell.preferences.autosave = true;
        let turn = game.sim.turn_view();
        let actor = game
            .sim
            .rendered_unit_views()
            .into_iter()
            .find(|unit| unit.owner == HUMAN)
            .unwrap();
        let position = game.sim.unit_position_view(actor.id);
        game.perform_action(UiAction::EndTurn);
        assert!(game.turn_busy());
        game.perform_action(UiAction::EndTurn);
        game.perform_action(UiAction::Fortify);
        game.perform_action(UiAction::Preference(
            super::preferences_screen::Change::ToggleSound(
                super::preferences_screen::Channel::Music,
            ),
        ));
        game.notify_important("Asynchronous save failure");
        // It waits for the turn rather than showing over the frozen map.
        assert!(game.shell.notices.pending_toasts().is_empty());
        assert!(game.shell.preferences.music().0);
        assert_eq!(game.sim.turn_view(), turn);
        assert_eq!(game.sim.unit_position_view(actor.id), position);
        let mut outcome = game
            .presentation
            .turn_flow
            .background
            .take()
            .unwrap()
            .wait()
            .unwrap()
            .outcome;
        outcome.take_events();
        let event = PresentationEventView::Move {
            unit: actor,
            from: (0, 24),
            to: (1, 24),
            duration: 1.0,
        };
        game.presentation.turn_flow.preparing = Some(TurnPreparation {
            outcome,
            pending: (0..129).map(|_| event.clone()).collect(),
            ready: VecDeque::new(),
        });
        assert!(!game.poll_background_turn_with(|_| {}).unwrap());
        assert_eq!(game.sim.turn_view(), turn);
        assert!(game.take_autosave_payload().is_none());
        let deadline = Instant::now() + Duration::from_secs(5);
        while game.turn_busy() {
            assert!(Instant::now() < deadline);
            game.poll_background_turn_with(|_| {}).unwrap();
        }
        assert_eq!(game.sim.turn_view(), turn + 1);
        assert_eq!(game.presentation.turn_flow.prepared_events.len(), 129);
        // The next unit becomes active only once it can take orders.
        assert!(game.controls_locked());
        assert_eq!(game.play.selection.active_unit(), None);
        assert!(game.presentation.turn_flow.opening_unit.is_some());
        assert!(game.take_autosave_payload().is_some());
        assert_eq!(
            game.shell.notices.pending_toasts(),
            ["Asynchronous save failure"]
        );
        assert!(
            !game
                .sim
                .campaign_notifications_view()
                .iter()
                .any(|notice| notice.text == "Asynchronous save failure")
        );
        assert!(game.presentation.turn_flow.pending_notices.is_empty());
    }

    /// A go-to carries on as our turn ends, and is handed over apart from what
    /// the rest of the turn brought.
    #[test]
    fn our_end_of_turn_moves_are_handed_over_apart_from_the_rest() {
        use crate::sim::Command;
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        // The order needs three turns of unobstructed movement. A route
        // through unexplored water can be canceled as soon as it is revealed.
        let (id, goal) = game.sim.review_fixture().turn_route();
        assert!(
            game.sim
                .goto_preview_view(id, goal.0, goal.1)
                .unwrap()
                .points
                .last()
                .unwrap()
                .turn
                >= 2
        );
        assert!(game.sim.apply(Command::GoTo(id, goal.0, goal.1)));
        game.sim.take_presentation_event_views();
        let ours = |event: &PresentationEventView| matches!(event, PresentationEventView::Move { unit, .. } if unit.id == id);
        // The first turn's movement went on the order itself.
        for _ in 0..2 {
            game.presentation.turn_flow.own_events.clear();
            game.presentation.turn_flow.prepared_events.clear();
            game.perform_action(UiAction::EndTurn);
            let deadline = Instant::now() + Duration::from_secs(30);
            while game.turn_busy() {
                assert!(Instant::now() < deadline);
                game.poll_background_turn_with(|_| {}).unwrap();
            }
        }
        let flow = &game.presentation.turn_flow;
        assert!(flow.own_events.iter().any(ours));
        assert!(!flow.prepared_events.iter().any(ours));
    }

    #[test]
    fn preparation_is_bounded_ordered_and_makes_progress_with_zero_budget() {
        let mut pending: VecDeque<_> = (0..10).collect();
        let mut ready = VecDeque::new();
        prepare_batch(
            &mut pending,
            &mut ready,
            3,
            Duration::from_secs(1),
            |value| *value += 10,
        );
        assert_eq!(ready, VecDeque::from([10, 11, 12]));
        assert_eq!(pending.len(), 7);
        prepare_batch(&mut pending, &mut ready, 3, Duration::ZERO, |value| {
            *value += 10
        });
        assert_eq!(pending.len(), 6);
        while !pending.is_empty() {
            prepare_batch(&mut pending, &mut ready, 3, Duration::ZERO, |value| {
                *value += 10
            });
        }
        assert_eq!(
            ready.into_iter().collect::<Vec<_>>(),
            (10..20).collect::<Vec<_>>()
        );
    }

    /// A game against Sonata plays on the turn thread, and its autosave loads
    /// and carries on exactly as the game itself does.
    #[test]
    fn a_game_against_sonata_saves_and_resumes() {
        use crate::mapgen::MapSize;
        use crate::sim::ClientSimulation;
        use crate::world_setup::WorldSetup;
        use civcraft_agents::AGENTS;

        fn end_turn(game: &mut Game) -> Vec<u8> {
            let before = game.turn_for_smoke_test();
            game.shell.preferences.autosave = true;
            game.perform_action(UiAction::EndTurn);
            assert!(game.turn_busy());
            let deadline = Instant::now() + Duration::from_secs(60);
            while !game.poll_background_turn_with(|_| {}).unwrap() {
                assert!(Instant::now() < deadline, "turn worker timed out");
                std::thread::yield_now();
            }
            assert_eq!(game.turn_for_smoke_test(), before + 1);
            game.take_autosave_payload().unwrap()
        }

        let world = WorldSetup::default_for(MapSize::Tiny);
        let mut campaign = ClientSimulation::new(world.generate(42));
        assert!(campaign.seat_computers(AGENTS, "nobody").is_err());
        campaign.seat_computers(AGENTS, "sonata-director").unwrap();
        let mut game = Game::from_client_simulation(campaign);
        for _ in 0..3 {
            end_turn(&mut game);
        }
        let payload = end_turn(&mut game);

        let path = std::env::temp_dir().join(format!("civcraft-sonata-{}", std::process::id()));
        ClientSimulation::write_campaign_payload(&path, &payload).unwrap();
        // Without the agents the save is refused: Sonata holds its seats.
        assert!(ClientSimulation::load_campaign(&path, Default::default()).is_err());
        assert!(ClientSimulation::load_save_summary(&path, AGENTS).is_ok());
        let resumed = ClientSimulation::load_campaign(&path, AGENTS).unwrap();
        std::fs::remove_file(&path).unwrap();
        let mut resumed = Game::from_client_simulation(resumed);
        for _ in 0..3 {
            assert!(end_turn(&mut resumed) == end_turn(&mut game));
        }
    }

    /// Exercise the desktop command-line start, turn thread and autosave
    /// writer without requiring artwork.
    #[test]
    fn genesis_desktop_game_resumes_a_worker_connecting_a_luxury() {
        use crate::client::AutosaveWriter;
        use crate::mapgen::MapSize;
        use crate::sim::{ClientSimulation, Command, Resource, UnitKind, WorkKind};
        use crate::world_setup::WorldSetup;

        fn end_turn(game: &mut Game) -> Vec<u8> {
            let before = game.turn_for_smoke_test();
            game.shell.preferences.autosave = true;
            game.perform_action(UiAction::EndTurn);
            assert!(game.turn_busy());
            let deadline = Instant::now() + Duration::from_secs(30);
            while !game.poll_background_turn_with(|_| {}).unwrap() {
                assert!(Instant::now() < deadline, "turn worker timed out");
                std::thread::yield_now();
            }
            assert_eq!(game.turn_for_smoke_test(), before + 1);
            game.take_autosave_payload().unwrap()
        }

        let world = WorldSetup::default_for(MapSize::Tiny);
        // Natural Ivory next to the human start after seat assignment.
        // Find the setup before issuing orders. Placement revisions may
        // change which seed has the adjacent luxury.
        let (seed, mut game, settler, worker, dir, (a, b)) = (1..=500)
            .find_map(|seed| {
                let sim = ClientSimulation::new(world.generate(seed));
                let unit = |kind| {
                    sim.selectable_unit_ids_view()
                        .find(|&id| sim.unit_kind_view(id) == Some(kind))
                };
                let settler = unit(UnitKind::Settler)?;
                let worker = unit(UnitKind::Worker)?;
                let (dir, target) = (0..8).find_map(|dir| {
                    let (a, b) = sim.step_target(worker, dir)?;
                    (sim.render_tile_view(a, b).resource == Some(Resource::Ivory))
                        .then_some((dir, (a, b)))
                })?;
                Some((
                    seed,
                    Game::from_client_simulation(sim),
                    settler,
                    worker,
                    dir,
                    target,
                ))
            })
            .expect("a Genesis start with adjacent Ivory");
        let (x, y) = game.sim.unit_position_view(settler).unwrap();
        game.activate_unit(settler);
        game.perform_action(UiAction::FoundCity);
        let city = game.sim.human_city_at_view(x, y).unwrap();
        assert_eq!(game.play.city_panel.pending_city_view, Some(city));
        assert!(!game.sim.city_has_resource_view(city, Resource::Ivory));

        let folder = std::env::temp_dir().join(format!("genesis-client-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("genesis.save");
        game.sim.save_campaign(&path).unwrap();
        let load = || {
            Game::from_client_simulation(
                ClientSimulation::load_campaign(&path, civcraft_agents::AGENTS).unwrap(),
            )
        };
        let mut game = load();
        game.activate_unit(worker);
        assert!(game.move_selected(Command::MoveByDirection(worker, dir), worker));
        assert_eq!(game.sim.unit_position_view(worker), Some((a, b)));
        end_turn(&mut game);
        game.activate_unit(worker);
        assert!(!game.sim.is_over());
        assert_eq!(game.play.city_panel.pending_city_view, None);
        assert_eq!(game.sim.unit_position_view(worker), Some((a, b)));
        let view = game.sim.unit_action_view(worker).unwrap();
        assert_eq!(view.road_work, WorkKind::Road);
        assert_eq!(view.road_action, Some(true));
        game.perform_action(UiAction::Road);
        let order = game.sim.unit_work_view(worker).unwrap();
        assert!(order.0 == WorkKind::Road && order.1 > 1);

        let payload = end_turn(&mut game);
        let mut writer = AutosaveWriter::new().unwrap();
        writer
            .enqueue(path.clone(), payload, game.autosave_timing())
            .unwrap();
        drop(writer);
        let mut resumed = load();
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(folder).unwrap();
        assert_eq!(resumed.world_seed(), seed);
        assert_eq!(resumed.turn_for_smoke_test(), game.turn_for_smoke_test());
        assert_eq!(
            resumed.sim.unit_work_view(worker),
            game.sim.unit_work_view(worker)
        );
        assert!(resumed.sim.unit_work_view(worker).is_some());
        assert_eq!(resumed.sim.human_city_at_view(x, y), Some(city));

        for _ in 0..15 {
            end_turn(&mut resumed);
            if resumed.sim.render_tile_view(a, b).road {
                break;
            }
        }
        assert!(resumed.sim.render_tile_view(a, b).road);
        assert!(resumed.sim.city_has_resource_view(city, Resource::Ivory));
        assert!(
            resumed
                .sim
                .trade_view(HUMAN)
                .local
                .contains(&Resource::Ivory)
        );
    }
}
