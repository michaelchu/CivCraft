//! Per-civilization AI plans, targets and diplomatic memory held by the
//! simulation. Grouped so the campaign struct names one AI field.

use super::guards;
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{diplomacy, government, settlement};

#[derive(Clone, Default)]
pub(in crate::sim) struct AiMemory {
    pub(in crate::sim) war_plans: std::collections::BTreeMap<(usize, usize), diplomacy::WarPlan>,
    pub(in crate::sim) ground_targets: std::collections::BTreeMap<UnitId, CityId>,
    pub(in crate::sim) air_raid_turn: std::collections::BTreeMap<(usize, usize), i32>,
    pub(in crate::sim) city_bombed_turn: std::collections::BTreeMap<CityId, i32>,
    pub(in crate::sim) settlement_targets:
        std::collections::BTreeMap<UnitId, settlement::SettlementReservation>,
    pub(in crate::sim) diplomatic_memory:
        std::collections::BTreeMap<(usize, usize), diplomacy::DiplomaticMemory>,
    pub(in crate::sim) diplomatic_intel:
        std::collections::BTreeMap<(usize, usize), diplomacy::DiplomaticIntel>,
    pub(in crate::sim) guard_targets: std::collections::BTreeMap<UnitId, guards::GuardTarget>,
    pub(in crate::sim) unit_guards: std::collections::BTreeMap<UnitId, guards::GuardState>,
    /// The enemy cities each nation marches on, one a landmass.
    pub(in crate::sim) land_targets: std::collections::BTreeSet<(usize, CityId)>,
    /// Units that go for the enemy's resources.
    pub(in crate::sim) raiders: std::collections::BTreeSet<UnitId>,
    pub(in crate::sim) worker_tasks: std::collections::BTreeSet<UnitId>,
    /// Cities that build a ship for the second of its two roles, and the
    /// ships built so. Any other ship has the first.
    pub(in crate::sim) second_role_orders: std::collections::BTreeSet<CityId>,
    pub(in crate::sim) second_role_ships: std::collections::BTreeSet<UnitId>,
    pub(in crate::sim) government_cache:
        std::collections::BTreeMap<usize, government::GovernmentAdvisorCache>,
}
