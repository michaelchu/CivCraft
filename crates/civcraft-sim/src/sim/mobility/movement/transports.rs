//! Implements transports behavior within the movement subsystem.

use super::{City, Simulation, Unit, UnitKind, UnitState, lifecycle};
use crate::rules::engine_rules::ActionId;
use crate::sim::UnitId;
use crate::sim::military_observation;
use crate::sim::movement_rules::MovementRules;

/// Boarding or leaving a transport on the unit's own tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportAction {
    Board,
    Deboard,
}

impl Simulation {
    pub(in crate::sim) fn is_port(&self, city: &City) -> bool {
        self.map_wrap
            .eight_way_neighbors(city.x, city.y)
            .any(|(x, y)| self.tile(x, y).terrain.is_water())
    }

    /// Freeciv `can_city_build_unit_direct`'s inland check,
    /// `is_native_near_tile`: a ship has access to `city` when the city tile
    /// or one of its eight neighbors is native to the ship's movement class
    /// (the cached movement nativity). Ships are native only to water (owner
    /// decision: no class sails rivers), and water terrains are NoCities, so
    /// this is "the city touches water". Non-naval kinds keep the port test.
    pub(in crate::sim) fn naval_city_access(&self, city: &City, kind: UnitKind) -> bool {
        if !kind.is_naval() {
            return self.is_port(city);
        }
        let class = MovementRules::campaign_unit_class(kind);
        std::iter::once((city.x, city.y))
            .chain(self.map_wrap.eight_way_neighbors(city.x, city.y))
            .any(|(x, y)| self.pf_movement_native_to_class(class, x, y))
    }

    /// The slots of `carrier` in use: one for each unit it carries, and one
    /// more for each unit inside that one (`0x5cd600`), so an Army of three
    /// takes four slots of a ship.
    pub fn cargo_count(&self, carrier: UnitId) -> usize {
        if self.list_order.planning_active() {
            return self.list_order.cargo(carrier).map_or(0, |cargo| {
                cargo
                    .iter()
                    .filter_map(|&id| self.unit_by_id(id))
                    .map(|unit| self.cargo_slots(unit))
                    .sum()
            });
        }
        self.units
            .iter()
            .filter(|unit| unit.transport == Some(carrier))
            .map(|unit| self.cargo_slots(unit))
            .sum()
    }

    /// The slots `unit` takes aboard a carrier, with all it carries itself.
    pub(in crate::sim) fn cargo_slots(&self, unit: &Unit) -> usize {
        if unit.kind.transport_capacity() == 0 {
            return 1;
        }
        1 + self.cargo_count(unit.id)
    }

    /// Whether `carrier` has the free slots `passenger` needs.
    pub(in crate::sim) fn has_room_for(&self, carrier: &Unit, passenger: &Unit) -> bool {
        self.cargo_count(carrier.id) + self.cargo_slots(passenger)
            <= self.unit_transport_capacity(carrier)
    }

    pub(in crate::sim) fn boarding_target(
        &self,
        passenger: &Unit,
        x: i32,
        y: i32,
    ) -> Option<UnitId> {
        self.units
            .iter()
            .find(|ship| (ship.x, ship.y) == (x, y) && self.can_board_ship(passenger, ship))
            .map(|ship| ship.id)
    }

    /// Cost of stepping onto a water tile that `passenger` may only enter to
    /// board a ship there: the terminal-step fallback of route searches and
    /// previews. The caller decides whether the tile qualifies as a goal and
    /// is visible; `actor` is the unit the raw cost is measured for.
    pub(in crate::sim) fn terminal_boarding_cost(
        &self,
        passenger: &Unit,
        actor: &Unit,
        x: i32,
        y: i32,
        profile: &super::StepMovementProfile,
    ) -> Option<i32> {
        (self.tile(x, y).terrain.is_water() && self.boarding_target(passenger, x, y).is_some())
            .then(|| self.raw_move_cost_with_profile(actor, x, y, profile))
    }

    pub(in crate::sim) fn can_board_ship(&self, passenger: &Unit, ship: &Unit) -> bool {
        passenger.transport != Some(ship.id)
            && passenger.id != ship.id
            && !self.transport_would_create_cycle(passenger.id, ship.id)
            && passenger.owner == ship.owner
            && (ship.kind != UnitKind::Army
                || (passenger.owner == ship.owner && ship.transport.is_none()))
            && self.ruleset_transport_pair_allowed_fail_closed(ship.kind, passenger.kind)
            && (ship.kind != UnitKind::Helicopter
                || self.helicopter_embark_access(passenger, ship.x, ship.y))
            && self.has_room_for(ship, passenger)
    }

