//! Capturing units that cannot defend themselves, and the bounce of units
//! left on a tile they may not hold.

use super::{EightWayDirection, MoveResult, Simulation, Unit, UnitState, VisualEvent};
use crate::sim::state::war_damage::damage;
use crate::sim::{BARBARIANS, UnitId, UnitKind, lifecycle};

impl Simulation {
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
        let home = captor.home_city.filter(|&id| {
            self.cities
                .iter()
                .any(|city| city.id == id && city.owner == captor.owner)
        });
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
                && Self::prisoner_kind(unit)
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
        let Some(actor) = self.unit_by_id(actor_id) else {
            return false;
        };
        if !self.can_capture_units_at(actor, x, y) {
            return false;
        }
        let Some(direction) = EightWayDirection::all().find(|&dir| {
            self.map_wrap.neighbor_in_direction(actor.x, actor.y, dir) == Some((x, y))
        }) else {
            return false;
        };
        if !matches!(self.try_step(actor_id, direction), MoveResult::Moved) {
            return false;
        }
        self.check_game_over();
        true
    }

    /// The capture shortcut is a move onto an exposed civilian or gun.
    /// Never turn a stale order into a battle, declaration of war or siege.
    pub(super) fn can_capture_units_at(&self, actor: &Unit, x: i32, y: i32) -> bool {
        if self.map_wrap.normalize(x, y) != Some((x, y))
            || self.map_wrap.step_distance(actor.x, actor.y, x, y) != 1
            || actor.moves_left <= 0
            || actor.work_left > 0
            || actor.state == UnitState::Sentry
            || !self.can_overrun(actor)
            || self.city_at(x, y).is_some()
            || self.treaty_blocks_move(actor, x, y)
            || !self.can_leave_transport(actor)
            || self.movement_cost_for(actor, x, y).is_none()
        {
            return false;
        }
        let mut exposed = false;
        for target in self.tile_units_ordered(x, y) {
            if target.owner == actor.owner {
                continue;
            }
            if !self.at_war(actor.owner, target.owner) || self.guards_its_tile(target) {
                return false;
            }
            exposed |= Self::prisoner_kind(target) && target.transport.is_none();
        }
        exposed
    }

    fn prisoner_kind(unit: &Unit) -> bool {
        unit.kind.stats().defense == 0
            && !unit.kind.is_aircraft()
            && !unit.kind.is_nuclear_weapon()
            && !matches!(unit.kind, UnitKind::Army | UnitKind::Leader)
    }

    pub(crate) fn can_begin_capture_units(&self, actor: &Unit) -> bool {
        self.map_wrap
            .eight_way_neighbors(actor.x, actor.y)
            .any(|(x, y)| self.viewer_sees_at(x, y) && self.can_capture_units_at(actor, x, y))
    }
}
