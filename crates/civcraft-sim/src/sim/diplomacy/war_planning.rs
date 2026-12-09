//! AI planning for declaring, preparing, and conducting wars.

#[cfg(test)]
use super::super::Terrain;
use super::super::{City, EIGHT_WAY_DIRS, Government, UnitKind, UnitState};
use super::{
    BARBARIANS, HUMAN, Simulation, Unit, WarObjective, WarObjectiveKind, WarPlan, WarReason,
    aggression_war_threshold,
};
use crate::sim::normal_paths::{GotoTask, NormalPaths};
use std::collections::{HashMap, HashSet};

const BEHAVIOR_READINESS_TIMEOUT: u16 = 4;

impl WarReason {
    fn requires_readiness(self) -> bool {
        matches!(self, Self::Hatred | Self::Excuse | Self::Spoils)
    }

    fn readiness_timeout(self) -> Option<u16> {
        matches!(self, Self::Behavior).then_some(BEHAVIOR_READINESS_TIMEOUT)
    }
}

impl Simulation {
    pub(in crate::sim) fn is_naval_assault_transport(kind: UnitKind) -> bool {
        matches!(
            kind,
            UnitKind::Galley | UnitKind::Caravel | UnitKind::Galleon | UnitKind::Transport
        )
    }

    pub(in crate::sim) fn buildable_naval_transport_kind(&self, city: &City) -> Option<UnitKind> {
        [
            UnitKind::Transport,
            UnitKind::Galleon,
            UnitKind::Caravel,
            UnitKind::Galley,
        ]
        .into_iter()
        .filter(|&kind| self.unit_buildable(city, kind) && self.naval_city_access(city, kind))
        .max_by_key(|&kind| (kind.transport_capacity(), kind.stats().moves))
    }

    pub(in crate::sim) fn available_naval_transport_kind(
        &self,
        owner: usize,
        city: &City,
    ) -> Option<UnitKind> {
        self.units_owned_by(owner)
            .filter(|unit| {
                Self::is_naval_assault_transport(unit.kind)
                    && self.naval_city_access(city, unit.kind)
            })
            .map(|unit| unit.kind)
            .max_by_key(|&kind| (kind.transport_capacity(), kind.stats().moves))
            .or_else(|| self.buildable_naval_transport_kind(city))
    }

    pub(in crate::sim) fn ai_war_plan_is_obligated(&self, owner: usize, target: usize) -> bool {
        self.ai
            .memory
            .war_plans
            .get(&(owner, target))
            .is_some_and(|plan| plan.countdown >= 0 && !plan.reason.requires_readiness())
    }

    fn valid_war_objective(&self, owner: usize, target: usize, objective: WarObjective) -> bool {
        let Some(home) = self
            .city_by_id(objective.muster_city)
            .filter(|city| city.owner == owner)
        else {
            return false;
        };
        if self
            .city_by_id(objective.city)
            .is_none_or(|city| city.owner != target)
            || !(0..self.map_wrap.height()).contains(&objective.staging.1)
        {
            return false;
        }
        match objective.kind {
            WarObjectiveKind::Land => self.land_war_staging_allowed(owner, objective.staging),
            WarObjectiveKind::Naval => {
                self.available_naval_transport_kind(owner, home).is_some()
                    && (objective.staging == (home.x, home.y)
                        || (self
                            .city_at_cached(objective.staging.0, objective.staging.1)
                            .is_none()
                            && self
                                .tile(objective.staging.0, objective.staging.1)
                                .terrain
                                .is_water()
                            && self
                                .tile(objective.staging.0, objective.staging.1)
                                .owner
                                .is_none_or(|controller| {
                                    controller == owner || self.allied(owner, controller)
                                })))
            }
        }
    }

    fn land_war_staging_allowed(&self, owner: usize, (x, y): (i32, i32)) -> bool {
        self.city_at_cached(x, y).is_none()
            && self.pf_native_tile(UnitKind::Warrior, x, y)
            && self
                .tile(x, y)
                .owner
                .is_none_or(|controller| self.allied(owner, controller))
    }

