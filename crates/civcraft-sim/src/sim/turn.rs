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

use super::{BARBARIANS, Building, EffectKind, HUMAN, Simulation, Tech, trace};
use crate::rules::engine_rules::RequirementKind;
use crate::rules::engine_rules::{
    EffectContext, EffectEvaluationError, Requirement, RequirementContext,
    RequirementEvaluationError, RequirementRange, RequirementValue, ResolvedRequirementValue,
    RulesetData, VictoryCondition, effect_value,
};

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
        let ruleset = RulesetData::campaign_default();
        let (year, year_0_hack) = next_calendar_state(
            self.year,
            self.year_0_hack,
            &self.global_advances,
            self.victory_enabled(VictoryCondition::SpaceRace),
            ruleset,
        )
        .unwrap_or_else(|error| panic!("campaign calendar evaluation failed: {error:?}"));
        self.year = year;
        self.year_0_hack = year_0_hack;
    }

    /// The game years the current turn covers.
    pub(super) fn years_this_turn(&self) -> i32 {
        let (year, _) = next_calendar_state(
            self.year,
            self.year_0_hack,
            &self.global_advances,
            self.victory_enabled(VictoryCondition::SpaceRace),
            RulesetData::campaign_default(),
        )
        .unwrap_or_else(|error| panic!("campaign calendar evaluation failed: {error:?}"));
        (year - self.year).max(1)
    }

    fn advance_turn_clock(&mut self) {
        self.advance_diplomacy();
        self.advance_calendar();
        self.turn += 1;
        self.recon_revealed_tiles.clear();
    }

    pub(in crate::sim) fn end_turn(&mut self) {
        if self.game_over.is_some() {
            return;
        }
        // Danger route maps depend only on the map, cities and diplomacy.
        // Share them across this turn's advisor passes and previews; each
        // pass drops them if that state has changed since they were built.
        self.share_ai_threat_routes();
        // srv_main:end_phase also enacts changes made during this phase.
        self.trace.phase(trace::Phase::EndActivities);
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("turn.revolutions_and_automation");
        self.finish_revolutions();
        let automated: Vec<u32> = self
            .player_units_ordered(HUMAN)
            .filter(|u| u.automated && !u.kind.is_worker())
            .map(|u| u.id)
            .collect();
        for id in automated {
            self.run_automated_unit(id);
        }
        drop(_profile);
        // srv_main::end_phase runs auto_workers_player before AI
        // last_activities, immediately before city activities.
        for owner in self.campaign_civilizations() {
            if !self.player_alive(owner) {
                continue;
            }
            let _profile = profiler.scope("turn.ai_worker_phase");
            self.run_ai_worker_phase(owner);
            drop(_profile);
            if self.players[owner].ai {
                let _profile = profiler.scope("turn.ai_last_activities");
                self.run_ai_last_activities(owner);
                drop(_profile);
            }
        }
        let _profile = profiler.scope("turn.barbarian_worker_phase");
        self.run_ai_worker_phase(BARBARIANS);
        drop(_profile);
        let _profile = profiler.scope("turn.prune_and_trade_routes");
        self.ai.memory.free_bulbs.clear();
        self.prune_ai_player_units();
        // Route connectivity is an actor-free CivCraft adapter for C2C3's
        // Caravan/Freight delivery step. Resolve it globally after all worker
        // and last-activity changes, before any city calculates output.
        self.reconcile_trade_routes();
        self.establish_connected_trade_routes();
        drop(_profile);
        self.trace.phase(trace::Phase::CityProcessing);
        for owner in 0..self.players.len() {
            if !self.player_alive(owner) || (owner < BARBARIANS && owner >= self.civilization_count)
            {
                continue;
            }
            let _profile = profiler.scope("turn.cities.player_processing");
            self.restore_player_units(owner);
            self.advance_deals_for(owner);
            let treasury = self.players[owner].gold;
            let income = self.process_player_cities(owner);
            self.finish_player_national_activities(owner, income);
            self.check_unit_disease(owner);
            let banks = self
                .cities
                .iter()
                .filter(|city| city.owner == owner && city.has_building(Building::BANK))
                .count();
            if banks >= 5
                && self
                    .cities
                    .iter()
                    .any(|city| city.owner == owner && city.has_building(Building::WALL_STREET))
            {
                self.players[owner].gold += self.players[owner].gold.max(0) / 20;
            }
            self.diplomacy
                .record_turn_income(owner, self.players[owner].gold - treasury);
            drop(_profile);
        }
        // Freeciv summons barbarians at end_turn(), after city activity. They
        // first move in ai_start_phase() at the following begin_phase().
        self.trace.phase(trace::Phase::WorldEvents);
        let _profile = profiler.scope("turn.world.events_and_visibility");
        self.summon_barbarians();
        self.check_city_migrations(crate::sim::migration::MigrationSettings::ruleset_default());
        self.check_disasters();
        self.check_volcanoes();
        // srv_main.c::end_phase calls do_reveal_effects before end_turn.
        // Refresh here so effects such as Apollo's Reveal_Map are reflected
        // before Freeciv's post-disaster achievement check.
        self.refresh_visibility();
        // srv_main.c::end_turn evaluates achievement cohorts after disasters
        // and before the global-warming/nuclear-winter phase.
        self.check_achievements();
        self.update_climate();
        // srv_main.c::end_turn advances diplomacy and the calendar after
        // migrations, disasters, achievements, climate, and other world
        // changes. check_for_game_over() runs immediately after end_turn().
        self.advance_religion();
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
        self.record_turn_score();
        self.trace.phase(trace::Phase::AiPlanning);
        self.begin_diplomatic_phase();
        // srv_main:begin_phase progresses activities with the previous
        // movement budget, then refills MP. Revolution completion is also
        // checked here, after activities (update_revolution at line 1381).
        self.trace.phase(trace::Phase::UnitActivities);
        let _profile = profiler.scope("turn.units.activities_and_visibility");
        for owner in 0..self.players.len() {
            self.progress_player_unit_activities(owner);
        }
        self.finish_revolutions();
        for city in &mut self.cities {
            city.airlift_used = false;
        }
        self.refresh_visibility();
        drop(_profile);
        self.trace.phase(trace::Phase::AiPlanning);
        self.run_begin_phase_diplomacy();
        let _profile = profiler.scope("turn.ai.civilizations");
        self.run_civilization_begin_phase_ai();
        drop(_profile);
        let _profile = profiler.scope("turn.ai.barbarians");
        self.run_barbarian_begin_phase();
        drop(_profile);
        let _profile = profiler.scope("turn.ai.gotos_and_indexes");
        self.continue_player_gotos();
        self.rebuild_city_ownership();
        self.refresh_city_governors();
        // Historical field name is retained for save compatibility; hunter
        // interception needs previous positions of land and sea units alike.
        self.ai.previous_naval_positions = self
            .units
            .iter()
            .map(|unit| (unit.id, (unit.x, unit.y)))
            .collect();
        self.ai.hunter_targets.retain(|hunter, target| {
            self.ai.previous_naval_positions.contains_key(hunter)
                && self.ai.previous_naval_positions.contains_key(target)
        });
        drop(_profile);
        self.trace.phase(trace::Phase::TurnEnd);
    }

    /// Runs Freeciv's `ai_start_phase()` for the campaign civilizations after
    /// unit activities, movement-point refresh, and visibility have updated.
    fn run_civilization_begin_phase_ai(&mut self) {
        for owner in self.campaign_civilizations() {
            if self.players[owner].ai && self.run_ai_player_planning(owner) {
                self.prune_ai_player_units();
            }
        }
    }

    /// Freeciv's `ai_start_phase()` runs barbarian unit planning after the
    /// end-turn uprising and after begin-phase activities and visibility.
    fn run_barbarian_begin_phase(&mut self) {
        self.run_ai_player_planning(BARBARIANS);
        self.prune_ai_player_units();
    }
}

