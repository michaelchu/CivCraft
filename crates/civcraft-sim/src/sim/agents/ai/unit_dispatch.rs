//! Per-unit AI dispatch for one planning pass, and its military turn summary.

use super::{
    BARBARIANS, GotoTask, Simulation, Unit, UnitKind, UnitOrder, diplomacy, military_observation,
};
use crate::sim::UnitId;
use crate::sim::attackers::AttackersTurn;
use crate::sim::escorts::{Charge, EscortCall};
use crate::sim::offense::OffensiveTarget;
use crate::sim::transports::WeakestCities;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::warships::FleetTurn;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What the role-assignment stages decided before units are dispatched.
pub(super) struct UnitPass {
    pub(super) coordinated_objective: Option<diplomacy::WarObjective>,
    pub(super) muster_guard: Option<UnitId>,
    /// Defenders their city keeps; they only fortify.
    pub(super) held: HashSet<UnitId>,
    pub(super) city_defender_homes: HashMap<UnitId, (i32, i32)>,
    pub(super) counterattacks: HashSet<UnitId>,
    pub(super) reinforcements: HashSet<UnitId>,
    pub(super) ground_missions: HashMap<UnitId, OffensiveTarget>,
    pub(super) claimed_targets: HashSet<UnitId>,
    pub(super) attackers: AttackersTurn,
    pub(super) weakest_cities: WeakestCities,
    pub(super) fleet: FleetTurn,
}

/// How each unit was handled, collected for the military turn summary.
pub(super) struct DispatchLog {
    want_summary: bool,
    war_enemies: Vec<usize>,
    at_war_now: bool,
    counts: BTreeMap<&'static str, u32>,
    army_dispatches: BTreeMap<UnitId, (&'static str, (i32, i32), i32)>,
    idle_wartime_military: u32,
}

impl Simulation {
    /// Dispatch every unit of `owner` through the AI priority list.
    pub(super) fn run_ai_unit_pass(&mut self, owner: usize, pass: &mut UnitPass) -> DispatchLog {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("ai.units");
        self.ai.planning.begin_units();
        self.prefill_guard_dangers(owner);
        let want_summary = owner != BARBARIANS
            && self
                .trace
                .wants::<military_observation::MilitaryTurnSummaryEvent>();
        let war_enemies = if want_summary {
            self.ai_war_enemies(owner)
        } else {
            Vec::new()
        };
        let mut log = DispatchLog {
            want_summary,
            at_war_now: !war_enemies.is_empty(),
            war_enemies,
            counts: BTreeMap::new(),
            army_dispatches: BTreeMap::new(),
            idle_wartime_military: 0,
        };
        let mut units: Vec<(u8, UnitId)> = self
            .player_units_ordered(owner)
            .map(|unit| (self.pass_rank(unit), unit.id))
            .collect();
        if owner != BARBARIANS {
            units.sort_by_key(|&(rank, _)| rank);
        }
        for &(_, id) in &units {
            let Some(unit) = self.unit_by_id(id).cloned() else {
                continue;
            };
            let track_unit = log.want_summary
                && (unit.kind.is_military()
                    || matches!(unit.kind, UnitKind::Leader | UnitKind::Army)
                    || unit.kind.is_naval()
                    || unit.kind.is_aircraft()
                    || unit.kind.is_missile()
                    || unit.kind.is_nuclear_weapon());
            let before_pos = (unit.x, unit.y);
            let before_moves = unit.moves_left;
            let dispatch = self.dispatch_ai_unit(owner, &unit, pass);
            if self.charge_of(&unit).is_some() {
                self.call_escorts(id);
            }
            if track_unit {
                self.log_dispatch(&mut log, &unit, dispatch, before_pos, before_moves);
            }
        }
        if owner != BARBARIANS {
            // What can still move has another go: a ship may have put it
            // ashore, or come to fetch it.
            for (_, id) in units {
                let Some(unit) = self
                    .unit_by_id(id)
                    .filter(|unit| self.is_still_movable(unit))
                    .cloned()
                else {
                    continue;
                };
                self.dispatch_ai_unit(owner, &unit, pass);
                if self.charge_of(&unit).is_some() {
                    self.call_escorts(id);
                }
            }
        }
        log
    }

