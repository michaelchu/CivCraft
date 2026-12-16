//! Aircraft, fuel, airlift, and paradrop rules.
//!
//! Bombardment by any unit (aircraft, artillery, ships) lives in `bombard`;
//! AI aircraft, bombard and air-ferry planning lives in `agents/aircraft_ai`.

use crate::sim::CityId;
use crate::sim::military::war_weariness::damage;
use crate::sim::{
    Base, City, MoveResult, PillageTarget, Simulation, Unit, UnitId, UnitKind, UnitOrder,
    UnitState, VisualEvent, lifecycle, military_observation, presentation,
};

mod bombard;
mod paradrop;
mod refuel;

// What the AI aircraft planner (`agents/aircraft_ai.rs`) reads from the
// bombard rules.
pub(in crate::sim) use bombard::{
    BOMBARD_BLOCKED_BY, bombardable_terrain_improvements, city_bombard_fortification,
};

#[cfg(test)]
fn selected_unit_class_flag(kind: UnitKind, flag: &str) -> Option<bool> {
    crate::sim::action_rules::unit_class_flag(kind, flag)
}

/// Fighter-class air superiority per Civ III Conquests aircraft rules.
/// A city SAM Battery's anti-air strength (Civ III airPower 8), rolled
/// against the plane's defense. The battery's only effect (AGENTS.md
/// aircraft exception: no DefendBonus).
pub(in crate::sim) const SAM_BATTERY_AA: i32 = 8;
/// Percent chance a SAM Battery fires at a normal fixed-wing bombard run;
/// firing aborts the run even when the plane survives.
pub(in crate::sim) const SAM_BATTERY_FIRE_PERCENT: i32 = 50;
/// Percent chance it fires at a stealth aircraft.
pub(in crate::sim) const SAM_BATTERY_STEALTH_FIRE_PERCENT: i32 = 5;

pub(in crate::sim) fn is_air_superiority_unit(kind: UnitKind) -> bool {
    kind.is_air_superiority_class()
}

impl Simulation {
    /// Whether the Conquests BIQ gives this unit usable bombard strength,
    /// rate, and a tile or aircraft operational range.
    ///
    /// Civ III Conquests bombard capability.
    pub(in crate::sim) fn has_bombard_capability(&self, kind: UnitKind) -> bool {
        kind.can_bombard()
    }

    pub fn aircraft_on_base(&self, unit: &Unit) -> bool {
        self.refuel_site(unit.owner, unit.kind, unit.x, unit.y)
            || self.aboard_refueling_transport(unit)
    }

    pub fn observed_air_raid_turn(&self, victim: usize, attacker: usize) -> Option<i32> {
        self.ai
            .memory
            .air_raid_turn
            .get(&(victim, attacker))
            .copied()
    }

    pub fn city_bombed_turn(&self, city_id: CityId) -> Option<i32> {
        self.ai.memory.city_bombed_turn.get(&city_id).copied()
    }

    fn rebase_carrier_at(&self, unit: &Unit, x: i32, y: i32) -> Option<UnitId> {
        self.tile_units_ordered(x, y)
            .find(|ship| {
                self.carrier_refuels(ship, unit.owner, unit.kind)
                    && (unit.transport == Some(ship.id)
                        || self.cargo_count(ship.id) < self.unit_transport_capacity(ship))
            })
            .map(|ship| ship.id)
    }

    pub(in crate::sim) fn aircraft_base_at(&self, unit: &Unit, x: i32, y: i32) -> bool {
        if !(0..self.map_wrap.width()).contains(&x) || !(0..self.map_wrap.height()).contains(&y) {
            return false;
        }
        if self.any_unit_at(x, y, |other| unit.owner != other.owner) {
            return false;
        }
        if self.refuel_city_at(unit.owner, x, y) {
            return true;
        }
        let tile = self.tile(x, y);
        if self.tile_has_refuel_extra(unit.kind, x, y)
            && tile.known_by[unit.owner]
            && !tile
                .owner
                .is_some_and(|owner| owner != unit.owner && self.at_war(unit.owner, owner))
        {
            return true;
        }
        self.rebase_carrier_at(unit, x, y).is_some()
    }

