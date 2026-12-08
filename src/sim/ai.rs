//! Tactical and strategic decisions for computer-controlled units and players.
//!
//! The AI evaluates the same map topology and rule outcomes as the human
//! player, but uses per-player observations and remembered routes where the
//! rules limit knowledge. Specialized child modules handle city defense,
//! invasion planning, transport assaults, hunting, and unit automation.
//! Economy and advisor decisions live in sibling modules and feed production
//! and research priorities back into the AI turn.
//!
//! Preserve stable candidate ordering and random draw behavior when adjusting
//! scores: ties can determine unit targets, production, and reference parity.

use super::normal_paths::GotoTask;
use super::{
    BARBARIANS, City, Contamination, POWER_FACTOR, Simulation, Unit, UnitKind, UnitOrder, WorkKind,
    combat_win_chance, diplomacy, military_observation, percent_of,
};

mod assault_transports;
mod city_defense;
mod great_leader;
mod ground_invasion;
pub(super) use ground_invasion::SharedInvasionSupport;
mod hunter;
mod planning;
pub(super) use planning::{MovementConnectivity, PlanningCaches};

/// Everything the AI carries between turns.
#[derive(Clone, Default)]
pub(in crate::sim) struct AiState {
    /// Per-civilization AI plans, targets and diplomatic memory.
    pub(in crate::sim) memory: super::ai_memory::AiMemory,
    /// Reconstructible caches for the planning passes.
    pub(in crate::sim) planning: PlanningCaches,
    /// Per-pass memoization while advisors run.
    pub(in crate::sim) advisor_cache: super::advisors::AdvisorCaches,
    /// Which unit each naval hunter is chasing.
    pub(in crate::sim) hunter_targets: std::collections::HashMap<u32, u32>,
    /// Where each hunted ship stood last turn.
    pub(in crate::sim) previous_naval_positions: std::collections::HashMap<u32, (i32, i32)>,
}
mod space_race;
mod unit_automation;

impl Simulation {
    /// Our ferry itinerary stores a sea waypoint separately from the final
    /// passenger destination. Native amphibious PF fills the ferry parameter
    /// with that final land tile, permanently retaining it as goto_tile.
    fn clean_current_tile(&mut self, unit: &Unit) -> bool {
        unit.kind.can_clean()
            && [
                Contamination::Fallout,
                Contamination::Pollution,
                Contamination::Craters,
            ]
            .into_iter()
            .any(|target| {
                self.tile(unit.x, unit.y).has_contamination(target)
                    && self.begin_work(unit.id, WorkKind::Clean(target))
            })
    }

    fn assault_capture_chance(&self, city: &City, troops: &[&Unit]) -> f64 {
        let Some(first) = troops.first() else {
            return 0.0;
        };
        let defenders: Vec<_> = self
            .units
            .iter()
            .filter(|unit| {
                (unit.x, unit.y) == (city.x, city.y)
                    && unit.transport.is_none()
                    && self.at_war(first.owner, unit.owner)
            })
            .collect();
        self.assault_capture_chance_against(city, troops, &defenders)
    }

    pub(in crate::sim) fn assault_capture_chance_against(
        &self,
        city: &City,
        troops: &[&Unit],
        defenders: &[&Unit],
    ) -> f64 {
        if !troops.iter().any(|unit| unit.kind.can_occupy_city()) || defenders.len() > troops.len()
        {
            return 0.0;
        }
        if defenders.is_empty() {
            return 1.0;
        }
        // Estimate successive victories conservatively: each attacker faces
        // the hardest remaining type at its current health.
        let needed = defenders.len();
        let mut victories = vec![0.0; needed + 1];
        victories[0] = 1.0;
        for attacker in troops {
            let chance = defenders
                .iter()
                .map(|defender| {
                    let (attack_fp, defense_fp) = self.combat_firepower(attacker, defender);
                    let attack = percent_of(
                        attacker.kind.stats().attack * POWER_FACTOR,
                        attacker.veteran_power(),
                    );
                    combat_win_chance(
                        attack,
                        attacker.hp,
                        attack_fp,
                        self.defense_power_against(defender, city.x, city.y, attacker.kind),
                        defender.hp,
                        defense_fp,
                    )
                })
                .fold(1.0_f64, f64::min);
            victories[needed] += victories[needed - 1] * chance;
            for wins in (1..needed).rev() {
                victories[wins] = victories[wins] * (1.0 - chance) + victories[wins - 1] * chance;
            }
            victories[0] *= 1.0 - chance;
        }
        victories[needed]
    }

