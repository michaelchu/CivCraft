//! Implements advisor behavior within the government subsystem.

use super::super::{Pact, trace};
#[cfg(test)]
use super::super::{Resource, Terrain};
use super::{
    BARBARIANS, Building, City, EffectKind, Government, GovernmentAdvisorCache, Simulation,
    SimulationRequirementContext, Tech, observation, rates_after_government_change,
};

struct GovernmentEvaluationFacts {
    supported_by_city: std::collections::HashMap<u32, i32>,
    land_units: i32,
    total_units: i32,
    womens_suffrage: bool,
    theology: bool,
    mysticism: bool,
}

impl GovernmentEvaluationFacts {
    fn collect(simulation: &Simulation, owner: usize) -> Self {
        let mut supported_by_city = std::collections::HashMap::new();
        let mut land_units = 0;
        let mut total_units = 0;
        for unit in &simulation.units {
            if unit.owner != owner {
                continue;
            }
            total_units += 1;
            land_units += i32::from(!unit.kind.is_aircraft() && !unit.kind.is_naval());
            if let Some(city) = unit.home_city {
                *supported_by_city.entry(city).or_default() += 1;
            }
        }
        Self {
            supported_by_city,
            land_units,
            total_units,
            womens_suffrage: simulation.has_active_wonder(owner, Building::UNIVERSAL_SUFFRAGE),
            theology: simulation.has_tech(owner, Tech::THEOLOGY),
            mysticism: simulation.has_tech(owner, Tech::MYSTICISM),
        }
    }
}

impl super::Simulation {
    pub(in crate::sim) fn government_available(
        &self,
        owner: usize,
        government: Government,
    ) -> bool {
        self.government_requirements_met(owner, government)
    }

    pub(super) fn government_player_bonus(&self, owner: usize, government: Government) -> i32 {
        // advdata.c:adv_gov_player_bonus_want values the selected ruleset's
        // player-wide Fanatics and Inspire_Partisans effects. Resolve them
        // through the shared evaluator so their technology and government
        // requirements remain editable in the campaign ruleset.
        let context = SimulationRequirementContext::for_player_at(self, owner, None)
            .with_government(government);
        [EffectKind::Fanatics, EffectKind::InspirePartisans]
            .into_iter()
            .map(|kind| context.effect(kind))
            .filter(|&value| value > 0)
            .count() as i32
            * 3
    }

    pub(super) fn government_revolution_unhappiness(
        &self,
        owner: usize,
        government: Government,
    ) -> i32 {
        // advdata.c:get_government_wants queries EFT_REVOLUTION_UNHAPPINESS
        // for the hypothetical government. Keep this value ruleset-driven:
        // C2C3's Republic, Democracy, and United Nations requirements are
        // data, not government-specific AI branches.
        let context = SimulationRequirementContext::for_player_at(self, owner, None)
            .with_government(government);
        context.effect_i32(EffectKind::RevolutionUnhappiness)
    }

    #[cfg(test)]
    pub(super) fn government_advisor_add_city_value(&self, city: &City, total: &mut f32) {
        let facts = GovernmentEvaluationFacts::collect(self, city.owner);
        self.government_advisor_add_city_value_with_facts(city, total, &facts);
    }

