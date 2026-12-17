//! Coordinates the ordered transition from one campaign turn to the next.
//!
//! `end_turn` is the phase orchestrator: it completes pending revolutions,
//! runs end-phase unit automation and city processing, applies world events,
//! advances diplomacy and the calendar, then progresses unit activities and
//! runs AI planning for the new phase. The order is gameplay behavior: later
//! phases observe earlier mutations, and movement/activity budgets cross the
//! turn boundary deliberately.
//!
//! Keep individual rule calculations in their owning modules and call them
//! here in the reference-compatible sequence. Save and unit tests behavior also
//! depends on this ordering.

use crate::sim::model::years_for_turn;

use super::agents::turn as ai_turn;
use super::{BARBARIANS, Simulation, trace};
use crate::rules::engine_rules::VictoryCondition;
use crate::sim::UnitId;

/// Scheduling at a completed interturn boundary. Network callers supply
/// already played human actions. This does not run a transport or timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterturnMode {
    Local,
    Hotseat,
    PlayByEmail,
    NetworkTurnBased,
    SimultaneousMoves,
    Turnless,
}

impl InterturnMode {
    fn offline_multiplayer(self) -> bool {
        matches!(self, Self::Hotseat | Self::PlayByEmail)
    }

    fn network_refill(self) -> bool {
        matches!(self, Self::NetworkTurnBased | Self::SimultaneousMoves)
    }
}

impl Simulation {
    pub fn victory_enabled(&self, condition: VictoryCondition) -> bool {
        let victories = self.game_rules.victories;
        match condition {
            VictoryCondition::Culture => victories.culture,
            VictoryCondition::SpaceRace => victories.space_race,
            VictoryCondition::Domination => victories.domination,
            VictoryCondition::Diplomatic => victories.diplomatic,
        }
    }

    fn advance_calendar(&mut self) {
        let (year, year_0_hack) = next_calendar_state(self.year, self.year_0_hack, self.turn);
        self.year = year;
        self.year_0_hack = year_0_hack;
    }

    /// The game years the current turn covers.
    pub(super) fn years_this_turn(&self) -> i32 {
        years_for_turn(self.turn)
    }

    fn advance_turn_clock(&mut self) {
        self.advance_diplomacy();
        self.advance_calendar();
        self.turn += 1;
        self.recon_revealed_tiles.clear();
    }

    pub(in crate::sim) fn end_turn(&mut self) {
        self.end_turn_in(InterturnMode::Local);
    }

