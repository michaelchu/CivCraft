//! Aircraft, fuel, airlift, and paradrop rules.
//!
//! Bombardment by any unit (aircraft, artillery, ships) lives in `bombard`;
//! AI aircraft, bombard and air-ferry planning lives in `agents/aircraft_ai`.

use crate::sim::CityId;
use crate::sim::state::war_damage::damage;
use crate::sim::{
    Base, City, MoveResult, PillageTarget, Simulation, Unit, UnitId, UnitKind, UnitOrder,
    UnitState, VisualEvent, lifecycle, military_observation, presentation,
};

mod bombard;
pub(in crate::sim) fn sam_fire_chance(city: &crate::sim::City, kind: UnitKind) -> i32 {
    if !city.has_building(crate::rules::Building::SAM_BATTERY) {
        0
    } else if kind.is_stealth_aircraft() {
        SAM_BATTERY_STEALTH_FIRE_PERCENT
    } else {
        SAM_BATTERY_FIRE_PERCENT
    }
}
mod paradrop;
mod refuel;

// What the AI aircraft planner (`agents/aircraft_ai.rs`) reads from the
// bombard rules.
pub(in crate::sim) use bombard::{bombardable_terrain_improvements, missile_hits_place};

/// A city SAM Battery's anti-air strength (Civ III airPower 8), rolled
/// against the plane's defense. The battery's only effect (AGENTS.md
/// aircraft exception: no DefendBonus).
pub(in crate::sim) const SAM_BATTERY_AA: i32 = 8;
/// Percent chance a SAM Battery fires at a normal fixed-wing bombard run;
/// firing aborts the run even when the plane survives.
pub(in crate::sim) const SAM_BATTERY_FIRE_PERCENT: i32 = 50;
/// Percent chance it fires at a stealth aircraft.
pub(in crate::sim) const SAM_BATTERY_STEALTH_FIRE_PERCENT: i32 = 5;

/// An anti-air unit's chance to shoot `plane` down, as parts of a whole: its
/// air defense against five times the plane's defense, once more for each
/// level of experience above Conscript.
pub(in crate::sim) fn anti_air_odds(air_defense: i32, plane: &Unit) -> (i32, i32) {
    let experience = 1 + plane.veteran as i32;
    let defense = 5 * plane.kind.stats().defense.max(1) * experience;
    (air_defense, air_defense + defense)
}

/// How far around a Recon mission's target the aircraft sees.
pub(in crate::sim) const RECON_RADIUS: i32 = 2;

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
        self.refuel_site(unit.owner, unit.kind, x, y)
            || self.rebase_carrier_at(unit, x, y).is_some()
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
        for passenger in self
            .units
            .iter_mut()
            .filter(|unit| unit.transport == Some(id))
        {
            (passenger.x, passenger.y) = (x, y);
            self.list_order.unit(passenger);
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
        unit.kind.can_fly_recon() && unit.moves_left > 0 && self.aircraft_on_base(unit)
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
        // Civ III Recon reveals the 5x5 square around the target tile for the
        // remainder of the current turn. Nothing intercepts it.
        self.reveal_map_circle(unit.owner, x, y, RECON_RADIUS);
        let patch: Vec<(i32, i32)> = self
            .map_wrap
            .tiles_within_steps(x, y, RECON_RADIUS)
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

    /// Whether a fighter may be sent on patrol: it spends its moves on it.
    pub(crate) fn can_set_air_superiority(&self, unit: &Unit) -> bool {
        unit.moves_left > 0 && self.can_stay_on_patrol(unit)
    }

    pub(in crate::sim) fn can_stay_on_patrol(&self, unit: &Unit) -> bool {
        is_air_superiority_unit(unit.kind) && self.aircraft_on_base(unit)
    }

    pub(crate) fn can_precision_bomb(&self, unit: &Unit) -> bool {
        matches!(
            unit.kind,
            UnitKind::StealthBomber | UnitKind::StealthFighter | UnitKind::F15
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
        // A person's fighter spends its turn on the order; a computer
        // player's keeps its moves.
        if !self.is_computer_controlled(unit.owner) {
            self.units[index].moves_left = 0;
            self.units[index].moved = true;
        }
        self.goto_orders.cancel(id);
        true
    }

    /// Fighters on patrol over `target` each detect the aircraft with 50%
    /// chance, a stealth one with 5%, until one does and fights it. Returns
    /// whether the mission goes on.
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
                    && (unit.x, unit.y) == (x, y)
                    && self.can_set_air_superiority(unit)
                    && self.map_wrap.step_distance(x, y, target.0, target.1)
                        <= unit.kind.patrol_range())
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
            self.resolve_combat(interceptor_id, attacking_id, target.0, target.1, None);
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
            // The fight spends its moves and ends its patrol.
            if let Some((_, _, _, was_moved)) = interceptor_info
                && let Some(interceptor) =
                    self.units.iter_mut().find(|unit| unit.id == interceptor_id)
            {
                interceptor.moved = was_moved;
                interceptor.moves_left = 0;
                interceptor.order = None;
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

    /// Share the four firing positions between combat and threat forecasts.
    pub(in crate::sim) fn strongest_air_defenses(
        &self,
        x: i32,
        y: i32,
        eligible: impl Fn(usize) -> bool,
    ) -> Vec<(i32, UnitId, usize, UnitKind)> {
        let mut aa_units: Vec<_> = self
            .tile_units_ordered(x, y)
            .filter(|unit| {
                eligible(unit.owner) && unit.transport.is_none() && unit.kind.air_defense() > 0
            })
            .map(|unit| (unit.kind.air_defense(), unit.id, unit.owner, unit.kind))
            .collect();
        aa_units.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        aa_units.truncate(4);
        aa_units
    }

    /// Resolve Civ III: Conquests passive anti-aircraft defense for a fixed-wing
    /// bombard run: city SAM Battery first (50% normal / 5% stealth fire chance,
    /// AA 8 vs aircraft defense; firing aborts the run even if the plane
    /// survives), followed by up to 4 strongest hostile tile AA units
    /// (`air_defense > 0`), each rolling [`anti_air_odds`].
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
        if let Some(city) = self.city_at(x, y)
            && city.owner != attacker.owner
            && self.at_war(attacker.owner, city.owner)
            && let fire_chance @ 1.. = sam_fire_chance(city, attacker.kind)
        {
            let (city_owner, city_name) = (city.owner, city.name.clone());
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
        let aa_units = self.strongest_air_defenses(x, y, |owner| {
            owner != attacker.owner && self.at_war(attacker.owner, owner)
        });
        for (aa_value, aa_id, aa_owner, aa_kind) in aa_units {
            let (hits, of) = anti_air_odds(aa_value, &attacker);
            if self.rand_below(of) < hits {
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
        }
    }

    pub(in crate::sim) fn restore_aircraft_unit(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return;
        };
        // Missions consume actions, not a flight endurance countdown.
        // A missile remains on its tile until moved or expended.
        let hp = unit.hp + self.unit_hitpoint_gain_at(&unit, unit.x, unit.y);
        if let Some(live) = self.units.iter_mut().find(|actor| actor.id == id) {
            live.hp = hp.max(1);
            live.moved = false;
            live.paradropped = false;
            live.attacked = false;
            live.promotion_due = false;
            live.fuel = unit.kind.fuel_capacity();
        }
    }
}

#[cfg(test)]
mod tests;