    fn government_advisor_add_city_value_with_facts(
        &self,
        city: &City,
        total: &mut f32,
        facts: &GovernmentEvaluationFacts,
    ) {
        let government = self.players[city.owner].government;
        let forecast = self.city_forecast(city);
        let (_, unhappy, _) = self.city_feelings(city, forecast.luxury);
        // CivCraft has one current-feelings adapter for both native
        // unhappy and earlier-unhappy reads; do not evaluate it twice.
        let earlier_unhappy = unhappy;
        let content =
            |amount: i32| amount.min(unhappy.min(earlier_unhappy) + city.specialists[2]) * 35;
        let supported = facts.supported_by_city.get(&city.id).copied().unwrap_or(0);
        let military_content = |amount: i32| unhappy * amount * supported * 2 + (amount + 2).max(1);
        // adv_want is float. Each source += rounds separately, including
        // the city output and each effect in effects.ruleset iteration order.
        *total += self.advisor_city_output_from_forecast(city, &forecast) as f32;
        if government != Government::REPUBLIC {
            *total -= military_content(1) as f32;
        }
        if matches!(
            government,
            Government::COMMUNISM | Government::MONARCHY | Government::REPUBLIC
        ) {
            *total -= military_content(2) as f32;
        }
        if !matches!(government, Government::COMMUNISM | Government::MONARCHY) {
            *total -= military_content(3) as f32;
        }
        if government == Government::DEMOCRACY && facts.womens_suffrage {
            *total += military_content(-1) as f32;
        }
        if government == Government::DESPOTISM {
            *total += content(1) as f32;
            *total += (2 + facts.land_units) as f32;
        }
        if matches!(government, Government::COMMUNISM | Government::FEUDALISM) {
            *total += (3 + facts.total_units) as f32;
        }
        if government == Government::COMMUNISM
            && city.has_building(Building::CATHEDRAL)
            && facts.theology
        {
            *total -= content(1) as f32;
        }
        if government == Government::DEMOCRACY
            && city.has_building(Building::POLICE_STATION)
            && !facts.womens_suffrage
        {
            *total += military_content(1) as f32;
        }
        if government == Government::COMMUNISM
            && city.has_building(Building::TEMPLE)
            && facts.mysticism
        {
            *total -= content(1) as f32;
        }
    }

    #[cfg(test)]
    pub(super) fn government_advisor_city_value(&self, city: &City) -> f64 {
        let mut value = 0.0_f32;
        self.government_advisor_add_city_value(city, &mut value);
        f64::from(value)
    }

    pub(super) fn calculate_government_scores(
        &mut self,
        owner: usize,
        mut scores: Vec<f64>,
    ) -> Vec<f64> {
        scores.resize(Government::count(), 0.0);
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("government.score_evaluation");
        let original = self.players[owner].government;
        let rates = self.players[owner].rates;
        let city_ids: Vec<_> = self
            .player_cities_ordered(owner)
            .map(|city| city.id)
            .collect();
        let facts = GovernmentEvaluationFacts::collect(self, owner);
        self.trace.count_operation(
            "government.unit_facts_scanned",
            self.units.len().try_into().unwrap_or(u64::MAX),
        );
        for &government in Government::targets() {
            if has_available_preferred_government(self, owner, government) {
                // Skipped governments must not retain a want from before their
                // preferred replacement became available (advdata.c's ai.better).
                scores[government.index()] = 0.0;
                continue;
            }
            self.players[owner].government = government;
            self.players[owner].rates = if self.players[owner].ai {
                rates
            } else {
                rates_after_government_change(rates, government.max_rate())
            };
            let _profile = profiler.scope("government.worker_arrangement");
            self.arrange_government_workers(owner);
            drop(_profile);
            let mut value = 0.0_f32;
            let _profile = profiler.scope("government.city_scoring");
            for &city_id in &city_ids {
                let city = self
                    .city_by_id(city_id)
                    .expect("government-advisor city remains present during evaluation");
                self.government_advisor_add_city_value_with_facts(city, &mut value, &facts);
                self.trace.count_operation("government.city_evaluations", 1);
            }
            drop(_profile);
            let _profile = profiler.scope("government.effect_scoring");
            let mut bonus = self.government_player_bonus(owner, government);
            let revolution_unhappiness = self.government_revolution_unhappiness(owner, government);
            if revolution_unhappiness > 0 {
                bonus -= 6 / revolution_unhappiness;
            }
            value += value * bonus as f32 / 100.0;
            drop(_profile);
            // advdata/daidata apply at least one amortization turn for every
            // technology requirement, even if already known or bypassed.
            let _profile = profiler.scope("government.research_distance");
            let distance = government.requirement().map_or(0, |tech| {
                self.shared_research_path(owner, tech).len().max(1) as i32
            });
            scores[government.index()] =
                f64::from((f64::from(value) * (23.0_f64 / 24.0).powi(distance)) as f32);
            drop(_profile);
        }
        self.players[owner].government = original;
        self.players[owner].rates = rates;
        self.arrange_government_workers(owner);
        scores
    }