    pub(in crate::sim) fn board_specific_ship(&mut self, unit_id: UnitId, ship_id: UnitId) -> bool {
        let Some(index) = self.unit_index_by_id(unit_id) else {
            return false;
        };
        let unit = &self.units[index];
        if unit.transport.is_some()
            || !self.units.iter().any(|ship| {
                ship.id == ship_id
                    && (ship.x, ship.y) == (unit.x, unit.y)
                    && self.can_board_ship(unit, ship)
            })
            || !self.action_available_fail_closed(
                unit_id,
                ActionId::TransportBoard,
                (unit.x, unit.y),
            )
        {
            return false;
        }
        self.set_transport(index, Some(ship_id));
        true
    }

    pub(in crate::sim) fn embark_adjacent_ship(
        &mut self,
        unit_id: UnitId,
        ship_id: UnitId,
    ) -> bool {
        let Some(index) = self.unit_index_by_id(unit_id) else {
            return false;
        };
        let passenger = &self.units[index];
        let Some(ship) = self.unit_by_id(ship_id) else {
            return false;
        };
        let (x, y) = (ship.x, ship.y);
        if passenger.moves_left <= 0
            || passenger.work_left > 0
            || passenger.state == UnitState::Sentry
            || passenger.transport.is_some()
            || !self
                .map_wrap
                .eight_way_neighbors(passenger.x, passenger.y)
                .any(|tile| tile == (x, y))
            || !self.tile(x, y).terrain.is_water()
            || self.treaty_blocks_move(passenger, x, y)
            || !self.can_board_ship(passenger, ship)
            || self.best_defender_id(passenger, x, y).is_some()
            || !self.ai_guard_allows_step(passenger, (x, y))
            || !self.action_available_fail_closed(unit_id, ActionId::TransportEmbark, (x, y))
        {
            return false;
        }
        let old_position = (passenger.x, passenger.y);
        let cost = self.raw_move_cost_for(passenger, x, y);
        let passenger = &mut self.units[index];
        (passenger.x, passenger.y) = (x, y);
        passenger.transport = Some(ship_id);
        passenger.moves_left = (passenger.moves_left - cost).max(0);
        passenger.moved = true;
        passenger.state = UnitState::Idle;
        self.list_order.unit(passenger);
        self.record_transport_change(unit_id, Some(ship_id));
        self.assign_ai_ferry(ship_id, unit_id);
        self.ai_guard_follow_step(unit_id, old_position);
        self.refresh_visibility();
        true
    }

    /// Off the ruleset embark enablers, cargo may board or leave a Helicopter
    /// where the Helicopter itself can refuel.
    fn helicopter_embark_access(&self, passenger: &Unit, x: i32, y: i32) -> bool {
        self.ruleset_unit_can_embark_fail_closed(passenger.kind, UnitKind::Helicopter)
            || self.refuel_site(passenger.owner, UnitKind::Helicopter, x, y)
    }

    fn helicopter_disembark_access(&self, passenger: &Unit, x: i32, y: i32) -> bool {
        self.ruleset_unit_can_disembark_fail_closed(passenger.kind, UnitKind::Helicopter)
            || self.refuel_site(passenger.owner, UnitKind::Helicopter, x, y)
    }

    pub(in crate::sim) fn can_leave_transport(&self, passenger: &Unit) -> bool {
        passenger.transport.is_none_or(|id| {
            self.units
                .iter()
                .find(|unit| unit.id == id)
                .is_some_and(|carrier| {
                    carrier.kind != UnitKind::Army
                        && (carrier.kind != UnitKind::Helicopter
                            || self.helicopter_disembark_access(
                                passenger,
                                passenger.x,
                                passenger.y,
                            ))
                })
        })
    }

    pub fn transport_action(&self, unit: &Unit) -> Option<TransportAction> {
        if unit.transport.is_some() {
            let can_exit = if unit.kind.is_fixed_wing_aircraft() {
                self.refuel_site(unit.owner, unit.kind, unit.x, unit.y)
            } else {
                unit.kind.is_aircraft() || !self.tile(unit.x, unit.y).terrain.is_water()
            } && self.can_leave_transport(unit);
            (can_exit
                && self.action_available_for_unit_fail_closed(
                    unit,
                    ActionId::TransportDeboard,
                    (unit.x, unit.y),
                ))
            .then_some(TransportAction::Deboard)
        } else {
            (self.boarding_target(unit, unit.x, unit.y).is_some()
                && self.action_available_for_unit_fail_closed(
                    unit,
                    ActionId::TransportBoard,
                    (unit.x, unit.y),
                ))
            .then_some(TransportAction::Board)
        }
    }

