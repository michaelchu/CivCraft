//! Goto, connect and patrol order execution: issuing player gotos, running
//! queued unit orders each turn, and following a grid path step by step.

use super::{BTreeMap, EIGHT_WAY_DIRS, MoveResult, Simulation, Unit, UnitOrder, WorkKind};
use crate::sim::UnitId;

/// Units that move together on go-to: one owner's units on one tile with one
/// goal. The owner keeps two seats' stacks from sharing their moves.
type PlayerGotoGroupKey = (usize, (i32, i32), (i32, i32));

impl Simulation {
    /// Whether `owner`'s go-to and standing orders carry on by themselves
    /// each turn: the viewer's, and an agent seat's (the classic AI moves its
    /// own units instead).
    fn follows_standing_orders(&self, owner: usize) -> bool {
        self.is_viewer(owner) || self.is_agent(owner)
    }

    pub(in crate::sim) fn issue_player_goto(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        if !(0..self.map_wrap.width()).contains(&x) || !(0..self.map_wrap.height()).contains(&y) {
            return false;
        }
        let Some(index) = self.unit_index_by_id(id) else {
            return false;
        };
        if self.units[index].kind.is_fixed_wing_aircraft() {
            return self.rebase_aircraft(id, x, y);
        }
        let unit = &self.units[index];
        let path = self.plan_route(unit, x, y, Some(unit.owner));
        if path.is_empty() && (unit.x, unit.y) != (x, y) {
            return false;
        }
        let unit = &mut self.units[index];
        self.explorer_paths.remove(&id);
        unit.automated = false;
        unit.order = None;
        unit.clear_work();
        self.ai.memory.worker_tasks.remove(&id);
        self.follow_player_goto(id, (x, y), path);
        true
    }

    pub(in crate::sim) fn issue_player_goto_group(
        &mut self,
        ids: Vec<UnitId>,
        x: i32,
        y: i32,
    ) -> bool {
        if !(0..self.map_wrap.width()).contains(&x) || !(0..self.map_wrap.height()).contains(&y) {
            return false;
        }
        let mut valid = Vec::new();
        for id in ids {
            if valid.contains(&id) {
                continue;
            }
            let Some(unit) = self.unit_by_id(id).filter(|unit| self.is_actor(unit.owner)) else {
                continue;
            };
            if unit.kind.is_fixed_wing_aircraft() {
                if self.can_rebase_to(unit, x, y) {
                    valid.push(id);
                }
            } else if (unit.x, unit.y) == (x, y)
                || !self.plan_route(unit, x, y, Some(unit.owner)).is_empty()
            {
                valid.push(id);
            }
        }
        let Some(shared_moves) = valid
            .iter()
            .filter_map(|id| self.unit_by_id(*id).map(|unit| unit.moves_left))
            .min()
        else {
            return false;
        };
        let mut succeeded = false;
        for id in valid {
            let Some(index) = self.unit_index_by_id(id) else {
                continue;
            };
            let before = self.turnless.as_ref().map(|_| self.units[index].clone());
            let original_moves = self.units[index].moves_left;
            self.units[index].moves_left = shared_moves;
            if self.issue_player_goto(id, x, y) {
                succeeded = true;
                if let Some(index) = self.unit_index_by_id(id) {
                    let spent = (shared_moves - self.units[index].moves_left).max(0);
                    self.units[index].moves_left = (original_moves - spent).max(0);
                    if let Some(before) = before {
                        self.schedule_after_order(&before);
                    }
                }
            } else if let Some(index) = self.unit_index_by_id(id) {
                self.units[index].moves_left = original_moves;
            }
        }
        succeeded
    }

    pub(in crate::sim) fn player_goto(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        let Some(unit) = self.unit_by_id(id) else {
            return false;
        };
        let path = self.plan_route(unit, x, y, Some(unit.owner));
        if path.is_empty() && (unit.x, unit.y) != (x, y) {
            return false;
        }
        self.follow_player_goto(id, (x, y), path)
    }

