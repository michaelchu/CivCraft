//! Per-civilization AI plans, targets and diplomatic memory held by the
//! simulation. Grouped so the campaign struct names one AI field.

use super::guards;
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{diplomacy, government, settlement};

#[derive(Clone, Default)]
pub(in crate::sim) struct AiMemory {
    /// Who secretly plans a war on whom.
    pub(in crate::sim) war_plans: std::collections::BTreeSet<(usize, usize)>,
    pub(in crate::sim) ground_targets: std::collections::BTreeMap<UnitId, CityId>,
    pub(in crate::sim) air_raid_turn: std::collections::BTreeMap<(usize, usize), i32>,
    pub(in crate::sim) city_bombed_turn: std::collections::BTreeMap<CityId, i32>,
    pub(in crate::sim) settlement_targets:
        std::collections::BTreeMap<UnitId, settlement::SettlementReservation>,
    pub(in crate::sim) diplomatic_memory:
        std::collections::BTreeMap<(usize, usize), diplomacy::DiplomaticMemory>,
    pub(in crate::sim) guard_targets: std::collections::BTreeMap<UnitId, guards::GuardTarget>,
    pub(in crate::sim) unit_guards: std::collections::BTreeMap<UnitId, guards::GuardState>,
    /// Live AI Explore orders (Unit state 0x1a), independent of remaining movement.
    pub(in crate::sim) explorers: std::collections::BTreeSet<UnitId>,
    /// Leader +0x1604 survives turn boundaries and save/load. Land and
    /// water labels are independent in CivCraft, so keep separate keys.
    pub(in crate::sim) exhausted_land: std::collections::BTreeSet<(usize, usize)>,
    /// (owner, sea) to accumulated exploration capabilities (bits 1, 2, 4).
    pub(in crate::sim) exhausted_seas: std::collections::BTreeMap<(usize, usize), u8>,
    /// The enemy cities each nation marches on, one a landmass.
    pub(in crate::sim) land_targets: std::collections::BTreeSet<(usize, CityId)>,
    /// Units that go for the enemy's resources.
    pub(in crate::sim) raiders: std::collections::BTreeSet<UnitId>,
    pub(in crate::sim) worker_tasks: std::collections::BTreeSet<UnitId>,
    /// Orders and units using an alternate PRTO. Keep the original ship
    /// field name and save layout when recording land and air units too.
    pub(in crate::sim) second_role_orders: std::collections::BTreeSet<CityId>,
    pub(in crate::sim) second_role_ships: std::collections::BTreeSet<UnitId>,
    pub(in crate::sim) government_cache:
        std::collections::BTreeMap<usize, government::GovernmentAdvisorCache>,
}