    pub(crate) fn can_unload_all(&self, carrier: &Unit) -> bool {
        self.is_actor(carrier.owner)
            && self
                .ruleset_transport_capacity(carrier.kind)
                .is_ok_and(|capacity| capacity > 0)
            && self.cargo_count(carrier.id) > 0
            && self.units.iter().any(|cargo| {
                cargo.transport == Some(carrier.id)
                    && self.transport_action(cargo) == Some(TransportAction::Deboard)
            })
    }

    pub(in crate::sim) fn unload_all(&mut self, carrier_id: UnitId) -> bool {
        let Some(carrier) = self.unit_by_id(carrier_id) else {
            return false;
        };
        if !self.can_unload_all(carrier) {
            return false;
        }
        let mut cargo: Vec<_> = self
            .units
            .iter()
            .filter(|unit| unit.transport == Some(carrier_id))
            .filter(|unit| self.transport_action(unit) == Some(TransportAction::Deboard))
            .map(|unit| unit.id)
            .collect();
        cargo.sort_unstable();
        let mut unloaded = false;
        for id in cargo {
            if let Some(index) = self.unit_index_by_id(id)
                && self.transport_action(&self.units[index]) == Some(TransportAction::Deboard)
            {
                self.set_transport(index, None);
                unloaded = true;
            }
        }
        unloaded
    }

    pub(in crate::sim) fn board_or_deboard(&mut self, unit_id: UnitId) -> bool {
        let Some(index) = self.unit_index_by_id(unit_id) else {
            return false;
        };
        let unit = &self.units[index];
        if self.transport_action(unit).is_none() {
            return false;
        }
        let carrier = if unit.transport.is_some() {
            None
        } else {
            self.boarding_target(unit, unit.x, unit.y)
        };
        self.set_transport(index, carrier);
        true
    }

    pub(in crate::sim) fn set_transport(&mut self, unit_index: usize, carrier: Option<UnitId>) {
        let previous = self.units[unit_index].transport;
        self.record_transport_change(self.units[unit_index].id, carrier);
        self.units[unit_index].transport = carrier;
        self.units[unit_index].state = UnitState::Idle;
        self.units[unit_index].clear_work();
        let unit = self.units[unit_index].clone();
        if let Some(ship) = carrier {
            self.assign_ai_ferry(ship, unit.id);
        } else {
            self.release_ai_ferry(unit.id);
        }
        if let Some(army) = carrier.filter(|id| {
            self.unit_by_id(*id)
                .is_some_and(|u| u.kind == UnitKind::Army)
        }) {
            self.rebuild_army(army);
            if previous != Some(army)
                && self.trace.wants::<military_observation::LeaderEvent>()
                && let Some(ship) = self.unit_by_id(army)
            {
                let members_now = self.cargo_count(army);
                let capacity = self.unit_transport_capacity(ship);
                let city_id = self.city_at(ship.x, ship.y).map(|city| city.id);
                self.trace_leader_event(military_observation::LeaderEvent {
                    owner: unit.owner,
                    action: "army_member_loaded",
                    unit_id: Some(unit.id),
                    leader_id: None,
                    army_id: Some(army),
                    city_id,
                    kind: Some(unit.kind.name()),
                    building: None,
                    attacked: None,
                    denominator: None,
                    heroic_epic: None,
                    shields_saved: None,
                    can_form_army: None,
                    members_now: Some(members_now),
                    capacity: Some(capacity),
                });
            }
        }
        self.reconcile_city_workers();
    }

    pub(in crate::sim) fn move_cargo(&mut self, transport: UnitId, x: i32, y: i32) {
        let mut transports = vec![transport];
        while let Some(transport) = transports.pop() {
            for passenger in self
                .units
                .iter_mut()
                .filter(|unit| unit.transport == Some(transport))
            {
                passenger.x = x;
                passenger.y = y;
                self.list_order.unit(passenger);
                passenger.clear_work();
                transports.push(passenger.id);
            }
        }
    }

    pub(in crate::sim) fn remove_units_with_cargo(&mut self, losses: Vec<UnitId>) {
        self.remove_units_with_cargo_because(losses, lifecycle::UnitRemoval::Destroyed);
    }