    pub(super) fn end_turn_in(&mut self, mode: InterturnMode) {
        // Each call gives agent seats a fresh imagining budget (not saved).
        self.renew_imagining();
        if self.game_over.is_some() {
            return;
        }
        // Danger route maps depend only on the map, cities and diplomacy.
        // Share them across this turn's advisor passes and previews; each
        // pass drops them if that state has changed since they were built.
        // A game with no classic seat (an imagined game: barbarians are
        // classic in every real one) has no advisor to share them with.
        if (0..self.players.len()).any(|owner| self.is_classic(owner)) {
            ai_turn::share_threat_routes(self);
        }
        // srv_main:end_phase also enacts changes made during this phase.
        self.trace.phase(trace::Phase::EndActivities);
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("turn.revolutions_and_automation");
        self.finish_revolutions();
        if mode != InterturnMode::Turnless {
            self.finish_unit_orders();
        }
        drop(_profile);
        self.prepare_interturn_units(mode);
        if mode != InterturnMode::Local && mode != InterturnMode::Turnless {
            self.run_interturn_computers(mode);
        }
        self.trace.phase(trace::Phase::CityProcessing);
        for owner in std::iter::once(BARBARIANS).chain(self.campaign_civilizations()) {
            if !self.player_alive(owner)
                || (mode.offline_multiplayer() && self.is_human_controlled(owner))
                || (mode == InterturnMode::Turnless
                    && owner != BARBARIANS
                    && !self.is_human_controlled(owner))
            {
                continue;
            }
            let _profile = profiler.scope("turn.cities.player_processing");
            if mode != InterturnMode::Turnless || owner == BARBARIANS {
                self.restore_player_units(owner);
            }
            self.process_interturn_cities(owner, mode);
        }
        // Both completed interturns trade before updating power.
        self.run_interturn_trades();
        // Camps resolve after the shared city pass.
        self.trace.phase(trace::Phase::WorldEvents);
        let _profile = profiler.scope("turn.world.events_and_visibility");
        self.advance_wonder_gifts();
        self.summon_barbarians();
        self.resolve_colonies();
        self.resolve_structures();
        self.forget_settled_camps();
        self.deplete_resources();
        self.check_volcanoes();
        // srv_main.c::end_phase calls do_reveal_effects before end_turn.
        // Refresh here so effects such as Apollo's Reveal_Map are reflected
        // before the climate and diplomacy passes.
        self.refresh_visibility();
        self.update_climate();
        // srv_main.c::end_turn advances diplomacy and the calendar after
        // disasters, climate, and other world
        // changes. check_for_game_over() runs immediately after end_turn().
        // 0x4ff4fb snapshots trade and forces before the calendar advances.
        let powers = self.power_snapshot();
        self.advance_turn_clock();
        // srv_main.c::check_for_game_over runs after end_turn() but before the
        // next begin_turn() refreshes score. Preserve its precedence: game
        // state, domination, culture victory, turn limit, spaceship.
        self.check_game_over();
        if self.game_over.is_some() {
            return;
        }
        if self.check_domination_victory() {
            return;
        }
        self.check_cultural_victory();
        if self.game_over.is_some() {
            return;
        }
        self.advance_united_nations();
        if self.game_over.is_some() {
            return;
        }
        if self.check_turn_limit() {
            return;
        }
        if self.game_over.is_some() {
            return;
        }
        drop(_profile);
        // begin_turn() calculates score before begin-phase activities and AI.
        self.refresh_score_snapshot();
        self.record_score_with_power(&powers);
        self.trace.phase(trace::Phase::UnitActivities);
        for owner in 0..self.players.len() {
            if self.brain(owner).is_none()
                && mode != InterturnMode::Turnless
                && !mode.network_refill()
            {
                self.progress_unit_activities(owner, false);
            }
        }
        self.finish_revolutions();
        for city in &mut self.cities {
            city.airlift_used = false;
        }
        self.airfields_used.clear();
        self.refresh_visibility();
        if mode == InterturnMode::Local {
            // CivCraft opens the next local planning phase after the clock.
            self.run_interturn_computers(mode);
        }
        let _profile = profiler.scope("turn.ai.gotos_and_indexes");
        if mode.offline_multiplayer() {
            // 0x4ff074, then 0x4ff135 before control passes to each person.
            for owner in self.campaign_civilizations() {
                if self.is_human_controlled(owner) && self.player_alive(owner) {
                    self.restore_player_units(owner);
                    self.process_interturn_cities(owner, mode);
                    self.refill_seat_moves(owner);
                }
            }
        } else if mode == InterturnMode::Local {
            self.refill_moves_of_people();
        }
        for owner in self.standing_order_seats(true) {
            self.count_trespassers(owner);
            self.call_for_protection(owner);
        }
        // This also stops a person's units that the others' moves threaten, so
        // they are offered for orders as the turn opens.
        if mode != InterturnMode::Turnless {
            let computers = self.standing_order_seats(false);
            self.continue_orders_of(&computers);
        }
        self.advance_war_weariness();
        for owner in self.campaign_civilizations() {
            if self.brain(owner).is_none() {
                self.fade_records(owner);
            }
        }
        self.rebuild_city_ownership();
        self.refresh_city_governors();
        ai_turn::record_unit_positions(self);
        drop(_profile);
        self.trace.phase(trace::Phase::TurnEnd);
    }

    fn prepare_interturn_units(&mut self, mode: InterturnMode) {
        // Network human movement is restored before computer actions
        // (0x4793b2). Turnless has no mass human or AI unit refresh.
        if mode.network_refill() {
            for owner in self.campaign_civilizations() {
                if self.is_human_controlled(owner) {
                    self.progress_unit_activities(owner, true);
                }
            }
        } else if mode == InterturnMode::Turnless {
            // 0x4794a0 updates only the barbarian slots on the world tick.
            self.progress_unit_activities(BARBARIANS, true);
        }
    }

