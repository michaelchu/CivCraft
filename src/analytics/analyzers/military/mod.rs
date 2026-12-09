//! Military effectiveness, force composition, combined-arms, Great Leader, and Army analytics.
//!
//! - `groups`: per-nation counter groups composed into `NationMilitary`.
//! - `collect`: folds trace events and snapshots into analyzer state.
//! - `findings`: findings raised from each nation's turn summary.
//! - `report`: the published metric layout.

mod collect;
mod findings;
mod groups;
mod report;
#[cfg(test)]
mod tests;

use crate::analytics::{AnalysisOutput, Analyzer, Descriptor};
use crate::sim::{observation::Snapshot, trace::Event};
use groups::{NationMilitary, WarEpisode};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};

const STRATEGIC_ROLES: &[&str] = &["bombard", "bomber", "fighter", "missile", "nuclear"];
const IDLE_WAR_STREAK_THRESHOLD: u32 = 5;
const OBJECTIVE_STALL_THRESHOLD: u32 = 10;
const UNUSED_ROLE_WAR_TURNS_THRESHOLD: u32 = 8;
const ARMY_UNDERUTILIZED_STREAK_THRESHOLD: u32 = 5;
const LEADER_SHORTFALL_EXPECTED_THRESHOLD: f64 = 3.0;
const RECENT_LIMIT: usize = 24;

#[derive(Default)]
pub(crate) struct Military {
    nations: BTreeMap<usize, NationMilitary>,
    wars: Vec<WarEpisode>,
    active_wars: BTreeMap<(usize, usize), usize>,
    combats_total: u64,
    bombards_total: u64,
    bombards_by_role: BTreeMap<String, u64>,
    air_missions_total: u64,
    missile_launches_total: u64,
    nuclear_strikes_total: u64,
    eligible_leader_kills_total: u64,
    leaders_spawned_total: u64,
    armies_formed_total: u64,
    army_combats_total: u64,
    dropped: u64,
    recent_combats: VecDeque<Value>,
    recent_strikes: VecDeque<Value>,
    recent_leader_events: VecDeque<Value>,
}

impl Military {
    fn nation(&mut self, id: usize) -> &mut NationMilitary {
        self.nations.entry(id).or_insert_with(|| NationMilitary {
            name: format!("Civilization {id}"),
            alive: true,
            ..Default::default()
        })
    }

    fn canonical_pair(a: usize, b: usize) -> (usize, usize) {
        if a <= b { (a, b) } else { (b, a) }
    }

    fn active_war_mut(&mut self, a: usize, b: usize) -> Option<(&mut WarEpisode, usize)> {
        let pair = Self::canonical_pair(a, b);
        let &index = self.active_wars.get(&pair)?;
        let slot = usize::from(a != pair.0);
        Some((&mut self.wars[index], slot))
    }

    fn push_recent(queue: &mut VecDeque<Value>, entry: Value) {
        queue.push_back(entry);
        if queue.len() > RECENT_LIMIT {
            queue.pop_front();
        }
    }
}

impl Analyzer for Military {
    fn descriptor(&self) -> Descriptor {
        Descriptor {
            id: "military",
            version: 2,
            events: vec![
                "military.combat",
                "military.leader",
                "military.bombard",
                "military.air_mission",
                "military.nuclear_strike",
                "military.production_decision",
                "military.turn_summary",
            ],
            providers: vec!["civilizations", "diplomacy", "lifecycle"],
            configuration: json!({
                "scope": "warfare_production_combined_arms_leaders_armies",
                "idle_war_streak_threshold": IDLE_WAR_STREAK_THRESHOLD,
                "objective_stall_threshold": OBJECTIVE_STALL_THRESHOLD,
                "unused_role_war_turns_threshold": UNUSED_ROLE_WAR_TURNS_THRESHOLD,
                "army_underutilized_streak_threshold": ARMY_UNDERUTILIZED_STREAK_THRESHOLD,
            }),
        }
    }

    fn on_start(&mut self, snapshot: &Snapshot, out: &mut AnalysisOutput) {
        self.on_boundary(snapshot, out);
    }

    fn on_event(&mut self, event: &Event, out: &mut AnalysisOutput) {
        match event.kind.as_str() {
            "military.combat" => self.handle_combat(event, out),
            "military.leader" => self.handle_leader(event, out),
            "military.bombard" => self.handle_bombard(event, out),
            "military.air_mission" => self.handle_air_mission(event, out),
            "military.nuclear_strike" => self.handle_nuclear(event, out),
            "military.production_decision" => self.handle_production_decision(event),
            "military.turn_summary" => self.handle_turn_summary(event, out),
            _ => return,
        }
        self.publish_metrics(out);
    }

    fn on_boundary(&mut self, snapshot: &Snapshot, out: &mut AnalysisOutput) {
        self.observe_snapshot(snapshot);
        self.publish_metrics(out);
    }

    fn on_gap(&mut self, dropped: u64, out: &mut AnalysisOutput) {
        self.dropped += dropped;
        self.publish_metrics(out);
    }

    fn finish(&mut self, out: &mut AnalysisOutput) {
        self.publish_metrics(out);
    }
}