    pub(in crate::sim) fn remove_units_with_cargo_because(
        &mut self,
        mut losses: Vec<UnitId>,
        reason: lifecycle::UnitRemoval,
    ) {
        let root_count = losses.len();
        let mut index = 0;
        while let Some(&lost) = losses.get(index) {
            let mut cargo: Vec<_> = self
                .units
                .iter()
                .filter(|unit| unit.transport == Some(lost) && !losses.contains(&unit.id))
                .map(|unit| (!self.can_leave_transport(unit), unit.clone()))
                .collect();
            cargo.sort_by_key(|(helpless, _)| !*helpless);
            for (helpless, passenger) in cargo {
                if !self.rescue_transport_cargo(lost, &passenger, helpless, &losses) {
                    losses.push(passenger.id);
                }
            }
            index += 1;
        }
        for unit in self.units.iter().filter(|unit| losses.contains(&unit.id)) {
            self.trace.unit_removed(
                self.turn,
                unit,
                if losses[..root_count].contains(&unit.id) {
                    reason
                } else {
                    lifecycle::UnitRemoval::CargoLost
                },
            );
        }
        if reason.uses_the_unit_up() {
            for unit in self.units.iter().filter(|unit| losses.contains(&unit.id)) {
                self.diplomacy
                    .remember_dead_of(unit.nationality, unit.owner);
            }
        }
        self.units.retain(|unit| !losses.contains(&unit.id));
        for lost in losses {
            self.discard_unit_ai(lost);
        }
        self.rebuild_armies();
    }

    fn rescue_transport_cargo(
        &mut self,
        lost: UnitId,
        passenger: &Unit,
        helpless: bool,
        losses: &[UnitId],
    ) -> bool {
        if self
            .unit_by_id(lost)
            .is_some_and(|carrier| carrier.kind == UnitKind::Army)
        {
            return false;
        }
        if passenger.kind.is_fixed_wing_aircraft()
            && !self.refuel_site(passenger.owner, passenger.kind, passenger.x, passenger.y)
        {
            // Civ III rule: fixed-wing aircraft aboard a Carrier sunk at sea
            // are destroyed with the Carrier rather than left hovering over water.
            return false;
        }
        let tile = (passenger.x, passenger.y);
        let can_survive = !helpless
            && (passenger.kind.is_aircraft() || !self.tile(tile.0, tile.1).terrain.is_water());
        let mut destination = tile;
        let mut replacement = None;
        if !can_survive {
            if !helpless {
                replacement = self
                    .units
                    .iter()
                    .filter(|ship| (ship.x, ship.y) == tile && self.can_board_ship(passenger, ship))
                    .filter_map(|ship| {
                        let mut outermost = ship;
                        let mut depth = 0;
                        let mut total_moves = 0;
                        loop {
                            if losses.contains(&outermost.id) || outermost.id == passenger.id {
                                return None;
                            }
                            total_moves += outermost.moves_left + self.unit_move_rate(outermost);
                            let Some(parent) = outermost.transport else {
                                break;
                            };
                            depth += 1;
                            if depth >= 5 {
                                return None;
                            }
                            outermost = self.unit_by_id(parent)?;
                        }
                        let busy = ship.state != UnitState::Idle || ship.work_left > 0;
                        let restricted_unload = ship.kind == UnitKind::Helicopter
                            && !self.helicopter_disembark_access(passenger, ship.x, ship.y);
                        Some((
                            (
                                busy,
                                restricted_unload,
                                depth,
                                -outermost.moves_left,
                                -total_moves,
                            ),
                            ship.id,
                        ))
                    })
                    .min_by_key(|(priority, _)| *priority)
                    .map(|(_, id)| id);
            }
            if replacement.is_none() {
                let carrier_kind = self.unit_by_id(lost).unwrap().kind;
                let Some(city) = self
                    .cities
                    .iter()
                    .filter(|city| {
                        city.owner == passenger.owner
                            && (!carrier_kind.is_naval()
                                || self.naval_city_access(city, carrier_kind))
                    })
                    .min_by_key(|city| self.map_distance(tile.0, tile.1, city.x, city.y))
                else {
                    return false;
                };
                destination = (city.x, city.y);
            }
        }

        let unit = self
            .units
            .iter_mut()
            .find(|unit| unit.id == passenger.id)
            .unwrap();
        unit.transport = replacement;
        if unit.state == UnitState::Sentry {
            unit.state = UnitState::Idle;
        }
        if destination != tile {
            (unit.x, unit.y) = destination;
            self.move_cargo(passenger.id, destination.0, destination.1);
        }
        true
    }
}