    pub(crate) fn can_begin_rebase(&self, unit: &Unit) -> bool {
        unit.kind.is_fixed_wing_aircraft() && unit.moves_left > 0 && self.aircraft_on_base(unit)
    }

    pub(crate) fn can_rebase_to(&self, unit: &Unit, x: i32, y: i32) -> bool {
        self.can_begin_rebase(unit)
            && (x, y) != (unit.x, unit.y)
            && (0..self.map_wrap.width()).contains(&x)
            && (0..self.map_wrap.height()).contains(&y)
            && self.tile(x, y).known_by[unit.owner]
            && self.map_wrap.step_distance(unit.x, unit.y, x, y) <= unit.kind.rebase_range()
            && self.aircraft_base_at(unit, x, y)
    }

    pub fn rebaseable_bases_in_range(&self, id: UnitId) -> Vec<(i32, i32)> {
        let Some(unit) = self.unit(id) else {
            return Vec::new();
        };
        if !self.can_begin_rebase(unit) {
            return Vec::new();
        }
        let static_sites = self.ai.planning.airfields(&self.tiles, self.map_wrap);
        let mut bases: Vec<_> = self
            .cities
            .iter()
            .filter(|city| unit.owner == city.owner)
            .map(|city| (city.x, city.y))
            .chain(static_sites.iter().copied())
            .chain(
                self.units
                    .iter()
                    .filter(|ship| self.carrier_refuels(ship, unit.owner, unit.kind))
                    .map(|ship| (ship.x, ship.y)),
            )
            .filter(|&(x, y)| self.can_rebase_to(unit, x, y))
            .collect();
        drop(static_sites);
        bases.sort_unstable_by_key(|&(x, y)| self.map_wrap.index(x, y));
        bases.dedup();
        bases
    }