    pub(super) fn refresh_government_advisor(&mut self, owner: usize) {
        if self
            .ai
            .memory
            .government_cache
            .get(&owner)
            .is_some_and(|cache| {
                self.turn >= cache.evaluated_turn && self.turn < cache.next_evaluation
            })
        {
            return;
        }
        let old = self.ai.memory.government_cache.get(&owner).map_or_else(
            || vec![0.0; Government::count()],
            |cache| cache.scores.clone(),
        );
        let scores = self.calculate_government_scores(owner, old);
        let cities = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .count() as i32;
        self.ai.memory.government_cache.insert(
            owner,
            GovernmentAdvisorCache {
                evaluated_turn: self.turn,
                next_evaluation: self.turn + cities.clamp(5, 20),
                scores,
            },
        );
    }

    /// Custom situational bias (owner-authorized exception to Freeciv
    /// parity; no Civ III parity is claimed). Returns the percent added to a government's advisor score:
    /// peace favors Republic/Democracy, war favors the military governments, and
    /// a militaristic nation leans toward the latter in any situation. Nothing is
    /// barred; the scores still decide.
    fn government_bias_percent(&self, owner: usize, government: Government) -> i32 {
        let catalog = crate::rules::native::government_situation();
        let named = |names: &[String]| {
            names
                .iter()
                .any(|name| Government::from_rule_name(name) == Some(government))
        };
        let at_war = (0..self.players.len()).any(|other| {
            other != owner
                && self.player_alive(other)
                && !self.player_has_no_diplomacy(other)
                && self.contacted_pact(owner, other) == Some(Pact::War)
        });
        let civ = self.ai_civilization(owner);
        let has_trait = civ.is_some_and(|civ| {
            catalog
                .wartime_traits
                .iter()
                .any(|name| crate::sim::ai_traits::trait_enabled(civ, name))
        });
        let mut bias = 0;
        if at_war {
            if named(&catalog.war) {
                // A nation without a record counts as willing, like a trait holder.
                let scale = if has_trait || civ.is_none() {
                    100
                } else {
                    catalog.unwarlike_war_scale_percent
                };
                bias += catalog.situation_bias_percent * scale / 100;
            }
        } else if named(&catalog.peace) {
            bias += catalog.situation_bias_percent;
        }
        if has_trait && named(&catalog.war) {
            bias += catalog.trait_war_bias_percent;
        }
        bias
    }

    /// Whether a city is about to trigger the disorder revolution (cityturn.c)
    /// under the current government, which would repeat the same revolution.
    fn government_unstable(&self, owner: usize) -> bool {
        let current = self.players[owner].government;
        let tolerance = self.government_revolution_unhappiness(owner, current);
        tolerance > 0
            && self
                .cities
                .iter()
                .any(|city| city.owner == owner && city.anarchy >= tolerance)
    }

    pub(super) fn government_goals(
        &self,
        owner: usize,
        scores: &[f64],
    ) -> (Government, Government, f64) {
        let current = self.players[owner].government;
        let unstable = self.government_unstable(owner);
        let margin = 1.0
            + f64::from(crate::rules::native::government_situation().retention_margin_percent)
                / 100.0;
        let adjusted = |government: Government| {
            let score = scores.get(government.index()).copied().unwrap_or(0.0);
            score * (1.0 + f64::from(self.government_bias_percent(owner, government)) / 100.0)
        };
        let pick = |only_available: bool| -> Government {
            // Scores of skipped governments are zeroed (advdata.c's ai.better).
            // An unstable government cannot be kept: leave every government
            // with revolution unhappiness rather than repeat its revolution.
            let candidate = |government: Government| {
                adjusted(government) > 0.0
                    && !has_available_preferred_government(self, owner, government)
                    && (!only_available || self.government_available(owner, government))
                    && !(unstable && self.government_revolution_unhappiness(owner, government) > 0)
            };
            let Some(best) = Government::targets()
                .iter()
                .copied()
                .filter(|&g| candidate(g))
                .max_by(|&a, &b| adjusted(a).total_cmp(&adjusted(b)))
            else {
                return current;
            };
            // Stay put unless the best is clearly better (anti flip-flop).
            if best != current && candidate(current) && adjusted(best) <= adjusted(current) * margin
            {
                return current;
            }
            best
        };
        let goal = pick(false);
        let available = pick(true);
        (goal, available, adjusted(goal) - adjusted(available))
    }