    /// When a unit moves in its nation's turn: warships before the land
    /// units, transports once those have boarded (`0x44ba90`).
    fn pass_rank(&self, unit: &Unit) -> u8 {
        let has = |role| self.unit_has_role(unit, role);
        if unit.kind.is_naval() {
            match self.ship_role(unit) {
                Some(Role::NavalMissileTransport) => 1,
                Some(Role::NavalCarrier) => 2,
                Some(Role::NavalTransport) => 10,
                _ => 5,
            }
        } else if unit.kind.is_missile() {
            0
        } else if has(Role::AirTransport) {
            10
        } else if unit.kind.is_aircraft() {
            3
        } else if has(Role::Artillery) {
            4
        } else if has(Role::Army) {
            8
        } else if has(Role::Defense) {
            7
        } else if has(Role::Offense) {
            6
        } else {
            9
        }
    }

    /// Choose and run the first matching behavior for one unit; the returned
    /// label names it in the turn summary.
    fn dispatch_ai_unit(&mut self, owner: usize, unit: &Unit, pass: &mut UnitPass) -> &'static str {
        let id = unit.id;
        let profiler = self.trace.profiler();
        if unit.moves_left <= 0 {
            self.trace.count_operation("ai.units.no_moves_skipped", 1);
            return "no_moves";
        }
        if unit.kind.fuel_capacity() == 0
            && unit
                .transport
                .and_then(|boat| self.unit_by_id(boat))
                .is_some_and(|boat| boat.owner == owner)
        {
            // The ship decides.
            return "cargo_passenger";
        }
        if Some(id) == pass.muster_guard {
            self.cancel_goto_order(id);
            self.fortify_unit(id);
            return "pass.muster_guard";
        }
        if pass.held.contains(&id) {
            self.fortify_unit(id);
            return "city_defender";
        }
        if self.escorts_a_charge(id) && self.follow_charge(id) {
            return "guard";
        }
        if self.raids(id) {
            return "raids";
        }
        if unit.kind.is_naval() && owner != BARBARIANS {
            let _profile = profiler.scope("ai.units.ships");
            return match self.ship_role(unit) {
                Some(Role::NavalTransport) => {
                    self.run_ai_transport(id, &mut pass.weakest_cities, &mut pass.fleet)
                }
                Some(Role::NavalCarrier) => self.run_ai_carrier(unit, &mut pass.fleet),
                Some(Role::NavalMissileTransport) => {
                    self.run_ai_missile_ship(unit, &mut pass.fleet)
                }
                _ => self.run_ai_warship(id, &mut pass.fleet),
            };
        }
        if unit.kind.has_ai_strategy(Role::Defense)
            && owner != BARBARIANS
            && unit.transport.is_none()
            && !pass.counterattacks.contains(&id)
            && !pass.reinforcements.contains(&id)
            && self.boards_ship_here(unit)
        {
            return "boards_ship";
        }
        if unit.kind == UnitKind::Leader {
            let _profile = profiler.scope("ai.units.great_leader");
            self.run_ai_great_leader(unit);
            return "great_leader";
        }
        if unit.kind.is_nuclear_weapon() {
            let _profile = profiler.scope("ai.units.nuclear");
            self.run_ai_nuclear_strike(id);
            self.missile_boards(id);
            return "nuclear";
        }
        if unit.kind.is_fixed_wing_aircraft() {
            let _profile = profiler.scope("ai.units.aircraft");
            self.run_ai_strike_aircraft(unit);
            return "strike_aircraft";
        }
        // A city keeps its gun. Any other goes nowhere without an escort, and
        // runs from danger before it fires.
        let mut gun_waits = false;
        if self.charge_of(unit) == Some(Charge::Artillery)
            && owner != BARBARIANS
            && unit.transport.is_none()
        {
            if self.keeps_artillery_in_city(unit) {
                self.clear_ai_guard(id);
                self.cancel_goto_order(id);
                if !self.run_ai_bombard(unit) {
                    self.fortify_unit(id);
                }
                return "city_defender";
            }
            gun_waits = !self.travels_with_escort(unit);
            if self
                .unit_by_id(id)
                .is_none_or(|now| (now.x, now.y) != (unit.x, unit.y))
            {
                return "flees";
            }
        }
        // Ranged bombardment is an action on the current tile; try it
        // before city defense, guard, or movement automation spends moves.
        let _profile = profiler.scope("ai.units.bombard");
        let bombarded = self.run_ai_bombard(unit);
        drop(_profile);
        if bombarded {
            return "bombard";
        }
        if gun_waits {
            return "awaits_escort";
        }
        let _profile = profiler.scope("ai.units.bombard_approach");
        let approached = self.run_ai_bombard_approach(unit);
        drop(_profile);
        if approached {
            return "bombard_approach";
        }
        if let Some(home) = pass.city_defender_homes.get(&id).copied() {
            // dai_manage_military tries Hunter management before the
            // DEFEND_HOME task, even for a unit selected by dai_set_defenders.
            if owner != BARBARIANS && crate::sim::action_rules::unit_has_role(unit.kind, "Hunter") {
                let _profile = profiler.scope("ai.units.city_hunter");
                if self.run_existing_hunter(unit, &mut pass.claimed_targets) {
                    return "hunter";
                }
            }
            let _profile = profiler.scope("ai.units.city_defender");
            self.manage_ai_city_defender(id, home);
            return "city_defender";
        }
        let sent = pass.counterattacks.contains(&id) || pass.reinforcements.contains(&id);
        if !sent && self.escort_a_charge(unit, EscortCall::First) {
            return "guard";
        }
        let _profile = profiler.scope("ai.units.assigned_guard");
        let guarded = self.ai.memory.guard_targets.contains_key(&id) && self.run_ai_guard(id);
        drop(_profile);
        if guarded {
            return "guard";
        }
        if unit.kind.fuel_capacity() > 0 {
            let _profile = profiler.scope("ai.units.aircraft");
            self.run_ai_strike_aircraft(unit);
            return "strike_aircraft";
        }
        if pass.counterattacks.contains(&id) {
            return "counterattack";
        }
        if pass.reinforcements.contains(&id) {
            return "reinforce";
        }
        if self.is_land_attacker(unit) && unit.transport.is_none() {
            let _profile = profiler.scope("ai.units.attacker");
            return self.run_ai_attacker(id, pass);
        }
        if unit.kind.stats().can_found && owner != BARBARIANS {
            // A Settler in port boards before the ships sail.
            let boards = self
                .city_at(unit.x, unit.y)
                .is_some_and(|city| self.ship_to_board(unit, city).is_some());
            if boards {
                self.run_ai_founder(unit);
            }
            return "civilian";
        }
        if unit.kind.is_worker() || unit.kind.stats().can_found {
            return "civilian";
        }
        if owner == BARBARIANS
            && unit.kind.is_naval()
            && unit.kind != UnitKind::Submarine
            && unit.kind.transport_capacity() > 0
        {
            self.run_barbarian_ship(unit);
            return "barbarian_ship";
        }
        if owner != BARBARIANS && crate::sim::action_rules::unit_has_role(unit.kind, "Hunter") {
            let _profile = profiler.scope("ai.units.hunter");
            if self.run_existing_hunter(unit, &mut pass.claimed_targets) {
                return "hunter";
            }
        }
        if self.escort_a_charge(unit, EscortCall::Second) {
            return "guard";
        }
        let _profile = profiler.scope("ai.units.guard_assignment");
        let assigned_guard = unit.kind.is_military()
            && !unit.kind.is_aircraft()
            && !Self::is_ai_ferry(unit.kind)
            && self.run_ai_guard(id);
        drop(_profile);
        if assigned_guard {
            return "guard";
        }
        if unit.kind.has_ai_strategy(Role::Defense)
            && owner != BARBARIANS
            && unit.transport.is_none()
        {
            if unit.hp < unit.max_hit_points() && self.goes_to_heal(unit) {
                return "heals";
            }
            if self.goes_raiding(unit) {
                return "raids";
            }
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
                    && pass
                        .coordinated_objective
                        .is_some_and(|objective| self.run_coordinated_ground_order(unit, objective))
                {
                    return "pass.coordinated_objective";
                }
                if unit.kind.is_military()
                    && !unit.kind.is_aircraft()
                    && !unit.kind.is_naval()
                    && owner != BARBARIANS
                {
                    let _profile = profiler.scope("ai.fallback.ground_mission");
                    if pass
                        .coordinated_objective
                        .is_some_and(|objective| self.run_coordinated_ground_order(unit, objective))
                    {
                        return "pass.coordinated_objective";
                    }
                    if !pass
                        .ground_missions
                        .get(&id)
                        .is_some_and(|target| self.run_ground_mission(unit, target))
                    {
                        self.ai.memory.ground_targets.remove(&id);
                        self.cancel_goto_order(id);
                        if self.escort_a_charge(unit, EscortCall::Last) {
                            return "guard";
                        }
                        self.run_auto_explorer(id);
                        return "fallback_explore";
                    }
                    return "ground_invasion";
                }
                let _profile = profiler.scope("ai.fallback.enemy_city_response");
                if let Some(target) = self
                    .cities
                    .iter()
                    .filter(|c| self.at_war(c.owner, owner))
                    .min_by_key(|c| self.map_distance(unit.x, unit.y, c.x, c.y))
                    .cloned()
                {
                    self.set_goto_order(id, (target.x, target.y));
                    self.ai_goto_unit(id, (target.x, target.y), GotoTask::Attack);
                    "fallback_attack"
                } else if owner == BARBARIANS {
                    self.wander_unit(id);
                    "wander"
                } else {
                    self.cancel_goto_order(id);
                    self.run_auto_explorer(id);
                    "fallback_explore"
                }
            }
        }
    }

    /// Conquests' own order for an attacker or Army, decided again for as
    /// long as it moves. The muster before a war is ours.
    fn run_ai_attacker(&mut self, id: UnitId, pass: &mut UnitPass) -> &'static str {
        let mut label = "idle";
        while let Some(unit) = self
            .unit_by_id(id)
            .filter(|unit| unit.moves_left > 0 && unit.transport.is_none())
            .cloned()
        {
            self.call_escorts(id);
            label = self.attacker_order(&unit, pass);
            if self.unit_by_id(id).is_none_or(|now| {
                (now.x, now.y, now.moves_left) == (unit.x, unit.y, unit.moves_left)
            }) {
                break;
            }
        }
        label
    }

    fn attacker_order(&mut self, unit: &Unit, pass: &mut UnitPass) -> &'static str {
        self.ai.memory.ground_targets.remove(&unit.id);
        if let Some(label) = self.attacker_goes_to_war(unit, &mut pass.attackers) {
            return label;
        }
        if pass
            .coordinated_objective
            .is_some_and(|objective| self.run_coordinated_ground_order(unit, objective))
        {
            return "pass.coordinated_objective";
        }
        if self.escort_a_charge(unit, EscortCall::Last) {
            return "guard";
        }
        self.attacker_without_target(unit, &mut pass.attackers)
    }

    pub(in crate::sim::agents) fn escort_a_charge(
        &mut self,
        unit: &Unit,
        call: EscortCall,
    ) -> bool {
        let sought = self.charges_sought(unit, call);
        self.take_charge(unit, &sought) && self.follow_charge(unit.id)
    }

    fn log_dispatch(
        &self,
        log: &mut DispatchLog,
        unit: &Unit,
        dispatch: &'static str,
        before_pos: (i32, i32),
        before_moves: i32,
    ) {
        let id = unit.id;
        *log.counts.entry(dispatch).or_default() += 1;
        if unit.kind == UnitKind::Army {
            log.army_dispatches
                .insert(id, (dispatch, before_pos, before_moves));
        }
        if log.at_war_now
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
            log.idle_wartime_military += 1;
        }
    }

    /// Emit the military turn summary for the pass just run, if observed.
    pub(super) fn trace_ai_turn_summary(
        &mut self,
        owner: usize,
        log: DispatchLog,
        pass: &UnitPass,
    ) {
        if !log.want_summary {
            return;
        }
        let DispatchLog {
            war_enemies,
            at_war_now,
            counts: dispatch_counts,
            army_dispatches,
            idle_wartime_military,
            ..
        } = log;
        let coordinated_objective = pass.coordinated_objective;
        let cities = self.cities_owned_by(owner).count();
        let army_limit =
            cities / crate::rules::engine_rules::GreatLeaderSettings::campaign().cities_per_army;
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
            coordinated_objective: coordinated_status,
            armies,
        });
    }
}