    fn choose_land_war_objective(
        &self,
        owner: usize,
        target: usize,
        continents: &[usize],
    ) -> Option<WarObjective> {
        let _profile = self.trace.profiler().scope("war_objective.land");
        let mut candidates = Vec::new();
        for city in self.cities_owned_by(target) {
            if !self.tile(city.x, city.y).known_by[owner] {
                continue;
            }
            let continent = continents[self.map_wrap.index(city.x, city.y)];
            let mut homes = self
                .cities_owned_by(owner)
                .filter(|home| continents[self.map_wrap.index(home.x, home.y)] == continent)
                .peekable();
            if homes.peek().is_none() {
                continue;
            }
            let staging: Vec<_> = self
                .map_wrap
                .tiles_within_steps(city.x, city.y, 3)
                .into_iter()
                .filter(|&(x, y, _)| {
                    self.tile(x, y).known_by[owner]
                        && continents[self.map_wrap.index(x, y)] == continent
                        && self.land_war_staging_allowed(owner, (x, y))
                })
                .collect();
            for home in homes {
                let distance = self.map_distance(home.x, home.y, city.x, city.y);
                for &(x, y, remaining) in &staging {
                    let objective = WarObjective {
                        city: city.id,
                        muster_city: home.id,
                        staging: (x, y),
                        kind: WarObjectiveKind::Land,
                    };
                    let approach = self.map_distance(home.x, home.y, x, y);
                    candidates.push((
                        (
                            distance,
                            approach + remaining,
                            remaining,
                            city.id,
                            home.id,
                            x,
                            y,
                        ),
                        objective,
                    ));
                }
            }
        }
        candidates.sort_unstable_by_key(|&(key, _)| key);
        let mut exhausted: HashMap<u32, Vec<bool>> = HashMap::new();
        let mut rejected_goals = HashSet::new();
        candidates
            .into_iter()
            .find_map(|((_, _, _, _, home, x, y), objective)| {
                let goal = self.map_wrap.index(x, y);
                if let Some(reachable) = exhausted.get(&home) {
                    self.trace
                        .count_operation("war_objective.land.exhausted_map_hits", 1);
                    return reachable[goal].then_some(objective);
                }
                if !rejected_goals.insert((home, goal)) {
                    return None;
                }
                let home = self.city_by_id(home)?;
                let probe = self.make_unit(0, owner, UnitKind::Warrior, home.x, home.y);
                self.trace.count_operation("war_objective.land.searches", 1);
                let (reached, reachable) =
                    NormalPaths::probe_goto_reachability(self, &probe, (x, y));
                if let Some(reachable) = reachable {
                    self.trace
                        .count_operation("war_objective.land.exhausted_maps", 1);
                    exhausted.insert(home.id, reachable);
                }
                reached.then_some(objective)
            })
    }

