//! Technology availability, cost, and research progression.

mod cache;
pub(in crate::sim) use cache::ResearchCache;

use crate::rules::TechEra;
use crate::rules::engine_rules::ResearchRulesetSettings;
use crate::sim::action_rules::SimulationRequirementContext;
use crate::sim::{
    BARBARIANS, EffectKind, Resource, Simulation, Tech, UnitKind, ai_strategy, notifications,
    research_observation,
};

pub(in crate::sim) fn campaign_research_settings() -> &'static ResearchRulesetSettings {
    &ResearchRulesetSettings::CAMPAIGN
}

impl Simulation {
    pub fn research_unit_unlocks(tech: Tech) -> Vec<&'static str> {
        UnitKind::all()
            .filter(|kind| !kind.has_no_build() && kind.required_tech() == Some(tech))
            .map(UnitKind::name)
            .collect()
    }

    /// The goal and every advance that must be known before it, whatever any
    /// nation already knows: its direct prerequisites, and every required
    /// advance of an earlier era (the era gate), followed transitively.
    /// `Tech::FUTURE` needs the whole catalog; `Tech::UNSET`, retired indices
    /// and out-of-range indices name no advance and have an empty branch.
    pub(crate) fn research_goal_branch(goal: Tech) -> Vec<Tech> {
        if goal == Tech::FUTURE {
            return Tech::all().chain([Tech::FUTURE]).collect();
        }
        if !goal.is_researchable_advance() {
            return Vec::new();
        }
        let mut found = vec![goal];
        let mut cursor = 0;
        while cursor < found.len() {
            let node = found[cursor];
            let era_gate =
                Tech::all().filter(|tech| tech.era() < node.era() && tech.is_required_for_era());
            for required in era_gate.chain(node.prerequisites().iter().copied()) {
                if !found.contains(&required) {
                    found.push(required);
                }
            }
            cursor += 1;
        }
        found
    }

    pub fn has_tech(&self, owner: usize, tech: Tech) -> bool {
        self.players[owner].known.contains(&tech)
    }

    pub(crate) fn resource_visible_to(&self, owner: usize, resource: Resource) -> bool {
        resource
            .visibility_tech()
            .is_none_or(|tech| self.has_tech(owner, tech))
    }

    pub fn tech_available(&self, owner: usize, tech: Tech) -> bool {
        if !tech.is_researchable_advance() && tech != Tech::FUTURE {
            return false;
        }
        if tech == Tech::FUTURE {
            return Tech::all()
                .filter(|advance| advance.is_researchable_advance())
                .all(|advance| self.has_tech(owner, advance));
        }
        if !tech.is_researchable_advance() {
            return false;
        }
        !self.has_tech(owner, tech)
            && tech.era() <= self.research_era(owner)
            && tech
                .catalog_prerequisites()
                .unwrap_or(&[])
                .iter()
                .all(|&req| self.has_tech(owner, req))
    }

    /// Highest era reached after acquiring every critical advance in each
    /// preceding era. The result also gates access to later-era technologies.
    pub(crate) fn research_era(&self, owner: usize) -> TechEra {
        self.trace.count_operation("research_era.calls", 1);
        if let Some(era) = self.research_cache.era(owner, &self.players[owner].known) {
            self.trace.count_operation("research_era.cache_hit", 1);
            return era;
        }
        self.trace.count_operation("research_era.cache_miss", 1);
        let mut current = TechEra::Ancient;
        for era in [TechEra::Ancient, TechEra::MiddleAges, TechEra::Industrial] {
            if Tech::all()
                .filter(|tech| tech.era() == era && tech.is_required_for_era())
                .all(|tech| self.has_tech(owner, tech))
            {
                current = match era {
                    TechEra::Ancient => TechEra::MiddleAges,
                    TechEra::MiddleAges => TechEra::Industrial,
                    TechEra::Industrial => TechEra::Modern,
                    TechEra::Modern => unreachable!(),
                };
            } else {
                break;
            }
        }
        self.research_cache
            .remember_era(owner, &self.players[owner].known, current);
        current
    }

    #[cfg(test)]
    pub(in crate::sim) fn research_path(&self, owner: usize, goal: Tech) -> Vec<Tech> {
        self.shared_research_path(owner, goal).to_vec()
    }

    pub(in crate::sim) fn shared_research_path(
        &self,
        owner: usize,
        goal: Tech,
    ) -> std::sync::Arc<[Tech]> {
        self.trace.count_operation("research_path.calls", 1);
        if let Some(path) = self
            .research_cache
            .path(owner, &self.players[owner].known, goal)
        {
            self.trace.count_operation("research_path.cache_hit", 1);
            return path;
        }
        self.trace.count_operation("research_path.cache_miss", 1);
        if (goal.data().is_none() || !goal.is_researchable_advance()) && goal != Tech::FUTURE {
            return Default::default();
        }
        fn visit(
            game: &Simulation,
            owner: usize,
            tech: Tech,
            path: &mut Vec<Tech>,
            current_era: TechEra,
            visited: &mut [bool],
        ) {
            if game.has_tech(owner, tech) || visited[tech.0] {
                return;
            }
            visited[tech.0] = true;
            for era in TechEra::ALL
                .into_iter()
                .filter(|era| *era >= current_era && *era < tech.era())
            {
                for required in Tech::all()
                    .filter(|advance| advance.era() == era && advance.is_required_for_era())
                {
                    visit(game, owner, required, path, current_era, visited);
                }
            }
            for &req in tech.catalog_prerequisites().unwrap_or(&[]) {
                visit(game, owner, req, path, current_era, visited);
            }
            path.push(tech);
        }

        let mut path = Vec::new();
        let era = self.research_era(owner);
        let mut visited = vec![
            false;
            Tech::all()
                .map(|tech| tech.0)
                .max()
                .unwrap_or(0)
                .max(goal.0)
                + 1
        ];
        if goal == Tech::FUTURE {
            for advance in Tech::all().filter(|advance| advance.is_researchable_advance()) {
                visit(self, owner, advance, &mut path, era, &mut visited);
            }
        }
        visit(self, owner, goal, &mut path, era, &mut visited);
        let path: std::sync::Arc<[Tech]> = path.into();
        self.research_cache
            .remember_path(owner, &self.players[owner].known, goal, path.clone());
        path
    }

    pub(in crate::sim) fn research_target(&self, owner: usize) -> Tech {
        let goal = self.research_goal_for_target(owner);
        self.shared_research_path(owner, goal)
            .first()
            .copied()
            .or_else(|| {
                let current = self.players[owner].researching;
                self.tech_available(owner, current).then_some(current)
            })
            .unwrap_or(Tech::FUTURE)
    }

    /// Select a new target when Freeciv would call choose_tech(). Goal steps
    /// take precedence; without one, choose_random_tech() reservoir-samples
    /// every currently researchable advance in source ID order.
    pub(in crate::sim) fn choose_research_target(&mut self, owner: usize) -> Tech {
        let goal = self.research_goal_for_target(owner);
        if let Some(step) = self.shared_research_path(owner, goal).first().copied() {
            return step;
        }
        self.random_available_research_target(owner)
    }

    fn research_goal_for_target(&self, owner: usize) -> Tech {
        let goal = self.players[owner].research_goal;
        if self.is_ai_controlled(owner) && goal != Tech::UNSET {
            let ferry_want = self.ferry_tech_want(owner, Tech::MAP_MAKING);
            if ferry_want > 0 && ferry_want as f32 > self.advisor_tech_want(owner, goal) {
                return Tech::MAP_MAKING;
            }
        }
        goal
    }

    fn random_available_research_target(&mut self, owner: usize) -> Tech {
        let mut choice = Tech::FUTURE;
        let mut count = 0;
        for tech in Tech::all() {
            if self.tech_available(owner, tech) {
                count += 1;
                if self.rand_below(count) == 0 {
                    choice = tech;
                }
            }
        }
        choice
    }

    #[cfg(test)]
    pub(in crate::sim) fn next_ai_research_target(&mut self, owner: usize) -> Tech {
        self.select_ai_research(owner).0
    }

    pub(in crate::sim) fn select_ai_research(&mut self, owner: usize) -> (Tech, i32, i32) {
        if !self.is_ai_controlled(owner) {
            return (self.research_target(owner), 0, 0);
        }
        // Score vectors are indexed by serialized tech ID, including gaps in
        // the player-facing Civ III subset. Legacy advances have empty paths.
        let advances: Vec<_> = Tech::all().collect();
        let slots = advances.iter().map(|t| t.0).max().unwrap_or(0) + 1;
        let mut paths = vec![std::sync::Arc::<[Tech]>::from([]); slots];
        for &tech in &advances {
            paths[tech.0] = self.shared_research_path(owner, tech);
        }
        if self.players[owner].researching == Tech::FUTURE
            && !advances
                .iter()
                .any(|&tech| self.tech_available(owner, tech))
        {
            self.players[owner].research_goal = Tech::UNSET;
            return (Tech::FUTURE, 1, 1);
        }
        // Government, city and effect contributions already belong to the
        // phase's persistent adv_want (float) snapshot. Selection consumes it
        // without recomputing after cities or technologies have changed.
        let strategy = self.strategic_priorities(owner);
        let cities = self.cities_owned_by(owner).count().max(1);
        let mut wants = vec![0.0; slots];
        for &tech in &advances {
            wants[tech.0] = self.strategic_research_want(
                owner,
                tech,
                self.advisor_tech_want(owner, tech),
                &strategy,
                cities,
            );
        }
        let (mut values, goal_values) = Self::source_research_scores(&wants, &paths);
        let space_goal = strategy
            .space_research_goal
            .filter(|_| !strategy.economic_crisis);
        if let Some(goal) = space_goal {
            let path = self.shared_research_path(owner, goal);
            let current = self.players[owner].researching;
            let step = path
                .iter()
                .copied()
                .filter(|&tech| self.tech_available(owner, tech))
                .min_by_key(|&tech| (tech != current, self.target_cost(owner, tech), tech.0));
            if let Some(step) = step {
                values[step.0] = values[step.0]
                    .saturating_add(ai_strategy::space_research_want() * cities as i32);
            }
        }
        let mut goal = None;
        let mut choice = None;
        for &tech in &advances {
            let index = tech.0;
            let path = &paths[index];
            if !path.is_empty() {
                let goal_value = goal_values[index];
                if goal_value > -1 && goal.is_none_or(|(_, current)| goal_value > current) {
                    goal = Some((tech, goal_value));
                }
            }
            // research_invention_gettable(..., TRUE) accepts known root
            // requirements, not ordinary prerequisites. Classic has no
            // restrictive roots; choose_tech performs the frontier check later.
            if values[index] > -1 && choice.is_none_or(|(_, current)| values[index] > current) {
                choice = Some((tech, values[index]));
            }
        }
        self.players[owner].research_goal = space_goal
            .or(goal.map(|(tech, _)| tech))
            .unwrap_or(Tech::UNSET);
        let cities = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .count()
            .max(1) as i32;
        let current = values
            .get(self.players[owner].researching.0)
            .copied()
            .unwrap_or(0)
            / cities;
        let (tech, want) = choice.unwrap_or((self.players[owner].researching, -1));
        (tech, want / cities, current)
    }

    pub(in crate::sim) fn source_research_scores(
        wants: &[f32],
        paths: &[impl AsRef<[Tech]>],
    ) -> (Vec<i32>, Vec<i32>) {
        let mut values = vec![0_i32; wants.len()];
        // daitech.c123-127 uses int += adv_want. Each compound addition
        // converts the existing integer to f32, adds, then truncates back to
        // int. Truncating wants once before this loop changes the result.
        for (index, path) in paths
            .iter()
            .map(AsRef::as_ref)
            .enumerate()
            .filter(|(_, path)| !path.is_empty())
        {
            values[index] = (values[index] as f32 + wants[index]) as i32;
            for prerequisite in path.iter().filter(|&&tech| tech != Tech(index)) {
                let target = &mut values[prerequisite.0];
                *target = (*target as f32 + wants[index] / path.len() as f32) as i32;
            }
        }
        // The goal pass is entirely integer arithmetic, including division;
        // neither the path average nor the later per-city average is f32.
        let goals = paths
            .iter()
            .map(AsRef::as_ref)
            .enumerate()
            .map(|(index, path)| {
                if path.is_empty() {
                    return -1;
                }
                let mut value = values[index];
                for prerequisite in path.iter().filter(|&&tech| tech != Tech(index)) {
                    value += values[prerequisite.0];
                }
                value / path.len() as i32
            })
            .collect();
        (values, goals)
    }

    pub(in crate::sim) fn manage_ai_research(&mut self, owner: usize) {
        if !self.is_ai_controlled(owner) || owner == BARBARIANS {
            return;
        }
        let (choice, want, current_want) = self.select_ai_research(owner);
        let current = self.players[owner].researching;
        if choice == current {
            return;
        }
        let researched = self.players[owner].research;
        let free = self.ai.memory.free_bulbs.get(&owner).copied().unwrap_or(0);
        let penalty = (researched - free).max(0);
        // daitech.c:dai_manage_tech compares the per-city gain with invested
        // bulbs, and refuses to abandon a project already near completion.
        if want - current_want > penalty
            && penalty.saturating_add(researched) <= self.target_cost(owner, current)
            && self.tech_available(owner, choice)
        {
            self.choose_research_tech(owner, choice, free);
        }
    }

    /// Total bulbs for every still-unknown advance on the path to `goal`.
    ///
    /// Advisors ask this for each city, unit kind and target in one pass, and
    /// each `target_cost` evaluates the requirement context. Within an advisor
    /// cache session technology, government and embassies are treated as
    /// frozen, as `counter_defender_request` already does, so the sum is
    /// memoized per (owner, goal).
    pub(in crate::sim) fn research_path_cost(&self, owner: usize, goal: Tech) -> i32 {
        let key = (owner, goal.0);
        let cache_enabled = self.ai.advisor_cache.active();
        if cache_enabled && let Some(cost) = self.ai.advisor_cache.memos().research_path_cost(key) {
            return cost;
        }
        let cost = self
            .shared_research_path(owner, goal)
            .iter()
            .copied()
            .map(|required| self.target_cost(owner, required))
            .sum();
        if cache_enabled {
            self.ai
                .advisor_cache
                .memos()
                .remember_research_path_cost(key, cost);
        }
        cost
    }

    pub(crate) fn has_contact(&self, owner: usize, other: usize) -> bool {
        owner != other
            && self
                .diplomacy
                .relations
                .get(&Self::relation_key(owner, other))
                .is_some_and(|relation| relation.first_contact.is_some())
    }

    pub(crate) fn map_tech_rate(&self) -> i32 {
        let area = self.tiles.len();
        [(60, 160), (80, 200), (100, 240), (130, 320)]
            .into_iter()
            .find(|&(side, _)| area <= side * side)
            .map_or(400, |(_, rate)| rate)
    }

    pub fn target_cost(&self, owner: usize, tech: Tech) -> i32 {
        self.technology_cost(owner, tech, false)
    }

    fn technology_cost(&self, owner: usize, tech: Tech, loss_value: bool) -> i32 {
        if !tech.is_researchable_advance() && tech != Tech::FUTURE {
            return 0;
        }
        let player = &self.players[owner];
        if tech != Tech::FUTURE && !loss_value && self.has_tech(owner, tech) {
            return 0;
        }
        let settings = campaign_research_settings();
        if settings.cost_style == crate::rules::engine_rules::ResearchCostStyle::Conquests {
            let tech_rate = f64::from(self.map_tech_rate());
            let tech_cost = if tech == Tech::FUTURE {
                300.0
            } else {
                f64::from(
                    tech.cost()
                        .expect("researchable C3 technology has a Conquests cost"),
                )
            };
            let alive_civs = (0..self.civilization_count)
                .filter(|&other| self.player_alive(other))
                .count()
                .max(1) as f64;
            let known_by_contacted = (0..self.civilization_count)
                .filter(|&other| {
                    other != owner
                        && self.player_alive(other)
                        && self.has_contact(owner, other)
                        && if tech == Tech::FUTURE {
                            self.players[other].future_techs > player.future_techs
                        } else {
                            self.has_tech(other, tech)
                        }
                })
                .count() as f64;
            let contact_factor = 1.0 - known_by_contacted / (alive_civs * 1.75);
            let difficulty_factor = self.ai_handicaps(owner).map_or(1.0, |handicaps| {
                f64::from(handicaps.ai_cost_percent) / 100.0
            });
            let cost = (tech_rate * tech_cost / 10.0) * contact_factor * difficulty_factor;
            return (cost.floor() as i32).max(1);
        }
        let base = match settings.cost_style {
            crate::rules::engine_rules::ResearchCostStyle::Linear => {
                if tech == Tech::FUTURE {
                    i64::from(settings.base_tech_cost)
                        * i64::from(
                            player
                                .known
                                .iter()
                                .filter(|known| known.is_researchable_advance())
                                .count() as i32
                                + player.future_techs
                                + 1,
                        )
                } else {
                    let requirement_count = tech
                        .linear_requirement_count()
                        .expect("researchable C3 technology has a Freeciv requirement count");
                    i64::from(settings.base_tech_cost)
                        .saturating_mul(i64::from(requirement_count))
                        .max(i64::from(settings.min_tech_cost))
                }
            }
            crate::rules::engine_rules::ResearchCostStyle::Conquests => unreachable!(),
        };

        // common/research.c::research_total_bulbs_required applies the
        // active Tech_Cost_Pct effect, embassy leakage, then sciencebox.
        let context = SimulationRequirementContext::for_player_at(self, owner, None)
            .with_government(player.government);
        let cost_percent = context.effect(EffectKind::TechCostPct);
        let mut cost = base as f64 * cost_percent as f64 / 100.0;
        if let Some(handicaps) = self.ai_handicaps(owner) {
            cost = cost * f64::from(handicaps.ai_cost_percent) / 100.0;
        }
        if settings.leakage_style == crate::rules::engine_rules::TechnologyLeakageStyle::Embassies
            && context.effect(EffectKind::TechLeakage) > 0
        {
            let mut alive = 0;
            let mut sources = 0;
            for other in 0..self.players.len() {
                if !self.player_alive(other) {
                    continue;
                }
                alive += 1;
                let knows = if tech == Tech::FUTURE {
                    self.players[other].future_techs > player.future_techs
                } else {
                    self.has_tech(other, tech)
                };
                if other != owner && knows && self.has_embassy(owner, other) {
                    sources += 1;
                }
            }
            if alive > 0 {
                let leak = cost * f64::from(sources) * f64::from(settings.tech_leak_percent)
                    / f64::from(alive)
                    / 100.0;
                cost = (cost - leak).max(0.0);
            }
        }
        cost = (cost * f64::from(settings.sciencebox_percent) / 100.0).max(1.0);
        cost as i32
    }

    /// Conquests research switching: forfeits accumulated bulbs (except
    /// `free_bulbs` overflow from a just-completed discovery) with no saved
    /// project carryover.
    pub(in crate::sim) fn choose_research_tech(
        &mut self,
        owner: usize,
        tech: Tech,
        free_bulbs: i32,
    ) {
        if !self.tech_available(owner, tech) {
            return;
        }
        let player = &mut self.players[owner];
        if player.researching == tech {
            return;
        }
        let investable = player.research.saturating_sub(free_bulbs);
        if investable > 0 {
            let loss =
                investable.saturating_mul(campaign_research_settings().tech_penalty_percent) / 100;
            player.research = player.research.saturating_sub(loss).max(0);
        }
        player.research_saved = 0;
        player.researching_saved = None;
        player.researching = tech;
    }

    pub(in crate::sim) fn apply_research_penalty(
        &mut self,
        owner: usize,
        tech: Tech,
        percent: i32,
    ) {
        let penalty = self.target_cost(owner, tech).saturating_mul(percent) / 100;
        self.players[owner].research = self.players[owner].research.saturating_sub(penalty);
        self.players[owner].researching_saved = None;
        self.players[owner].research_saved = 0;
    }

    pub fn technology_upkeep(&self, owner: usize) -> i32 {
        let player = &self.players[owner];
        let settings = campaign_research_settings();
        let known_cost: i64 = player
            .known
            .iter()
            .filter(|tech| tech.is_researchable_advance())
            .map(|tech| {
                let count = tech
                    .linear_requirement_count()
                    .expect("known C3 advance has a Freeciv requirement count");
                (i64::from(settings.base_tech_cost) * i64::from(count))
                    .max(i64::from(settings.min_tech_cost))
            })
            .sum();
        let future = i64::from(player.future_techs);
        let techs_researched = player
            .known
            .iter()
            .filter(|tech| tech.is_researchable_advance())
            .count() as i64
            + future
            + 1;
        let future_cost = if future > 0 {
            i64::from(settings.base_tech_cost)
                * (future * (2 * techs_researched + future + 1) + 2 * techs_researched)
                / 2
        } else {
            0
        };
        let cost_percent = self.player_effect(owner, EffectKind::TechCostPct);
        let free = self.player_effect(owner, EffectKind::TechUpkeepFree);
        let cities = match settings.upkeep_style {
            crate::rules::engine_rules::TechnologyUpkeepStyle::Cities => {
                self.cities
                    .iter()
                    .filter(|city| city.owner == owner)
                    .count() as f64
            }
        };
        let base = (known_cost + future_cost) as f64;
        let upkeep = base
            * (cost_percent as f64 / 100.0 + 1.0)
            * (f64::from(settings.sciencebox_percent) / 100.0)
            / f64::from(settings.upkeep_divider);
        ((upkeep - free as f64).max(0.0) * cities) as i32
    }

    pub(in crate::sim) fn apply_research_upkeep(&mut self, owner: usize, income: i32) {
        let upkeep = self.technology_upkeep(owner);
        self.players[owner].last_science = income - upkeep;
        self.trace.research_output(owner, self.turn, income, upkeep);
        self.players[owner].researching_saved = None;
        self.players[owner].research_saved = 0;
        self.players[owner].research += income - upkeep;
        let settings = campaign_research_settings();
        let forgiveness = settings.tech_loss_forgiveness_percent;
        let loss_threshold = -self
            .target_cost(owner, self.players[owner].researching)
            .saturating_mul(forgiveness)
            / 100;
        if self.players[owner].research >= 0
            || forgiveness < 0
            || self.players[owner].research >= loss_threshold
        {
            return;
        }
        let lost = if self.players[owner].future_techs > 0 {
            Some(Tech::FUTURE)
        } else {
            let known = &self.players[owner].known;
            let eligible: Vec<_> = Tech::all()
                .filter(|tech| {
                    known.contains(tech)
                        && (settings.tech_loss_allow_holes
                            || known.iter().all(|other| {
                                !other.catalog_prerequisites().unwrap_or(&[]).contains(tech)
                            }))
                })
                .collect();
            if eligible.is_empty() {
                None
            } else {
                Some(eligible[self.rand_below(eligible.len() as i32) as usize])
            }
        };
        let Some(tech) = lost else {
            return;
        };
        let restore_percent = campaign_research_settings().tech_loss_restore_percent;
        if restore_percent < 0 {
            self.players[owner].research = 0;
        } else {
            self.players[owner].research +=
                self.technology_cost(owner, tech, true) * restore_percent / 100;
        }
        if tech == Tech::FUTURE {
            self.players[owner].future_techs -= 1;
        } else {
            self.players[owner].known.retain(|&known| known != tech);
        }
        self.trace.technology_changed(
            self.turn,
            owner,
            tech,
            research_observation::TechnologyAction::Lost,
            research_observation::TechnologySource::Upkeep,
            None,
        );
        self.invalidate_stable_city_advice_for_owner(owner);
        self.players[owner].researching_saved = None;
        self.players[owner].research_saved = 0;
        if self.is_viewer(owner) {
            self.add_event(format!(
                "Insufficient science to maintain {}. The technology was lost.",
                tech.name()
            ));
        }
        if tech != Tech::FUTURE {
            self.handle_government_tech_loss(owner, tech);
        }
    }

    pub(in crate::sim) fn grant_cheapest_advance(&mut self, owner: usize) {
        let available: Vec<_> = Tech::all()
            .filter(|&tech| self.tech_available(owner, tech))
            .collect();
        let advance = match campaign_research_settings().free_technology_style {
            crate::rules::engine_rules::FreeTechnologyStyle::Cheapest => {
                if let Some(cost) = available
                    .iter()
                    .map(|&tech| self.target_cost(owner, tech))
                    .min()
                {
                    let cheapest: Vec<_> = available
                        .into_iter()
                        .filter(|&tech| self.target_cost(owner, tech) == cost)
                        .collect();
                    cheapest[self.rand_below(cheapest.len() as i32) as usize]
                } else {
                    Tech::FUTURE
                }
            }
        };
        self.grant_free_advance(owner, advance);
    }

    /// Gives `owner` a free `advance` and moves research on if it was the
    /// current project.
    fn grant_free_advance(&mut self, owner: usize, advance: Tech) {
        self.discover_with_source(
            owner,
            advance,
            research_observation::TechnologySource::FreeAdvance,
            None,
        );
        if self.players[owner].researching == advance {
            let free = self.players[owner].research;
            let next = self.choose_research_target(owner);
            self.choose_research_tech(owner, next, free);
        }
    }

    #[cfg(test)]
    pub(in crate::sim) fn discover(&mut self, owner: usize, tech: Tech) {
        self.discover_with_source(
            owner,
            tech,
            research_observation::TechnologySource::Unspecified,
            None,
        );
    }

    pub(in crate::sim) fn discover_with_source(
        &mut self,
        owner: usize,
        tech: Tech,
        source: research_observation::TechnologySource,
        other_owner: Option<usize>,
    ) {
        if !tech.is_researchable_advance() && tech != Tech::FUTURE {
            return;
        }
        self.invalidate_stable_city_advice_for_owner(owner);
        let era_before = self.research_era(owner);
        let was_researching = self.players[owner].researching == tech;
        // techtools.c:found_new_tech keeps a finished project's overflow free
        // to put into any advance this turn, for every research owner.
        if was_researching {
            self.ai
                .memory
                .free_bulbs
                .insert(owner, self.players[owner].research);
        }
        // `server/techtools.c::tech_researched` forgets the one suspended
        // project after any newly discovered technology.
        self.players[owner].researching_saved = None;
        self.players[owner].research_saved = 0;
        let newly_known = tech == Tech::FUTURE || !self.players[owner].known.contains(&tech);
        let obsoleted = if newly_known && self.is_viewer(owner) {
            self.wonders_obsoleted_by(owner, tech)
        } else {
            Vec::new()
        };
        if newly_known && self.is_viewer(owner) {
            use research_observation::TechnologySource as Source;
            if matches!(
                source,
                Source::Trade
                    | Source::Conquest
                    | Source::FreeAdvance
                    | Source::FirstDiscoveryBonus
            ) {
                self.advances_gained_for_human
                    .push(crate::sim::GainedAdvance {
                        tech,
                        from: other_owner.into_iter().collect(),
                    });
            }
        }
        if newly_known {
            self.trace.technology_changed(
                self.turn,
                owner,
                tech,
                research_observation::TechnologyAction::Acquired,
                source,
                other_owner,
            );
        }
        if tech == Tech::FUTURE {
            self.players[owner].future_techs += 1;
        } else {
            self.players[owner].known.push(tech);
            if !self.global_advances.contains(&tech) {
                self.global_advances.push(tech);
            }
            if tech == Tech::STEAM_POWER {
                let centers: Vec<_> = self
                    .cities
                    .iter()
                    .filter(|city| city.owner == owner)
                    .map(|city| (city.x, city.y))
                    .collect();
                for (x, y) in centers {
                    self.tile_mut(x, y).railroad = true;
                }
            }
        }
        if self.is_viewer(owner) {
            self.add_contextual_notification(
                format!("Research complete: {}.", tech.name()),
                notifications::NotificationCategory::Research,
                notifications::NotificationPriority::Important,
                None,
                None,
            );
            // Civ III's SUMMARY_WONDER_OBSOLETE.
            for wonder in obsoleted {
                self.add_contextual_notification(
                    format!(
                        "The discovery of {} has rendered {} obsolete.",
                        tech.name(),
                        wonder.data().name
                    ),
                    notifications::NotificationCategory::Research,
                    notifications::NotificationPriority::Routine,
                    None,
                    None,
                );
                self.in_script_words(
                    "SUMMARY_WONDER_OBSOLETE",
                    &[
                        ("$TECH0", tech.name().to_owned()),
                        ("$WONDER1", wonder.data().name.to_owned()),
                    ],
                );
            }
        }
        // techtools.c:found_new_tech clears a completed goal for every
        // research owner, regardless of whether the discovery was the
        // current project or a gift/trade.
        if self.players[owner].research_goal == tech {
            self.players[owner].research_goal = Tech::UNSET;
        }
        if self.is_ai_controlled(owner) && was_researching {
            let free = self.ai.memory.free_bulbs.get(&owner).copied().unwrap_or(0);
            let next = self.post_discovery_ai_target(owner);
            self.choose_research_tech(owner, next, free);
        }
        self.grant_scientific_era_advance(owner, era_before);
    }

    /// Our wonders that learning `tech` makes obsolete, each named once.
    fn wonders_obsoleted_by(&self, owner: usize, tech: Tech) -> Vec<crate::sim::Building> {
        let mut obsoleted = Vec::new();
        for city in self.cities.iter().filter(|city| city.owner == owner) {
            for &building in &city.buildings {
                let wonder = matches!(
                    building.data().genus,
                    crate::rules::Genus::GreatWonder | crate::rules::Genus::SmallWonder
                );
                if wonder
                    && !obsoleted.contains(&building)
                    && !self.building_is_obsolete(city, building, None)
                    && self.building_is_obsolete(city, building, Some(tech))
                {
                    obsoleted.push(building);
                }
            }
        }
        obsoleted
    }

    /// Civ III: a Scientific civilization "receives a free Civilization
    /// Advance at the start of every era" (Conquests Civilopedia
    /// `GCON_Strengths`). Which advance follows community testing (owner
    /// decision 2026-12-10; CivFanatics "How 'Random' free Tech advances are
    /// determined for scientific civilizations"): an even random pick among
    /// the new era's first-tier advances, those needing nothing from that era;
    /// failing those, among its other available advances.
    fn grant_scientific_era_advance(&mut self, owner: usize, era_before: TechEra) {
        let era = self.research_era(owner);
        if era <= era_before
            || !self
                .ai_civilization(owner)
                .is_some_and(|civ| civ.scientific)
        {
            return;
        }
        if self.is_viewer(owner) {
            self.add_contextual_notification(
                format!(
                    "A new era, the {}: our scientists make a free discovery.",
                    era.name()
                ),
                notifications::NotificationCategory::Research,
                notifications::NotificationPriority::Important,
                None,
                None,
            );
        }
        let available: Vec<_> = Tech::all()
            .filter(|&tech| tech.era() == era && self.tech_available(owner, tech))
            .collect();
        let first_tier: Vec<_> = available
            .iter()
            .copied()
            .filter(|tech| {
                tech.catalog_prerequisites()
                    .unwrap_or(&[])
                    .iter()
                    .all(|req| req.era() < era)
            })
            .collect();
        let pool = if first_tier.is_empty() {
            available
        } else {
            first_tier
        };
        if pool.is_empty() {
            self.grant_cheapest_advance(owner);
        } else {
            let advance = pool[self.rand_below(pool.len() as i32) as usize];
            self.grant_free_advance(owner, advance);
        }
    }

    fn post_discovery_ai_target(&mut self, owner: usize) -> Tech {
        let goal = self.players[owner].research_goal;
        if goal.data().is_some() {
            // common/tech.c advance_req_iter traverses the first prerequisite
            // immediately and queues additional branches in encounter order.
            let mut pending = vec![goal];
            let mut done = Vec::new();
            let mut index = 0;
            while index < pending.len() {
                let tech = pending[index];
                if self.tech_available(owner, tech) {
                    return tech;
                }
                let mut first = true;
                for &req in tech.catalog_prerequisites().unwrap_or(&[]) {
                    if !done.contains(&req) {
                        done.push(req);
                        if first {
                            pending[index] = req;
                            first = false;
                        } else {
                            pending.push(req);
                        }
                    }
                }
                if first {
                    index += 1;
                }
            }
        }
        // techtools.c:pick_random_tech uses reservoir sampling in advance-ID
        // order, including the first random draw with a bound of one.
        let mut choice = Tech::FUTURE;
        let mut count = 0;
        for tech in Tech::all() {
            if self.tech_available(owner, tech) {
                count += 1;
                if self.rand_below(count) == 0 {
                    choice = tech;
                }
            }
        }
        choice
    }

    /// Whether researching `tech` now would be a world first: it is an actual
    /// advance that no nation knows and that was never discovered before
    /// (`global_advances` is the history, so a technology that upkeep made its
    /// last owner forget is not a world first). Judged before the discovery.
    pub(in crate::sim) fn is_world_first_discovery(&self, tech: Tech) -> bool {
        tech.is_researchable_advance()
            && !self.global_advances.contains(&tech)
            && self
                .players
                .iter()
                .all(|player| !player.known.contains(&tech))
    }

    pub(in crate::sim) fn apply_great_library(&mut self, owner: usize) {
        if owner >= self.civilization_count
            || !self.player_alive(owner)
            || self.has_tech(owner, Tech::EDUCATION)
            || !self.has_active_wonder(owner, crate::sim::Building::GREAT_LIBRARY)
        {
            return;
        }
        let granted: Vec<Tech> = Tech::all()
            .filter(|&tech| {
                tech.is_researchable_advance()
                    && !self.has_tech(owner, tech)
                    && (0..self.civilization_count)
                        .filter(|&other| {
                            other != owner
                                && self.player_alive(other)
                                && self.has_contact(owner, other)
                                && self.has_tech(other, tech)
                        })
                        .count()
                        >= 2
            })
            .collect();
        for tech in granted {
            let was_researching = self.players[owner].researching == tech;
            let sources: Vec<usize> = (0..self.civilization_count)
                .filter(|&other| {
                    other != owner
                        && self.player_alive(other)
                        && self.has_contact(owner, other)
                        && self.has_tech(other, tech)
                })
                .take(2)
                .collect();
            self.discover_with_source(
                owner,
                tech,
                research_observation::TechnologySource::FreeAdvance,
                None,
            );
            // Civ III names the two civilizations the Great Library learned
            // it from (`TECH_ACQUIRED_TWO_SOURCES`).
            let ours = self.is_viewer(owner);
            if let Some(gained) = self.advances_gained_for_human.last_mut()
                && gained.tech == tech
                && ours
            {
                gained.from = sources;
            }
            if was_researching && !self.is_ai_controlled(owner) {
                let free = self.players[owner].research;
                let next = self.choose_research_target(owner);
                self.choose_research_tech(owner, next, free);
            }
        }
    }

    pub(in crate::sim) fn resolve_research_turn(&mut self, owner: usize, science: i32) {
        self.apply_great_library(owner);
        self.apply_research_upkeep(owner, science);
        loop {
            let current = self.players[owner].researching;
            let cost = self.target_cost(owner, current);
            if self.players[owner].research < cost {
                break;
            }
            self.players[owner].research -= cost;
            let first_bonus = current
                .data()
                .is_some_and(|advance| advance.first_discovery_bonus)
                && self
                    .players
                    .iter()
                    .all(|player| !player.known.contains(&current));
            // Judged before the discovery: only the first nation in the world
            // to research a technology can earn a Scientific Great Leader.
            let first_in_world = self.is_world_first_discovery(current);
            self.discover_with_source(
                owner,
                current,
                research_observation::TechnologySource::Research,
                None,
            );
            if first_in_world {
                self.roll_scientific_leader(owner, current);
            }
            if first_bonus {
                let bonus = self.choose_research_target(owner);
                if bonus != Tech::FUTURE {
                    self.discover_with_source(
                        owner,
                        bonus,
                        research_observation::TechnologySource::FirstDiscoveryBonus,
                        None,
                    );
                }
            }
            if !self.is_ai_controlled(owner) {
                let free = self.players[owner].research;
                let next = self.choose_research_target(owner);
                self.choose_research_tech(owner, next, free);
            }
        }
    }
}

#[cfg(test)]
mod tests;
