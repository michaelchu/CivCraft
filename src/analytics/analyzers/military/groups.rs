//! Per-nation counter groups. Each struct describes one aspect of a nation's
//! military; [`NationMilitary`] composes them. The report layout in
//! `report.rs` is independent of this grouping.

use std::collections::{BTreeMap, BTreeSet};

/// Force composition: how long the nation fought and what it unlocked, built and fielded.
#[derive(Default)]
pub(super) struct Force {
    pub war_turns: u32,
    pub war_footing_turns: u32,
    pub peak_military_units: usize,
    pub peak_elite_land_units: usize,
    pub unlocked_roles: BTreeSet<String>,
    pub unlocked_war_turns: BTreeMap<String, u32>,
    pub roles_built: BTreeMap<String, u64>,
    pub roles_fielded_peak: BTreeMap<String, usize>,
}

/// Military production decisions and how units were dispatched.
#[derive(Default)]
pub(super) struct Production {
    pub selected_by_role: BTreeMap<String, u64>,
    pub stage_wins: BTreeMap<String, u64>,
    pub suppressed_by_reason: BTreeMap<String, u64>,
    pub dispatch_unit_turns: BTreeMap<String, u64>,
    pub idle_wartime_unit_turns: u64,
}

/// Direct combat results (attacks, defenses, city captures, shield exchange).
#[derive(Default)]
pub(super) struct CombatResults {
    pub attacks: u64,
    pub attack_wins: u64,
    pub defenses: u64,
    pub defense_wins: u64,
    pub city_attacks: u64,
    pub city_captures: u64,
    pub softened_city_attacks: u64,
    pub shields_destroyed: i64,
    pub shields_lost: i64,
}

/// Bombardment shots and their effects.
#[derive(Default)]
pub(super) struct Bombard {
    pub shots: u64,
    pub shots_by_role: BTreeMap<String, u64>,
    pub aircraft_shots: u64,
    pub ground_naval_shots: u64,
    pub precision_shots: u64,
    pub intercepted: u64,
    pub hp_damage: i64,
    pub units_killed: u64,
    pub buildings_destroyed: u64,
    pub population_lost: i64,
    pub terrain_destroyed: u64,
    pub targets_by_kind: BTreeMap<String, u64>,
}

/// Air missions, paradrops, cruise missiles and nuclear strikes.
#[derive(Default)]
pub(super) struct AirMissile {
    pub missions_by_type: BTreeMap<String, u64>,
    pub interceptions: u64,
    pub interception_kills: u64,
    pub paradrops: u64,
    pub paradrops_succeeded: u64,
    pub cruise_missile_launches: u64,
    pub cruise_missiles_expended: u64,
    pub nuclear_strikes: u64,
    pub nuclear_sdi_intercepts: u64,
    pub nuclear_units_killed: i64,
    pub nuclear_cities_hit: u64,
}

/// Great Leader creation and use.
#[derive(Default)]
pub(super) struct Leaders {
    pub elite_kills: u64,
    pub eligible_kills: u64,
    pub rolls_attempted: u64,
    pub expected: f64,
    pub spawned: u64,
    pub ineligible_elite_kills_by_reason: BTreeMap<String, u64>,
    pub actions: BTreeMap<String, u64>,
    pub rushed_when_army_legal: u64,
    pub shields_saved: i64,
}

impl Leaders {
    /// Records a won elite kill that is not a powerless combat.
    pub(super) fn record_elite_kill(
        &mut self,
        eligible: bool,
        roll_denominator: Option<i64>,
        ineligible_reason: Option<&str>,
    ) {
        self.elite_kills += 1;
        if eligible {
            self.eligible_kills += 1;
            if let Some(denom) = roll_denominator.filter(|&d| d > 0) {
                self.expected += 1.0 / denom as f64;
            }
        } else if let Some(reason) = ineligible_reason {
            *self
                .ineligible_elite_kills_by_reason
                .entry(reason.to_owned())
                .or_default() += 1;
        }
    }
}

/// Army formation, upkeep turns and combat.
#[derive(Default)]
pub(super) struct Armies {
    pub formed: u64,
    pub members_loaded: u64,
    pub unit_turns: u64,
    pub empty_turns: u64,
    pub active_turns: u64,
    pub moved_turns: u64,
    pub dispatch_counts: BTreeMap<String, u64>,
    pub attacks: u64,
    pub attack_wins: u64,
    pub defenses: u64,
    pub defense_wins: u64,
    pub losses: u64,
}

/// Coordinated war objectives and amphibious logistics.
#[derive(Default)]
pub(super) struct CoordinatedWar {
    pub objective_turns: u32,
    pub objective_ready_turns: u32,
    pub objective_stalled_streak: u32,
    pub objective_max_stalled_streak: u32,
    pub assault_transports_dispatched: u64,
}

/// Recency and streak state that drives idle/underuse findings.
#[derive(Default)]
pub(super) struct Activity {
    pub idle_war_streak: u32,
    pub army_underutilized_streak: u32,
    pub last_combat_action_turn: Option<i32>,
    pub last_army_combat_turn: Option<i32>,
}

#[derive(Default)]
pub(super) struct NationMilitary {
    pub name: String,
    pub alive: bool,
    pub force: Force,
    pub production: Production,
    pub combat: CombatResults,
    pub bombard: Bombard,
    pub air: AirMissile,
    pub leaders: Leaders,
    pub armies: Armies,
    pub coordinated: CoordinatedWar,
    pub activity: Activity,
}

#[derive(Clone)]
pub(super) struct WarEpisode {
    pub players: [usize; 2],
    pub names: [String; 2],
    pub start_turn: i32,
    pub end_turn: Option<i32>,
    pub active: bool,
    pub combats: u64,
    pub bombards: u64,
    pub bombards_by_role: BTreeMap<String, u64>,
    pub air_strikes: u64,
    pub nuclear_strikes: u64,
    pub cities_captured_by: [u64; 2],
    pub shields_destroyed_by: [i64; 2],
    pub armies_engaged: u64,
}

impl WarEpisode {
    pub(super) fn new(players: [usize; 2], names: [String; 2], start_turn: i32) -> Self {
        Self {
            players,
            names,
            start_turn,
            end_turn: None,
            active: true,
            combats: 0,
            bombards: 0,
            bombards_by_role: BTreeMap::new(),
            air_strikes: 0,
            nuclear_strikes: 0,
            cities_captured_by: [0, 0],
            shields_destroyed_by: [0, 0],
            armies_engaged: 0,
        }
    }
}
