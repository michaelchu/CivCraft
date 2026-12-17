//! Unit activity execution such as fortifying, roads, and terrain work.

use super::{Simulation, Unit, UnitKind, UnitState, VisualEvent, WorkKind, lifecycle};
use crate::rules::engine_rules::ActionId;
use crate::sim::UnitId;
use crate::sim::{ACTIVITY_FACTOR, Contamination};

impl Simulation {
    pub(in crate::sim) fn activity_rate(&self, unit: &Unit) -> i32 {
        if unit.kind != UnitKind::Worker {
            return unit.activity_rate();
        }
        // Conquests 0x5c1d10 applies every modifier before truncating.
        let mut points = self.players[unit.owner].government.worker_speed_percent() as f32 / 50.0;
        if self
            .ai_civilization(unit.owner)
            .is_some_and(|civ| civ.has_trait(crate::rules::native::CivTrait::Industrious))
        {
            points *= 1.5;
        }
        if self.has_tech(unit.owner, crate::rules::Tech::REPLACEABLE_PARTS) {
            points *= 2.0;
        }
        if unit.nationality != unit.owner {
            points *= 0.5;
        }
        points *= unit.kind.conquests_rule().worker_strength;
        // Two points fill one baseline turn in the existing progress scale.
        (points as i32).max(1) * (ACTIVITY_FACTOR / 2)
    }

    pub(crate) fn work_turns_left(&self, unit: &Unit) -> i32 {
        let rate = self.activity_rate(unit);
        (unit.work_left + rate - 1) / rate
    }

    /// Stops our unit's job part-way through; the work done is lost.
    pub(in crate::sim) fn stop_work(&mut self, unit_id: UnitId) -> bool {
        let Some(index) = self.unit_index_by_id(unit_id) else {
            return false;
        };
        let unit = &mut self.units[index];
        if unit.work_kind.is_none() || unit.work_left <= 0 {
            return false;
        }
        unit.clear_work();
        true
    }

    pub(in crate::sim) fn begin_work(&mut self, unit_id: UnitId, kind: WorkKind) -> bool {
        let Some(index) = self.unit_index_by_id(unit_id) else {
            return false;
        };
        let unit = self.units[index].clone();
        if kind == WorkKind::Colony {
            return unit.work_left == 0 && unit.moves_left > 0 && self.found_colony(unit_id);
        }
        let allowed = self.work_action_available_fail_closed(unit_id, kind, (unit.x, unit.y));
        if !allowed || unit.work_left > 0 || unit.transport.is_some() {
            return false;
        }
        if let WorkKind::Pillage(target) = kind {
            if !self.can_pillage(&unit, target) {
                return false;
            }
            let barricade = self.tile(unit.x, unit.y).base == Some(crate::sim::Base::Barricade);
            let worker = &mut self.units[index];
            if barricade {
                worker.moves_left = 0;
                worker.attacked = true;
            } else if unit.kind != UnitKind::Army {
                let cost = crate::sim::movement_rules::campaign_move_fragments();
                worker.moves_left = (worker.moves_left - cost).max(0);
                worker.attacked = true;
            }
            worker.moved = true;
            worker.state = UnitState::Idle;
            if let Some(them) = self.peace_broken_on_land(&unit) {
                self.cancel_pact(unit.owner, them);
            }
            self.finish_pillage(unit.owner, unit.x, unit.y, target);
            return true;
        }
        let tile = self.tile(unit.x, unit.y);
        let turns = match kind {
            WorkKind::Road if !tile.road => self.work_activity_time_fail_closed(kind, tile.terrain),
            WorkKind::Railroad if !tile.railroad => {
                self.work_activity_time_fail_closed(kind, tile.terrain)
            }
            WorkKind::Irrigation if !tile.irrigation => {
                self.work_activity_time_fail_closed(kind, tile.terrain)
            }
            WorkKind::Cultivate => self.terrain_work(&unit, kind).map_or(0, |_| {
                self.work_activity_time_fail_closed(kind, tile.terrain)
            }),
            WorkKind::Plant => self.terrain_work(&unit, kind).map_or(0, |_| {
                self.work_activity_time_fail_closed(kind, tile.terrain)
            }),
            WorkKind::BuildBase(base) => self.base_work_time(&unit, base).unwrap_or(0),
            WorkKind::Colony => self.work_activity_time_fail_closed(kind, tile.terrain),
            WorkKind::Clean(target) if tile.has_contamination(target) => {
                self.work_activity_time_fail_closed(kind, tile.terrain)
            }
            WorkKind::Mine if !tile.mine => self.work_activity_time_fail_closed(kind, tile.terrain),
            _ => 0,
        };
        if turns <= 0 {
            return false;
        }
        let required = Self::installation_points(kind, tile.terrain)
            .map_or(turns * ACTIVITY_FACTOR, |points| {
                points * (ACTIVITY_FACTOR / 2)
            });
        let worker = &mut self.units[index];
        worker.work_kind = Some(kind);
        worker.work_left = required;
        worker.work_done = 0;
        worker.state = UnitState::Idle;
        self.publish_visual_event(VisualEvent::WorkStarted {
            unit: self.units[index].clone(),
            kind,
        });
        true
    }