    pub(in crate::sim) fn choose_ai_government(&mut self, owner: usize) {
        self.refresh_government_advisor(owner);
        // Leaving a rioting government removes the evidence of disorder at once.
        // Zero the cached scores of governments with revolution unhappiness so
        // the AI cannot return before the next honest re-evaluation.
        if self.government_unstable(owner) {
            let blocked: Vec<_> = Government::targets()
                .iter()
                .copied()
                .filter(|&g| self.government_revolution_unhappiness(owner, g) > 0)
                .collect();
            if let Some(cache) = self.ai.memory.government_cache.get_mut(&owner) {
                for government in blocked {
                    if let Some(score) = cache.scores.get_mut(government.index()) {
                        *score = 0.0;
                    }
                }
            }
        }
        let advice = self
            .trace
            .wants::<observation::GovernmentDecision>()
            .then(|| self.observe_government(owner));
        if self.players[owner]
            .revolution_target
            .is_some_and(|target| target != Government::during_revolution())
            || !self.cities.iter().any(|city| city.owner == owner)
        {
            if let Some(advice) = advice {
                let selected = advice.revolution_target.unwrap_or(advice.current);
                self.trace.emit(
                    self.turn,
                    || vec![trace::Entity::Civilization(owner)],
                    || observation::GovernmentDecision {
                        advice,
                        selected,
                        outcome: "deferred".into(),
                    },
                );
            }
            return;
        }
        let (_, mut government, _) =
            self.government_goals(owner, &self.ai.memory.government_cache[&owner].scores);
        let anarchy = self.players[owner].government == Government::during_revolution();
        let outcome = if anarchy && !self.government_choice_due(owner) {
            "deferred"
        } else if government == self.players[owner].government && !anarchy {
            "retained"
        } else if anarchy {
            if !self.can_change_government(owner, government)
                && let Some(fallback) = self.random_available_government(owner)
            {
                government = fallback;
            }
            if self.change_government(owner, government) {
                "adopted"
            } else {
                "rejected"
            }
        } else if self.begin_revolution(owner) {
            // Without anarchy (the Statue of Liberty) the choice is due now.
            if self.government_choice_due(owner) {
                self.change_government(owner, government);
            }
            "revolution_started"
        } else {
            "rejected"
        };
        if let Some(advice) = advice {
            self.trace.emit(
                self.turn,
                || vec![trace::Entity::Civilization(owner)],
                || observation::GovernmentDecision {
                    advice,
                    selected: government,
                    outcome: outcome.into(),
                },
            );
        }
    }

    /// A revolution's anarchy collects no taxes (all trade goes to luxury), so
    /// upkeep comes out of the treasury until a government is chosen. The
    /// treasury carries it only outside an economic crisis and with the upkeep
    /// buffer in hand; that buffer already allows for anarchy's unit support.
    pub(in crate::sim) fn ai_can_afford_anarchy(&self, owner: usize) -> bool {
        if self.player_effect(owner, EffectKind::NoAnarchy) > 0 {
            return true;
        }
        let strategy = self.strategic_priorities(owner);
        !strategy.economic_crisis && self.players[owner].gold >= self.strategic_upkeep_buffer(owner)
    }

