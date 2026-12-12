//! Transport automation for moving land units over water.

use crate::sim::UnitId;
use crate::sim::{Simulation, Unit, UnitKind};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) enum FerryState {
    Available,
    Assigned(UnitId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) enum FerryRequest {
    Wanted,
    Assigned(UnitId),
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct BoatRecord {
    pub(in crate::sim) owner: usize,
    pub(in crate::sim) state: FerryState,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct PassengerRecord {
    pub(in crate::sim) owner: usize,
    pub(in crate::sim) request: FerryRequest,
}

#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct FerryRegistry {
    pub(in crate::sim) boats: BTreeMap<UnitId, BoatRecord>,
    pub(in crate::sim) passengers: BTreeMap<UnitId, PassengerRecord>,
}

impl FerryRegistry {
    pub(in crate::sim) fn forget(&mut self, id: UnitId) {
        self.boats.remove(&id);
        self.release(id);
        for passenger in self.passengers.values_mut() {
            if passenger.request == FerryRequest::Assigned(id) {
                passenger.request = FerryRequest::Wanted;
            }
        }
    }

    fn release(&mut self, id: UnitId) {
        if let Some(record) = self.passengers.remove(&id)
            && let FerryRequest::Assigned(boat) = record.request
            && let Some(ferry) = self.boats.get_mut(&boat)
            && ferry.state == FerryState::Assigned(id)
        {
            ferry.state = FerryState::Available;
        }
    }

    pub(in crate::sim) fn valid(&self, units: &[Unit]) -> bool {
        self.boats.iter().all(|(&id, boat)| {
            units.iter().any(|unit| {
                unit.id == id && unit.owner == boat.owner && Simulation::is_ai_ferry(unit.kind)
            }) && match boat.state {
                FerryState::Available => true,
                FerryState::Assigned(id) => units
                    .iter()
                    .any(|unit| unit.id == id && unit.owner == boat.owner),
            }
        }) && self.passengers.iter().all(|(&id, passenger)| {
            units
                .iter()
                .any(|unit| unit.id == id && unit.owner == passenger.owner)
                && match passenger.request {
                    FerryRequest::Wanted => true,
                    FerryRequest::Assigned(boat) => self
                        .boats
                        .get(&boat)
                        .is_some_and(|boat| boat.owner == passenger.owner),
                }
        })
    }
}

impl Simulation {
    /// Whether `owner` is an agent seat. An agent plans its own transport and
    /// escorts, so the classic ferry and guard registries keep no record of
    /// its units.
    pub(in crate::sim) fn keeps_no_classic_unit_records(&self, owner: usize) -> bool {
        self.is_computer_controlled(owner) && !self.is_classic(owner)
    }

    /// Records a newly created transport as an available AI ferry. Unit
    /// creation calls this at once, so the boat is in the ferry memory before
    /// anything else that turn can look for one.
    pub(in crate::sim) fn register_new_ai_ferry(
        &mut self,
        id: UnitId,
        owner: usize,
        kind: UnitKind,
    ) {
        if Self::is_ai_ferry(kind) && !self.keeps_no_classic_unit_records(owner) {
            self.ai.memory.ferries.boats.insert(
                id,
                BoatRecord {
                    owner,
                    state: FerryState::Available,
                },
            );
        }
    }

    pub(in crate::sim) fn is_ai_ferry(kind: UnitKind) -> bool {
        // daiunit.c classifies transports by potential non-suicide cargo.
        // These three types represent the supported big-land, small-land,
        // and fueled aircraft cargo classes (including carriers/helicopters).
        (kind.is_naval() || kind.is_aircraft())
            && [UnitKind::Settler, UnitKind::Warrior, UnitKind::Fighter]
                .into_iter()
                .any(|cargo| kind.can_carry(cargo))
    }

    pub(in crate::sim) fn refresh_ai_ferries(&mut self) {
        let invalid: Vec<_> = self
            .ai
            .memory
            .ferries
            .boats
            .iter()
            .filter_map(|(&id, boat)| {
                (!self
                    .unit_by_id(id)
                    .is_some_and(|unit| unit.owner == boat.owner && Self::is_ai_ferry(unit.kind)))
                .then_some(id)
            })
            .chain(
                self.ai
                    .memory
                    .ferries
                    .passengers
                    .iter()
                    .filter_map(|(&id, passenger)| {
                        self.unit_by_id(id)
                            .is_none_or(|unit| unit.owner != passenger.owner)
                            .then_some(id)
                    }),
            )
            .collect();
        for id in invalid {
            self.ai.memory.ferries.forget(id);
        }
        for unit in &self.units {
            if Self::is_ai_ferry(unit.kind) && !self.keeps_no_classic_unit_records(unit.owner) {
                self.ai
                    .memory
                    .ferries
                    .boats
                    .entry(unit.id)
                    .or_insert(BoatRecord {
                        owner: unit.owner,
                        state: FerryState::Available,
                    });
            }
        }
    }

    #[cfg(test)]
    pub(in crate::sim) fn ferry_available_count(&self, owner: usize) -> usize {
        self.units
            .iter()
            .filter(|unit| {
                unit.owner == owner
                    && Self::is_ai_ferry(unit.kind)
                    && self
                        .ai
                        .memory
                        .ferries
                        .boats
                        .get(&unit.id)
                        .is_none_or(|boat| boat.state == FerryState::Available)
            })
            .count()
    }

    pub(in crate::sim) fn ferry_can_take_unit(&self, ship: &Unit, unit: &Unit) -> bool {
        if !Self::is_ai_ferry(ship.kind)
            || ship.owner != unit.owner
            || !ship.kind.can_carry(unit.kind)
        {
            return false;
        }
        self.ai
            .memory
            .ferries
            .boats
            .get(&ship.id)
            .is_none_or(|record| {
                record.state == FerryState::Available
                    || record.state == FerryState::Assigned(unit.id)
            })
    }

    pub(in crate::sim) fn ferry_can_take(&self, boat: UnitId, passenger: UnitId) -> bool {
        let Some(ship) = self.unit_by_id(boat) else {
            return false;
        };
        let Some(unit) = self.unit_by_id(passenger) else {
            return false;
        };
        self.ferry_can_take_unit(ship, unit)
    }

    pub(in crate::sim) fn ferry_boss(&self, boat: UnitId) -> Option<UnitId> {
        self.ai
            .memory
            .ferries
            .boats
            .get(&boat)
            .and_then(|record| match record.state {
                FerryState::Assigned(id) => Some(id),
                FerryState::Available => None,
            })
    }

    pub(in crate::sim) fn request_ai_ferry(&mut self, id: UnitId) {
        if let Some(owner) = self.unit_by_id(id).map(|unit| unit.owner)
            && !self.keeps_no_classic_unit_records(owner)
        {
            self.ai
                .memory
                .ferries
                .passengers
                .entry(id)
                .or_insert(PassengerRecord {
                    owner,
                    request: FerryRequest::Wanted,
                });
        }
    }

    pub(in crate::sim) fn assign_ai_ferry(&mut self, boat: UnitId, passenger: UnitId) -> bool {
        if !self.ferry_can_take(boat, passenger) {
            return false;
        }
        let owner = self
            .units
            .iter()
            .find(|unit| unit.id == boat)
            .unwrap()
            .owner;
        if self.keeps_no_classic_unit_records(owner) {
            return false;
        }
        self.ai.memory.ferries.release(passenger);
        self.ai.memory.ferries.boats.insert(
            boat,
            BoatRecord {
                owner,
                state: FerryState::Assigned(passenger),
            },
        );
        self.ai.memory.ferries.passengers.insert(
            passenger,
            PassengerRecord {
                owner,
                request: FerryRequest::Assigned(boat),
            },
        );
        true
    }

    pub(in crate::sim) fn release_ai_ferry(&mut self, passenger: UnitId) {
        self.ai.memory.ferries.release(passenger);
    }

    pub(in crate::sim) fn refresh_ferry_boss(&mut self, boat: UnitId) {
        let Some(ship) = self.units.iter().find(|unit| {
            unit.id == boat
                && Self::is_ai_ferry(unit.kind)
                && !self.keeps_no_classic_unit_records(unit.owner)
        }) else {
            return;
        };
        let previous =
            self.ai
                .memory
                .ferries
                .boats
                .get(&boat)
                .and_then(|record| match record.state {
                    FerryState::Available => None,
                    FerryState::Assigned(id) => Some(id),
                });
        if previous.is_some_and(|id| {
            self.units.iter().any(|unit| {
                unit.id == id
                    && unit.owner == ship.owner
                    && self.map_wrap.step_distance(unit.x, unit.y, ship.x, ship.y) <= 1
            })
        }) {
            return;
        }
        let mut last_escort = None;
        let candidate = self
            .cargo_units_ordered(boat)
            .filter(|unit| unit.owner == ship.owner)
            .find_map(|unit| {
                if self.ai.memory.guard_targets.contains_key(&unit.id) {
                    last_escort = Some(unit.id);
                    None
                } else {
                    Some(unit.id)
                }
            })
            .or(last_escort);
        if let Some(candidate) = candidate {
            // daiferry.c temporarily abandons a distant boss, appoints cargo,
            // and otherwise restores the old boss until it is released.
            let owner = ship.owner;
            self.ai.memory.ferries.boats.insert(
                boat,
                BoatRecord {
                    owner,
                    state: FerryState::Available,
                },
            );
            self.assign_ai_ferry(boat, candidate);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::guards;
    use super::*;
    use crate::sim::{AgentId, ControlMode};

    #[test]
    fn ferry_classification_includes_air_transports_but_not_missile_only_platforms() {
        for kind in [UnitKind::Transport, UnitKind::Carrier, UnitKind::Helicopter] {
            assert!(Simulation::is_ai_ferry(kind));
        }
        assert!(!Simulation::is_ai_ferry(UnitKind::Submarine));
        assert!(!Simulation::is_ai_ferry(UnitKind::Destroyer));
    }

    #[test]
    fn boat_assignment_availability_is_independent_of_cargo_and_released_on_death() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.ai_ferry_registry_test();
    }

    #[test]
    fn a_displaced_boss_can_rebook_another_available_ferry() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.ai.memory.ferries = Default::default();
        let first_boat = game.spawn_unit(1, UnitKind::Transport, 10, 24);
        let second_boat = game.spawn_unit(1, UnitKind::Transport, 18, 24);
        let waiting = game.spawn_unit(1, UnitKind::Settler, 18, 24);
        let cargo = game.spawn_unit(1, UnitKind::Warrior, 10, 24);
        assert!(game.assign_ai_ferry(first_boat, waiting));
        game.units
            .iter_mut()
            .find(|unit| unit.id == cargo)
            .unwrap()
            .transport = Some(first_boat);
        game.refresh_ferry_boss(first_boat);
        assert_eq!(game.ferry_boss(first_boat), Some(cargo));
        assert!(!game.ferry_can_take(first_boat, waiting));
        assert!(game.ferry_can_take(second_boat, waiting));
        assert!(game.assign_ai_ferry(second_boat, waiting));
        assert_eq!(game.ferry_boss(first_boat), Some(cargo));
        assert_eq!(game.ferry_boss(second_boat), Some(waiting));
        assert!(game.ai.memory.ferries.valid(&game.units));
    }

    #[test]
    fn loss_of_a_reserved_boat_returns_its_waiting_passenger_to_requests() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.ai.memory.ferries = Default::default();
        let boat = game.spawn_unit(1, UnitKind::Transport, 10, 24);
        let passenger = game.spawn_unit(1, UnitKind::Settler, 12, 24);
        assert!(game.assign_ai_ferry(boat, passenger));
        game.remove_units_with_cargo(vec![boat]);
        assert_eq!(
            game.ai.memory.ferries.passengers[&passenger].request,
            FerryRequest::Wanted
        );
        assert!(game.ai.memory.ferries.valid(&game.units));
    }

    #[test]
    fn cargo_boss_uses_first_non_escort_or_last_escort_in_boarding_order() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.native_cargo_order_test();
        let boat = game
            .units
            .iter()
            .find(|unit| unit.kind == UnitKind::Carrier)
            .unwrap()
            .id;
        let first = game.cargo_units_ordered(boat).next().unwrap().id;
        assert!(game.board_or_deboard(first));
        assert!(game.board_or_deboard(first));
        let ids: Vec<_> = game.cargo_units_ordered(boat).map(|unit| unit.id).collect();
        game.ai.memory.ferries.boats.get_mut(&boat).unwrap().state = FerryState::Available;
        game.refresh_ferry_boss(boat);
        assert_eq!(game.ferry_boss(boat), Some(ids[0]));
        game.ai
            .memory
            .guard_targets
            .insert(ids[0], guards::GuardTarget::Unit(boat));
        game.ai.memory.ferries.boats.get_mut(&boat).unwrap().state = FerryState::Available;
        game.refresh_ferry_boss(boat);
        assert_eq!(game.ferry_boss(boat), Some(ids[1]));
        game.ai
            .memory
            .guard_targets
            .insert(ids[1], guards::GuardTarget::Unit(boat));
        game.ai.memory.ferries.boats.get_mut(&boat).unwrap().state = FerryState::Available;
        game.refresh_ferry_boss(boat);
        assert_eq!(game.ferry_boss(boat), Some(*ids.last().unwrap()));
    }

    const SEAT: usize = 1;

    /// An agent seat keeps its own plans: the classic registries never hold
    /// its units.
    #[test]
    fn agent_units_get_no_classic_ferry_or_guard_records() {
        let mut game = Simulation::empty_grassland_world();
        game.players[SEAT].control = ControlMode::Agent(AgentId(1));
        let boat = game.spawn_unit(SEAT, UnitKind::Galley, 14, 20);
        let rider = game.spawn_unit(SEAT, UnitKind::Settler, 14, 20);
        let escort = game.spawn_unit(SEAT, UnitKind::Warrior, 14, 20);
        // A classic seat's transport, for contrast.
        let classic_boat = game.spawn_unit(2, UnitKind::Galley, 30, 20);
        assert!(game.ai.memory.ferries.boats.contains_key(&classic_boat));

        game.refresh_ai_ferries();
        assert!(!game.assign_ai_ferry(boat, rider));
        game.request_ai_ferry(rider);
        game.refresh_ferry_boss(boat);
        game.request_ai_guard(rider);
        assert!(!game.assign_ai_guard(escort, guards::GuardTarget::Unit(rider)));
        game.refresh_ai_guards();

        let memory = &game.ai.memory;
        for id in [boat, rider, escort] {
            assert!(!memory.ferries.boats.contains_key(&id));
            assert!(!memory.ferries.passengers.contains_key(&id));
            assert!(!memory.unit_guards.contains_key(&id));
            assert!(!memory.guard_targets.contains_key(&id));
        }
    }
}