    #[cfg(test)]
    pub(in crate::sim) fn run_ai_player(&mut self, owner: usize) {
        if !self.run_ai_player_planning(owner) {
            return;
        }
        self.run_ai_worker_phase(owner);
        self.prune_ai_player_units();
    }

    /// Run the AI's non-worker first-activity unit planning. Campaign turn
    /// orchestration calls this in begin phase after activity and movement
    /// refresh and visibility; end phase runs worker automation before AI
    /// last activities. Tests can use `run_ai_player` as an isolated wrapper.
    pub(super) fn run_ai_player_planning(&mut self, owner: usize) -> bool {
        // The first-activity, reinforcement and guard-danger passes of one
        // planning phase route the same enemy units over the same map.
        let shared = self.share_ai_threat_routes();
        let planned = self.run_ai_player_planning_inner(owner);
        if shared {
            self.stop_sharing_ai_threat_routes();
        }
        planned
    }

    /// Military units whose persisted goto order leads back to an owned city:
    /// they keep DEFEND_HOME after rampage spent the prior turn's movement.
    // `unit_goto_tiles` is CivCraft's persisted movement order. Reuse an
    // owned-city destination to retain DEFEND_HOME when rampage spent the
    // defender's remaining movement on the prior turn.
    fn returning_ai_defenders(&self, owner: usize) -> Vec<(u32, (i32, i32))> {
        self.units
            .iter()
            .filter_map(|unit| {
                if unit.owner != owner
                    || !unit.kind.is_military()
                    || unit.kind.is_naval()
                    || unit.kind.is_aircraft()
                    || unit.transport.is_some()
                    || self.ai.memory.guard_targets.contains_key(&unit.id)
                    || self.ai.memory.ground_targets.contains_key(&unit.id)
                    || self.ai.memory.settlement_targets.contains_key(&unit.id)
                    || self.ai.hunter_targets.contains_key(&unit.id)
                    || self.ai.memory.ferries.passengers.contains_key(&unit.id)
                    || self.ai.memory.ferries.boats.contains_key(&unit.id)
                {
                    return None;
                }
                let home = *self.unit_goto_tiles.get(&unit.id)?;
                if (unit.x, unit.y) == home
                    || !self
                        .cities
                        .iter()
                        .any(|city| city.owner == owner && (city.x, city.y) == home)
                {
                    return None;
                }
                Some((unit.id, home))
            })
            .collect()
    }

    /// Naval assault transports reserved by a coordinated naval war objective.
    fn coordinated_naval_boats(
        &self,
        owner: usize,
        objective: Option<diplomacy::WarObjective>,
    ) -> std::collections::HashSet<u32> {
        if objective.is_some_and(|objective| objective.kind == diplomacy::WarObjectiveKind::Naval) {
            self.units_owned_by(owner)
                .filter(|unit| Self::is_naval_assault_transport(unit.kind))
                .map(|unit| unit.id)
                .collect()
        } else {
            Default::default()
        }
    }

    /// Living civilizations `owner` is currently at war with.
    fn ai_war_enemies(&self, owner: usize) -> Vec<usize> {
        (0..self.players.len())
            .filter(|&other| {
                other != owner
                    && other != BARBARIANS
                    && self.player_alive(other)
                    && self.diplomatic_at_war(owner, other)
            })
            .collect()
    }