struct CalendarContext<'a> {
    year: i32,
    global_advances: &'a [Tech],
}

impl RequirementContext for CalendarContext<'_> {
    fn is_present(&self, requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        let unsupported = || RequirementEvaluationError::Unsupported {
            kind: requirement.kind.name().to_owned(),
            name: requirement.name.clone(),
        };
        if requirement.range != RequirementRange::World {
            return Err(unsupported());
        }
        if requirement.kind == RequirementKind::MinYear {
            let threshold = match &requirement.name {
                RequirementValue::String(value) => value.parse::<i32>().ok(),
                RequirementValue::Integer(value) => i32::try_from(*value).ok(),
                RequirementValue::Bool(_) => None,
            }
            .ok_or_else(unsupported)?;
            return Ok(self.year >= threshold);
        }
        if requirement.kind == RequirementKind::Tech && requirement.survives {
            let tech = match requirement.resolved {
                Some(ResolvedRequirementValue::Tech(tech)) => tech,
                _ => match &requirement.name {
                    RequirementValue::String(name) => {
                        Tech::from_name(name).ok_or_else(unsupported)?
                    }
                    _ => return Err(unsupported()),
                },
            };
            return Ok(self.global_advances.contains(&tech));
        }
        Err(unsupported())
    }
}

impl EffectContext for CalendarContext<'_> {
    fn multiplier_percent(&self, _multiplier: &str) -> Option<i64> {
        None
    }
}

