//! Per-civilization AI plans, targets and diplomatic memory held by the
//! simulation. Grouped so the campaign struct names one AI field.

use super::{diplomacy, ferries, government, guards, settlement};

#[derive(Clone, Default)]
pub(super) struct AiMemory {
    pub(super) purchase_reserve: std::collections::BTreeMap<usize, i32>,
    pub(super) war_plans: std::collections::BTreeMap<(usize, usize), diplomacy::WarPlan>,
    pub(super) space_warnings: std::collections::BTreeMap<(usize, usize), i32>,
    pub(super) free_bulbs: std::collections::BTreeMap<usize, i32>,
    pub(super) tech_wants: std::collections::BTreeMap<usize, Vec<f32>>,
    /// Part of `tech_wants` that came from offensive advice; profiling only.
    pub(super) offense_tech_wants: std::collections::BTreeMap<usize, Vec<f32>>,
    pub(super) ground_targets: std::collections::BTreeMap<u32, u32>,
    pub(super) air_raid_turn: std::collections::BTreeMap<(usize, usize), i32>,
    pub(super) city_bombed_turn: std::collections::BTreeMap<u32, i32>,
    pub(super) settlement_targets:
        std::collections::BTreeMap<u32, settlement::SettlementReservation>,
    pub(super) relationship_memory:
        std::collections::BTreeMap<(usize, usize), diplomacy::relationships::RelationshipMemory>,
    pub(super) diplomatic_memory:
        std::collections::BTreeMap<(usize, usize), diplomacy::DiplomaticMemory>,
    pub(super) diplomatic_intel:
        std::collections::BTreeMap<(usize, usize), diplomacy::DiplomaticIntel>,
    pub(super) pending_war_targets: std::collections::BTreeMap<usize, usize>,
    pub(super) guard_targets: std::collections::BTreeMap<u32, guards::GuardTarget>,
    pub(super) unit_guards: std::collections::BTreeMap<u32, guards::GuardState>,
    pub(super) worker_tasks: std::collections::BTreeSet<u32>,
    pub(super) ferries: ferries::FerryRegistry,
    pub(super) government_cache:
        std::collections::BTreeMap<usize, government::GovernmentAdvisorCache>,
}