    pub(in crate::sim) fn fortify_unit(&mut self, unit_id: UnitId) -> bool {
        let Some(unit) = self.unit_by_id(unit_id).cloned() else {
            return false;
        };
        if unit.transport.is_some()
            || !self.action_available_fail_closed(unit_id, ActionId::Fortify, (unit.x, unit.y))
        {
            return false;
        }
        if let Some(candidate) = self
            .units
            .iter_mut()
            .find(|candidate| candidate.id == unit_id)
        {
            candidate.state = UnitState::Fortifying;
        } else {
            return false;
        }
        let unit = self.unit_by_id(unit_id).unwrap().clone();
        self.publish_visual_event(VisualEvent::Fortify { unit });
        true
    }

    pub(crate) fn project_turns_left(&self, unit: &Unit) -> i32 {
        let Some(project) = unit.work_key() else {
            return self.work_turns_left(unit);
        };
        let (progress, rate) = self
            .units
            .iter()
            .filter(|worker| worker.work_key() == Some(project))
            .fold((0, 0), |(progress, rate), worker| {
                (
                    progress + worker.work_done,
                    rate + self.activity_rate(worker),
                )
            });
        if rate == 0 {
            return self.work_turns_left(unit);
        }
        let remaining = (unit.work_left + unit.work_done - progress).max(0);
        (remaining + rate - 1) / rate
    }

    pub(in crate::sim) fn restore_player_units(&mut self, owner: usize) {
        self.sink_ships_lost_at_sea(owner);
        let ids: Vec<_> = self
            .player_units_ordered(owner)
            .map(|unit| unit.id)
            .collect();
        for id in ids {
            let Some(unit) = self.unit_by_id(id) else {
                continue;
            };
            if unit.kind.is_aircraft() {
                self.restore_aircraft_unit(id);
            } else {
                self.restore_ground_unit(id);
            }
        }
        self.finish_aircraft_fuel_deaths(owner);
    }

