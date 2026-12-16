//! Capture Units and the bounce of units left on a tile they may not hold.

use super::{ActionId, EffectKind, Simulation, Unit, VisualEvent};
use crate::sim::UnitId;
use crate::sim::military::war_weariness::damage;

impl Simulation {
    fn try_capture_units(&mut self, actor: &Unit, x: i32, y: i32) -> bool {
        if !self.can_capture_units_at(actor, x, y) {
            return false;
        }
        let targets: Vec<_> = self
            .units
            .iter()
            .filter(|unit| (unit.x, unit.y) == (x, y))
            .cloned()
            .collect();
        // Freeciv validates every unit in the stack before transferring any
        // of them. In particular, Unique units cannot duplicate an existing
        // unit owned by the capturer or another Unique unit in the stack.
        if !self.capture_units_unique_preflight(actor.owner, &targets) {
            return false;
        }
        let target_ids: Vec<_> = targets.iter().map(|unit| unit.id).collect();
        let home = if crate::sim::combat_rules::selected().homecaughtunits {
            actor.home_city.filter(|&id| {
                self.cities
                    .iter()
                    .any(|city| city.id == id && city.owner == actor.owner)
            })
        } else {
            None
        };
        let mut captured_count = 0;
        for (index, listed_target) in targets.iter().enumerate() {
            let Some(target) = self.unit_by_id(listed_target.id).cloned() else {
                continue;
            };
            // The source action skips units that already belong to the actor.
            if target.owner == actor.owner {
                continue;
            }
            let captured_id = self.transfer_unit(&target, actor.owner, home);
            if let Some(captured) = self.unit_by_id(captured_id).cloned() {
                captured_count += 1;
                self.diplomacy
                    .record_war_damage(actor.owner, target.owner, damage::UNIT_CAPTURED);
                self.publish_visual_event(VisualEvent::Capture { unit: captured });
                self.bounce_captured_unit_if_needed(captured_id, &target_ids[index + 1..]);
            }
        }
        if self.is_viewer(actor.owner) || targets.iter().any(|unit| self.is_viewer(unit.owner)) {
            self.add_event(format!(
                "{} captured {} units.",
                actor.kind.name(),
                captured_count
            ));
            // Civ III names a lone unit taken, and speaks of units otherwise.
            let ours = self.is_viewer(actor.owner);
            let lone = (captured_count == 1)
                .then(|| targets.first().map(|unit| unit.kind.name().to_owned()))
                .flatten();
            match (ours, lone) {
                (true, Some(unit)) => {
                    self.in_script_words("THEIRUNITCAPTURED", &[("$UNIT0", unit)])
                }
                (true, None) => self.in_script_words("THEIRUNITSCAPTURED", &[]),
                (false, Some(unit)) => self.in_script_words("UNITCAPTURED", &[("$UNIT0", unit)]),
                (false, None) => self.in_script_words("UNITSCAPTURED", &[]),
            }
            if let Some(first) = targets.first() {
                self.caption_last_notice_at(first.x, first.y);
            }
        }
        // Action_Success_Actor_Move_Cost is expressed in movement fragments
        // and selected C2C3 charges six fragments for Capture Units.
        self.spend_action_success_move_cost(actor, ActionId::CaptureUnits);
        self.refresh_visibility();
        self.check_game_over();
        true
    }

    pub(super) fn spend_action_success_move_cost(&mut self, actor: &Unit, action: ActionId) -> i32 {
        let cost = crate::sim::action_rules::SimulationRequirementContext::for_unit(self, actor)
            .with_action(action)
            .effect(EffectKind::ActionSuccessActorMoveCost);
        let cost = i32::try_from(cost).expect("campaign C2C3 action movement cost fits in i32");
        if let Some(live_actor) = self.units.iter_mut().find(|unit| unit.id == actor.id) {
            live_actor.moves_left = (live_actor.moves_left - cost).max(0);
        }
        cost
    }

    fn capture_units_unique_preflight(&self, owner: usize, targets: &[Unit]) -> bool {
        let mut unique_types = Vec::new();
        for target in targets {
            if !crate::sim::native_unit_rules::get(target.kind).unique {
                continue;
            }
            if self
                .units
                .iter()
                .any(|unit| unit.owner == owner && unit.kind == target.kind)
                || unique_types.contains(&target.kind)
            {
                return false;
            }
            unique_types.push(target.kind);
        }
        true
    }

