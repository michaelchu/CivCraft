//! Capturing units that cannot defend themselves, and the bounce of units
//! left on a tile they may not hold.

use super::{ActionId, EffectKind, Simulation, Unit, VisualEvent};
use crate::sim::state::war_damage::damage;
use crate::sim::{BARBARIANS, UnitId, UnitKind, lifecycle};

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
        let mut captured = Vec::new();
        for (index, listed_target) in targets.iter().enumerate() {
            let Some(target) = self.unit_by_id(listed_target.id).cloned() else {
                continue;
            };
            // The source action skips units that already belong to the actor.
            if target.owner == actor.owner {
                continue;
            }
            self.diplomacy
                .record_war_damage(actor.owner, target.owner, damage::UNIT_CAPTURED);
            if !self.keeps_captive(actor, &target) {
                self.remove_units_with_cargo_because(
                    vec![target.id],
                    lifecycle::UnitRemoval::Combat,
                );
                continue;
            }
            captured.push(target.clone());
            for captive in self.take_captive(actor, &target) {
                self.bounce_captured_unit_if_needed(captive, &target_ids[index + 1..]);
            }
        }
        self.announce_capture(actor, &captured.iter().collect::<Vec<_>>());
        // Action_Success_Actor_Move_Cost is expressed in movement fragments
        // and selected C2C3 charges six fragments for Capture Units.
        self.spend_action_success_move_cost(actor, ActionId::CaptureUnits);
        self.refresh_visibility();
        self.check_game_over();
        true
    }

    /// Whether `captor` keeps `victim` when it takes it: a unit that cost
    /// citizens comes as Workers, any other only to a nation that could build
    /// it (`0x5c65be`). The rest are destroyed.
    fn keeps_captive(&self, captor: &Unit, victim: &Unit) -> bool {
        victim.kind.conquests_rule().population_cost > 0
            || self.unit_within_reach(captor.owner, victim.kind)
    }

    /// Hands a unit to its captor. A unit that cost citizens comes as that
    /// many Workers (a Settler as two), any other as it is. They keep the
    /// nationality they had.
    fn take_captive(&mut self, captor: &Unit, victim: &Unit) -> Vec<UnitId> {
        let home = if crate::sim::combat_rules::selected().homecaughtunits {
            captor.home_city.filter(|&id| {
                self.cities
                    .iter()
                    .any(|city| city.id == id && city.owner == captor.owner)
            })
        } else {
            None
        };
        let workers = victim.kind.conquests_rule().population_cost;
        let captives = if workers > 1 {
            self.remove_units_with_cargo_because(
                vec![victim.id],
                lifecycle::UnitRemoval::Transferred,
            );
            (0..workers)
                .map(|_| {
                    let id = self.spawn_unit_with_origin(
                        captor.owner,
                        UnitKind::Worker,
                        victim.x,
                        victim.y,
                        lifecycle::UnitOrigin::Transferred {
                            previous_owner: victim.owner,
                            previous_unit_id: victim.id,
                        },
                    );
                    let worker = self.units.last_mut().unwrap();
                    worker.nationality = victim.nationality;
                    worker.moves_left = victim.moves_left;
                    worker.home_city = home;
                    worker.home_order = id.get();
                    id
                })
                .collect()
        } else {
            vec![self.transfer_unit(victim, captor.owner, home)]
        };
        for id in &captives {
            if let Some(unit) = self.unit_by_id(*id).cloned() {
                self.publish_visual_event(VisualEvent::Capture { unit });
            }
        }
        captives
    }

    fn announce_capture(&mut self, captor: &Unit, victims: &[&Unit]) {
        let Some(first) = victims.first() else {
            return;
        };
        if !self.is_viewer(captor.owner) && !victims.iter().any(|unit| self.is_viewer(unit.owner)) {
            return;
        }
        self.add_event(format!(
            "{} captured {} units.",
            captor.kind.name(),
            victims.len()
        ));
        // Civ III names a lone unit taken, and speaks of units otherwise.
        let lone = (victims.len() == 1).then(|| first.kind.name().to_owned());
        match (self.is_viewer(captor.owner), lone) {
            (true, Some(unit)) => self.in_script_words("THEIRUNITCAPTURED", &[("$UNIT0", unit)]),
            (true, None) => self.in_script_words("THEIRUNITSCAPTURED", &[]),
            (false, Some(unit)) => self.in_script_words("UNITCAPTURED", &[("$UNIT0", unit)]),
            (false, None) => self.in_script_words("UNITSCAPTURED", &[]),
        }
        self.caption_last_notice_at(first.x, first.y);
    }

    /// Whether `unit` can walk onto a tile of enemies none of which can
    /// defend it.
    pub(in crate::sim) fn can_overrun(&self, unit: &Unit) -> bool {
        self.unit_attack_strength(unit) > 0 && !unit.kind.is_aircraft() && !unit.kind.is_missile()
    }

    /// `captor` has entered a tile held only by enemies that cannot defend
    /// it. Units without a defense are captured, if the captor could build
    /// them; Leaders, empty Armies,
    /// nuclear weapons, aircraft on the ground and ships in port are
    /// destroyed. Barbarians take no prisoners.
    pub(super) fn overrun_tile(&mut self, captor: UnitId) {
        let Some(captor) = self.unit_by_id(captor).cloned() else {
            return;
        };
        let enemies: Vec<_> = self
            .tile_units_ordered(captor.x, captor.y)
            .filter(|unit| self.at_war(captor.owner, unit.owner))
            .cloned()
            .collect();
        // What falls inside a captured city counts with the city.
        if self.city_at(captor.x, captor.y).is_none() {
            for victim in &enemies {
                self.diplomacy
                    .record_war_damage(captor.owner, victim.owner, damage::UNIT_CAPTURED);
            }
        }
        let (captives, lost): (Vec<_>, Vec<_>) = enemies.iter().partition(|unit| {
            captor.owner != BARBARIANS
                && unit.kind.stats().defense == 0
                && !unit.kind.is_aircraft()
                && !unit.kind.is_nuclear_weapon()
                && !matches!(unit.kind, UnitKind::Army | UnitKind::Leader)
                && self.keeps_captive(&captor, unit)
        });
        for victim in &captives {
            self.take_captive(&captor, victim);
        }
        self.announce_capture(&captor, &captives);
        if !lost.is_empty() {
            let before = self.units.len();
            self.remove_units_with_cargo_because(
                lost.iter().map(|unit| unit.id).collect(),
                lifecycle::UnitRemoval::Combat,
            );
            self.nation_scores[captor.owner].units_killed += (before - self.units.len()) as i32;
        }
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