    pub(in crate::sim) fn government_research_want(&mut self, owner: usize) -> Option<(Tech, i32)> {
        if owner == BARBARIANS
            || !self.players[owner].ai
            || !self.cities.iter().any(|city| city.owner == owner)
        {
            return None;
        }
        self.refresh_government_advisor(owner);
        let (goal, _, value) =
            self.government_goals(owner, &self.ai.memory.government_cache[&owner].scores);
        let required = goal.requirement()?;
        if value <= 0.0 || self.has_tech(owner, required) {
            return None;
        }
        Some((
            required,
            (value as i32).max(100)
                + if self.players[owner].government == Government::DESPOTISM {
                    25 * self.turn
                } else {
                    0
                },
        ))
    }

    pub(in crate::sim) fn ai_goal_government(&self, owner: usize) -> Government {
        // Freeciv's settler reads adv->goal.govt.gov. The reevaluation date
        // schedules the government advisor; settlement queries between that
        // date and the advisor phase still use its last published assessment.
        if let Some(cache) = self.ai.memory.government_cache.get(&owner)
            && cache.evaluated_turn <= self.turn
        {
            return self.government_goals(owner, &cache.scores).0;
        }
        // A new campaign or standalone preview may have no assessment yet.
        self.trace
            .count_operation("government.goal_preview_evaluations", 1);
        let mut scratch = self.clone();
        scratch.refresh_government_advisor(owner);
        scratch
            .government_goals(owner, &scratch.ai.memory.government_cache[&owner].scores)
            .0
    }

    /// Test fixture: a live rival and a contacted war put the owner in the
    /// wartime government family (Monarchy/Communism/Fascism).
    #[cfg(test)]
    pub fn put_owner_at_war_for_government_test(&mut self, owner: usize, rival: usize) {
        self.create_city(rival, 20, 8);
        self.sign_pact(owner, rival, Pact::War);
        // Rome carries the verified militaristic trait, so war selects the war family.
        self.players[owner].civilization_id = Some("rome".into());
    }

    #[cfg(test)]
    pub fn ai_government_cache_test(&mut self) {
        self.units.clear();
        self.cities.clear();
        self.ai.memory.government_cache.clear();
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Plains;
            tile.resource = Some(Resource::Wheat);
            tile.irrigation = true;
            tile.road = true;
            tile.river = true;
        }
        self.create_city(1, 5, 8);
        self.put_owner_at_war_for_government_test(1, 2);
        self.cities.sort_by_key(|city| city.owner != 1);
        self.cities[0].size = 4;
        self.reconcile_city_workers();
        self.players[1].government = Government::DESPOTISM;
        self.players[1].known = self.research_path(1, Tech::MONARCHY);
        self.players[1].known.retain(|&tech| tech != Tech::MONARCHY);
        self.players[1].rates = [60, 40, 0];
        self.turn = 0;
        self.refresh_government_advisor(1);
        let before = self.ai.memory.government_cache[&1].clone();
        let wanted = self
            .government_research_want(1)
            .is_some_and(|(goal, _)| goal == Tech::MONARCHY);
        self.players[1].known.push(Tech::MONARCHY);
        let available = self
            .government_goals(1, &self.ai.memory.government_cache[&1].scores)
            .1
            == Government::MONARCHY
            && self.government_research_want(1).is_none()
            && self.ai.memory.government_cache[&1].evaluated_turn == 0;
        self.cities[0].size = 8;
        self.reconcile_city_workers();
        self.turn = before.next_evaluation - 1;
        self.refresh_government_advisor(1);
        let held = self.ai.memory.government_cache[&1].scores == before.scores;
        self.turn += 1;
        self.refresh_government_advisor(1);
        let recomputed = self.ai.memory.government_cache[&1].evaluated_turn == self.turn
            && self.ai.memory.government_cache[&1].scores != before.scores;
        assert!(wanted);
        assert!(available);
        assert!(held);
        assert!(recomputed);
        assert_eq!(before.next_evaluation, 5);
        assert_eq!(self.players[1].government, Government::DESPOTISM);
        assert_eq!(self.players[1].rates, [60, 40, 0]);
    }
}