/// Apply the selected ruleset's calendar effects to one transition. The
/// current C2C3 campaign sets `fragments=0`; nonzero fragments require their
/// own persistent counter before they can be enabled safely.
fn next_calendar_state(
    current_year: i32,
    mut year_0_hack: bool,
    global_advances: &[Tech],
    space_race: bool,
    ruleset: &RulesetData,
) -> Result<(i32, bool), EffectEvaluationError> {
    let settings = crate::rules::engine_rules::CalendarSettings::campaign();
    assert_eq!(
        settings.fragments_per_year, 0,
        "calendar fragments need persistent fragment-count state"
    );
    let context = CalendarContext {
        year: current_year,
        global_advances,
    };
    let mut increase = i32::try_from(effect_value(
        &ruleset.effects,
        EffectKind::TurnYears,
        &context,
    )?)
    .map_err(|_| EffectEvaluationError::Overflow)?;

    if space_race {
        let slowdown = effect_value(&ruleset.effects, EffectKind::SlowDownTimeline, &context)?;
        if slowdown >= 3 {
            increase = increase.min(1);
        } else if slowdown >= 2 {
            increase = increase.min(2);
        } else if slowdown >= 1 {
            increase = increase.min(5);
        }
    }

    // Freeciv evaluates calendar effects from the displayed year first, then
    // resets a skipped year zero before adding that already-computed step.
    let mut next_year = current_year;
    if year_0_hack {
        next_year = 0;
        year_0_hack = false;
    }
    next_year = next_year
        .checked_add(increase)
        .ok_or(EffectEvaluationError::Overflow)?;
    if next_year == 0 && settings.skip_year_0 {
        next_year = 1;
        year_0_hack = true;
    }
    Ok((next_year, year_0_hack))
}

