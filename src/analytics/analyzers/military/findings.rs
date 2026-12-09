//! Findings raised from a nation's per-turn military summary.

use super::groups::NationMilitary;
use super::{
    ARMY_UNDERUTILIZED_STREAK_THRESHOLD, IDLE_WAR_STREAK_THRESHOLD,
    LEADER_SHORTFALL_EXPECTED_THRESHOLD, STRATEGIC_ROLES, UNUSED_ROLE_WAR_TURNS_THRESHOLD,
};
use crate::analytics::AnalysisOutput;
use crate::sim::trace::Entity;
use serde_json::{Value, json};

/// Facts of one turn summary that are not kept in [`NationMilitary`].
pub(super) struct TurnFacts {
    pub owner: usize,
    pub idle_wartime: u64,
    pub total_military: usize,
    pub objective_stalled: bool,
    pub objective_evidence: Value,
}

/// Raises this turn's findings for one nation, after collection updated its counters.
pub(super) fn emit(
    n: &NationMilitary,
    facts: &TurnFacts,
    armies: &Value,
    out: &mut AnalysisOutput,
) {
    let TurnFacts {
        owner,
        idle_wartime,
        total_military,
        objective_stalled,
        ref objective_evidence,
    } = *facts;
    let idle_streak = n.activity.idle_war_streak;
    let army_streak = n.activity.army_underutilized_streak;
    let stalled_streak = n.coordinated.objective_stalled_streak;
    let mut unused_role_alerts: Vec<(String, u32)> = Vec::new();
    for &role in STRATEGIC_ROLES {
        let turns = n.force.unlocked_war_turns.get(role).copied().unwrap_or(0);
        let built = n.force.roles_built.get(role).copied().unwrap_or(0);
        let peak = n.force.roles_fielded_peak.get(role).copied().unwrap_or(0);
        if turns >= UNUSED_ROLE_WAR_TURNS_THRESHOLD && built == 0 && peak == 0 {
            unused_role_alerts.push((role.to_owned(), turns));
        }
    }
    let leader_shortfall = (n.leaders.expected >= LEADER_SHORTFALL_EXPECTED_THRESHOLD
        && n.leaders.spawned == 0)
        .then_some((n.leaders.eligible_kills, n.leaders.expected));

    out.check(
        format!("war_army_idle:{owner}"),
        "war_army_idle",
        vec![Entity::Civilization(owner)],
        idle_streak >= IDLE_WAR_STREAK_THRESHOLD,
        "AI military stayed mostly idle without combat or bombardment during an active war",
        json!({
            "owner": owner,
            "idle_war_streak": idle_streak,
            "idle_wartime_military": idle_wartime,
            "total_military": total_military,
        }),
    );
    out.check(
        format!("war_objective_stalled:{owner}"),
        "war_objective_stalled",
        vec![Entity::Civilization(owner)],
        objective_stalled,
        "Coordinated war objective remained unready for an extended period",
        json!({
            "owner": owner,
            "stalled_streak": stalled_streak,
            "detail": objective_evidence,
        }),
    );
    out.check(
        format!("army_underutilized:{owner}"),
        "army_underutilized",
        vec![Entity::Civilization(owner)],
        army_streak >= ARMY_UNDERUTILIZED_STREAK_THRESHOLD,
        "Owned Army remained empty or inactive during wartime",
        json!({
            "owner": owner,
            "streak": army_streak,
            "armies": armies,
        }),
    );
    for (role, turns) in unused_role_alerts {
        out.check(
                format!("unlocked_role_unused_in_war:{owner}:{role}"),
                "unlocked_role_unused_in_war",
                vec![Entity::Civilization(owner)],
                true,
                "Civilization had a strategic military unit role unlocked during war but never built or fielded one",
                json!({
                    "owner": owner,
                    "role": role,
                    "unlocked_war_turns": turns,
                }),
            );
    }
    if let Some((eligible, expected)) = leader_shortfall {
        out.check(
                format!("leader_spawn_shortfall:{owner}"),
                "leader_spawn_shortfall",
                vec![Entity::Civilization(owner)],
                true,
                "Eligible elite kills accumulated high expected Great Leader spawns without producing one",
                json!({
                    "owner": owner,
                    "eligible_leader_kills": eligible,
                    "expected_leaders": (expected * 1000.0).round() / 1000.0,
                }),
            );
    }
}