    pub(super) fn bounce_captured_unit_if_needed(
        &mut self,
        id: UnitId,
        remaining_capture_ids: &[UnitId],
    ) {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return;
        };
        let city_tile = self.city_at(unit.x, unit.y).is_some();
        let hostile_city = self.cities.iter().any(|city| {
            (city.x, city.y) == (unit.x, unit.y)
                && !self.diplomacy.military_access(unit.owner, city.owner)
        });
        let hostile_unlisted_unit = self.units.iter().any(|other| {
            other.id != id
                && (other.x, other.y) == (unit.x, unit.y)
                && !self.diplomacy.military_access(unit.owner, other.owner)
                && !remaining_capture_ids.contains(&other.id)
        });
        if city_tile || hostile_city || hostile_unlisted_unit {
            self.bounce_unit(id);
        }
    }

    pub(in crate::sim) fn bounce_unit(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return;
        };
        let mut destinations = Vec::new();
        for (x, y) in self
            .map_wrap
            .square_radius_in_source_order(unit.x, unit.y, 2)
        {
            if (x, y) == (unit.x, unit.y) {
                continue;
            }
            if self.unit_can_survive_at_tile(&unit, x, y)
                && self.cities.iter().all(|city| {
                    (city.x, city.y) != (x, y)
                        || self.diplomacy.military_access(unit.owner, city.owner)
                })
                && self.units.iter().all(|other| {
                    (other.x, other.y) != (x, y) || !self.unit_is_nonallied_to(other, unit.owner)
                })
            {
                destinations.push((x, y));
            }
        }
        if destinations.is_empty() {
            let cargo: Vec<_> = self
                .units
                .iter()
                .filter(|other| other.transport == Some(id))
                .map(|other| other.id)
                .collect();
            for passenger in cargo {
                if self.unit_by_id(passenger).is_some() {
                    self.bounce_unit(passenger);
                }
            }
            self.remove_units_with_cargo(vec![id]);
            return;
        }
        let (x, y) = destinations[self.rand_below(destinations.len() as i32) as usize];
        if self
            .unit_by_id(id)
            .is_some_and(|unit| unit.transport.is_some())
            && let Some(index) = self.unit_index_by_id(id)
        {
            self.set_transport(index, None);
        }
        if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) {
            (unit.x, unit.y) = (x, y);
            unit.clear_work();
            self.list_order.unit(unit);
        }
        self.move_cargo(id, x, y);
    }

    pub(in crate::sim) fn unit_is_nonallied_to(&self, unit: &Unit, owner: usize) -> bool {
        unit.owner != owner
            && (!self.diplomacy.military_access(owner, unit.owner)
                || crate::sim::native_unit_rules::get(unit.kind).flagless)
    }

    pub(in crate::sim) fn try_capture_units_by_id(
        &mut self,
        actor_id: UnitId,
        x: i32,
        y: i32,
    ) -> bool {
        let Some(actor) = self.unit_by_id(actor_id).cloned() else {
            return false;
        };
        self.try_capture_units(&actor, x, y)
    }

    fn can_capture_units_at(&self, actor: &Unit, x: i32, y: i32) -> bool {
        if self.map_wrap.step_distance(actor.x, actor.y, x, y) != 1 {
            return false;
        }
        let targets = self
            .units
            .iter()
            .filter(|unit| (unit.x, unit.y) == (x, y))
            .collect::<Vec<_>>();
        !targets.is_empty()
            && targets.iter().any(|target| {
                self.action_available_for_unit_against_unit(actor, ActionId::CaptureUnits, target)
                    .unwrap_or(false)
            })
    }

    pub(crate) fn can_begin_capture_units(&self, actor: &Unit) -> bool {
        actor.moves_left > 0
            && self.units.iter().any(|target| {
                target.owner != actor.owner
                    && self.viewer_sees_at(target.x, target.y)
                    && self.can_capture_units_at(actor, target.x, target.y)
            })
    }
}
