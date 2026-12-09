//! Report layout. The JSON shape is independent of how counters are grouped.

use super::Military;
use crate::analytics::AnalysisOutput;
use serde_json::{Value, json};

impl Military {
    pub(super) fn publish_metrics(&self, out: &mut AnalysisOutput) {
        let nations: Vec<Value> = self
            .nations
            .iter()
            .map(|(&id, n)| {
                let exchange_ratio = if n.combat.shields_lost > 0 {
                    Some(
                        ((n.combat.shields_destroyed as f64 / n.combat.shields_lost as f64) * 100.0).round()
                            / 100.0,
                    )
                } else if n.combat.shields_destroyed > 0 {
                    Some(n.combat.shields_destroyed as f64)
                } else {
                    None
                };
                let unused_unlocked_roles: Vec<&String> = n
                    .force
                    .unlocked_war_turns
                    .iter()
                    .filter(|(role, turns)| {
                        **turns > 0
                            && n.force.roles_built.get(*role).copied().unwrap_or(0) == 0
                            && n.force.roles_fielded_peak.get(*role).copied().unwrap_or(0) == 0
                    })
                    .map(|(role, _)| role)
                    .collect();
                json!({
                    "id": id,
                    "name": n.name,
                    "alive": n.alive,
                    "war_turns": n.force.war_turns,
                    "war_footing_turns": n.force.war_footing_turns,
                    "peak_military_units": n.force.peak_military_units,
                    "peak_elite_land_units": n.force.peak_elite_land_units,
                    "unlocked_roles": n.force.unlocked_roles,
                    "unlocked_war_turns": n.force.unlocked_war_turns,
                    "roles_built": n.force.roles_built,
                    "roles_fielded_peak": n.force.roles_fielded_peak,
                    "unlocked_but_never_used_in_war": unused_unlocked_roles,
                    "production_decisions": {
                        "selected_by_role": n.production.selected_by_role,
                        "military_stage_wins": n.production.stage_wins,
                        "suppressed_by_reason": n.production.suppressed_by_reason,
                    },
                    "dispatch_unit_turns": n.production.dispatch_unit_turns,
                    "idle_wartime_unit_turns": n.production.idle_wartime_unit_turns,
                    "combat": {
                        "attacks": n.combat.attacks,
                        "attack_wins": n.combat.attack_wins,
                        "defenses": n.combat.defenses,
                        "defense_wins": n.combat.defense_wins,
                        "city_attacks": n.combat.city_attacks,
                        "city_captures": n.combat.city_captures,
                        "softened_city_attacks": n.combat.softened_city_attacks,
                        "shields_destroyed": n.combat.shields_destroyed,
                        "shields_lost": n.combat.shields_lost,
                        "exchange_ratio": exchange_ratio,
                    },
                    "bombard": {
                        "shots": n.bombard.shots,
                        "shots_by_role": n.bombard.shots_by_role,
                        "aircraft_shots": n.bombard.aircraft_shots,
                        // Retained for report compatibility. This legacy bucket
                        // means every role except bomber and fighter; it is not
                        // limited to ground and naval units.
                        "ground_naval_shots": n.bombard.ground_naval_shots,
                        "precision_shots": n.bombard.precision_shots,
                        "intercepted": n.bombard.intercepted,
                        "hp_damage": n.bombard.hp_damage,
                        "units_killed": n.bombard.units_killed,
                        "buildings_destroyed": n.bombard.buildings_destroyed,
                        "population_lost": n.bombard.population_lost,
                        "terrain_destroyed": n.bombard.terrain_destroyed,
                        "targets_by_kind": n.bombard.targets_by_kind,
                    },
                    "air_and_missiles": {
                        "missions_by_type": n.air.missions_by_type,
                        "interceptions": n.air.interceptions,
                        "interception_kills": n.air.interception_kills,
                        "paradrops": n.air.paradrops,
                        "paradrops_succeeded": n.air.paradrops_succeeded,
                        "cruise_missile_launches": n.air.cruise_missile_launches,
                        "cruise_missiles_expended": n.air.cruise_missiles_expended,
                        "nuclear_strikes": n.air.nuclear_strikes,
                        "nuclear_sdi_intercepts": n.air.nuclear_sdi_intercepts,
                        "nuclear_units_killed": n.air.nuclear_units_killed,
                        "nuclear_cities_hit": n.air.nuclear_cities_hit,
                    },
                    "leaders_and_armies": {
                        "elite_kills": n.leaders.elite_kills,
                        "eligible_leader_kills": n.leaders.eligible_kills,
                        "leader_rolls_attempted": n.leaders.rolls_attempted,
                        "expected_leaders": (n.leaders.expected * 1000.0).round() / 1000.0,
                        "leaders_spawned": n.leaders.spawned,
                        "ineligible_elite_kills_by_reason": n.leaders.ineligible_elite_kills_by_reason,
                        "leader_actions": n.leaders.actions,
                        "leader_rushed_when_army_legal": n.leaders.rushed_when_army_legal,
                        "leader_shields_saved": n.leaders.shields_saved,
                        "armies_formed": n.armies.formed,
                        "army_members_loaded": n.armies.members_loaded,
                        "army_unit_turns": n.armies.unit_turns,
                        "army_empty_turns": n.armies.empty_turns,
                        "army_active_turns": n.armies.active_turns,
                        "army_moved_turns": n.armies.moved_turns,
                        "army_dispatch_counts": n.armies.dispatch_counts,
                        "army_attacks": n.armies.attacks,
                        "army_attack_wins": n.armies.attack_wins,
                        "army_defenses": n.armies.defenses,
                        "army_defense_wins": n.armies.defense_wins,
                        "army_losses": n.armies.losses,
                    },
                    "coordinated_wars": {
                        "objective_turns": n.coordinated.objective_turns,
                        "ready_turns": n.coordinated.objective_ready_turns,
                        "max_stalled_streak": n.coordinated.objective_max_stalled_streak,
                        "assault_transports_dispatched": n.coordinated.assault_transports_dispatched,
                    },
                })
            })
            .collect();
        let wars: Vec<Value> = self
            .wars
            .iter()
            .map(|w| {
                json!({
                    "players": w.players,
                    "names": w.names,
                    "start_turn": w.start_turn,
                    "end_turn": w.end_turn,
                    "active": w.active,
                    "combats": w.combats,
                    "bombards": w.bombards,
                    "bombards_by_role": w.bombards_by_role,
                    "air_strikes": w.air_strikes,
                    "nuclear_strikes": w.nuclear_strikes,
                    "cities_captured_by": w.cities_captured_by,
                    "shields_destroyed_by": w.shields_destroyed_by,
                    "armies_engaged": w.armies_engaged,
                })
            })
            .collect();
        out.metric("nations", json!(nations));
        out.metric("wars", json!(wars));
        out.metric(
            "totals",
            json!({
                "combats": self.combats_total,
                "bombards": self.bombards_total,
                "bombards_by_role": self.bombards_by_role,
                "air_missions": self.air_missions_total,
                "missile_launches": self.missile_launches_total,
                "nuclear_strikes": self.nuclear_strikes_total,
                "eligible_leader_kills": self.eligible_leader_kills_total,
                "leaders_spawned": self.leaders_spawned_total,
                "armies_formed": self.armies_formed_total,
                "army_combats": self.army_combats_total,
                "event_counts_complete": self.dropped == 0,
            }),
        );
        out.metric("recent_combats", json!(self.recent_combats));
        out.metric("recent_strikes", json!(self.recent_strikes));
        out.metric("recent_leader_events", json!(self.recent_leader_events));
        out.metric("event_counts_complete", self.dropped == 0);
    }
}