    fn run_ai_player_planning_inner(&mut self, owner: usize) -> bool {
        if owner != BARBARIANS
            && (!self.is_campaign_civilization(owner) || !self.player_alive(owner))
        {
            return false;
        }
        if owner != BARBARIANS {
            self.run_ai_espionage(owner);
        }
        // dai_do_first_activities assesses danger (and its research feedback)
        // before moving units; do_last_activities clears these wants later.
        self.begin_ai_planning();
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("ai.tech_and_registries");
        let _profile = profiler.scope("ai.first_activity.tech_wants");
        let owns_advisor_cache = !self.ai.advisor_cache.active();
        if owns_advisor_cache {
            self.begin_ai_advisor_cache();
        }
        self.record_ai_first_activity_tech_wants(owner);
        if owns_advisor_cache {
            self.end_ai_advisor_cache();
        }
        drop(_profile);
        let _profile = profiler.scope("ai.registries.refresh_ferries");
        self.refresh_ai_ferries();
        drop(_profile);
        let _profile = profiler.scope("ai.registries.refresh_guards");
        self.refresh_ai_guards();
        drop(_profile);
        let boats: Vec<_> = self
            .units
            .iter()
            .filter(|unit| unit.owner == owner && Self::is_ai_ferry(unit.kind))
            .map(|unit| unit.id)
            .collect();
        let _profile = profiler.scope("ai.registries.refresh_ferry_bosses");
        for boat in boats {
            self.refresh_ferry_boss(boat);
        }
        drop(_profile);
        let _profile = profiler.scope("ai.city_defenders");
        let coordinated_objective = self.coordinated_war_objective(owner);
        let muster_guard = coordinated_objective
            .filter(|objective| {
                self.city_by_id(objective.city)
                    .is_some_and(|target| !self.at_war(owner, target.owner))
            })
            .and_then(|objective| self.city_by_id(objective.muster_city))
            .and_then(|city| self.war_muster_garrison(city));
        let mut city_defenders = self.assign_ai_city_defenders(owner);
        city_defenders.extend(muster_guard);
        // Keep the home city for this pass. A Freeciv DEFEND_HOME unit may
        // rampage and leave its tile before dai_military_defend sends it back.
        let mut city_defender_homes: std::collections::HashMap<_, _> = city_defenders
            .iter()
            .filter_map(|&id| {
                let unit = self.unit_by_id(id)?;
                let city = self
                    .cities
                    .iter()
                    .find(|city| city.owner == owner && (city.x, city.y) == (unit.x, unit.y))?;
                Some((id, (city.x, city.y)))
            })
            .collect();
        let returning_defenders = self.returning_ai_defenders(owner);
        for (id, home) in returning_defenders {
            city_defenders.insert(id);
            city_defender_homes.entry(id).or_insert(home);
        }
        drop(_profile);
        let _profile = profiler.scope("ai.counterattack_and_reinforcement");
        let counterattacks = {
            let _profile = profiler.scope("ai.counterattack");
            self.counterattack_from_ai_cities(owner, &city_defenders)
        };
        let reinforcements = self.reinforce_ai_cities(owner, &city_defenders, muster_guard);
        let paratroopers: Vec<_> = self
            .units
            .iter()
            .filter(|unit| {
                unit.owner == owner
                    && unit.kind == UnitKind::Paratrooper
                    && Some(unit.id) != muster_guard
                    && !counterattacks.contains(&unit.id)
                    && !reinforcements.contains(&unit.id)
            })
            .cloned()
            .collect();
        let drops: std::collections::HashSet<_> = paratroopers
            .iter()
            .filter_map(|unit| self.run_ai_paratrooper(unit).then_some(unit.id))
            .collect();
        // Paradrops execute before ground management. Replace defenders that
        // actually left their post using the same city defense calculation.
        let vacated: std::collections::HashSet<_> = drops
            .iter()
            .filter_map(|id| {
                let home = city_defender_homes.get(id)?;
                self.unit_by_id(*id)
                    .is_none_or(|u| (u.x, u.y) != *home)
                    .then_some(*home)
            })
            .collect();
        if !vacated.is_empty() {
            for id in self.assign_ai_city_defenders_where(owner, |c| vacated.contains(&(c.x, c.y)))
            {
                if let Some(unit) = self.unit_by_id(id) {
                    city_defender_homes.insert(id, (unit.x, unit.y));
                    city_defenders.insert(id);
                }
            }
        }
        drop(_profile);
        let _profile = profiler.scope("ai.transports_and_settlement");
        self.prune_settlement_reservations(owner);
        let settlement_ferries = self.dispatch_settlement_ferries(owner, &city_defenders);
        let coordinated_naval_boats = self.coordinated_naval_boats(owner, coordinated_objective);
        let assault = self.dispatch_assault_transports(
            owner,
            |id| settlement_ferries.contains_key(&id) || coordinated_naval_boats.contains(&id),
            |id| {
                counterattacks.contains(&id)
                    || city_defenders.contains(&id)
                    || reinforcements.contains(&id)
                    || drops.contains(&id)
            },
        );
        let reserved = city_defenders
            .iter()
            .chain(&counterattacks)
            .chain(&reinforcements)
            .chain(&drops)
            .chain(&assault)
            .copied()
            .collect();
        drop(_profile);
        let _profile = profiler.scope("ai.ground_invasions");
        let ground_missions = self.refresh_ground_invasions(owner, &reserved);
        let mut claimed_targets = std::collections::HashSet::new();
        let mut ferry_managed = std::collections::HashSet::new();
        drop(_profile);
        let _profile = profiler.scope("ai.units");
        self.ai.planning.begin_units();
        self.prefill_guard_dangers(owner);
        let want_turn_summary = owner != BARBARIANS
            && self
                .trace
                .wants::<military_observation::MilitaryTurnSummaryEvent>();
        let mut dispatch_counts = std::collections::BTreeMap::<&'static str, u32>::new();
        let mut army_dispatches =
            std::collections::BTreeMap::<u32, (&'static str, (i32, i32), i32)>::new();
        let mut idle_wartime_military = 0_u32;
        let war_enemies = if want_turn_summary {
            self.ai_war_enemies(owner)
        } else {
            Vec::new()
        };
        let at_war_now = !war_enemies.is_empty();
        let unit_ids: Vec<u32> = self.player_units_ordered(owner).map(|u| u.id).collect();
        for id in unit_ids {
            let Some(unit) = self.unit_by_id(id).cloned() else {
                continue;
            };
            let track_unit = want_turn_summary
                && (unit.kind.is_military()
                    || matches!(unit.kind, UnitKind::Leader | UnitKind::Army)
                    || unit.kind.is_naval()
                    || unit.kind.is_aircraft()
                    || unit.kind.is_missile()
                    || unit.kind.is_nuclear_weapon());
            let before_pos = (unit.x, unit.y);
            let before_moves = unit.moves_left;
            let dispatch: &'static str = 'dispatch: {
                if drops.contains(&id) {
                    break 'dispatch "paratrooper";
                }
                if unit.moves_left <= 0 {
                    self.trace.count_operation("ai.units.no_moves_skipped", 1);
                    break 'dispatch "no_moves";
                }
                if Some(id) == muster_guard {
                    self.unit_goto_tiles.remove(&id);
                    self.fortify_unit(id);
                    break 'dispatch "muster_guard";
                }
                if unit.kind == UnitKind::Leader {
                    let _profile = profiler.scope("ai.units.great_leader");
                    self.run_ai_great_leader(&unit);
                    break 'dispatch "great_leader";
                }
                if unit.kind.is_nuclear_weapon() {
                    let _profile = profiler.scope("ai.units.nuclear");
                    self.run_ai_nuclear_strike(id);
                    break 'dispatch "nuclear";
                }
                if unit.kind.is_fixed_wing_aircraft() {
                    let _profile = profiler.scope("ai.units.aircraft");
                    self.run_ai_strike_aircraft(&unit);
                    break 'dispatch "strike_aircraft";
                }
                // Ranged bombardment is an action on the current tile; try it
                // before city defense, guard, or movement automation spends moves.
                let _profile = profiler.scope("ai.units.bombard");
                let bombarded = self.run_ai_bombard(&unit);
                drop(_profile);
                if bombarded {
                    break 'dispatch "bombard";
                }
                let _profile = profiler.scope("ai.units.bombard_approach");
                let approached = self.run_ai_bombard_approach(&unit);
                drop(_profile);
                if approached {
                    break 'dispatch "bombard_approach";
                }
                if let Some(home) = city_defender_homes.get(&id).copied() {
                    // dai_manage_military tries Hunter management before the
                    // DEFEND_HOME task, even for a unit selected by dai_set_defenders.
                    if owner != BARBARIANS
                        && super::action_rules::unit_has_role(unit.kind, "Hunter")
                    {
                        let _profile = profiler.scope("ai.units.city_hunter");
                        if self.run_existing_hunter(&unit, &mut claimed_targets) {
                            break 'dispatch "hunter";
                        }
                    }
                    let _profile = profiler.scope("ai.units.city_defender");
                    self.manage_ai_city_defender(id, home);
                    break 'dispatch "city_defender";
                }
                let _profile = profiler.scope("ai.units.assigned_guard");
                let guarded =
                    self.ai.memory.guard_targets.contains_key(&id) && self.run_ai_guard(id);
                drop(_profile);
                if guarded {
                    break 'dispatch "guard";
                }
                if ferry_managed.contains(&id)
                    || unit
                        .transport
                        .and_then(|boat| self.unit_by_id(boat))
                        .is_some_and(|boat| boat.owner == owner)
                {
                    // Native owner iteration delegates own passengers through
                    // their transport. Foreign allied transports are different.
                    break 'dispatch "cargo_passenger";
                }
                if unit.kind.fuel_capacity() > 0 {
                    let _profile = profiler.scope("ai.units.aircraft");
                    self.run_ai_strike_aircraft(&unit);
                    break 'dispatch "strike_aircraft";
                }
                if assault.contains(&id) {
                    break 'dispatch "assault_transport";
                }
                if counterattacks.contains(&id) {
                    break 'dispatch "counterattack";
                }
                if reinforcements.contains(&id) {
                    break 'dispatch "reinforce";
                }
                if settlement_ferries.values().any(|plan| plan.founder == id) {
                    break 'dispatch "settlement_ferry";
                }
                // Native worker/founder dispatch precedes standalone ferry AI.
                if unit.kind.is_worker() || unit.kind.stats().can_found {
                    break 'dispatch "civilian";
                }
                if unit.kind.is_naval()
                    && unit.kind != UnitKind::Submarine
                    && unit.kind.transport_capacity() > 0
                    && !self.ai.hunter_targets.contains_key(&id)
                {
                    let _profile = profiler.scope("ai.units.source_ferry");
                    let (handled, done) = self.run_source_air_ferry(&unit);
                    drop(_profile);
                    ferry_managed.extend(done);
                    if handled {
                        break 'dispatch "source_ferry";
                    }
                    if coordinated_objective.is_some_and(|objective| {
                        self.run_coordinated_naval_transport(&unit, objective, muster_guard)
                    }) {
                        break 'dispatch "coordinated_naval";
                    }
                    if let Some(plan) = settlement_ferries.get(&id) {
                        self.run_settlement_ferry(id, plan);
                        break 'dispatch "settlement_ferry";
                    }
                    let _profile = profiler.scope("ai.units.transport_raider");
                    if !self.clean_current_tile(&unit) {
                        self.run_raider_transport(&unit);
                    }
                    drop(_profile);
                    break 'dispatch "transport_raider";
                }
                if owner != BARBARIANS && super::action_rules::unit_has_role(unit.kind, "Hunter") {
                    let _profile = profiler.scope("ai.units.hunter");
                    if self.run_existing_hunter(&unit, &mut claimed_targets) {
                        break 'dispatch "hunter";
                    }
                }
                let _profile = profiler.scope("ai.units.guard_assignment");
                let assigned_guard = unit.kind.is_military()
                    && !unit.kind.is_aircraft()
                    && !Self::is_ai_ferry(unit.kind)
                    && self.run_ai_guard(id);
                drop(_profile);
                if assigned_guard {
                    break 'dispatch "guard";
                }
                let _profile = profiler.scope("ai.units.fallback_movement");
                match unit.kind {
                    // Founders and workers share the late-phase workermap.
                    UnitKind::Settler | UnitKind::Worker => "civilian",
                    UnitKind::Explorer => {
                        self.run_auto_explorer(id);
                        "explore"
                    }
                    _ => {
                        if owner != BARBARIANS
                            && Self::can_join_bombard_support(unit.kind)
                            && coordinated_objective.is_some_and(|objective| {
                                self.run_coordinated_ground_order(&unit, objective)
                            })
                        {
                            break 'dispatch "coordinated_objective";
                        }
                        if unit.kind.is_military()
                            && !unit.kind.is_aircraft()
                            && !unit.kind.is_naval()
                            && owner != BARBARIANS
                        {
                            let _profile = profiler.scope("ai.fallback.ground_mission");
                            if coordinated_objective.is_some_and(|objective| {
                                self.run_coordinated_ground_order(&unit, objective)
                            }) {
                                break 'dispatch "coordinated_objective";
                            }
                            if !ground_missions
                                .get(&id)
                                .is_some_and(|target| self.run_ground_mission(&unit, target))
                            {
                                self.ai.memory.ground_targets.remove(&id);
                                self.unit_goto_tiles.remove(&id);
                                self.run_auto_explorer(id);
                                break 'dispatch "fallback_explore";
                            }
                            break 'dispatch "ground_invasion";
                        }
                        let _profile = profiler.scope("ai.fallback.enemy_city_response");
                        if let Some(target) = self
                            .cities
                            .iter()
                            .filter(|c| self.at_war(c.owner, owner))
                            .min_by_key(|c| self.map_distance(unit.x, unit.y, c.x, c.y))
                            .cloned()
                        {
                            self.unit_goto_tiles.insert(id, (target.x, target.y));
                            self.ai_goto_unit(id, (target.x, target.y), GotoTask::Attack);
                            "fallback_attack"
                        } else if owner == BARBARIANS {
                            self.wander_unit(id);
                            "wander"
                        } else {
                            self.unit_goto_tiles.remove(&id);
                            self.run_auto_explorer(id);
                            "fallback_explore"
                        }
                    }
                }
            };
            if track_unit {
                *dispatch_counts.entry(dispatch).or_default() += 1;
                if unit.kind == UnitKind::Army {
                    army_dispatches.insert(id, (dispatch, before_pos, before_moves));
                }
                if at_war_now
                    && !matches!(
                        dispatch,
                        "city_defender"
                            | "muster_guard"
                            | "guard"
                            | "cargo_passenger"
                            | "no_moves"
                            | "great_leader"
                    )
                    && self.unit_by_id(id).is_some_and(|after| {
                        (after.x, after.y) == before_pos
                            && after.moves_left == before_moves
                            && after.moves_left > 0
                            && !matches!(after.order, Some(UnitOrder::AirSuperiority { .. }))
                    })
                {
                    idle_wartime_military += 1;
                }
            }
        }
        drop(_profile);
        if want_turn_summary {
            let cities = self.cities_owned_by(owner).count();
            let army_limit = cities
                / crate::rules::engine_rules::GreatLeaderSettings::campaign().cities_per_army;
            let mut units_by_role = std::collections::BTreeMap::<&'static str, usize>::new();
            let mut armies_owned = 0;
            let mut leaders_owned = 0;
            let mut elite_land_units = 0;
            let mut armies = Vec::new();
            for unit in self.units_owned_by(owner) {
                let role = military_observation::military_unit_role(unit.kind);
                if role != "civilian" {
                    *units_by_role.entry(role).or_default() += 1;
                }
                if unit.kind == UnitKind::Army {
                    armies_owned += 1;
                    let (dispatch, before_pos, before_moves) = army_dispatches
                        .get(&unit.id)
                        .copied()
                        .unwrap_or(("unscheduled", (unit.x, unit.y), unit.moves_left));
                    armies.push(military_observation::ArmyTurnStatus {
                        id: unit.id,
                        members: self.cargo_count(unit.id),
                        capacity: self.unit_transport_capacity(unit),
                        hp: unit.hp,
                        max_hp: unit.max_hit_points(),
                        tile: (unit.x, unit.y),
                        dispatch,
                        moved: (unit.x, unit.y) != before_pos,
                        spent_moves: unit.moves_left < before_moves,
                    });
                } else if unit.kind == UnitKind::Leader {
                    leaders_owned += 1;
                } else if !unit.kind.is_naval()
                    && !unit.kind.is_aircraft()
                    && !unit.kind.is_missile()
                    && self.unit_is_elite(unit)
                {
                    elite_land_units += 1;
                }
            }
            let coordinated_status = coordinated_objective.and_then(|objective| {
                let city = self.city_by_id(objective.city)?;
                let staging_troops = self.staged_objective_troops(owner, objective).len();
                Some(military_observation::CoordinatedObjectiveStatus {
                    city_id: objective.city,
                    target_owner: city.owner,
                    at_war_with_target: self.diplomatic_at_war(owner, city.owner),
                    staging_troops,
                    force_ready: self.war_force_ready(owner, objective),
                })
            });
            let unlocked_roles = self.unlocked_military_roles(owner);
            let on_war_footing = self.ai_on_war_footing(owner);
            let assault_transports_dispatched = assault
                .iter()
                .filter(|&&id| self.unit_by_id(id).is_some_and(|u| u.kind.is_naval()))
                .count();
            self.trace_military_turn_summary(military_observation::MilitaryTurnSummaryEvent {
                owner,
                at_war: at_war_now,
                war_enemies,
                on_war_footing,
                cities,
                army_limit,
                armies_owned,
                leaders_owned,
                elite_land_units,
                unlocked_roles,
                units_by_role,
                dispatch_counts,
                idle_wartime_military,
                assault_transports_dispatched,
                coordinated_objective: coordinated_status,
                armies,
            });
        }
        self.end_ai_planning();
        true
    }

    pub(super) fn prune_ai_player_units(&mut self) {
        let alive: std::collections::HashSet<_> = self.units.iter().map(|u| u.id).collect();
        self.ai
            .memory
            .ground_targets
            .retain(|id, _| alive.contains(id));
    }
}

#[cfg(test)]
#[path = "ai/hunter_tests.rs"]
mod hunter_tests;
