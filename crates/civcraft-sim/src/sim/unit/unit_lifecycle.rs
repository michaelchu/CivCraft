//! Unit creation, loss, capture, and state cleanup.

use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{City, Production, Simulation, Unit, UnitKind, UnitState, lifecycle};

/// Unit-record edits that computer players make. The step 5 boundary in
/// `docs/SIM_SPLIT_PLAN.md` keeps `agents/` from writing `units` directly. Each
/// returns whether the unit exists; callers that required it assert that.
impl Simulation {
    pub(in crate::sim) fn set_unit_state(&mut self, id: UnitId, state: UnitState) -> bool {
        self.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .map(|unit| unit.state = state)
            .is_some()
    }

    /// End exploration for this turn without marking the unit moved.
    pub(in crate::sim) fn rest_explorer(&mut self, id: UnitId) {
        if let Some(unit) = self.units.iter_mut().find(|u| u.id == id) {
            unit.moves_left = 0;
        }
    }

    /// Ends a unit's automation, so it becomes Ready for its owner.
    pub(in crate::sim) fn end_unit_automation(&mut self, id: UnitId) -> bool {
        self.explorer_paths.remove(&id);
        self.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .map(|unit| unit.automated = false)
            .is_some()
    }

    pub(in crate::sim) fn clear_unit_work(&mut self, id: UnitId) -> bool {
        self.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .map(Unit::clear_work)
            .is_some()
    }

    /// Homes a freshly formed Army in its city; it keeps no more movement
    /// than the Leader that formed it had left.
    pub(in crate::sim) fn settle_formed_army(
        &mut self,
        army_id: UnitId,
        city_id: CityId,
        leader_moves_left: i32,
    ) -> bool {
        self.units
            .iter_mut()
            .find(|unit| unit.id == army_id)
            .map(|army| {
                army.home_city = Some(city_id);
                army.home_order = army_id.get();
                army.moves_left = army.moves_left.min(leader_moves_left);
            })
            .is_some()
    }

    pub(in crate::sim) fn prune_unit_ai_state(&mut self) {
        let ids: std::collections::BTreeSet<_> = self
            .ai
            .memory
            .ground_targets
            .keys()
            .chain(self.ai.memory.settlement_targets.keys())
            .chain(self.ai.memory.guard_targets.keys())
            .chain(self.ai.memory.unit_guards.keys())
            .chain(self.goto_orders.as_map().keys())
            .chain(self.ai.memory.worker_tasks.iter())
            .chain(self.ai.memory.second_role_ships.iter())
            .chain(self.ai.memory.explorers.iter())
            .chain(self.explorer_paths.keys())
            .chain(self.ai.memory.raiders.iter())
            .copied()
            .filter(|id| self.unit_by_id(*id).is_none())
            .collect();
        for id in ids {
            self.discard_unit_ai(id);
        }
        let cities = &self.cities;
        self.ai
            .memory
            .second_role_orders
            .retain(|id| cities.iter().any(|city| city.id == *id));
        self.refresh_ai_guards();
        self.sync_list_order();
    }

    pub(in crate::sim) fn discard_unit_ai(&mut self, id: UnitId) {
        self.list_order.forget_unit(id);
        self.goto_orders.cancel(id);
        self.ai.memory.worker_tasks.remove(&id);
        self.forget_ai_guard_unit(id);
        self.ai.memory.second_role_ships.remove(&id);
        self.explorer_paths.remove(&id);
        self.ai.memory.explorers.remove(&id);
        self.ai.memory.raiders.remove(&id);
        self.ai.memory.ground_targets.remove(&id);
        self.ai.memory.settlement_targets.remove(&id);
        self.ai.hunter_targets.remove(&id);
        self.ai.hunter_targets.retain(|_, &mut target| target != id);
    }

    pub(in crate::sim) fn spawn_unit(
        &mut self,
        owner: usize,
        kind: UnitKind,
        x: i32,
        y: i32,
    ) -> UnitId {
        self.spawn_unit_with_origin(owner, kind, x, y, lifecycle::UnitOrigin::Spawned)
    }

    pub(in crate::sim) fn spawn_unit_with_origin(
        &mut self,
        owner: usize,
        kind: UnitKind,
        x: i32,
        y: i32,
        origin: lifecycle::UnitOrigin,
    ) -> UnitId {
        let id = self.ids.next_unit_id();
        self.register_spawn(self.make_unit(id, owner, kind, x, y), origin)
    }

