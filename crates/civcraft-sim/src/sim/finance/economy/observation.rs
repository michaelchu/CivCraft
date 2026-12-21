//! Important financial losses; recording never changes debt resolution.
use super::{Simulation, trace};
use serde::Serialize;

#[derive(Serialize)]
struct UpkeepFailure {
    owner: usize,
    action: &'static str,
    asset: Option<trace::Entity>,
    item: Option<&'static str>,
    gold_before: i32,
    gold_after: i32,
}
impl trace::Payload for UpkeepFailure {
    const KIND: &'static str = "economy.upkeep_shortfall";
}

#[derive(Serialize)]
struct UpkeepBill {
    owner: usize,
    buildings: i32,
    units: i32,
    treasury: i32,
}
impl trace::Payload for UpkeepBill {
    const KIND: &'static str = "economy.upkeep_bill";
}

impl Simulation {
    pub(super) fn trace_upkeep_bill(&mut self, owner: usize, buildings: i32, units: i32) {
        let treasury = self.players[owner].gold;
        self.trace.emit(
            self.turn,
            || vec![trace::Entity::Civilization(owner)],
            || UpkeepBill {
                owner,
                buildings,
                units,
                treasury,
            },
        );
    }

    pub(in crate::sim) fn trace_upkeep_shortfall(
        &mut self,
        owner: usize,
        action: &'static str,
        asset: Option<trace::Entity>,
        item: Option<&'static str>,
        gold_before: i32,
    ) {
        let gold_after = self.players[owner].gold;
        self.trace.emit(
            self.turn,
            || {
                std::iter::once(trace::Entity::Civilization(owner))
                    .chain(asset)
                    .collect()
            },
            || UpkeepFailure {
                owner,
                action,
                asset,
                item,
                gold_before,
                gold_after,
            },
        );
    }
}