    fn choose_naval_war_objective(
        &self,
        owner: usize,
        target: usize,
        continents: &[usize],
    ) -> Option<WarObjective> {
        let _profile = self.trace.profiler().scope("war_objective.naval");
        type NavalObjectiveKey = (u8, i32, i32, u32, u32, i32, i32);
        let mut best: Option<(NavalObjectiveKey, WarObjective)> = None;
        for home in self.cities_owned_by(owner) {
            let Some(transport_kind) = self.available_naval_transport_kind(owner, home) else {
                continue;
            };
            let home_continent = continents[self.map_wrap.index(home.x, home.y)];
            let probe = self.make_unit(0, owner, transport_kind, home.x, home.y);
            let mut peace_routes = None;
            let mut attack_routes = None;

            for city in self.cities_owned_by(target) {
                if !self.tile(city.x, city.y).known_by[owner] {
                    continue;
                }
                let city_continent = continents[self.map_wrap.index(city.x, city.y)];
                if city_continent == home_continent {
                    continue;
                }
                let mut found_forward = false;
                let mut water_candidates = Vec::new();
                for (x, y, dist) in self.map_wrap.tiles_within_steps(city.x, city.y, 4) {
                    if dist == 0 || !self.tile(x, y).known_by[owner] {
                        continue;
                    }
                    let objective = WarObjective {
                        city: city.id,
                        muster_city: home.id,
                        staging: (x, y),
                        kind: WarObjectiveKind::Naval,
                    };
                    if !self.valid_war_objective(owner, target, objective) {
                        continue;
                    }
                    let near_landing =
                        self.map_wrap
                            .tiles_within_steps(x, y, 2)
                            .into_iter()
                            .any(|(lx, ly, _)| {
                                self.pf_native_tile(UnitKind::Warrior, lx, ly)
                                    && continents[self.map_wrap.index(lx, ly)] == city_continent
                                    && self.map_distance(lx, ly, city.x, city.y) <= 2
                            });
                    if near_landing {
                        water_candidates.push((dist, x, y, objective));
                    }
                }
                water_candidates.sort_unstable_by_key(|&(dist, x, y, _)| (dist, x, y));
                for (dist, x, y, objective) in water_candidates {
                    let routes = peace_routes
                        .get_or_insert_with(|| NormalPaths::goto_map(self, &probe, GotoTask::None));
                    if let Some(turns) = routes.position_turn_astar(self, x, y) {
                        let key = (0, turns, dist, city.id, home.id, x, y);
                        if best.is_none_or(|(best_key, _)| key < best_key) {
                            best = Some((key, objective));
                        }
                        found_forward = true;
                        break;
                    }
                }
                if !found_forward {
                    let mut coastal_water = Vec::new();
                    for (x, y, dist) in self.map_wrap.tiles_within_steps(city.x, city.y, 3) {
                        if dist == 0
                            || !self.tile(x, y).known_by[owner]
                            || !self.tile(x, y).terrain.is_water()
                        {
                            continue;
                        }
                        let adjacent_landing = EIGHT_WAY_DIRS.into_iter().any(|(dx, dy)| {
                            self.map_wrap
                                .eight_way_offset(x, y, dx, dy)
                                .is_some_and(|(lx, ly)| {
                                    self.pf_native_tile(UnitKind::Warrior, lx, ly)
                                        && continents[self.map_wrap.index(lx, ly)] == city_continent
                                        && self.map_distance(lx, ly, city.x, city.y) <= 2
                                })
                        });
                        if adjacent_landing {
                            coastal_water.push((dist, x, y));
                        }
                    }
                    coastal_water.sort_unstable();
                    for (dist, x, y) in coastal_water {
                        let routes = attack_routes.get_or_insert_with(|| {
                            NormalPaths::goto_map(self, &probe, GotoTask::Attack)
                        });
                        if let Some(turns) = routes.position_turn_astar(self, x, y) {
                            let objective = WarObjective {
                                city: city.id,
                                muster_city: home.id,
                                staging: (home.x, home.y),
                                kind: WarObjectiveKind::Naval,
                            };
                            if self.valid_war_objective(owner, target, objective) {
                                let key = (1, turns, dist, city.id, home.id, home.x, home.y);
                                if best.is_none_or(|(best_key, _)| key < best_key) {
                                    best = Some((key, objective));
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
        best.map(|(_, objective)| objective)
    }

    fn choose_war_objective(&self, owner: usize, target: usize) -> Option<WarObjective> {
        // No game state changes during objective selection. Share tile
        // occupancy, action and ZOC facts across probes for this objective.
        let owns_cache = !self.ai.advisor_cache.active();
        if owns_cache {
            self.begin_ai_advisor_cache();
        }
        let continents = self.continent_labels();
        let objective = self
            .choose_land_war_objective(owner, target, &continents)
            .or_else(|| self.choose_naval_war_objective(owner, target, &continents));
        if owns_cache {
            self.end_ai_advisor_cache();
        }
        objective
    }

    pub fn coordinated_war_objective(&self, owner: usize) -> Option<WarObjective> {
        let mut optional_preparation = None;
        self.ai
            .memory
            .war_plans
            .iter()
            .filter_map(|(&(planner, target), plan)| {
                if planner != owner {
                    return None;
                }
                let objective = plan.objective?;
                let at_war = self.at_war(owner, target);
                if !at_war
                    && (plan.countdown < 0
                        || plan.reason.requires_readiness()
                            && !*optional_preparation.get_or_insert_with(|| {
                                self.strategic_priorities(owner)
                                    .can_start_optional_war(self.game_rules.aggression.extra_wars())
                            }))
                {
                    return None;
                }
                (self
                    .city_by_id(objective.city)
                    .is_some_and(|city| city.owner == target)
                    && self
                        .city_by_id(objective.muster_city)
                        .is_some_and(|city| city.owner == owner))
                .then_some((!at_war, objective.city, objective))
            })
            .min_by_key(|&(preparing, city, _)| (preparing, city))
            .map(|(_, _, objective)| objective)
    }

    pub(in crate::sim) fn war_muster_has_garrison(&self, city: &City) -> bool {
        self.war_muster_garrison(city).is_some()
    }

    pub(in crate::sim) fn war_muster_garrison(&self, city: &City) -> Option<u32> {
        self.tile_units_ordered(city.x, city.y)
            .filter(|unit| {
                unit.owner == city.owner
                    && unit.transport.is_none()
                    && unit.kind.is_military()
                    && !unit.kind.is_naval()
                    && !unit.kind.is_aircraft()
                    && unit.kind.stats().defense > 0
            })
            .max_by_key(|unit| {
                (
                    unit.kind.stats().defense * unit.hp,
                    std::cmp::Reverse(unit.id),
                )
            })
            .map(|unit| unit.id)
    }

    pub(in crate::sim) fn can_join_ground_offensive(kind: UnitKind) -> bool {
        kind.is_military()
            && !kind.is_naval()
            && !kind.is_aircraft()
            && kind.can_occupy_city()
            && kind.stats().attack >= 2
    }

    pub(in crate::sim) fn can_join_bombard_support(kind: UnitKind) -> bool {
        !kind.is_naval()
            && !kind.is_aircraft()
            && !kind.is_missile()
            && !kind.stats().can_found
            && !kind.is_worker()
            && kind.stats().attack == 0
            && kind.bombard_strength() > 0
            && kind.bombard_rate() > 0
    }

    pub(in crate::sim) fn staged_objective_troops(
        &self,
        owner: usize,
        objective: WarObjective,
    ) -> Vec<&Unit> {
        match objective.kind {
            WarObjectiveKind::Land => self
                .tile_units_ordered(objective.staging.0, objective.staging.1)
                .filter(|unit| {
                    unit.owner == owner
                        && unit.transport.is_none()
                        && Self::can_join_ground_offensive(unit.kind)
                })
                .collect(),
            WarObjectiveKind::Naval => {
                let boats: Vec<_> = self
                    .tile_units_ordered(objective.staging.0, objective.staging.1)
                    .filter(|unit| {
                        unit.owner == owner
                            && Self::is_naval_assault_transport(unit.kind)
                            && self.military_ferry_ready(unit.id)
                    })
                    .map(|boat| boat.id)
                    .collect();
                boats
                    .into_iter()
                    .flat_map(|boat_id| {
                        self.cargo_units_ordered(boat_id)
                            .filter(|unit| {
                                unit.owner == owner && Self::can_join_ground_offensive(unit.kind)
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect()
            }
        }
    }

    pub(in crate::sim) fn staged_bombard_units(
        &self,
        owner: usize,
        objective: WarObjective,
    ) -> Vec<&Unit> {
        match objective.kind {
            WarObjectiveKind::Land => self
                .tile_units_ordered(objective.staging.0, objective.staging.1)
                .filter(|unit| {
                    unit.owner == owner
                        && unit.transport.is_none()
                        && Self::can_join_bombard_support(unit.kind)
                })
                .collect(),
            WarObjectiveKind::Naval => {
                let boats: Vec<_> = self
                    .tile_units_ordered(objective.staging.0, objective.staging.1)
                    .filter(|unit| {
                        unit.owner == owner
                            && Self::is_naval_assault_transport(unit.kind)
                            && self.military_ferry_ready(unit.id)
                    })
                    .map(|boat| boat.id)
                    .collect();
                boats
                    .into_iter()
                    .flat_map(|boat_id| {
                        self.cargo_units_ordered(boat_id)
                            .filter(|unit| {
                                unit.owner == owner && Self::can_join_bombard_support(unit.kind)
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect()
            }
        }
    }

    pub(in crate::sim) fn war_force_ready(&self, owner: usize, objective: WarObjective) -> bool {
        let Some(city) = self.city_by_id(objective.city) else {
            return false;
        };
        let Some(home) = self.city_by_id(objective.muster_city) else {
            return false;
        };
        if !self.war_muster_has_garrison(home) {
            return false;
        }
        let troops = self.staged_objective_troops(owner, objective);
        if troops.len() < 2 {
            return false;
        }
        // Cities conceal their garrison. Estimate that garrison separately
        // from troops that can visibly reinforce it from surrounding tiles.
        let mut expected = self.make_unit(0, city.owner, UnitKind::Spearman, city.x, city.y);
        expected.state = UnitState::Fortified;
        let bombarders = self.staged_bombard_units(owner, objective);
        let bombard_softening = bombarders
            .iter()
            .map(|unit| (unit.kind.bombard_rate() + 1) / 2)
            .sum::<i32>();
        if bombard_softening > 0 {
            expected.hp = (expected.hp - bombard_softening).max(1);
        }
        let mut defenders = vec![&expected];
        for (x, y, distance) in self.map_wrap.tiles_within_steps(city.x, city.y, 3) {
            if distance == 0 {
                continue;
            }
            defenders.extend(self.tile_units_ordered(x, y).filter(|unit| {
                unit.owner == city.owner
                    && unit.kind.is_military()
                    && !unit.kind.is_aircraft()
                    && !unit.kind.is_naval()
                    && unit.kind.stats().defense > 0
                    && self.unit_visible_to(owner, unit)
            }));
        }
        self.assault_capture_chance_against(city, &troops, &defenders) >= 0.70
    }

    pub(super) fn map_size_factor(&self) -> i32 {
        (self.map_wrap.width() * self.map_wrap.height() / 1000).max(1)
    }

    pub(in crate::sim) fn ai_on_war_footing(&self, owner: usize) -> bool {
        self.ai
            .memory
            .war_plans
            .iter()
            .any(|(&(planner, target), plan)| {
                planner == owner && plan.countdown >= 0 && self.player_alive(target)
            })
    }

    pub(in crate::sim) fn ai_potentially_hostile(&self, owner: usize, other: usize) -> bool {
        owner != other
            && !self.diplomacy.same_vassal_group(owner, other)
            && (self.at_war(owner, other)
                || self.ai_war_countdown(owner, other) >= 0
                || self
                    .diplomacy
                    .relations
                    .get(&Self::relation_key(owner, other))
                    .is_none_or(|relation| relation.first_contact.is_none()))
    }

    pub(in crate::sim) fn advisor_player_dangerous(&self, owner: usize, other: usize) -> bool {
        if self.diplomacy.same_vassal_group(owner, other) {
            return false;
        }
        // advdata.c:adv_is_player_dangerous and the default-AI override.
        // Do not substitute the stricter military target predicate or the
        // alive/contact-filtered default-AI diplomatic intelligence cache.
        if self.players[owner].ai && self.ai_war_countdown(owner, other) >= 0 {
            return true;
        }
        if owner == other {
            return false;
        }
        if self.diplomatic_at_war(owner, other) {
            return true;
        }
        let allied_with_enemy = (0..self.players.len())
            .any(|third| self.allied(other, third) && self.diplomatic_at_war(owner, third));
        if allied_with_enemy {
            return true;
        }
        self.diplomacy
            .relations
            .get(&Self::relation_key(owner, other))
            .is_none_or(|relation| {
                let direction = usize::from(owner > other);
                relation.cause_until[direction] > self.turn || relation.trust[direction] < 1000
            })
    }

    pub(super) fn ai_war_countdown(&self, owner: usize, target: usize) -> i32 {
        self.ai
            .memory
            .war_plans
            .get(&(owner, target))
            .map_or(-1, |plan| plan.countdown)
    }

    pub(super) fn begin_ai_war_plan(
        &mut self,
        owner: usize,
        target: usize,
        delay: i32,
        reason: WarReason,
    ) {
        if self.ai_war_countdown(owner, target) != -1 {
            return;
        }
        self.ai.memory.war_plans.insert(
            (owner, target),
            WarPlan {
                countdown: delay,
                reason,
                objective: None,
                readiness_waited: 0,
            },
        );
        self.trace_diplomacy(
            owner,
            target,
            "war_plan_started",
            reason.observation_name(),
            self.contacted_pact(owner, target),
            None,
        );
        if target == HUMAN {
            let name = &self.players[owner].name;
            let message = if reason.requires_readiness() {
                format!("{name} is preparing for war with you.")
            } else {
                format!("{name} is preparing for war with you in {delay} turns.")
            };
            self.add_event(message);
        }
    }

    /// A ship that can still win the game; none while the space race is off.
    pub(super) fn ai_space_threat(&self, owner: usize) -> bool {
        self.victory_enabled(crate::rules::engine_rules::VictoryCondition::SpaceRace)
            && self.space_race.ship(owner).started()
    }

    pub(in crate::sim) fn ai_space_race_leader(&self) -> Option<usize> {
        (0..self.players.len())
            .filter(|&owner| owner != BARBARIANS && self.player_alive(owner))
            .filter(|&owner| self.ai_space_threat(owner))
            .max_by_key(|&owner| {
                (
                    self.space_race.ship(owner).parts_built(),
                    std::cmp::Reverse(owner),
                )
            })
    }

    #[cfg(test)]
    pub(super) fn advance_ai_war_plans(&mut self) {
        for owner in 0..self.players.len() {
            self.advance_ai_war_plans_for(owner);
        }
    }

    pub(super) fn advance_ai_war_plans_for(&mut self, owner: usize) {
        if self.vassal_master(owner).is_some() {
            return;
        }
        let map_size = self.map_size_factor();
        let space_leader = self.ai_space_race_leader();
        let pairs: Vec<_> = self.diplomacy.relations.keys().copied().collect();
        if owner == BARBARIANS || !self.players[owner].ai || !self.player_alive(owner) {
            return;
        }
        let contacts: Vec<_> = pairs
            .iter()
            .filter_map(|&(a, b)| {
                let target = if a == owner {
                    b
                } else if b == owner {
                    a
                } else {
                    return None;
                };
                (target != BARBARIANS
                    && !self.diplomacy.same_vassal_group(owner, target)
                    && self.player_alive(target)
                    && self.diplomacy.relations[&(a, b)].first_contact.is_some())
                .then_some(target)
            })
            .collect();

        for &target in &contacts {
            let relation = &self.diplomacy.relations[&Self::relation_key(owner, target)];
            let side = usize::from(owner > target);
            if !self.at_war(owner, target)
                && relation.trust[side] < 0
                && relation.cause_until[side] - self.turn >= 2
            {
                self.begin_ai_war_plan(owner, target, map_size, WarReason::Behavior);
            }
        }
        if space_leader != Some(owner) {
            for &target in &contacts {
                if self.at_war(owner, target)
                    || self.ai_war_countdown(owner, target) != -1
                    || !self.ai_space_threat(target)
                {
                    continue;
                }
                {
                    if self
                        .ai
                        .memory
                        .space_warnings
                        .get(&(owner, target))
                        .copied()
                        .unwrap_or(0)
                        == 0
                    {
                        let side = usize::from(owner > target);
                        let relation = self
                            .diplomacy
                            .relations
                            .get_mut(&Self::relation_key(owner, target))
                            .unwrap();
                        relation.trust[side] = (relation.trust[side] - 1000).max(-10_000);
                        let delay = 10 + self.rand_below(6);
                        self.ai.memory.space_warnings.insert((owner, target), delay);
                        if target == HUMAN {
                            self.add_event(format!(
                                "{} warns that continued spaceship construction may lead to war.",
                                self.players[owner].name
                            ));
                        }
                    }
                }
            }
        }

        // Keep the selected C2C3 aggression baseline, then apply the
        // owner-authorized strategic policy preference for military action.
        let strategy = self.strategic_priorities(owner);
        let aggression =
            crate::sim::ai_traits::fixed_default("aggressive") + (strategy.military - 100) / 5;
        let war_threshold =
            aggression_war_threshold(aggression) + self.game_rules.aggression.war_trust_shift();
        let target = contacts
            .iter()
            .copied()
            .filter(|&target| {
                let relation = &self.diplomacy.relations[&Self::relation_key(owner, target)];
                !self.at_war(owner, target) && self.turn - relation.first_contact.unwrap() > 15
            })
            .min_by_key(|&target| {
                self.diplomacy.relations[&Self::relation_key(owner, target)].trust
                    [usize::from(owner > target)]
                    - (self.relationship_war_adjustment(owner, target)
                        - self.religion_attitude(owner, target) * 10)
            });
        let extra_wars = self.game_rules.aggression.extra_wars();
        let too_many_wars = contacts
            .iter()
            .filter(|&&target| self.at_war(owner, target))
            .count()
            > extra_wars;
        if !too_many_wars
            && !strategy.preparing
            && strategy.can_start_optional_war(extra_wars)
            && let Some(target) = target
            && self.diplomacy.relations[&Self::relation_key(owner, target)].trust
                [usize::from(owner > target)]
                < war_threshold
                    + (self.relationship_war_adjustment(owner, target)
                        - self.religion_attitude(owner, target) * 10)
        {
            let relation = &self.diplomacy.relations[&Self::relation_key(owner, target)];
            let reason = if relation.cause_until[usize::from(owner > target)] > self.turn {
                WarReason::Excuse
            } else {
                WarReason::Hatred
            };
            self.begin_ai_war_plan(owner, target, 4 + map_size, reason);
        }

        // Unlike a shared enemy, an enemy of an ally supplies a specific
        // obligation. Freeciv gives this a shorter preparation countdown.
        for &target in &contacts {
            if self.at_war(owner, target)
                || self.allied(owner, target)
                || self.ai_war_countdown(owner, target) != -1
            {
                continue;
            }
            let intel = self.diplomatic_intel(owner, target);
            let defended_ally = intel.at_war_with_ally;
            let shared_ally = intel.allied_with_ally.is_some();
            if defended_ally.is_some() && !shared_ally {
                self.begin_ai_war_plan(owner, target, 2 + map_size, WarReason::Alliance);
            }
        }

        let plans: Vec<_> = self
            .ai
            .memory
            .war_plans
            .iter()
            .filter(|(pair, _)| pair.0 == owner)
            .map(|(&pair, &plan)| (pair, plan))
            .collect();
        for ((owner, target), plan) in plans {
            if !self.player_alive(owner) || !self.player_alive(target) || !self.players[owner].ai {
                self.ai.memory.war_plans.remove(&(owner, target));
                continue;
            }
            if plan.countdown >= 0 && !self.at_war(owner, target) {
                let objective = plan
                    .objective
                    .filter(|objective| self.valid_war_objective(owner, target, *objective))
                    .or_else(|| self.choose_war_objective(owner, target));
                self.ai
                    .memory
                    .war_plans
                    .get_mut(&(owner, target))
                    .unwrap()
                    .objective = objective;
                if plan.countdown == 0 {
                    if plan.reason.requires_readiness() {
                        let reason = match objective {
                            None => {
                                self.ai
                                    .memory
                                    .war_plans
                                    .get_mut(&(owner, target))
                                    .unwrap()
                                    .countdown = -10;
                                "no_reachable_objective"
                            }
                            Some(_) if strategy.economic_crisis => "economic_recovery",
                            Some(_)
                                if !strategy.can_start_optional_war(
                                    self.game_rules.aggression.extra_wars(),
                                ) || contacts
                                    .iter()
                                    .filter(|&&other| self.at_war(owner, other))
                                    .count()
                                    > self.game_rules.aggression.extra_wars() =>
                            {
                                "other_strategic_commitment"
                            }
                            Some(objective) if !self.war_force_ready(owner, objective) => {
                                "assembling_force"
                            }
                            Some(_) => {
                                self.declare_prepared_ai_war(owner, target, plan.reason);
                                continue;
                            }
                        };
                        self.trace_diplomacy(
                            owner,
                            target,
                            "war_deferred",
                            reason,
                            self.contacted_pact(owner, target),
                            None,
                        );
                        continue;
                    } else if let Some(timeout) = plan.reason.readiness_timeout()
                        && let Some(objective) = objective
                        && !self.war_force_ready(owner, objective)
                        && plan.readiness_waited < timeout
                    {
                        self.ai
                            .memory
                            .war_plans
                            .get_mut(&(owner, target))
                            .unwrap()
                            .readiness_waited += 1;
                        self.trace_diplomacy(
                            owner,
                            target,
                            "war_deferred",
                            "assembling_force",
                            self.contacted_pact(owner, target),
                            None,
                        );
                        continue;
                    }
                }
            }
            if plan.countdown > 0 {
                self.ai
                    .memory
                    .war_plans
                    .get_mut(&(owner, target))
                    .unwrap()
                    .countdown -= 1;
            } else if plan.countdown < -1 {
                self.ai
                    .memory
                    .war_plans
                    .get_mut(&(owner, target))
                    .unwrap()
                    .countdown += 1;
            } else if plan.countdown == 0 && !self.at_war(owner, target) {
                self.declare_prepared_ai_war(owner, target, plan.reason);
            }
        }
    }

    pub(super) fn declare_prepared_ai_war(
        &mut self,
        owner: usize,
        target: usize,
        reason: WarReason,
    ) {
        if matches!(reason, WarReason::Alliance)
            && self
                .diplomatic_intel(owner, target)
                .at_war_with_ally
                .is_none()
        {
            self.ai.memory.war_plans.remove(&(owner, target));
            return;
        }
        let previous = self.contacted_pact(owner, target);
        self.trace_diplomacy(
            owner,
            target,
            "war_decision",
            reason.observation_name(),
            previous,
            None,
        );
        let stubbornness = match reason {
            WarReason::Spoils | WarReason::Space => -10,
            WarReason::Hatred | WarReason::Excuse | WarReason::Behavior => -20,
            WarReason::Alliance => -3,
        };
        // dai_go_to_war commits the diplomatic cooldown before consulting
        // the Senate.
        self.ai.memory.war_plans.insert(
            (owner, target),
            WarPlan {
                countdown: stubbornness,
                reason,
                objective: self
                    .ai
                    .memory
                    .war_plans
                    .get(&(owner, target))
                    .and_then(|plan| plan.objective),
                readiness_waited: 0,
            },
        );
        if !self.at_war(owner, target) && self.senate_blocks_cancellation(owner, target) {
            let government = self.players[owner].government;
            self.players[owner].government = Government::during_revolution();
            // dai_go_to_war revolts past the Senate. CivCraft also asks that
            // the treasury carry the anarchy, which collects no taxes, rather
            // than disband units for the sake of the war.
            let revolution_helps = !self.senate_blocks_cancellation(owner, target);
            self.players[owner].government = government;
            let revolution_helps = revolution_helps && self.ai_can_afford_anarchy(owner);
            self.trace_diplomacy(
                owner,
                target,
                "war_deferred",
                "senate_blocks_cancellation",
                self.contacted_pact(owner, target),
                None,
            );
            if revolution_helps && self.begin_ai_war_revolution(owner) {
                // revolution_start runs inside the request above, before
                // native dai_go_to_war assigns its transient war_target.
                self.ai.memory.pending_war_targets.insert(owner, target);
                // Anarchy has no Senate to object.
                self.resume_ai_war_after_revolution(owner);
            } else {
                self.ai.memory.war_plans.remove(&(owner, target));
            }
            return;
        }
        self.declare_ai_war_now(owner, target);
    }

    pub(in crate::sim) fn resume_ai_war_after_revolution(&mut self, owner: usize) {
        if let Some(target) = self.ai.memory.pending_war_targets.remove(&owner)
            && self.player_alive(target)
        {
            self.declare_ai_war_now(owner, target);
        }
    }

    pub(in crate::sim) fn declare_ai_war_now(&mut self, owner: usize, target: usize) {
        if !self.pact_transition_allowed(owner, target) {
            return;
        }
        let previous = self.contacted_pact(owner, target);
        while !self.at_war(owner, target) {
            if !self.cancel_pact(owner, target) {
                self.ai.memory.war_plans.remove(&(owner, target));
                return;
            }
        }
        let relation = self
            .diplomacy
            .relations
            .get_mut(&Self::relation_key(owner, target))
            .unwrap();
        let trust = &mut relation.trust[usize::from(owner > target)];
        let love = *trust / 10;
        *trust = (if love > 0 { -1 } else { love } - 125) * 10;
        relation.offer = None;
        self.trace_diplomacy(
            owner,
            target,
            "war_declared",
            "prepared_ai_war",
            previous,
            None,
        );
        if target == HUMAN {
            self.add_contextual_notification(
                format!("{} declared war on you.", self.players[owner].name),
                super::super::notifications::NotificationCategory::Diplomacy,
                super::super::notifications::NotificationPriority::Important,
                None,
                Some(owner),
            );
        }
        self.refresh_visibility();
    }
}

#[cfg(test)]
pub(in crate::sim) fn war_planning_game() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    for (owner, (x, y)) in [(HUMAN, (8, 20)), (1, (12, 24)), (2, (18, 30))] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.create_city(owner, x, y);
    }
    game.turn = 30;
    game.sign_pact(HUMAN, 1, super::Pact::Peace);
    let relation = game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
    relation.first_contact = Some(1);
    relation.trust[1] = -5000;
    game.make_diplomatic_contact(HUMAN, 1);
    game
}

#[cfg(test)]
mod tests;