    fn finish_unit_orders(&mut self) {
        let profiler = self.trace.profiler();
        // Owner, 2026-12-15: a person orders their active units first, and
        // their go-to and other standing orders carry on as the turn ends.
        let people = self.standing_order_seats(true);
        self.continue_orders_of(&people);
        let automated: Vec<UnitId> = self
            .player_units_ordered(self.viewer())
            .filter(|u| u.automated && !u.kind.is_worker())
            .map(|u| u.id)
            .collect();
        for id in automated {
            ai_turn::run_automated_unit(self, id);
        }
        // srv_main::end_phase runs auto_workers_player before AI
        // last_activities, immediately before city activities.
        for owner in self.campaign_civilizations() {
            if !self.player_alive(owner) {
                continue;
            }
            let _profile = profiler.scope("turn.ai_worker_phase");
            ai_turn::run_worker_phase(self, owner);
            drop(_profile);
            if self.is_viewer(owner) {
                self.close_own_phase_events();
            }
            if let Some(brain) = self.brain(owner) {
                let _profile = profiler.scope("turn.ai_last_activities");
                brain.last_activities(self, owner);
                drop(_profile);
            }
        }
        let _profile = profiler.scope("turn.barbarian_worker_phase");
        ai_turn::run_worker_phase(self, BARBARIANS);
        drop(_profile);
        let _profile = profiler.scope("turn.prune_and_trade_routes");
        ai_turn::prune_player_units(self);
        drop(_profile);
    }

    fn process_interturn_cities(&mut self, owner: usize, mode: InterturnMode) {
        // 0x56ca88: on the opening treasury, without recounting the exchanges.
        let interest = self.treasury_interest(owner);
        self.advance_deals_for(owner);
        let treasury = self.players[owner].gold;
        self.players[owner].gold += interest;
        let science = if mode == InterturnMode::Turnless {
            self.turnless_income(owner)
        } else {
            self.process_player_cities(owner)
        };
        self.refresh_power_income(owner);
        self.finish_player_national_activities(owner, science);
        self.check_war_weariness_revolution(owner);
        self.check_unit_disease(owner);
        self.diplomacy
            .record_turn_income(owner, self.players[owner].gold - treasury);
    }

    // 0x4ff2c1–0x4ff3cf. Seat zero in Conquests is the barbarians.
    // Refresh each computer immediately before its own actions. In
    // particular, a later fighter cannot use next turn's movement yet.
    fn run_interturn_computers(&mut self, mode: InterturnMode) {
        self.trace.phase(trace::Phase::AiPlanning);
        self.run_begin_phase_diplomacy();
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("turn.ai.civilizations");
        for owner in self.campaign_civilizations().rev() {
            if let Some(brain) = self.brain(owner) {
                brain.open_turn(self, owner);
                self.progress_unit_activities(owner, true);
                self.fade_records(owner);
                self.count_trespassers(owner);
                self.call_for_protection(owner);
                if brain.plan_turn(self, owner) {
                    ai_turn::prune_player_units(self);
                }
            } else if mode == InterturnMode::PlayByEmail && self.is_human_controlled(owner) {
                self.refill_seat_moves(owner);
            }
        }
        drop(_profile);
        let _profile = profiler.scope("turn.ai.barbarians");
        self.progress_unit_activities(BARBARIANS, true);
        self.run_barbarian_begin_phase();
    }

    /// Freeciv's `ai_start_phase()` runs barbarian unit planning after the
    /// end-turn uprising and after begin-phase activities and visibility.
    /// Barbarians that are not classic (inert test fixtures, an imagined
    /// game) do not plan.
    fn run_barbarian_begin_phase(&mut self) {
        if !self.is_classic(BARBARIANS) {
            return;
        }
        ai_turn::plan_player(self, BARBARIANS);
        ai_turn::prune_player_units(self);
    }
}

#[cfg(test)]
mod wall_street_tests {
    use crate::sim::finance::treasury_news::wall_street_interest;
    use crate::sim::{Building, HUMAN, Simulation, Terrain};

    #[test]
    fn interest_is_five_percent_capped_at_fifty() {
        assert_eq!(wall_street_interest(400), 20);
        assert_eq!(wall_street_interest(1_000), 50);
        assert_eq!(wall_street_interest(1_020), 50);
        assert_eq!(wall_street_interest(50_000), 50);
        assert_eq!(wall_street_interest(-100), 0);
    }