fn preferred_government(government: Government) -> Option<Government> {
    let preferred = government
        .native_record()?
        .preferred_government
        .as_deref()?;
    Government::from_rule_name(preferred)
}

fn has_available_preferred_government(
    simulation: &Simulation,
    owner: usize,
    government: Government,
) -> bool {
    preferred_government(government)
        .is_some_and(|preferred| simulation.government_available(owner, preferred))
}

#[cfg(test)]
mod ruleset_government_tests {
    use super::*;

    #[test]
    fn superseded_government_is_excluded_before_and_after_cache_refresh() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.create_city(1, 10, 20);
        game.players[1].known.clear();
        game.players[1].government = Government::MONARCHY;
        let mut scores = vec![0.0; Government::count()];
        scores[Government::DESPOTISM.index()] = 4999.0;
        scores[Government::MONARCHY.index()] = 100.0;

        // Without Monarchy's technology, the preference does not exclude it.
        assert_eq!(game.government_goals(1, &scores).1, Government::DESPOTISM);
        game.players[1].known.push(Tech::MONARCHY);
        game.ai.memory.government_cache.insert(
            1,
            GovernmentAdvisorCache {
                evaluated_turn: game.turn,
                next_evaluation: game.turn + 20,
                scores: scores.clone(),
            },
        );
        assert_eq!(game.government_goals(1, &scores).0, Government::MONARCHY);
        assert_eq!(game.government_goals(1, &scores).1, Government::MONARCHY);
        game.choose_ai_government(1);
        assert_eq!(game.players[1].government, Government::MONARCHY);
        assert!(game.players[1].revolution_target.is_none());

