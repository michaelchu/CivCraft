//! Per-civilization AI plans, targets and diplomatic memory held by the
//! simulation. Grouped so the campaign struct names one AI field.

use super::{diplomacy, ferries, government, guards, settlement};

#[derive(Clone, Default)]
pub(in crate::sim) struct AiMemory {
    pub(in crate::sim) purchase_reserve: std::collections::BTreeMap<usize, i32>,
    pub(in crate::sim) war_plans: std::collections::BTreeMap<(usize, usize), diplomacy::WarPlan>,
    pub(in crate::sim) space_warnings: std::collections::BTreeMap<(usize, usize), i32>,
    pub(in crate::sim) free_bulbs: std::collections::BTreeMap<usize, i32>,
    pub(in crate::sim) tech_wants: std::collections::BTreeMap<usize, Vec<f32>>,
    pub(in crate::sim) ground_targets: std::collections::BTreeMap<u32, u32>,
    pub(in crate::sim) air_raid_turn: std::collections::BTreeMap<(usize, usize), i32>,
    pub(in crate::sim) city_bombed_turn: std::collections::BTreeMap<u32, i32>,
    pub(in crate::sim) settlement_targets:
        std::collections::BTreeMap<u32, settlement::SettlementReservation>,
    pub(in crate::sim) relationship_memory:
        std::collections::BTreeMap<(usize, usize), diplomacy::relationships::RelationshipMemory>,
    pub(in crate::sim) diplomatic_memory:
        std::collections::BTreeMap<(usize, usize), diplomacy::DiplomaticMemory>,
    pub(in crate::sim) diplomatic_intel:
        std::collections::BTreeMap<(usize, usize), diplomacy::DiplomaticIntel>,
    pub(in crate::sim) guard_targets: std::collections::BTreeMap<u32, guards::GuardTarget>,
    pub(in crate::sim) unit_guards: std::collections::BTreeMap<u32, guards::GuardState>,
    pub(in crate::sim) worker_tasks: std::collections::BTreeSet<u32>,
    pub(in crate::sim) ferries: ferries::FerryRegistry,
    pub(in crate::sim) government_cache:
        std::collections::BTreeMap<usize, government::GovernmentAdvisorCache>,
    /// Each city's stable production and technology advice.
    pub(in crate::sim) city_advice: super::advisors::CityAdvice,
}