    /// Camps and tribal villages award full-health Conscripts (CAMP-04).
    pub(in crate::sim) fn spawn_conscript(
        &mut self,
        owner: usize,
        kind: UnitKind,
        x: i32,
        y: i32,
    ) -> UnitId {
        let id = self.ids.next_unit_id();
        let mut unit = self.make_unit(id, owner, kind, x, y);
        unit.set_experience_rank(0);
        unit.hp = unit.max_hit_points();
        self.register_spawn(unit, lifecycle::UnitOrigin::Spawned)
    }

    fn register_spawn(&mut self, unit: Unit, origin: lifecycle::UnitOrigin) -> UnitId {
        let (id, owner, x, y) = (unit.id, unit.owner, unit.x, unit.y);
        if self.is_human_controlled(owner)
            && let Some(clock) = &mut self.turnless
        {
            clock.add_unit(&unit);
        }
        self.units.push(unit);
        self.list_order.unit(self.units.last().unwrap());
        self.trace
            .unit_created(self.turn, self.units.last().unwrap(), origin);
        if self.visibility_refresh.deferred() {
            let unit = self.units.last().unwrap().clone();
            self.record_visibility_render_scope(&unit, (x, y), (x, y));
        }
        self.refresh_diplomatic_contact_at(owner, x, y);
        self.wake_neighbor_sentries(id);
        id
    }

    pub(in crate::sim) fn make_unit(
        &self,
        id: UnitId,
        owner: usize,
        kind: UnitKind,
        x: i32,
        y: i32,
    ) -> Unit {
        let mut unit = Unit::new(id, owner, kind, x, y);
        unit.moves_left = self.unit_move_rate(&unit);
        unit
    }
    /// A unit gives its shields only to the city it stands in (`0x5cae50`).
    pub fn can_disband(&self, unit: &Unit, city: Option<&City>) -> bool {
        city.is_none_or(|city| unit.owner == city.owner && (unit.x, unit.y) == (city.x, city.y))
    }

    pub(super) fn recover_disband_shields(&mut self, index: usize, unit: &Unit) -> i32 {
        // Conquests 0x5caecc: the owner's unit price, divided by four.
        let cost = self.production_cost(unit.owner, Production::Unit(unit.kind));
        self.add_salvaged_shields(index, cost / 4)
    }

    pub(in crate::sim) fn disband_unit(&mut self, id: UnitId, city_id: Option<CityId>) -> bool {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return false;
        };
        let city = city_id.and_then(|id| self.city_index_by_id(id));
        if city_id.is_some() != city.is_some()
            || !self.can_disband(&unit, city.map(|index| &self.cities[index]))
        {
            return false;
        }
        // Another seat's disbanding is not news for the viewer.
        let ours = self.is_viewer(unit.owner);
        if let Some(index) = city {
            let shields = self.recover_disband_shields(index, &unit);
            let name = self.cities[index].name.clone();
            if ours {
                self.add_event(format!(
                    "Disbanded {} for {shields} shields in {name}.",
                    unit.kind.name()
                ));
                self.in_script_words(
                    "DISBANDSHIELDS",
                    &[
                        ("$UNIT0", unit.kind.name().to_owned()),
                        ("$NUM0", shields.to_string()),
                    ],
                );
                self.caption_last_notice_at(unit.x, unit.y);
            }
        } else if ours {
            self.add_event(format!("Disbanded {}.", unit.kind.name()));
        }

        self.remove_units_with_cargo_because(vec![id], lifecycle::UnitRemoval::Disbanded);
        self.refresh_visibility();
        self.check_game_over();
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::sim::{Building, HUMAN, Production, Simulation, UnitKind};

    #[test]
    fn disbanding_rounds_down_caps_and_marks_only_eligible_orders() {
        let mut game = Simulation::empty_grassland_world();
        game.create_city(HUMAN, 10, 20);
        let id = game.cities[0].id;
        for building in [
            Building::PYRAMIDS,
            Building::PALACE,
            Building::FORBIDDEN_PALACE,
            Building::SS_ENGINE,
            Building::COINAGE,
        ] {
            game.cities[0].production = Production::Building(building);
            let unit = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
            assert!(game.disband_unit(unit, Some(id)));
            assert_eq!(game.cities[0].shields, 0);
            assert!(!game.cities[0].bought_production);
        }
        game.cities[0].production = Production::Unit(UnitKind::Warrior);
        for (before, after) in [(0, 2), (9, 10)] {
            game.cities[0].shields = before;
            let unit = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
            assert!(game.disband_unit(unit, Some(id)));
            assert_eq!(game.cities[0].shields, after);
            assert!(game.cities[0].bought_production);
        }
    }
}