    fn restore_ground_unit(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id) else {
            return;
        };
        if self.is_army_member(unit) {
            return;
        }
        let army = unit.kind == UnitKind::Army;
        let old_hp = unit.hp;
        let hp = unit.hp + self.unit_hitpoint_gain_at(unit, unit.x, unit.y);
        let unit = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
        unit.hp = hp;
        unit.moved = false;
        unit.defensive_bombarded = false;
        unit.attacked = false;
        unit.promotion_due = false;
        unit.paradropped = false;
        if army {
            for member in self
                .units
                .iter_mut()
                .filter(|unit| unit.transport == Some(id))
            {
                member.promotion_due = false;
            }
            self.heal_army_members(id, (hp - old_hp).max(0));
        }
        if hp <= 0 {
            self.remove_units_with_cargo_because(vec![id], lifecycle::UnitRemoval::Attrition);
        }
    }

    // Compatibility fixture helper; runtime uses the two source phases.
    #[cfg(test)]
    pub(in crate::sim) fn update_activities_and_restore(&mut self) {
        let ids: Vec<_> = (0..self.players.len())
            .flat_map(|owner| self.player_units_ordered(owner))
            .filter(|unit| !unit.kind.is_aircraft())
            .map(|unit| unit.id)
            .collect();
        for id in ids {
            self.restore_ground_unit(id);
        }
        for owner in 0..self.players.len() {
            self.progress_player_unit_activities(owner);
        }
    }

    /// Gives a person's units their moves back as the person's turn opens,
    /// after every computer has moved (`0x4ff135`).
    pub(in crate::sim) fn refill_moves_of_people(&mut self) {
        for index in 0..self.units.len() {
            if self.brain(self.units[index].owner).is_none() {
                self.units[index].moves_left = self.unit_move_rate(&self.units[index]);
            }
        }
    }

    pub(in crate::sim) fn refill_seat_moves(&mut self, owner: usize) {
        for index in 0..self.units.len() {
            if self.units[index].owner == owner {
                self.units[index].moves_left = self.unit_move_rate(&self.units[index]);
            }
        }
    }

    #[cfg(test)]
    pub(in crate::sim) fn progress_player_unit_activities(&mut self, owner: usize) {
        self.progress_unit_activities(owner, true);
    }

    /// Advances the work of `owner`'s units. `refills` gives their moves back
    /// at the same time.
    pub(in crate::sim) fn progress_unit_activities(&mut self, owner: usize, refills: bool) {
        let ids: Vec<_> = self
            .player_units_ordered(owner)
            .map(|unit| unit.id)
            .collect();
        self.progress_activity_batch(ids, refills);
    }

    pub(in crate::sim) fn refresh_timed_unit(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id) else {
            return;
        };
        if unit.kind.is_aircraft() {
            self.restore_aircraft_unit(id);
        } else {
            self.restore_ground_unit(id);
        }
        self.progress_activity_batch([id], true);
    }

    fn progress_activity_batch(&mut self, ids: impl IntoIterator<Item = UnitId>, refills: bool) {
        let mut required = std::collections::HashMap::<_, i32>::new();
        for unit in &self.units {
            if let Some(key) = unit.work_key() {
                let time = required.entry(key).or_default();
                *time = (*time).max(unit.work_left + unit.work_done);
            }
        }
        for id in ids {
            let Some(index) = self.unit_index_by_id(id) else {
                continue;
            };
            let rate = self.activity_rate(&self.units[index]);
            let unit = &mut self.units[index];
            let work = unit.work_key();
            if work.is_some() && unit.moves_left > 0 {
                // Native activity_count receives a FULL activity rate whenever
                // any old MP remain, even when that overshoots the project time.
                unit.work_left = (unit.work_left - rate).max(0);
                unit.work_done += rate;
            }
            let fortifies = unit.state == UnitState::Fortifying && unit.moves_left > 0;
            if refills {
                let rate = self.unit_move_rate(&self.units[index]);
                self.units[index].moves_left = rate;
            }
            if let Some(key @ (x, y, kind)) = work {
                let progress: i32 = self
                    .units
                    .iter()
                    .filter(|unit| unit.work_key() == Some(key))
                    .map(|unit| unit.work_done)
                    .sum();
                if progress >= required[&key] && self.complete_unit_project(id, x, y, kind) {
                    // Native completion clears all matching coworkers before
                    // the next unit's activity/promotion and MP restoration.
                    for unit in &mut self.units {
                        if unit.work_key() == Some(key) {
                            unit.clear_work();
                        }
                    }
                }
            }
            if fortifies && let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) {
                unit.state = UnitState::Fortified;
            }
        }
    }

    fn complete_unit_project(&mut self, id: UnitId, x: i32, y: i32, kind: WorkKind) -> bool {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return false;
        };
        let owner = unit.owner;
        if matches!(kind, WorkKind::Cultivate | WorkKind::Plant) {
            let Some((target, _)) = self.terrain_work(&unit, kind) else {
                return false;
            };
            if self.tile(x, y).terrain == crate::sim::Terrain::Forest
                && target != crate::sim::Terrain::Forest
            {
                self.credit_forest(owner, x, y);
            }
            self.alter_terrain(x, y, target);
            return true;
        }
        if let WorkKind::BuildBase(base) = kind {
            if self.base_work_time(&unit, base).is_none() {
                return false;
            }
            if !crate::sim::action_rules::apply_work_extra(self.tile_mut(x, y), kind) {
                return false;
            }
            if base.is_owned_structure() {
                self.found_structure(id);
            }
            return true;
        }
        if let WorkKind::Pillage(target) = kind {
            self.finish_pillage(owner, x, y, target);
            return true;
        }
        if kind == WorkKind::Colony {
            return self.found_colony(id);
        }
        let tile = self.tile(x, y);
        let valid = self.work_action_available_fail_closed(id, kind, (x, y))
            && match kind {
                WorkKind::Road => !tile.road,
                WorkKind::Railroad => !tile.railroad,
                WorkKind::Irrigation => !tile.irrigation,
                WorkKind::Mine => !tile.mine,
                WorkKind::Clean(target) => tile.has_contamination(target),
                _ => unreachable!(),
            };
        if !valid {
            return false;
        }
        let tile = self.tile_mut(x, y);
        match kind {
            WorkKind::Clean(Contamination::Pollution) => tile.pollution = false,
            WorkKind::Clean(Contamination::Fallout) => tile.fallout = false,
            WorkKind::Clean(Contamination::Craters) => tile.craters = false,
            _ if crate::sim::action_rules::apply_work_extra(tile, kind) => {}
            _ => return false,
        }
        true
    }
}
