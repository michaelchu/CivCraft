//! Collection: folds trace events and snapshots into [`Military`] state.

use super::findings::{self, TurnFacts};
use super::groups::WarEpisode;
use super::{Military, OBJECTIVE_STALL_THRESHOLD};
use crate::analytics::AnalysisOutput;
use crate::sim::{
    Pact,
    military_observation::military_role_for_unit_name,
    observation::{DiplomacySnapshot, Snapshot},
    trace::Event,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

impl Military {
    pub(super) fn handle_combat(&mut self, event: &Event, out: &mut AnalysisOutput) {
        let p = &event.payload;
        let Some(attacker_owner) = p["attacker_owner"].as_u64().map(|v| v as usize) else {
            return;
        };
        let Some(defender_owner) = p["defender_owner"].as_u64().map(|v| v as usize) else {
            return;
        };
        let winner = p["winner"].as_str().unwrap_or("none");
        let attacker_cost = p["attacker_cost"].as_i64().unwrap_or(0);
        let defender_cost = p["defender_cost"].as_i64().unwrap_or(0);
        let attacker_elite = p["attacker_elite"].as_bool().unwrap_or(false);
        let defender_elite = p["defender_elite"].as_bool().unwrap_or(false);
        let attacker_is_army = p["attacker_is_army"].as_bool().unwrap_or(false);
        let defender_is_army = p["defender_is_army"].as_bool().unwrap_or(false);
        let city_attack = p["city_id"].is_number();
        let city_captured = p["city_captured"].as_bool().unwrap_or(false);
        let defender_was_damaged = p["defender_was_damaged"].as_bool().unwrap_or(false);
        let missile_expended = p["missile_expended"].as_bool().unwrap_or(false);
        let powerless = p["powerless_combat"].as_bool().unwrap_or(false);
        let leader_eligible = p["leader_eligible"].as_bool().unwrap_or(false);
        let leader_reason = p["leader_ineligible_reason"].as_str();
        let leader_denom = p["leader_roll_denominator"].as_i64();

        self.combats_total += 1;
        if attacker_is_army || defender_is_army {
            self.army_combats_total += 1;
        }
        if leader_eligible {
            self.eligible_leader_kills_total += 1;
        }

        {
            let a = self.nation(attacker_owner);
            a.combat.attacks += 1;
            a.activity.last_combat_action_turn = Some(event.turn);
            if city_attack {
                a.combat.city_attacks += 1;
                if defender_was_damaged {
                    a.combat.softened_city_attacks += 1;
                }
            }
            if city_captured {
                a.combat.city_captures += 1;
            }
            if missile_expended {
                a.air.cruise_missiles_expended += 1;
            }
            if attacker_is_army {
                a.armies.attacks += 1;
                a.activity.last_army_combat_turn = Some(event.turn);
            }
            if winner == "attacker" {
                a.combat.attack_wins += 1;
                a.combat.shields_destroyed += defender_cost;
                if attacker_is_army {
                    a.armies.attack_wins += 1;
                }
                if attacker_elite && !powerless {
                    a.leaders
                        .record_elite_kill(leader_eligible, leader_denom, leader_reason);
                }
            } else if winner == "defender" {
                a.combat.shields_lost += attacker_cost;
                if attacker_is_army {
                    a.armies.losses += 1;
                }
            }
        }
        {
            let d = self.nation(defender_owner);
            d.combat.defenses += 1;
            d.activity.last_combat_action_turn = Some(event.turn);
            if defender_is_army {
                d.armies.defenses += 1;
                d.activity.last_army_combat_turn = Some(event.turn);
            }
            if winner == "defender" {
                d.combat.defense_wins += 1;
                d.combat.shields_destroyed += attacker_cost;
                if defender_is_army {
                    d.armies.defense_wins += 1;
                }
                if defender_elite && !powerless {
                    d.leaders
                        .record_elite_kill(leader_eligible, leader_denom, leader_reason);
                }
            } else if winner == "attacker" {
                d.combat.shields_lost += defender_cost;
                if defender_is_army {
                    d.armies.losses += 1;
                }
            }
        }

        if let Some((war, att_slot)) = self.active_war_mut(attacker_owner, defender_owner) {
            let def_slot = 1 - att_slot;
            war.combats += 1;
            if attacker_is_army || defender_is_army {
                war.armies_engaged += 1;
            }
            if winner == "attacker" {
                war.shields_destroyed_by[att_slot] += defender_cost;
            } else if winner == "defender" {
                war.shields_destroyed_by[def_slot] += attacker_cost;
            }
            if city_captured {
                war.cities_captured_by[att_slot] += 1;
            }
        }

        Self::push_recent(
            &mut self.recent_combats,
            json!({
                "turn": event.turn,
                "evidence": out.evidence(),
                "attacker_owner": attacker_owner,
                "attacker_kind": p["attacker_kind"],
                "defender_owner": defender_owner,
                "defender_kind": p["defender_kind"],
                "winner": winner,
                "city_captured": city_captured,
                "army_battle": attacker_is_army || defender_is_army,
                "leader_eligible": leader_eligible,
                "leader_created_id": p["leader_created_id"],
            }),
        );
    }

    pub(super) fn handle_leader(&mut self, event: &Event, out: &mut AnalysisOutput) {
        let p = &event.payload;
        let Some(owner) = p["owner"].as_u64().map(|v| v as usize) else {
            return;
        };
        let Some(action) = p["action"].as_str() else {
            return;
        };
        let n = self.nation(owner);
        *n.leaders.actions.entry(action.to_owned()).or_default() += 1;
        match action {
            "spawned" => {
                n.leaders.rolls_attempted += 1;
                n.leaders.spawned += 1;
                self.leaders_spawned_total += 1;
            }
            "roll_missed" => {
                n.leaders.rolls_attempted += 1;
            }
            "rushed_building" => {
                n.leaders.shields_saved += p["shields_saved"].as_i64().unwrap_or(0);
                if p["can_form_army"].as_bool().unwrap_or(false) {
                    n.leaders.rushed_when_army_legal += 1;
                }
            }
            "formed_army" => {
                n.armies.formed += 1;
                self.armies_formed_total += 1;
            }
            "army_member_loaded" => {
                n.armies.members_loaded += 1;
            }
            _ => {}
        }
        if matches!(
            action,
            "spawned" | "rushed_building" | "formed_army" | "army_member_loaded"
        ) {
            Self::push_recent(
                &mut self.recent_leader_events,
                json!({
                    "turn": event.turn,
                    "evidence": out.evidence(),
                    "event": p,
                }),
            );
        }
    }

    pub(super) fn handle_bombard(&mut self, event: &Event, out: &mut AnalysisOutput) {
        let p = &event.payload;
        let Some(owner) = p["attacker_owner"].as_u64().map(|v| v as usize) else {
            return;
        };
        let role = p["attacker_role"].as_str().unwrap_or("other");
        let target_kind = p["target_kind"].as_str().unwrap_or("other");
        let precision = p["precision"].as_bool().unwrap_or(false);
        let intercepted = p["intercepted"].as_bool().unwrap_or(false);
        let hp_damage = p["hp_damage"].as_i64().unwrap_or(0);
        let units_killed = p["units_killed"].as_u64().unwrap_or(0);
        let population_lost = p["population_lost"].as_i64().unwrap_or(0);
        let terrain_destroyed = p["terrain_destroyed"]
            .as_array()
            .map_or(0, |items| items.len() as u64);
        let missile_expended = p["missile_expended"].as_bool().unwrap_or(false);
        let target_owner = p["target_owner"].as_u64().map(|v| v as usize);

        self.bombards_total += 1;
        *self.bombards_by_role.entry(role.to_owned()).or_default() += 1;
        {
            let n = self.nation(owner);
            n.bombard.shots += 1;
            *n.bombard.shots_by_role.entry(role.to_owned()).or_default() += 1;
            n.activity.last_combat_action_turn = Some(event.turn);
            if matches!(role, "bomber" | "fighter") {
                n.bombard.aircraft_shots += 1;
            } else {
                n.bombard.ground_naval_shots += 1;
            }
            if precision {
                n.bombard.precision_shots += 1;
            }
            if intercepted {
                n.bombard.intercepted += 1;
            }
            n.bombard.hp_damage += hp_damage;
            n.bombard.units_killed += units_killed;
            if p["building_destroyed"].is_string() {
                n.bombard.buildings_destroyed += 1;
            }
            n.bombard.population_lost += population_lost;
            n.bombard.terrain_destroyed += terrain_destroyed;
            if missile_expended {
                n.air.cruise_missiles_expended += 1;
            }
            *n.bombard
                .targets_by_kind
                .entry(target_kind.to_owned())
                .or_default() += 1;
        }
        if let Some(other) = target_owner
            && let Some((war, _)) = self.active_war_mut(owner, other)
        {
            war.bombards += 1;
            *war.bombards_by_role.entry(role.to_owned()).or_default() += 1;
            if matches!(role, "bomber" | "fighter") {
                war.air_strikes += 1;
            }
        }
        Self::push_recent(
            &mut self.recent_strikes,
            json!({
                "turn": event.turn,
                "kind": "bombard",
                "evidence": out.evidence(),
                "owner": owner,
                "unit_kind": p["attacker_kind"],
                "target_kind": target_kind,
                "hp_damage": hp_damage,
                "units_killed": units_killed,
                "building_destroyed": p["building_destroyed"],
                "intercepted": intercepted,
            }),
        );
    }

    pub(super) fn handle_air_mission(&mut self, event: &Event, out: &mut AnalysisOutput) {
        let p = &event.payload;
        let Some(owner) = p["owner"].as_u64().map(|v| v as usize) else {
            return;
        };
        let Some(mission) = p["mission"].as_str() else {
            return;
        };
        let succeeded = p["succeeded"].as_bool().unwrap_or(false);
        let target_owner = p["target_owner"].as_u64().map(|v| v as usize);

        self.air_missions_total += 1;
        if mission == "missile_launch" {
            self.missile_launches_total += 1;
        }
        {
            let n = self.nation(owner);
            *n.air
                .missions_by_type
                .entry(mission.to_owned())
                .or_default() += 1;
            match mission {
                "interception" => {
                    n.air.interceptions += 1;
                    if succeeded {
                        n.air.interception_kills += 1;
                    }
                    n.activity.last_combat_action_turn = Some(event.turn);
                }
                "paradrop" => {
                    n.air.paradrops += 1;
                    if succeeded {
                        n.air.paradrops_succeeded += 1;
                    }
                    n.activity.last_combat_action_turn = Some(event.turn);
                }
                "missile_launch" => {
                    n.air.cruise_missile_launches += 1;
                    n.activity.last_combat_action_turn = Some(event.turn);
                }
                "air_strike" | "bombard" => {
                    n.activity.last_combat_action_turn = Some(event.turn);
                }
                _ => {}
            }
        }
        if mission == "air_strike"
            && let Some(other) = target_owner
            && let Some((war, _)) = self.active_war_mut(owner, other)
        {
            war.air_strikes += 1;
        }
        if matches!(
            mission,
            "interception" | "paradrop" | "missile_launch" | "air_strike"
        ) {
            Self::push_recent(
                &mut self.recent_strikes,
                json!({
                    "turn": event.turn,
                    "kind": mission,
                    "evidence": out.evidence(),
                    "owner": owner,
                    "unit_kind": p["kind"],
                    "to": p["to"],
                    "succeeded": succeeded,
                }),
            );
        }
    }

    pub(super) fn handle_nuclear(&mut self, event: &Event, out: &mut AnalysisOutput) {
        let p = &event.payload;
        let Some(owner) = p["owner"].as_u64().map(|v| v as usize) else {
            return;
        };
        let intercepted = p["intercepted_by_sdi"].is_number();
        let units_killed = p["units_killed"].as_i64().unwrap_or(0);
        let cities_hit = p["cities_hit"].as_u64().unwrap_or(0);
        let target_owner = p["target_owner"].as_u64().map(|v| v as usize);

        self.nuclear_strikes_total += 1;
        {
            let n = self.nation(owner);
            n.air.nuclear_strikes += 1;
            n.activity.last_combat_action_turn = Some(event.turn);
            if intercepted {
                n.air.nuclear_sdi_intercepts += 1;
            } else {
                n.air.nuclear_units_killed += units_killed;
                n.air.nuclear_cities_hit += cities_hit;
            }
        }
        if let Some(other) = target_owner
            && let Some((war, _)) = self.active_war_mut(owner, other)
        {
            war.nuclear_strikes += 1;
        }
        Self::push_recent(
            &mut self.recent_strikes,
            json!({
                "turn": event.turn,
                "kind": "nuclear_strike",
                "evidence": out.evidence(),
                "owner": owner,
                "unit_kind": p["kind"],
                "action": p["action"],
                "intercepted_by_sdi": p["intercepted_by_sdi"],
                "units_killed": units_killed,
                "cities_hit": cities_hit,
            }),
        );
    }

    pub(super) fn handle_production_decision(&mut self, event: &Event) {
        let p = &event.payload;
        let Some(owner) = p["owner"].as_u64().map(|v| v as usize) else {
            return;
        };
        let changed = p["changed"].as_bool().unwrap_or(false);
        let n = self.nation(owner);
        if changed && let Some(role) = p["selected_role"].as_str() {
            *n.production
                .selected_by_role
                .entry(role.to_owned())
                .or_default() += 1;
        }
        if changed
            && let Some(stage) = p["military_stage"].as_str()
            && p["suppressed_reason"].is_null()
        {
            *n.production.stage_wins.entry(stage.to_owned()).or_default() += 1;
        }
        if let Some(reason) = p["suppressed_reason"].as_str() {
            *n.production
                .suppressed_by_reason
                .entry(reason.to_owned())
                .or_default() += 1;
        }
    }

    pub(super) fn handle_turn_summary(&mut self, event: &Event, out: &mut AnalysisOutput) {
        let p = &event.payload;
        let Some(owner) = p["owner"].as_u64().map(|v| v as usize) else {
            return;
        };
        let at_war = p["at_war"].as_bool().unwrap_or(false);
        let on_war_footing = p["on_war_footing"].as_bool().unwrap_or(false);
        let elite_land_units = p["elite_land_units"].as_u64().unwrap_or(0) as usize;
        let idle_wartime = p["idle_wartime_military"].as_u64().unwrap_or(0);
        let assault_dispatched = p["assault_transports_dispatched"].as_u64().unwrap_or(0);

        let mut total_military = 0_usize;
        let mut army_underutilized_this_turn = false;
        let mut has_army = false;
        let mut objective_stalled = false;
        let mut objective_evidence = Value::Null;

        {
            let n = self.nation(owner);
            if at_war {
                n.force.war_turns += 1;
            }
            if on_war_footing {
                n.force.war_footing_turns += 1;
            }
            n.force.peak_elite_land_units = n.force.peak_elite_land_units.max(elite_land_units);
            n.production.idle_wartime_unit_turns += idle_wartime;
            n.coordinated.assault_transports_dispatched += assault_dispatched;

            if let Some(roles) = p["unlocked_roles"].as_array() {
                for role in roles.iter().filter_map(Value::as_str) {
                    n.force.unlocked_roles.insert(role.to_owned());
                    if at_war {
                        *n.force
                            .unlocked_war_turns
                            .entry(role.to_owned())
                            .or_default() += 1;
                    }
                }
            }
            if let Some(units_by_role) = p["units_by_role"].as_object() {
                for (role, count) in units_by_role {
                    let count = count.as_u64().unwrap_or(0) as usize;
                    if role != "leader" {
                        total_military += count;
                    }
                    let peak = n.force.roles_fielded_peak.entry(role.clone()).or_default();
                    *peak = (*peak).max(count);
                }
            }
            n.force.peak_military_units = n.force.peak_military_units.max(total_military);

            if let Some(dispatches) = p["dispatch_counts"].as_object() {
                for (branch, count) in dispatches {
                    *n.production
                        .dispatch_unit_turns
                        .entry(branch.clone())
                        .or_default() += count.as_u64().unwrap_or(0);
                }
            }

            if let Some(armies) = p["armies"].as_array()
                && !armies.is_empty()
            {
                has_army = true;
                let mut any_empty_or_idle = false;
                for army in armies {
                    n.armies.unit_turns += 1;
                    let members = army["members"].as_u64().unwrap_or(0);
                    let moved = army["moved"].as_bool().unwrap_or(false);
                    let spent_moves = army["spent_moves"].as_bool().unwrap_or(false);
                    if let Some(branch) = army["dispatch"].as_str() {
                        *n.armies
                            .dispatch_counts
                            .entry(branch.to_owned())
                            .or_default() += 1;
                    }
                    if members == 0 {
                        n.armies.empty_turns += 1;
                        any_empty_or_idle = true;
                    } else if moved
                        || spent_moves
                        || n.activity.last_army_combat_turn == Some(event.turn)
                    {
                        n.armies.active_turns += 1;
                        if moved {
                            n.armies.moved_turns += 1;
                        }
                    } else if at_war {
                        any_empty_or_idle = true;
                    }
                }
                army_underutilized_this_turn = any_empty_or_idle;
            }
            if has_army && army_underutilized_this_turn {
                n.activity.army_underutilized_streak += 1;
            } else {
                n.activity.army_underutilized_streak = 0;
            }

            if let Some(obj) = p["coordinated_objective"].as_object() {
                n.coordinated.objective_turns += 1;
                let ready = obj
                    .get("force_ready")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let at_war_with_target = obj
                    .get("at_war_with_target")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if ready || at_war_with_target {
                    if ready {
                        n.coordinated.objective_ready_turns += 1;
                    }
                    n.coordinated.objective_stalled_streak = 0;
                } else {
                    n.coordinated.objective_stalled_streak += 1;
                    n.coordinated.objective_max_stalled_streak = n
                        .coordinated
                        .objective_max_stalled_streak
                        .max(n.coordinated.objective_stalled_streak);
                    objective_stalled =
                        n.coordinated.objective_stalled_streak >= OBJECTIVE_STALL_THRESHOLD;
                    objective_evidence = json!({
                        "stalled_streak": n.coordinated.objective_stalled_streak,
                        "objective": obj,
                    });
                }
            } else {
                n.coordinated.objective_stalled_streak = 0;
            }

            let had_action_this_turn = n.activity.last_combat_action_turn == Some(event.turn);
            if at_war
                && total_military >= 4
                && !had_action_this_turn
                && (idle_wartime as usize) * 2 >= total_military
            {
                n.activity.idle_war_streak += 1;
            } else {
                n.activity.idle_war_streak = 0;
            }
        }

        let facts = TurnFacts {
            owner,
            idle_wartime,
            total_military,
            objective_stalled,
            objective_evidence,
        };
        findings::emit(&self.nations[&owner], &facts, &p["armies"], out);
    }

    /// Reads civilizations, lifecycle and diplomacy providers from a boundary snapshot.
    pub(super) fn observe_snapshot(&mut self, snapshot: &Snapshot) {
        if let Some(civs) = snapshot.civilizations() {
            for civ in civs {
                let n = self.nation(civ.id);
                n.name = civ.name.clone();
                n.alive = civ.alive;
            }
        }
        if let Some(lifecycle) = snapshot.lifecycle() {
            for nation in self.nations.values_mut() {
                nation.force.roles_built.clear();
            }
            for row in &lifecycle.unit_totals {
                if row.built == 0 {
                    continue;
                }
                let role = military_role_for_unit_name(&row.kind);
                if role == "civilian" {
                    continue;
                }
                let n = self.nation(row.owner);
                *n.force.roles_built.entry(role.to_owned()).or_default() += row.built;
            }
        }
        if let Some(pairs) = snapshot.get::<Vec<DiplomacySnapshot>>("diplomacy") {
            let mut currently_at_war = BTreeSet::new();
            for pair in pairs {
                let key = Self::canonical_pair(pair.players[0], pair.players[1]);
                let at_war = pair.pact == Some(Pact::War) && pair.alive[0] && pair.alive[1];
                if at_war {
                    currently_at_war.insert(key);
                    if !self.active_wars.contains_key(&key) {
                        let idx = self.wars.len();
                        self.wars.push(WarEpisode::new(
                            [key.0, key.1],
                            if key.0 == pair.players[0] {
                                pair.names.clone()
                            } else {
                                [pair.names[1].clone(), pair.names[0].clone()]
                            },
                            snapshot.turn,
                        ));
                        self.active_wars.insert(key, idx);
                    }
                }
            }
            let ended: Vec<_> = self
                .active_wars
                .keys()
                .copied()
                .filter(|pair| !currently_at_war.contains(pair))
                .collect();
            for pair in ended {
                if let Some(idx) = self.active_wars.remove(&pair) {
                    self.wars[idx].active = false;
                    self.wars[idx].end_turn = Some(snapshot.turn);
                }
            }
        }
    }
}