    pub(in crate::sim) fn rebase_aircraft(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return false;
        };
        if !self.can_rebase_to(&unit, x, y) {
            return false;
        }
        let target_carrier = if self.refuel_site(unit.owner, unit.kind, x, y) {
            None
        } else {
            let Some(carrier_id) = self.rebase_carrier_at(&unit, x, y) else {
                return false;
            };
            Some(carrier_id)
        };
        let from = (unit.x, unit.y);
        if unit.transport.is_some() {
            self.release_ai_ferry(id);
        }
        let visual_mover = self.visual_events.enabled.then(|| unit.clone());
        let Some(index) = self.unit_index_by_id(id) else {
            return false;
        };
        {
            let live = &mut self.units[index];
            live.x = x;
            live.y = y;
            live.transport = target_carrier;
            live.moves_left = 0;
            live.moved = true;
            live.state = UnitState::Idle;
            live.order = None;
            live.automated = false;
            live.clear_work();
            self.list_order.unit(live);
        }
        self.goto_orders.cancel(id);
        self.record_transport_change(id, target_carrier);
        self.refresh_visibility();
        if let Some(visual_unit) = visual_mover {
            self.publish_visual_event(VisualEvent::AirMission(Box::new(
                presentation::AirMissionVisual {
                    aircraft: visual_unit,
                    from,
                    to: (x, y),
                    kind: presentation::AirMissionVisualKind::Rebase,
                },
            )));
        }
        if self.trace.wants::<military_observation::AirMissionEvent>() {
            self.trace_air_mission(military_observation::AirMissionEvent {
                to: Some((x, y)),
                ..military_observation::AirMissionEvent::from_parts(
                    unit.owner, id, unit.kind, "rebase", from,
                )
            });
        }
        true
    }

    pub(crate) fn can_begin_recon(&self, unit: &Unit) -> bool {
        unit.kind.is_fixed_wing_aircraft()
            && unit.kind.operational_range() > 0
            && unit.moves_left > 0
            && self.aircraft_on_base(unit)
    }

    pub(crate) fn can_recon_tile(&self, unit: &Unit, x: i32, y: i32) -> bool {
        self.can_begin_recon(unit)
            && (x, y) != (unit.x, unit.y)
            && (0..self.map_wrap.width()).contains(&x)
            && (0..self.map_wrap.height()).contains(&y)
            && self.map_wrap.step_distance(unit.x, unit.y, x, y) <= unit.kind.operational_range()
    }

    pub fn recon_targets_in_range(&self, id: UnitId) -> Vec<(i32, i32)> {
        let Some(unit) = self.unit(id) else {
            return Vec::new();
        };
        if !self.can_begin_recon(unit) {
            return Vec::new();
        }
        self.map_wrap
            .tiles_within_steps(unit.x, unit.y, unit.kind.operational_range())
            .into_iter()
            .filter_map(|(x, y, _)| self.can_recon_tile(unit, x, y).then_some((x, y)))
            .collect()
    }

    pub(in crate::sim) fn recon_aircraft(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return false;
        };
        if !self.can_recon_tile(&unit, x, y) {
            return false;
        }
        let from = (unit.x, unit.y);
        self.cancel_unit_order(id);
        if !self.try_air_superiority_interceptions(id, (x, y)) {
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent {
                    to: Some((x, y)),
                    target_owner: self.tile(x, y).owner,
                    succeeded: false,
                    ..military_observation::AirMissionEvent::from_parts(
                        unit.owner, id, unit.kind, "recon", from,
                    )
                });
            }
            return true;
        }
        // Civ III Recon reveals the target tile and all 8 adjacent tiles (3x3)
        // for the remainder of the current turn, enabling follow-up strikes.
        self.reveal_map_circle(unit.owner, x, y, 1);
        let patch: Vec<(i32, i32)> = self
            .map_wrap
            .tiles_within_steps(x, y, 1)
            .into_iter()
            .map(|(tx, ty, _)| (tx, ty))
            .collect();
        {
            let entry = self.recon_revealed_tiles.entry(unit.owner).or_default();
            for &coord in &patch {
                if !entry.contains(&coord) {
                    entry.push(coord);
                }
            }
        }
        // Every seat with live sight that shares the owner's vision sees
        // the patch at once: the viewer, and agent seats.
        let recipients = self.diplomacy.vision_recipients(unit.owner);
        for seat in self.live_sight_seats() {
            if recipients.contains(&seat) {
                for &(tx, ty) in &patch {
                    let index = self.map_wrap.index(tx, ty);
                    self.grant_seat_sight(seat, index, false);
                }
            }
        }
        if let Some(live) = self.units.iter_mut().find(|candidate| candidate.id == id) {
            live.moves_left = 0;
            live.moved = true;
            live.state = UnitState::Idle;
        }
        if self.visual_events.enabled {
            self.publish_visual_event(VisualEvent::AirMission(Box::new(
                presentation::AirMissionVisual {
                    aircraft: unit.clone(),
                    from,
                    to: (x, y),
                    kind: presentation::AirMissionVisualKind::Recon,
                },
            )));
        }
        if self.is_viewer(unit.owner) {
            self.add_event(format!("{} completed a recon mission.", unit.kind.name()));
        }
        if self.trace.wants::<military_observation::AirMissionEvent>() {
            self.trace_air_mission(military_observation::AirMissionEvent {
                to: Some((x, y)),
                target_owner: self.tile(x, y).owner,
                ..military_observation::AirMissionEvent::from_parts(
                    unit.owner, id, unit.kind, "recon", from,
                )
            });
        }
        true
    }

    pub(crate) fn can_set_air_superiority(&self, unit: &Unit) -> bool {
        is_air_superiority_unit(unit.kind)
            && unit.kind.operational_range() >= 2
            && self.aircraft_on_base(unit)
    }

    pub(crate) fn can_precision_bomb(&self, unit: &Unit) -> bool {
        matches!(
            unit.kind,
            UnitKind::StealthBomber | UnitKind::StealthFighter
        ) && self.has_tech(unit.owner, crate::rules::Tech::SMART_WEAPONS)
            && self.can_begin_bombard(unit)
    }

    pub(in crate::sim) fn start_air_superiority(&mut self, id: UnitId) -> bool {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return false;
        };
        if !self.can_set_air_superiority(&unit) {
            return false;
        }
        let Some(index) = self.unit_index_by_id(id) else {
            return false;
        };
        self.units[index].order = Some(UnitOrder::AirSuperiority {
            x: unit.x,
            y: unit.y,
        });
        self.units[index].air_superiority_shot = false;
        self.goto_orders.cancel(id);
        true
    }

    /// Resolve Conquests-style Air Superiority detection for a mission target.
    /// The manual gives the defensive radius but not detection odds; the PTW
    /// guide's 50% normal / 5% stealth values are used as supplementary data.
    pub(in crate::sim) fn try_air_superiority_interceptions(
        &mut self,
        attacking_id: UnitId,
        target: (i32, i32),
    ) -> bool {
        let Some(incoming) = self.unit_by_id(attacking_id).cloned() else {
            return false;
        };
        if !incoming.kind.is_aircraft() {
            return true;
        }
        let interceptors: Vec<_> = self
            .units
            .iter()
            .filter_map(|unit| {
                let Some(UnitOrder::AirSuperiority { x, y }) = unit.order else {
                    return None;
                };
                (self.at_war(unit.owner, incoming.owner)
                    && !unit.air_superiority_shot
                    && is_air_superiority_unit(unit.kind)
                    && (unit.x, unit.y) == (x, y)
                    && self.can_set_air_superiority(unit)
                    && self.map_wrap.step_distance(x, y, target.0, target.1)
                        <= unit.kind.operational_range() / 2)
                    .then_some((unit.id, unit.kind))
            })
            .collect();
        for (interceptor_id, _) in interceptors {
            if self.unit_by_id(interceptor_id).is_none() {
                continue;
            }
            let detection_chance = if incoming.kind.is_stealth_aircraft() {
                5
            } else {
                50
            };
            if self.rand_below(100) >= detection_chance {
                continue;
            }
            let interceptor_info = self
                .unit_by_id(interceptor_id)
                .map(|unit| (unit.owner, unit.kind, (unit.x, unit.y), unit.moved));
            if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == interceptor_id) {
                unit.air_superiority_shot = true;
            }
            self.resolve_combat_inner(
                interceptor_id,
                attacking_id,
                target.0,
                target.1,
                None,
                false,
            );
            // Position the air-to-air dogfight over the contested target tile so
            // both aircraft face each other in combat instead of shooting from
            // distant airfields.
            if self.visual_events.enabled {
                let incoming_pos = self
                    .map_wrap
                    .eight_way_neighbors(target.0, target.1)
                    .min_by_key(|&(nx, ny)| {
                        self.map_wrap.step_distance(nx, ny, incoming.x, incoming.y)
                    })
                    .unwrap_or(target);
                self.relocate_last_combat_visual(
                    interceptor_id,
                    attacking_id,
                    target,
                    incoming_pos,
                );
            }
            // A defending CAP interceptor scrambled on the opponent's turn;
            // preserve its own-turn `moved` flag so it heals normally at base.
            if let Some((_, _, _, was_moved)) = interceptor_info
                && let Some(interceptor) =
                    self.units.iter_mut().find(|unit| unit.id == interceptor_id)
            {
                interceptor.moved = was_moved;
            }
            let shot_down = self.unit_by_id(attacking_id).is_none();
            // Civ III rule: any Air Superiority interception aborts the
            // incoming aircraft's mission, even if the attacker survives.
            if let Some(live) = self.units.iter_mut().find(|unit| unit.id == attacking_id) {
                live.moves_left = 0;
                live.moved = true;
                live.state = UnitState::Idle;
            }
            if let Some((owner, kind, from, _)) = interceptor_info {
                self.record_air_threat_contact(owner, incoming.owner, None);
                self.record_air_threat_contact(incoming.owner, owner, None);
                if self.is_viewer(owner) || self.is_viewer(incoming.owner) {
                    let message = if shot_down {
                        format!(
                            "{} {} shot down {} {} during interception!",
                            self.players[owner].name,
                            kind.name(),
                            self.players[incoming.owner].name,
                            incoming.kind.name()
                        )
                    } else {
                        format!(
                            "{} {} intercepted {} {} and aborted its mission.",
                            self.players[owner].name,
                            kind.name(),
                            self.players[incoming.owner].name,
                            incoming.kind.name()
                        )
                    };
                    self.add_event(message);
                }
                if self.trace.wants::<military_observation::AirMissionEvent>() {
                    self.trace_air_mission(military_observation::AirMissionEvent {
                        to: Some(target),
                        target_owner: Some(incoming.owner),
                        succeeded: shot_down,
                        ..military_observation::AirMissionEvent::from_parts(
                            owner,
                            interceptor_id,
                            kind,
                            "interception",
                            from,
                        )
                    });
                }
            }
            return false;
        }
        self.unit_by_id(attacking_id).is_some()
    }

    /// Resolve Civ III: Conquests passive anti-aircraft defense for a fixed-wing
    /// bombard run: city SAM Battery first (50% normal / 5% stealth fire chance,
    /// AA 8 vs aircraft defense; firing aborts the run even if the plane
    /// survives), followed by up to 4 strongest hostile tile AA units
    /// (`air_defense > 0`), each rolling `air_defense / (air_defense + 10 * D)`.
    fn try_anti_aircraft_defense(
        &mut self,
        attacker_id: UnitId,
        x: i32,
        y: i32,
    ) -> Option<&'static str> {
        let attacker = self.unit_by_id(attacker_id).cloned()?;
        if !attacker.kind.is_fixed_wing_aircraft() {
            return None;
        }
        let plane_defense = attacker.kind.stats().defense.max(1);

        // 1. City SAM Battery check.
        if let Some((city_owner, city_name)) = self
            .city_at(x, y)
            .filter(|city| {
                city.owner != attacker.owner
                    && self.at_war(attacker.owner, city.owner)
                    && city.has_building(crate::rules::Building::SAM_BATTERY)
            })
            .map(|city| (city.owner, city.name.clone()))
        {
            let fire_chance = if attacker.kind.is_stealth_aircraft() {
                SAM_BATTERY_STEALTH_FIRE_PERCENT
            } else {
                SAM_BATTERY_FIRE_PERCENT
            };
            if self.rand_below(100) < fire_chance {
                let shot_down = self.rand_below(SAM_BATTERY_AA + plane_defense) < SAM_BATTERY_AA;
                if shot_down {
                    self.remove_units_with_cargo_because(
                        vec![attacker.id],
                        lifecycle::UnitRemoval::Combat,
                    );
                    self.nation_scores[city_owner].units_killed += 1;
                    self.diplomacy.record_war_damage(
                        city_owner,
                        attacker.owner,
                        damage::UNIT_KILLED,
                    );
                } else if let Some(live) = self.units.iter_mut().find(|unit| unit.id == attacker.id)
                {
                    live.moves_left = 0;
                    live.moved = true;
                    live.state = UnitState::Idle;
                }
                if self.visual_events.enabled {
                    self.publish_visual_event(VisualEvent::AirMission(Box::new(
                        presentation::AirMissionVisual {
                            aircraft: attacker.clone(),
                            from: (attacker.x, attacker.y),
                            to: (x, y),
                            kind: presentation::AirMissionVisualKind::SamIntercept { shot_down },
                        },
                    )));
                }
                if self.is_viewer(attacker.owner) || self.is_viewer(city_owner) {
                    let message = if shot_down {
                        format!(
                            "{}'s SAM Battery shot down {} {}!",
                            city_name,
                            self.players[attacker.owner].name,
                            attacker.kind.name()
                        )
                    } else {
                        format!(
                            "{}'s SAM Battery drove off {} {}.",
                            city_name,
                            self.players[attacker.owner].name,
                            attacker.kind.name()
                        )
                    };
                    self.add_event(message);
                }
                return Some("intercepted_sam");
            }
        }

        // 2. Tile AA units (up to 4 strongest hostile units with air_defense > 0).
        let mut aa_units: Vec<_> = self
            .tile_units_ordered(x, y)
            .filter(|unit| {
                unit.owner != attacker.owner
                    && self.at_war(attacker.owner, unit.owner)
                    && unit.transport.is_none()
                    && unit.kind.air_defense() > 0
            })
            .map(|unit| (unit.kind.air_defense(), unit.id, unit.owner, unit.kind))
            .collect();
        aa_units.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        aa_units.truncate(4);
        for (aa_value, aa_id, aa_owner, aa_kind) in aa_units {
            let denom = aa_value + 10 * plane_defense;
            if self.rand_below(denom) < aa_value {
                let aa_unit = self.unit_by_id(aa_id).cloned();
                self.remove_units_with_cargo_because(
                    vec![attacker.id],
                    lifecycle::UnitRemoval::Combat,
                );
                self.nation_scores[aa_owner].units_killed += 1;
                self.diplomacy
                    .record_war_damage(aa_owner, attacker.owner, damage::UNIT_KILLED);
                if self.visual_events.enabled
                    && let Some(aa_unit) = aa_unit
                {
                    self.publish_visual_event(VisualEvent::AirMission(Box::new(
                        presentation::AirMissionVisual {
                            aircraft: attacker.clone(),
                            from: (attacker.x, attacker.y),
                            to: (x, y),
                            kind: presentation::AirMissionVisualKind::AaUnitIntercept {
                                aa_unit,
                                shot_down: true,
                            },
                        },
                    )));
                }
                if self.is_viewer(attacker.owner) || self.is_viewer(aa_owner) {
                    self.add_event(format!(
                        "{} {} shot down {} {} with anti-aircraft fire!",
                        self.players[aa_owner].name,
                        aa_kind.name(),
                        self.players[attacker.owner].name,
                        attacker.kind.name()
                    ));
                    let tag = if self.is_viewer(attacker.owner) {
                        "AIRFLAKINTERCEPTED"
                    } else {
                        "AIRINTERCEPTSUCCESS"
                    };
                    self.in_script_words(tag, &[]);
                }
                return Some("intercepted_aa");
            }
        }
        None
    }

    pub(in crate::sim) fn record_air_threat_contact(
        &mut self,
        victim_owner: usize,
        attacker_owner: usize,
        city_id: Option<CityId>,
    ) {
        if victim_owner != attacker_owner {
            self.ai
                .memory
                .air_raid_turn
                .insert((victim_owner, attacker_owner), self.turn);
            if let Some(cid) = city_id {
                self.ai.memory.city_bombed_turn.insert(cid, self.turn);
            }
        }
    }

    #[cfg(test)]
    pub(in crate::sim) fn restore_aircraft(&mut self) {
        for owner in 0..self.players.len() {
            let ids: Vec<_> = self
                .player_units_ordered(owner)
                .filter(|unit| unit.kind.is_aircraft())
                .map(|unit| unit.id)
                .collect();
            for id in ids {
                self.restore_aircraft_unit(id);
            }
            self.finish_aircraft_fuel_deaths(owner);
        }
    }

    pub(in crate::sim) fn finish_aircraft_fuel_deaths(&mut self, owner: usize) {
        let dead: Vec<_> = self
            .player_units_ordered(owner)
            .filter(|unit| {
                unit.kind.fuel_capacity() > 0
                    && !unit.kind.is_fixed_wing_aircraft()
                    && unit.fuel == 0
            })
            .map(|unit| (unit.id, unit.kind))
            .collect();
        for (id, kind) in dead {
            if !self.units.iter().any(|unit| unit.id == id) {
                continue;
            }
            self.remove_units_with_cargo_because(vec![id], lifecycle::UnitRemoval::FuelExhausted);
            if self.is_viewer(owner) {
                self.add_event(format!("Your {} crashed.", kind.name()));
            }
        }
    }

    pub(in crate::sim) fn restore_aircraft_unit(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return;
        };
        let max_fuel = unit.kind.fuel_capacity();
        if unit.kind.is_fixed_wing_aircraft() {
            // Civ III fixed-wing aircraft are base-only, heal at base, and never
            // auto-fly or crash from fuel exhaustion.
            let hp = unit.hp + self.unit_hitpoint_gain_at(&unit, unit.x, unit.y);
            if let Some(live) = self.units.iter_mut().find(|actor| actor.id == id) {
                live.hp = hp.max(1);
                live.moved = false;
                live.paradropped = false;
                live.air_superiority_shot = false;
                live.attacked = false;
                live.promotion_due = false;
                live.fuel = max_fuel;
            }
            return;
        }
        let site = self.refuel_site(unit.owner, unit.kind, unit.x, unit.y);
        let refueled = site || self.aboard_refueling_transport(&unit);
        // player_restore_units calls unit_gain_hitpoints before refueling.
        // The same ruleset effects now drive aircraft and other unit recovery.
        let hp = unit.hp + self.unit_hitpoint_gain_at(&unit, unit.x, unit.y);
        if let Some(live) = self.units.iter_mut().find(|actor| actor.id == id) {
            live.hp = hp;
            live.moved = false;
            live.paradropped = false;
            live.air_superiority_shot = false;
            live.attacked = false;
            live.promotion_due = false;
            if refueled {
                live.fuel = max_fuel;
            }
        }
        if hp <= 0 {
            self.remove_units_with_cargo_because(vec![id], lifecycle::UnitRemoval::Attrition);
            if self.is_viewer(unit.owner) {
                self.add_event(format!("Your {} crashed.", unit.kind.name()));
            }
            return;
        }
        if !refueled
            && max_fuel > 0
            && unit.fuel <= 1
            && self.boarding_target(&unit, unit.x, unit.y).is_some()
        {
            self.board_or_deboard(id);
            self.units
                .iter_mut()
                .find(|unit| unit.id == id)
                .unwrap()
                .fuel = max_fuel;
            return;
        }
        if !refueled
            && max_fuel > 0
            && unit.fuel <= 1
            && unit.moves_left > 0
            && let Some(mut map) =
                super::fuel_paths::FuelPaths::new(self, &unit, self.is_classic(unit.owner))
        {
            let destination = map
                .reachable_within(self, unit.moves_left, false, true)
                .into_iter()
                .find(|&(x, y, _)| {
                    !self
                        .tile_units_ordered(x, y)
                        .any(|other| unit.owner != other.owner)
                        && (self.refuel_site(unit.owner, unit.kind, x, y)
                            || self.boarding_target(&unit, x, y).is_some())
                });
            if let Some((x, y, _)) = destination
                && let Some(path) = map.path(self, x, y)
            {
                self.follow_source_ai_path(id, path);
                if let Some(live) = self.unit_by_id(id).cloned() {
                    if (live.x, live.y) == (x, y)
                        && self.boarding_target(&live, x, y).is_some()
                        && !self.refuel_site(live.owner, live.kind, x, y)
                    {
                        self.board_or_deboard(id);
                    }
                    if let Some(actor) = self.units.iter_mut().find(|actor| actor.id == id) {
                        actor.state = UnitState::Idle;
                    }
                }
            }
        }

        let Some(index) = self.unit_index_by_id(id) else {
            return;
        };
        let unit = &self.units[index];
        let refueled = self.refuel_site(unit.owner, unit.kind, unit.x, unit.y)
            || self.aboard_refueling_transport(unit);
        let unit = &mut self.units[index];
        unit.fuel = if refueled {
            max_fuel
        } else {
            unit.fuel.saturating_sub(1)
        };
    }
}

#[cfg(test)]
mod tests;