    fn follow_player_goto(
        &mut self,
        id: UnitId,
        destination: (i32, i32),
        path: Vec<(i32, i32)>,
    ) -> bool {
        if path.is_empty() {
            self.goto_orders.cancel(id);
            return true;
        }
        self.goto_orders.set(id, destination);
        let moved = self.follow_grid_path(id, path);
        if self
            .unit_by_id(id)
            .is_some_and(|unit| (unit.x, unit.y) == destination)
        {
            self.goto_orders.cancel(id);
        }
        moved
    }

    pub(in crate::sim) fn can_start_connect(&self, unit: &Unit) -> bool {
        unit.kind.stats().can_work
            && unit.order.is_none()
            && unit.transport.is_none()
            && unit.work_left == 0
    }

    pub(in crate::sim) fn can_start_patrol(&self, unit: &Unit) -> bool {
        unit.kind.is_military()
            && !unit.kind.is_fixed_wing_aircraft()
            && unit.order.is_none()
            && unit.transport.is_none()
    }

    fn movement_order_path(&self, unit: &Unit, x: i32, y: i32) -> Option<Vec<(i32, i32)>> {
        if (unit.x, unit.y) == (x, y)
            || !(0..self.map_wrap.width()).contains(&x)
            || !(0..self.map_wrap.height()).contains(&y)
        {
            return None;
        }
        let path = self.plan_route(unit, x, y, Some(unit.owner));
        (!path.is_empty()).then_some(path)
    }

    pub(in crate::sim) fn start_connect_order(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        let Some(index) = self.unit_index_by_id(id) else {
            return false;
        };
        let unit = &self.units[index];
        if !self.can_start_connect(unit) || self.movement_order_path(unit, x, y).is_none() {
            return false;
        }
        self.units[index].order = Some(UnitOrder::Connect { x, y });
        self.goto_orders.cancel(id);
        true
    }

    pub(in crate::sim) fn start_patrol_order(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        let Some(index) = self.unit_index_by_id(id) else {
            return false;
        };
        let unit = &self.units[index];
        if !self.can_start_patrol(unit) {
            return false;
        }
        let Some(path) = self.movement_order_path(unit, x, y) else {
            return false;
        };
        let origin = (unit.x, unit.y);
        self.units[index].order = Some(UnitOrder::Patrol {
            origin,
            destination: (x, y),
            returning: false,
        });
        self.follow_player_goto(id, (x, y), path);
        if self
            .unit_by_id(id)
            .is_some_and(|unit| (unit.x, unit.y) == (x, y))
            && let Some(UnitOrder::Patrol { returning, .. }) = self
                .unit_index_by_id(id)
                .and_then(|index| self.units[index].order.as_mut())
        {
            *returning = true;
        }
        true
    }

    pub(in crate::sim) fn cancel_unit_order(&mut self, id: UnitId) -> bool {
        let Some(index) = self.unit_index_by_id(id) else {
            return false;
        };
        let had_order = self.units[index].order.take().is_some();
        self.goto_orders.cancel(id);
        had_order
    }

    fn continue_unit_orders(&mut self, seats: &[usize]) {
        let orders: Vec<_> = self
            .units
            .iter()
            .filter(|unit| seats.contains(&unit.owner) && unit.order.is_some())
            .map(|unit| (unit.id, unit.order.unwrap()))
            .collect();
        self.execute_standing_orders(orders);
    }

    pub(in crate::sim) fn continue_timed_order(&mut self, id: UnitId) {
        if self.interrupt_human_unit(id) {
            return;
        }
        if let Some((x, y)) = self.goto_orders.get(id) {
            self.player_goto(id, x, y);
        }
        if let Some(order) = self.unit_by_id(id).and_then(|u| u.order) {
            self.execute_standing_orders([(id, order)]);
        }
    }