    #[test]
    fn opening_gold_earns_interest_even_after_losing_the_exchanges() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.players[HUMAN].gold = 400;
        assert_eq!(game.treasury_interest(HUMAN), 0);
        city_with(&mut game, 4, 10, Building::WALL_STREET);
        assert_eq!(game.treasury_interest(HUMAN), 20);
        assert_eq!(game.domestic_view(HUMAN).interest, 20);
    }

    fn city_with(game: &mut Simulation, x: i32, y: i32, building: Building) {
        game.create_city(HUMAN, x, y);
        game.cities.last_mut().unwrap().buildings.push(building);
    }

    #[test]
    fn the_wonder_needs_five_stock_exchanges_not_banks() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        for i in 0..5 {
            city_with(&mut game, 4 + i * 3, 10, Building::BANK);
        }
        game.cities[0].buildings.push(Building::STOCK_EXCHANGE);
        assert!(
            game.building_blocker(&game.cities[0], Building::WALL_STREET)
                .is_some(),
            "five Banks are not enough"
        );
        for city in &mut game.cities[1..5] {
            city.buildings.push(Building::STOCK_EXCHANGE);
        }
        assert_eq!(
            game.building_blocker(&game.cities[0], Building::WALL_STREET),
            None
        );
    }
}

/// Civ III: Conquests fixed 540-turn year schedule:
/// 50 yrs/turn (25 turns), 40 (25), 25 (40), 20 (50), 10 (100), 5 (100), 2 (100), 1 (100).
fn next_calendar_state(current_year: i32, mut year_0_hack: bool, turn: i32) -> (i32, bool) {
    let settings = crate::rules::engine_rules::CalendarSettings::campaign();
    assert_eq!(
        settings.fragments_per_year, 0,
        "calendar fragments need persistent fragment-count state"
    );
    let increase = years_for_turn(turn);
    let mut next_year = current_year;
    if year_0_hack {
        next_year = 0;
        year_0_hack = false;
    }
    next_year += increase;
    if next_year == 0 && settings.skip_year_0 {
        next_year = 1;
        year_0_hack = true;
    }
    (next_year, year_0_hack)
}

impl Simulation {
    pub(in crate::sim) fn check_game_over(&mut self) {
        self.check_game_over_by(&[]);
    }

