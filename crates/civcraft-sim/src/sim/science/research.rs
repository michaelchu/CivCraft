//! Technology availability, cost, and research progression.

mod cache;
mod valuation;
pub(in crate::sim) use cache::ResearchCache;

use crate::rules::TechEra;
use crate::rules::engine_rules::ResearchRulesetSettings;
use crate::rules::game_rules::{CIV3_FUTURE_TECH_COST, Civ3WorldSize};
use crate::sim::{Resource, Simulation, Tech, UnitKind, notifications, research_observation};

pub(in crate::sim) fn campaign_research_settings() -> &'static ResearchRulesetSettings {
    &ResearchRulesetSettings::CAMPAIGN
}

/// Conquests' limits on the turns of science an advance takes (BIQ `GAME`).
pub(in crate::sim) const MIN_RESEARCH_TURNS: i32 = 4;
const MAX_RESEARCH_TURNS: i32 = 50;

/// Turns of science behind a prepared project with `progress` beakers, so
/// that the next turn may finish it.
pub(in crate::sim) fn turns_behind(progress: i32) -> i32 {
    if progress > 0 {
        MIN_RESEARCH_TURNS - 1
    } else {
        0
    }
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
        if self.is_classic(owner) && goal != Tech::UNSET {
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

    /// Sets the long-range research goal; the AI research choice writes it
    /// through here (agents may not assign player fields directly).
    pub(in crate::sim) fn set_research_goal(&mut self, owner: usize, goal: Tech) {
        self.players[owner].research_goal = goal;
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
        Civ3WorldSize::closest_to_area(self.tiles.len()).tech_rate
    }

    /// Conquests' price of `tech` in beakers, with the original's truncations
    /// in its order. A person pays the standard price times 10 over the
    /// difficulty's cost factor; a computer seat pays the standard price at
    /// every level. Every living nation met that knows the advance lowers it.
    pub fn target_cost(&self, owner: usize, tech: Tech) -> i32 {
        if !tech.is_researchable_advance() && tech != Tech::FUTURE {
            return 0;
        }
        if tech != Tech::FUTURE && self.has_tech(owner, tech) {
            return 0;
        }
        // The cost factor is 20 at Chieftain down to 4 at Sid; a discount to
        // the human below Regent was never given, hence the cap of 10.
        let cost_factor = (self.game_rules.difficulty.handicaps().ai_cost_percent / 10).min(10);
        let payer_factor = if self.ai_handicaps(owner).is_some() {
            cost_factor
        } else {
            10
        };
        if tech == Tech::FUTURE {
            return (CIV3_FUTURE_TECH_COST * payer_factor * self.map_tech_rate()
                / (10 * cost_factor))
                .max(1);
        }
        self.advance_cost(owner, tech, payer_factor).0
    }

    // The trade and village evaluator always passes the human numerator.
    fn advance_cost(&self, owner: usize, tech: Tech, payer_factor: i32) -> (i32, i32) {
        let cost_factor = (self.game_rules.difficulty.handicaps().ai_cost_percent / 10).min(10);
        let cost = tech
            .cost()
            .expect("researchable C3 technology has a Conquests cost");
        let living = (0..self.civilization_count)
            .filter(|&other| self.player_alive(other))
            .count()
            .max(1) as i32;
        let known = (0..self.civilization_count)
            .filter(|&other| {
                other != owner
                    && self.player_alive(other)
                    && self.has_contact(owner, other)
                    && self.has_tech(other, tech)
            })
            .count() as i32;
        let nations = 7 * living / 4;
        let scaled = (nations - known) * cost * payer_factor / nations;
        (
            (scaled * self.map_tech_rate() / (10 * cost_factor)).max(1),
            known,
        )
    }

    /// Turns until `owner` learns `tech` with `science` beakers a turn, for
    /// every screen and forecast; `None` with no science. Only the project
    /// under way has progress: switching to another starts from nothing.
    pub(crate) fn research_turns_left(
        &self,
        owner: usize,
        tech: Tech,
        science: i32,
    ) -> Option<i32> {
        if science <= 0 {
            return None;
        }
        let player = &self.players[owner];
        let (stored, turns) = if player.researching == tech {
            (player.research, player.research_turns)
        } else {
            (0, 0)
        };
        let missing = (self.target_cost(owner, tech) - stored).max(0);
        let turns_to_pay = (missing + science - 1) / science;
        Some(
            turns_to_pay
                .max(MIN_RESEARCH_TURNS - turns)
                .min(MAX_RESEARCH_TURNS - turns)
                .max(1),
        )
    }

    /// Conquests: taking up another project loses the beakers and the turns
    /// put into the last one; choosing the same project again keeps them.
    pub(in crate::sim) fn choose_research_tech(&mut self, owner: usize, tech: Tech) {
        if !self.tech_available(owner, tech) || self.players[owner].researching == tech {
            return;
        }
        self.players[owner].researching = tech;
        self.reset_research_progress(owner);
    }

    fn reset_research_progress(&mut self, owner: usize) {
        self.players[owner].research = 0;
        self.players[owner].research_turns = 0;
    }

    pub(in crate::sim) fn apply_research_penalty(
        &mut self,
        owner: usize,
        tech: Tech,
        percent: i32,
    ) {
        let penalty = self.target_cost(owner, tech).saturating_mul(percent) / 100;
        self.players[owner].research = self.players[owner].research.saturating_sub(penalty);
    }

    /// Civ III has no technology upkeep: a turn's gross science all goes to
    /// the current advance. A turn without science does not count towards the
    /// project's turns.
    pub(in crate::sim) fn apply_research_income(&mut self, owner: usize, income: i32) {
        self.players[owner].last_science = income;
        self.trace.research_output(owner, self.turn, income);
        if income > 0 {
            self.players[owner].research += income;
            self.players[owner].research_turns += 1;
        }
    }

    /// The Theory of Evolution (`0x4b45e1`): the advance under research, or
    /// the next one after it in the technology list that can be researched.
    pub(in crate::sim) fn grant_current_advance(&mut self, owner: usize) {
        let current = self.players[owner].researching;
        let techs = || Tech::all().filter(|tech| tech.is_researchable_advance());
        if let Some(advance) = techs()
            .filter(|tech| tech.0 >= current.0)
            .chain(techs().filter(|tech| tech.0 < current.0))
            .find(|&tech| self.tech_available(owner, tech))
        {
            self.grant_free_advance(owner, advance);
        }
    }

    fn grant_cheapest_advance(&mut self, owner: usize) {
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
            let next = self.next_research_target(owner);
            self.choose_research_tech(owner, next);
        }
    }

    /// One turn of science that completes the current project.
    #[cfg(test)]
    pub(in crate::sim) fn finish_research(&mut self, owner: usize) {
        self.players[owner].research_turns = MIN_RESEARCH_TURNS - 1;
        let cost = self.target_cost(owner, self.players[owner].researching);
        self.resolve_research_turn(owner, cost.max(1));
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
                for index in 0..self.cities.len() {
                    if self.cities[index].owner == owner {
                        self.lay_city_road(index);
                    }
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
        if self.is_classic(owner) && was_researching {
            let next = self.post_discovery_ai_target(owner);
            self.choose_research_tech(owner, next);
        }
        self.check_barbarian_uprising(owner, era_before);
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
    /// (`global_advances` is the history, so a technology its last owner
    /// lost is not a world first). Judged before the discovery.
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
        // 0x56e4f0 walks the list once, and an advance must be one the owner
        // could research now: of an era it has reached, prerequisites known.
        for tech in Tech::all().filter(|tech| tech.is_researchable_advance()) {
            if !self.tech_available(owner, tech) {
                continue;
            }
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
            if sources.len() < 2 {
                continue;
            }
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
            if was_researching && !self.is_classic(owner) {
                let next = self.next_research_target(owner);
                self.choose_research_tech(owner, next);
            }
        }
    }

    /// The computer's own pick for a first-discovery free advance (its usual
    /// research target); nothing is granted when only future technology is left.
    pub(in crate::sim) fn grant_first_discovery_bonus(&mut self, owner: usize) {
        let bonus = self.choose_research_target(owner);
        self.give_first_discovery_advance(owner, bonus);
    }

    fn give_first_discovery_advance(&mut self, owner: usize, bonus: Tech) {
        if bonus != Tech::FUTURE {
            self.discover_with_source(
                owner,
                bonus,
                research_observation::TechnologySource::FirstDiscoveryBonus,
                None,
            );
        }
    }

    /// Advances `owner` could take as a free advance now: those available in
    /// `era`, or, when that era has none, any available advance.
    fn free_advance_choices_in(&self, owner: usize, era: TechEra) -> Vec<Tech> {
        let available: Vec<_> = Tech::all()
            .filter(|&tech| tech.is_researchable_advance() && self.tech_available(owner, tech))
            .collect();
        let in_era: Vec<_> = available
            .iter()
            .copied()
            .filter(|tech| tech.era() == era)
            .collect();
        if in_era.is_empty() { available } else { in_era }
    }

    /// The advances `owner` may choose between for a pending first-discovery
    /// free advance; empty when none is pending.
    pub fn free_advance_choices(&self, owner: usize) -> Vec<Tech> {
        self.players
            .get(owner)
            .and_then(|player| player.pending_free_advance)
            .map(|discovered| self.free_advance_choices_in(owner, discovered.era()))
            .unwrap_or_default()
    }

    /// Takes a pending free advance; false when `tech` is not among the choices.
    pub(in crate::sim) fn choose_free_advance(&mut self, owner: usize, tech: Tech) -> bool {
        if !self.free_advance_choices(owner).contains(&tech) {
            return false;
        }
        self.players[owner].pending_free_advance = None;
        let was_researching = self.players[owner].researching == tech;
        self.give_first_discovery_advance(owner, tech);
        if was_researching {
            let next = self.next_research_target(owner);
            self.choose_research_tech(owner, next);
        }
        true
    }

    /// The advance `owner` researches once its current project is done or
    /// taken away: a computer seat's brain picks; anyone else gets the
    /// generic pick (`choose_research_target`). An agent seat's research goal
    /// (`Command::Research`) is its standing order, so the next step towards
    /// it comes first, as it does for a person; its brain is asked only when
    /// there is no goal or the goal is reached.
    pub(in crate::sim) fn next_research_target(&mut self, owner: usize) -> Tech {
        if self.is_agent(owner) {
            let goal = self.players[owner].research_goal;
            if let Some(step) = self.shared_research_path(owner, goal).first().copied() {
                return step;
            }
        }
        match self.brain(owner) {
            Some(brain) => brain.choose_research(self, owner),
            None => self.choose_research_target(owner),
        }
    }

    pub(in crate::sim) fn resolve_research_turn(&mut self, owner: usize, science: i32) {
        // A choice left unmade through a whole turn (no one at the keyboard,
        // as in a headless run) is made the way the computer would. An agent
        // seat's brain settles its own: it takes the pending choice, so the
        // choice stays pending until then. Any other brain grants whether or
        // not a choice is pending, so it is cleared first.
        if self.players[owner].pending_free_advance.is_some() {
            // An agent's choice with nothing left to choose from is dropped.
            if !self.is_agent(owner) || self.free_advance_choices(owner).is_empty() {
                self.players[owner].pending_free_advance = None;
            }
            match self.brain(owner) {
                Some(brain) => brain.choose_free_advance(self, owner),
                None => self.grant_first_discovery_bonus(owner),
            }
        }
        self.apply_great_library(owner);
        self.apply_research_income(owner, science);
        let current = self.players[owner].researching;
        let turns = self.players[owner].research_turns;
        // Conquests: an advance takes at least 4 turns and at most 50, at
        // most one is learned a turn, and what is left over is lost.
        if science <= 0
            || turns < MIN_RESEARCH_TURNS
            || (self.players[owner].research < self.target_cost(owner, current)
                && turns < MAX_RESEARCH_TURNS)
        {
            return;
        }
        self.reset_research_progress(owner);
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
            let choosable = !self
                .free_advance_choices_in(owner, current.era())
                .is_empty();
            // The person picks among the era's available advances
            // (owner decision 2026-12-11); so does an agent seat.
            let asked = (self.is_human_controlled(owner) || self.is_agent(owner)) && choosable;
            if asked {
                self.players[owner].pending_free_advance = Some(current);
            }
            match self.brain(owner) {
                // The classic brain grants its own pick; an agent's
                // brain takes the pending choice.
                Some(brain) => brain.choose_free_advance(self, owner),
                None if asked => {}
                None => self.grant_first_discovery_bonus(owner),
            }
        }
        if !self.is_classic(owner) {
            let next = self.next_research_target(owner);
            self.choose_research_tech(owner, next);
        }
    }
}

#[cfg(test)]
mod tests;