    fn execute_standing_orders(&mut self, orders: impl IntoIterator<Item = (UnitId, UnitOrder)>) {
        for (id, order) in orders {
            match order {
                UnitOrder::AirSuperiority { x, y } => {
                    if self.unit_by_id(id).is_none_or(|unit| {
                        (unit.x, unit.y) != (x, y) || !self.can_stay_on_patrol(unit)
                    }) {
                        self.cancel_unit_order(id);
                    }
                }
                UnitOrder::Patrol {
                    origin,
                    destination,
                    returning,
                } => {
                    let target = if returning { origin } else { destination };
                    let Some(unit) = self.unit_by_id(id) else {
                        continue;
                    };
                    if (unit.x, unit.y) == target {
                        if let Some(index) = self.unit_index_by_id(id)
                            && let Some(UnitOrder::Patrol { returning, .. }) =
                                self.units[index].order.as_mut()
                        {
                            *returning = !*returning;
                        }
                    } else {
                        self.player_goto(id, target.0, target.1);
                        if self
                            .unit_by_id(id)
                            .is_some_and(|unit| (unit.x, unit.y) == target)
                            && let Some(index) = self.unit_index_by_id(id)
                            && let Some(UnitOrder::Patrol { returning, .. }) =
                                self.units[index].order.as_mut()
                        {
                            *returning = !*returning;
                        }
                    }
                }
                UnitOrder::Bombard { x, y } => {
                    let Some(unit) = self.unit_by_id(id).cloned() else {
                        continue;
                    };
                    if !self.can_bombard_tile(&unit, x, y)
                        || self.try_ranged_bombard(id, x, y) == MoveResult::Blocked
                        || self
                            .unit_by_id(id)
                            .is_none_or(|unit| !self.repeated_bombard_target_remains(unit, x, y))
                    {
                        self.cancel_unit_order(id);
                    }
                }
                UnitOrder::PrecisionBombard { x, y } => {
                    let Some(unit) = self.unit_by_id(id).cloned() else {
                        continue;
                    };
                    if !self.repeated_precision_bombard_target_remains(&unit, x, y)
                        || self.try_precision_bombard(id, x, y) == MoveResult::Blocked
                        || self.unit_by_id(id).is_none_or(|unit| {
                            !self.repeated_precision_bombard_target_remains(unit, x, y)
                        })
                    {
                        self.cancel_unit_order(id);
                    }
                }
                UnitOrder::Connect { x, y } => {
                    let Some(unit) = self.unit_by_id(id).cloned() else {
                        continue;
                    };
                    if (unit.x, unit.y) == (x, y) {
                        let tile_is_city = self
                            .cities
                            .iter()
                            .any(|city| (city.x, city.y) == (unit.x, unit.y));
                        if !self.tile(unit.x, unit.y).road && !tile_is_city {
                            if !self.begin_work(id, WorkKind::Road)
                                && let Some(index) = self.unit_index_by_id(id)
                            {
                                self.units[index].order = None;
                            }
                        } else if let Some(index) = self.unit_index_by_id(id) {
                            self.units[index].order = None;
                        }
                        continue;
                    }
                    if unit.work_left > 0 {
                        continue;
                    }
                    let tile_is_city = self
                        .cities
                        .iter()
                        .any(|city| (city.x, city.y) == (unit.x, unit.y));
                    if !self.tile(unit.x, unit.y).road && !tile_is_city {
                        if !self.begin_work(id, WorkKind::Road)
                            && let Some(index) = self.unit_index_by_id(id)
                        {
                            self.units[index].order = None;
                        }
                        continue;
                    }
                    let path = self.plan_route(&unit, x, y, Some(unit.owner));
                    if path.is_empty() {
                        if let Some(index) = self.unit_index_by_id(id) {
                            self.units[index].order = None;
                        }
                        continue;
                    }
                    for (dx, dy) in path {
                        let Some(direction) =
                            EIGHT_WAY_DIRS.iter().position(|&step| step == (dx, dy))
                        else {
                            break;
                        };
                        if self.try_move_unit(id, direction) == MoveResult::Blocked {
                            break;
                        }
                        let Some(unit) = self.unit_by_id(id) else {
                            break;
                        };
                        let tile_is_city = self
                            .cities
                            .iter()
                            .any(|city| (city.x, city.y) == (unit.x, unit.y));
                        if !self.tile(unit.x, unit.y).road && !tile_is_city {
                            if !self.begin_work(id, WorkKind::Road)
                                && let Some(index) = self.unit_index_by_id(id)
                            {
                                self.units[index].order = None;
                            }
                            break;
                        }
                        if unit.moves_left <= 0 {
                            break;
                        }
                    }
                }
            }
        }
    }