impl Simulation {
    pub(in crate::sim) fn check_game_over(&mut self) {
        if self.game_over.is_some() {
            return;
        }
        let ai_only = self.players[HUMAN].ai;
        if !self.player_alive(HUMAN) && !ai_only {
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
                    owner != HUMAN
                        && self.player_alive(owner)
                        && self.vassal_master(owner).is_none()
                }))
        {
            let victor = if ai_only {
                self.campaign_civilizations()
                    .find(|&owner| self.player_alive(owner) && self.vassal_master(owner).is_none())
            } else {
                Some(HUMAN)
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
    use super::super::{PLAYER_SLOTS, Pact, Terrain, UnitKind, year_label};
    use super::*;

    #[test]
    fn breakaway_civilizations_get_unit_and_production_ai_turns() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for &(x, y) in &[(8, 20), (14, 20), (20, 20)] {
            game.tile_mut(x, y).terrain = Terrain::Grassland;
            game.create_city(1, x, y);
        }
        let rebel = game.players.len();
        game.split_civil_war(1);
        assert!(game.player_alive(rebel));
        assert!(game.players[rebel].ai);
        game.enable_all_civilizations_as_ai();
        game.trace = trace::Collector::enabled(["military.*".to_owned()].into(), 1_000);

        game.simulate_turn();
        let events = game.trace.drain();
        for kind in ["military.turn_summary", "military.production_decision"] {
            assert!(
                events.iter().any(|event| {
                    event.kind == kind
                        && event.entities.contains(&trace::Entity::Civilization(rebel))
                }),
                "missing breakaway {kind}"
            );
        }
    }

    fn ruleset() -> &'static RulesetData {
        RulesetData::campaign_default()
    }

    fn transition(year: i32, global_advances: &[Tech]) -> (i32, bool) {
        next_calendar_state(year, false, global_advances, true, ruleset()).unwrap()
    }

    /// Mirrors the civ2civ3 ruleset and Civ III behavior.
    #[test]
    fn calendar_uses_ruleset_year_threshold_effects() {
        for (year, expected) in [
            (-1001, -951),
            (-1000, -975),
            (-1, 24),
            (0, 20),
            (999, 1019),
            (1000, 1010),
            (1499, 1509),
            (1500, 1505),
            (1749, 1754),
            (1750, 1752),
            (1899, 1901),
            (1900, 1901),
        ] {
            assert_eq!(transition(year, &[]), (expected, false), "year {year}");
        }
        assert_eq!(year_label(-4000), "4000 BCE");
        assert_eq!(year_label(4000), "4000 CE");
    }

    #[test]
    fn timeline_technology_effects_cap_year_increase() {
        assert_eq!(transition(1450, &[]), (1460, false));
        assert_eq!(transition(1450, &[Tech::SPACE_FLIGHT]), (1455, false));
        assert_eq!(
            transition(1450, &[Tech::SPACE_FLIGHT, Tech::SUPERCONDUCTOR]),
            (1452, false)
        );
    }

    /// Mirrors Freeciv behavior.
    #[test]
    fn calendar_skip_year_zero_carries_reference_hack_state() {
        let (year, year_0_hack) = next_calendar_state(-25, false, &[], true, ruleset()).unwrap();
        assert_eq!((year, year_0_hack), (1, true));
        assert_eq!(
            next_calendar_state(year, year_0_hack, &[], true, ruleset()).unwrap(),
            (20, false)
        );
    }

    #[test]
    fn campaign_victory_flags_match_the_selected_ruleset() {
        let game = Simulation::new(crate::test_support::seeded_map());
        assert!(game.victory_enabled(VictoryCondition::SpaceRace));
        assert!(game.victory_enabled(VictoryCondition::Domination));
        assert!(game.victory_enabled(VictoryCondition::Culture));
    }

    #[test]
    fn diplomacy_phase_checks_expiry_before_the_turn_clock_advances() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let starting_turn = game.turn;
        let starting_year = game.year;
        let mut relation = crate::sim::diplomacy::Relation::default();
        relation.pact = Pact::Ceasefire;
        relation.until = starting_turn + 1;
        game.diplomacy.relations.insert((HUMAN, 1), relation);

        game.advance_turn_clock();

        assert_eq!(game.turn, starting_turn + 1);
        assert_eq!(game.year, starting_year + 50);
        assert_eq!(game.diplomacy.relations[&(HUMAN, 1)].pact, Pact::Ceasefire);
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
            tile.visible = true;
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
        assert_eq!(game.cities[0].owner, BARBARIANS);
        assert!(
            game.units
                .iter()
                .any(|unit| { unit.owner == BARBARIANS && (unit.x, unit.y) == city_position })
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