    /// `check_game_over` after a blow between `combatants`, who are named as
    /// the destroyers of whichever of them it finished off.
    pub(in crate::sim) fn check_game_over_by(&mut self, combatants: &[usize]) {
        if self.game_over.is_some() {
            return;
        }
        self.announce_destroyed_civs(combatants);
        let viewer = self.viewer();
        let ai_only = !self.is_human_controlled(viewer);
        if !self.player_alive(viewer) && !ai_only {
            self.finish_game(
                super::VictoryKind::Elimination,
                None,
                "Your civilization has passed into history.".to_owned(),
            );
            return;
        }
        self.advance_vassalage();
        let living = self
            .campaign_civilizations()
            .filter(|&owner| self.player_alive(owner) && self.vassal_master(owner).is_none())
            .count();
        if !self.game_rules.victories.conquest {
            return;
        }
        if (ai_only && living <= 1)
            || (!ai_only
                && !self.campaign_civilizations().any(|owner| {
                    !self.is_viewer(owner)
                        && self.player_alive(owner)
                        && self.vassal_master(owner).is_none()
                }))
        {
            let victor = if ai_only {
                self.campaign_civilizations()
                    .find(|&owner| self.player_alive(owner) && self.vassal_master(owner).is_none())
            } else {
                Some(viewer)
            };
            self.finish_game(
                super::VictoryKind::Conquest,
                victor,
                if ai_only {
                    if self.diplomacy.vassalage.agreements.is_empty() {
                        "One civilization remains.".to_owned()
                    } else {
                        "One independent civilization remains.".to_owned()
                    }
                } else {
                    "The world is united beneath your banner.".to_owned()
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{PLAYER_SLOTS, Terrain, UnitKind, year_label};
    use super::*;
    use crate::sim::HUMAN;

    #[test]
    fn only_the_network_round_readies_a_new_human_patrol_before_the_computers_move() {
        use InterturnMode::*;
        let mut base = Simulation::new(crate::test_support::seeded_map());
        base.create_city(HUMAN, 10, 20);
        let fighter = base.spawn_unit(HUMAN, UnitKind::Fighter, 10, 20);
        assert!(base.start_air_superiority(fighter));
        for mode in [
            Local,
            Hotseat,
            PlayByEmail,
            NetworkTurnBased,
            SimultaneousMoves,
            Turnless,
        ] {
            let mut game = base.clone();
            game.prepare_interturn_units(mode);
            let patrol = game.unit_by_id(fighter).unwrap();
            assert!(patrol.order.is_some());
            assert_eq!(
                game.can_set_air_superiority(patrol),
                matches!(mode, NetworkTurnBased | SimultaneousMoves),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn completed_world_ticks_sample_power_once_but_turnless_keeps_spent_human_moves() {
        use InterturnMode::*;
        for mode in [
            Local,
            Hotseat,
            PlayByEmail,
            NetworkTurnBased,
            SimultaneousMoves,
            Turnless,
        ] {
            let mut game = Simulation::new(crate::test_support::seeded_map());
            let unit = game.units.iter_mut().find(|u| u.owner == HUMAN).unwrap();
            let id = unit.id;
            unit.moves_left = 0;
            let turn = game.turn;
            let records = game.nation_scores[HUMAN].history.len();
            game.simulate_turn_with_mode(mode);
            assert_eq!(game.turn, turn + 1, "{mode:?}");
            assert_eq!(
                game.nation_scores[HUMAN].history.len(),
                records + 1,
                "{mode:?}"
            );
            let remaining = game.unit_by_id(id).unwrap().moves_left;
            assert_eq!(remaining == 0, mode == Turnless, "{mode:?}");
        }
    }

    #[test]
    fn offline_human_production_follows_the_power_snapshot() {
        use InterturnMode::*;
        for mode in [
            Hotseat,
            PlayByEmail,
            NetworkTurnBased,
            SimultaneousMoves,
            Turnless,
        ] {
            let mut game = Simulation::new(crate::test_support::seeded_map());
            game.create_city(HUMAN, 10, 20);
            game.nation_scores[HUMAN].culture_income = 12000;
            game.simulate_turn_with_mode(mode);
            assert_eq!(
                game.nation_power(HUMAN) >= 12000,
                matches!(mode, Hotseat | PlayByEmail),
                "{mode:?}"
            );
            assert!(game.nation_scores[HUMAN].culture_income < 12000);
        }
    }

    /// Verifies Conquests' fixed 540-turn year schedule from 4000 BCE to 2050 CE.
    #[test]
    fn calendar_follows_conquests_540_turn_schedule() {
        let mut year = -4000;
        let mut year_0_hack = false;
        for turn in 1..=540 {
            let (next_year, next_hack) = next_calendar_state(year, year_0_hack, turn);
            year = next_year;
            year_0_hack = next_hack;
            match turn {
                25 => assert_eq!(year, -2750),
                50 => assert_eq!(year, -1750),
                90 => assert_eq!(year, -750),
                140 => assert_eq!(year, 250),
                240 => assert_eq!(year, 1250),
                340 => assert_eq!(year, 1750),
                440 => assert_eq!(year, 1950),
                540 => assert_eq!(year, 2050),
                _ => {}
            }
        }
        assert_eq!(years_for_turn(1), 50);
        assert_eq!(years_for_turn(25), 50);
        assert_eq!(years_for_turn(26), 40);
        assert_eq!(years_for_turn(51), 25);
        assert_eq!(years_for_turn(91), 20);
        assert_eq!(years_for_turn(141), 10);
        assert_eq!(years_for_turn(241), 5);
        assert_eq!(years_for_turn(341), 2);
        assert_eq!(years_for_turn(441), 1);
        assert_eq!(years_for_turn(540), 1);
        assert_eq!(year_label(-4000), "4000 BCE");
        assert_eq!(year_label(2050), "2050 CE");
    }

    /// Mirrors skip-year-zero behavior if a transition lands exactly on 0.
    #[test]
    fn calendar_skip_year_zero_carries_reference_hack_state() {
        let (year, year_0_hack) = next_calendar_state(-50, false, 1);
        assert_eq!((year, year_0_hack), (1, true));
        assert_eq!(next_calendar_state(year, year_0_hack, 1), (50, false));
    }

    #[test]
    fn campaign_victory_flags_match_the_selected_ruleset() {
        let game = Simulation::new(crate::test_support::seeded_map());
        assert!(game.victory_enabled(VictoryCondition::SpaceRace));
        assert!(game.victory_enabled(VictoryCondition::Domination));
        assert!(game.victory_enabled(VictoryCondition::Culture));
    }

    /// A flat world with one of our warriors on a go-to it has not begun, and
    /// a far rival so that the game goes on.
    fn a_go_to_under_way() -> (Simulation, UnitId, (i32, i32)) {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let start = (20, 20);
        let id = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
        game.create_city(1, 50, 40);
        game.refresh_visibility();
        let goal = game.east_by(start, 6);
        game.goto_orders.set(id, goal);
        (game, id, start)
    }

    /// Owner, 2026-12-15: a go-to takes its step as our turn ends, so the next
    /// turn opens with the unit's whole movement still to spend.
    #[test]
    fn our_go_to_moves_as_the_turn_ends_and_keeps_the_next_turns_movement() {
        let (mut game, id, start) = a_go_to_under_way();
        let full = game.unit_by_id(id).unwrap().moves_left;
        game.end_turn();
        assert!(game.game_over.is_none());
        let unit = game.unit_by_id(id).unwrap();
        assert_ne!((unit.x, unit.y), start, "it took its step");
        assert_eq!(unit.moves_left, full, "the new turn's movement is unspent");
        assert!(game.goto_orders.has(id));
    }

    /// A go-to that has already used this turn's movement waits for the next
    /// end of turn.
    #[test]
    fn a_spent_go_to_does_not_move_again_when_the_turn_ends() {
        let (mut game, id, start) = a_go_to_under_way();
        game.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .unwrap()
            .moves_left = 0;
        game.end_turn();
        assert!(game.game_over.is_none());
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!((unit.x, unit.y), start);
    }

    /// What came near while the others moved is checked before our turn opens,
    /// so a threatened unit is offered for orders with its movement unspent.
    #[test]
    fn a_go_to_that_meets_an_enemy_waits_for_orders_when_the_turn_opens() {
        let (mut game, id, start) = a_go_to_under_way();
        game.human_build_preferences = crate::sim::HumanBuildPreferences {
            cancel_for_enemy: true,
            ..Default::default()
        };
        // It stands still: only our own step brings the two together.
        game.players[BARBARIANS].control = crate::sim::ControlMode::Inert;
        let enemy = game.east_by(start, 2);
        game.spawn_unit(BARBARIANS, UnitKind::Warrior, enemy.0, enemy.1);
        game.refresh_visibility();
        assert!(!game.viewer_sees_at(enemy.0, enemy.1));
        game.end_turn();
        assert!(game.game_over.is_none());
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!((unit.x, unit.y), game.east_by(start, 1));
        assert!(unit.moves_left > 0);
        assert!(!game.goto_orders.has(id));
        assert!(game.selectable_unit_ids_view().any(|unit| unit == id));
    }

    #[test]
    fn barbarians_move_in_the_begin_phase_after_the_turn_clock_advances() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.turn = 1;
        for tile in &mut game.tiles {
            tile.terrain = Terrain::Grassland;
            tile.known_by = [true; PLAYER_SLOTS].into();
        }
        for index in 0..game.tiles.len() {
            game.set_viewer_visible(index, true);
        }
        let city_position = (10, 20);
        game.create_city(HUMAN, city_position.0, city_position.1);
        game.cities[0].size = 2;
        let approach = game
            .map_wrap
            .eight_way_neighbor(city_position.0, city_position.1, 1)
            .expect("the test city has a northeast neighbor");
        game.spawn_unit(BARBARIANS, UnitKind::ModernArmor, approach.0, approach.1);

        game.advance_turn_clock();
        game.refresh_visibility();
        game.run_barbarian_begin_phase();

        assert_eq!(game.turn, 2);
        // They walked in, sacked the city and left; it is still ours.
        assert_eq!(game.cities[0].owner, HUMAN);
        assert!(game.units.iter().all(|unit| unit.owner != BARBARIANS));
        let tags: Vec<_> = game
            .notifications
            .iter()
            .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.as_str()))
            .collect();
        assert!(
            tags.iter()
                .any(|tag| tag.starts_with("BARBARIAN_CAPTURE_CITY_")),
            "{tags:?}"
        );
    }

    #[test]
    fn elimination_waits_until_a_civilization_has_no_units_or_cities() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.units.clear();
        game.spawn_unit(HUMAN, UnitKind::Warrior, 4, 10);
        game.spawn_unit(1, UnitKind::Warrior, 20, 30);

        game.check_game_over();
        assert!(game.game_over().is_none());

        game.units.retain(|unit| unit.owner != 1);
        game.check_game_over();
        assert!(game.game_over().unwrap().contains("world is united"));

        let mut defeated_human = Simulation::new(crate::mapgen::generate(43));
        defeated_human.cities.clear();
        defeated_human.units.clear();
        defeated_human.spawn_unit(1, UnitKind::Warrior, 20, 30);
        defeated_human.check_game_over();
        assert!(
            defeated_human
                .game_over()
                .unwrap()
                .contains("passed into history")
        );
    }
}