        let refreshed = game.calculate_government_scores(1, scores);
        assert_eq!(refreshed[Government::DESPOTISM.index()], 0.0);
        assert_ne!(
            game.government_goals(1, &refreshed).1,
            Government::DESPOTISM
        );
    }

    fn situational_game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.create_city(1, 10, 20);
        game.players[1]
            .known
            .extend([Tech::MONARCHY, Tech::THE_REPUBLIC, Tech::DEMOCRACY]);
        game
    }

    fn scores_for(entries: &[(Government, f64)]) -> Vec<f64> {
        let mut scores = vec![0.0; Government::count()];
        for &(government, value) in entries {
            scores[government.index()] = value;
        }
        scores
    }

    #[test]
    fn peace_biases_toward_republic_but_scores_can_still_win() {
        let mut game = situational_game();
        game.players[1].civilization_id = Some("india".into());
        let close = scores_for(&[
            (Government::MONARCHY, 5000.0),
            (Government::REPUBLIC, 4500.0),
        ]);
        assert_eq!(game.government_goals(1, &close).1, Government::REPUBLIC);
        let far = scores_for(&[
            (Government::MONARCHY, 9000.0),
            (Government::REPUBLIC, 5000.0),
        ]);
        assert_eq!(game.government_goals(1, &far).1, Government::MONARCHY);
    }

    #[test]
    fn war_and_militaristic_trait_bias_toward_military_governments() {
        let mut game = situational_game();
        game.put_owner_at_war_for_government_test(1, 2);
        let scores = scores_for(&[
            (Government::MONARCHY, 7000.0),
            (Government::REPUBLIC, 9000.0),
        ]);
        // Rome is militaristic: war (+20%) and trait (+20%) beat a 29% score gap.
        game.players[1].civilization_id = Some("rome".into());
        assert_eq!(game.government_goals(1, &scores).1, Government::MONARCHY);
        // A non-militaristic civilization feels only half the wartime bias.
        game.players[1].civilization_id = Some("india".into());
        assert_eq!(game.government_goals(1, &scores).1, Government::REPUBLIC);
        let close = scores_for(&[
            (Government::MONARCHY, 8500.0),
            (Government::REPUBLIC, 9000.0),
        ]);
        assert_eq!(game.government_goals(1, &close).1, Government::MONARCHY);
    }

    #[test]
    fn militaristic_civilization_may_keep_a_military_government_at_peace() {
        let mut game = situational_game();
        game.players[1].civilization_id = Some("rome".into());
        game.players[1].government = Government::MONARCHY;
        let scores = scores_for(&[
            (Government::MONARCHY, 5000.0),
            (Government::REPUBLIC, 5400.0),
        ]);
        assert_eq!(game.government_goals(1, &scores).1, Government::MONARCHY);
    }

    #[test]
    fn city_about_to_riot_drops_governments_with_revolution_unhappiness() {
        let mut game = situational_game();
        game.players[1].civilization_id = Some("india".into());
        game.players[1].government = Government::REPUBLIC;
        let scores = scores_for(&[
            (Government::MONARCHY, 4000.0),
            (Government::REPUBLIC, 9000.0),
        ]);
        assert_eq!(game.government_goals(1, &scores).1, Government::REPUBLIC);
        let tolerance = game.government_revolution_unhappiness(1, Government::REPUBLIC);
        assert!(tolerance > 0, "Republic must tolerate some disorder turns");
        game.cities[0].anarchy = tolerance;
        // Republic would repeat the same revolution; leave it for Monarchy.
        assert_eq!(game.government_goals(1, &scores).1, Government::MONARCHY);
    }

    #[test]
    fn nation_without_a_civilization_record_counts_as_willing_for_war() {
        let mut game = situational_game();
        game.put_owner_at_war_for_government_test(1, 2);
        let scores = scores_for(&[
            (Government::MONARCHY, 7000.0),
            (Government::REPUBLIC, 8000.0),
        ]);
        game.players[1].civilization_id = None;
        // Full wartime bias (+20%): 8,400 beats 8,000.
        assert_eq!(game.government_goals(1, &scores).1, Government::MONARCHY);
        game.players[1].civilization_id = Some("india".into());
        // Half bias (+10%): 7,700 loses to 8,000.
        assert_eq!(game.government_goals(1, &scores).1, Government::REPUBLIC);
    }

    #[test]
    fn war_with_barbarians_is_not_a_wartime_situation() {
        let mut game = situational_game();
        game.players[1].civilization_id = Some("india".into());
        game.sign_pact(1, BARBARIANS, Pact::War);
        assert_eq!(
            game.contacted_pact(1, BARBARIANS),
            Some(Pact::War),
            "the test needs a real barbarian war"
        );
        let scores = scores_for(&[
            (Government::MONARCHY, 5000.0),
            (Government::REPUBLIC, 4500.0),
        ]);
        // Peace bias still applies: Republic 5,400 beats Monarchy 5,000.
        assert_eq!(game.government_goals(1, &scores).1, Government::REPUBLIC);
    }

    #[test]
    fn unavailable_government_is_a_goal_but_never_the_available_choice() {
        let mut game = situational_game();
        game.players[1].civilization_id = Some("india".into());
        game.players[1]
            .known
            .retain(|&tech| tech != Tech::THE_REPUBLIC);
        let scores = scores_for(&[
            (Government::MONARCHY, 3000.0),
            (Government::REPUBLIC, 9000.0),
        ]);
        let (goal, available, _) = game.government_goals(1, &scores);
        assert_eq!(goal, Government::REPUBLIC, "research should aim at it");
        assert_ne!(available, Government::REPUBLIC);
        assert!(game.government_available(1, available));
    }

    #[test]
    fn unstable_government_with_no_alternative_stays_put() {
        let mut game = situational_game();
        game.players[1].civilization_id = Some("india".into());
        game.players[1].known.retain(|&tech| tech != Tech::MONARCHY);
        game.players[1].government = Government::REPUBLIC;
        let tolerance = game.government_revolution_unhappiness(1, Government::REPUBLIC);
        game.cities[0].anarchy = tolerance;
        let scores = scores_for(&[(Government::REPUBLIC, 9000.0)]);
        let (_, available, _) = game.government_goals(1, &scores);
        assert_eq!(available, Government::REPUBLIC);
    }

    #[test]
    fn all_zero_scores_keep_the_current_government() {
        let mut game = situational_game();
        game.players[1].government = Government::MONARCHY;
        let scores = vec![0.0; Government::count()];
        let (goal, available, value) = game.government_goals(1, &scores);
        assert_eq!(
            (goal, available, value),
            (Government::MONARCHY, Government::MONARCHY, 0.0)
        );
    }

    #[test]
    fn nation_without_cities_starts_no_revolution() {
        let mut game = situational_game();
        game.cities.clear();
        game.players[1].government = Government::MONARCHY;
        game.choose_ai_government(1);
        assert_eq!(game.players[1].government, Government::MONARCHY);
        assert!(game.players[1].revolution_target.is_none());
    }

    #[test]
    fn instability_block_lasts_only_until_the_next_evaluation() {
        let mut game = situational_game();
        game.players[1].civilization_id = Some("india".into());
        game.players[1].government = Government::REPUBLIC;
        game.refresh_government_advisor(1);
        let tolerance = game.government_revolution_unhappiness(1, Government::REPUBLIC);
        game.cities[0].anarchy = tolerance;
        game.choose_ai_government(1);
        assert_eq!(
            game.ai.memory.government_cache[&1].scores[Government::REPUBLIC.index()],
            0.0
        );
        // The next honest evaluation recomputes Republic from the real city.
        game.turn = game.ai.memory.government_cache[&1].next_evaluation;
        game.cities[0].anarchy = 0;
        game.refresh_government_advisor(1);
        assert!(game.ai.memory.government_cache[&1].scores[Government::REPUBLIC.index()] > 0.0);
    }

    #[test]
    fn near_tied_family_members_do_not_flip_flop() {
        let mut game = situational_game();
        game.players[1].government = Government::REPUBLIC;
        let near = scores_for(&[
            (Government::REPUBLIC, 5000.0),
            (Government::DEMOCRACY, 5400.0),
        ]);
        assert_eq!(game.government_goals(1, &near).1, Government::REPUBLIC);
        let clear = scores_for(&[
            (Government::REPUBLIC, 5000.0),
            (Government::DEMOCRACY, 6000.0),
        ]);
        assert_eq!(game.government_goals(1, &clear).1, Government::DEMOCRACY);
    }

    #[test]
    fn government_availability_uses_the_selected_ruleset_requirements() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.players[1].known.clear();
        assert!(!game.government_available(1, Government::MONARCHY));

        game.players[1].known.push(Tech::MONARCHY);
        assert!(game.government_available(1, Government::MONARCHY));
    }

    #[test]
    fn government_advisor_reads_native_preferred_government() {
        let mut game = Simulation::new(crate::test_support::seeded_map());

        // Native Despotism data prefers Monarchy once its requirement is
        // available.
        game.players[1].known.push(Tech::MONARCHY);
        assert!(has_available_preferred_government(
            &game,
            1,
            Government::DESPOTISM
        ));

        game.players[1].known.clear();
        assert!(!has_available_preferred_government(
            &game,
            1,
            Government::DESPOTISM
        ));
    }

    #[test]
    fn government_revolution_unhappiness_uses_selected_ruleset_effects() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        assert_eq!(
            game.government_revolution_unhappiness(1, Government::REPUBLIC),
            2
        );
        assert_eq!(
            game.government_revolution_unhappiness(1, Government::DEMOCRACY),
            2
        );
        assert_eq!(
            game.government_revolution_unhappiness(1, Government::DESPOTISM),
            0
        );

        game.create_city(1, 10, 20);
        game.cities[0].buildings.push(Building::UNITED_NATIONS);
        assert_eq!(
            game.government_revolution_unhappiness(1, Government::DESPOTISM),
            2
        );
        assert_eq!(
            game.government_revolution_unhappiness(1, Government::REPUBLIC),
            2
        );
    }
}