    /// The seats whose standing orders a person gives (`person`), or a
    /// computer. A person's units carry on as their turn ends, after the units
    /// given orders by hand; a computer's carry on once it has planned its turn.
    pub(in crate::sim) fn standing_order_seats(&self, person: bool) -> Vec<usize> {
        (0..self.players.len())
            .filter(|&owner| {
                self.follows_standing_orders(owner) && self.brain(owner).is_none() == person
            })
            .collect()
    }

    /// Carries on the go-to and other standing orders of `seats`.
    pub(in crate::sim) fn continue_orders_of(&mut self, seats: &[usize]) {
        // Units whose orders a newly seen combat unit stops wait this turn.
        self.interrupt_human_orders();
        let mut groups: BTreeMap<PlayerGotoGroupKey, Vec<UnitId>> = BTreeMap::new();
        for (id, goal) in self.goto_orders.iter() {
            let Some(unit) = self
                .unit_by_id(id)
                .filter(|unit| seats.contains(&unit.owner))
            else {
                continue;
            };
            let position = (unit.x, unit.y);
            if position == goal {
                continue;
            }
            groups
                .entry((unit.owner, position, goal))
                .or_default()
                .push(id);
        }
        for ((_, _, (x, y)), ids) in groups {
            let shared_moves = ids
                .iter()
                .filter_map(|id| self.unit_by_id(*id).map(|unit| unit.moves_left))
                .min()
                .unwrap_or(0);
            for id in ids {
                let Some(index) = self.unit_index_by_id(id) else {
                    continue;
                };
                let original_moves = self.units[index].moves_left;
                let original_position = (self.units[index].x, self.units[index].y);
                self.units[index].moves_left = shared_moves;
                if let Some(unit) = self.unit_by_id(id) {
                    let path = self.plan_route(unit, x, y, Some(unit.owner));
                    if !path.is_empty() {
                        self.follow_grid_path(id, path);
                    }
                }
                if let Some(index) = self.unit_index_by_id(id) {
                    let current_position = (self.units[index].x, self.units[index].y);
                    if current_position == (x, y) {
                        self.goto_orders.cancel(id);
                    }
                    if current_position != original_position {
                        let spent = (shared_moves - self.units[index].moves_left).max(0);
                        self.units[index].moves_left = (original_moves - spent).max(0);
                    } else {
                        self.units[index].moves_left = original_moves;
                    }
                }
            }
        }
        let finished: Vec<_> = self
            .goto_orders
            .iter()
            .filter_map(|(id, (x, y))| {
                self.unit_by_id(id)
                    .is_some_and(|unit| (unit.x, unit.y) == (x, y))
                    .then_some(id)
            })
            .collect();
        for id in finished {
            self.goto_orders.cancel(id);
        }
        self.continue_unit_orders(seats);
    }

    /// Follows a path over Civ III's eight-direction grid.
    pub(in crate::sim) fn follow_grid_path(
        &mut self,
        unit_id: UnitId,
        path: impl IntoIterator<Item = (i32, i32)>,
    ) -> bool {
        // A seat with live sight (the viewer, an agent) sees after each step;
        // other owners' sight is refreshed once the path is done.
        let defer_visibility = self
            .unit_by_id(unit_id)
            .is_some_and(|unit| !self.holds_live_sight(unit.owner));
        let visibility_batch = self.visibility_refresh.begin_batch(defer_visibility);
        let mut moved = false;
        for (dx, dy) in path {
            let Some(direction) = EIGHT_WAY_DIRS.iter().position(|&step| step == (dx, dy)) else {
                break;
            };
            let result = self.try_move_unit(unit_id, direction);
            if result == MoveResult::Blocked {
                break;
            }
            moved = true;
            let Some(unit) = self.unit_by_id(unit_id) else {
                break;
            };
            if unit.moves_left <= 0 || result == MoveResult::Fought {
                break;
            }
            // A combat unit seen on the way stops our unit where it stands.
            if self.is_viewer(unit.owner) && self.interrupt_human_unit(unit_id) {
                break;
            }
        }
        if self.visibility_refresh.end_batch(visibility_batch) {
            let _profile = self
                .trace
                .profiler()
                .scope("movement.follow_path.flush_visibility");
            self.flush_deferred_visibility();
        }
        moved
    }
}
