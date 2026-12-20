//! Paratrooper launch and landing rules.

use super::{City, Simulation, Unit, UnitState, military_observation};
use crate::rules::unit_capabilities::Capability;
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{Base, Building};

impl Simulation {
    /// Whether the city has an Airport. Both ends of an airlift need one
    /// (`0x5d3c40`, `0x536644`), and so does the city a drop starts from.
    pub(in crate::sim) fn has_airlift_building(&self, city: &City) -> bool {
        city.has_building(Building::AIRPORT)
    }

    /// Whether `unit` may leave by air for `destination` from where it stands:
    /// its own city's Airport or its nation's Airfield, unless that has sent
    /// its one airlift this turn (`0x5d3c40`).
    fn can_depart_by_airlift(&self, unit: &Unit, destination: (i32, i32)) -> bool {
        // Airlifts have no range limit (`airlift_max_range = "unlimited"`).
        let at = (unit.x, unit.y);
        at != destination
            && unit.transport.is_none()
            && self.pf_native_tile(unit.kind, destination.0, destination.1)
            && unit.moves_left > 0
            && unit
                .kind
                .conquests_rule()
                .has_capability(Capability::Airlift)
            && self.cargo_count(unit.id) == 0
            && match self.city_at(at.0, at.1) {
                Some(city) => {
                    city.owner == unit.owner
                        && !city.airlift_used
                        && self.has_airlift_building(city)
                }
                None => {
                    self.owns_airfield(unit.owner, at.0, at.1) && !self.airfields_used.contains(&at)
                }
            }
    }

    fn owns_airfield(&self, owner: usize, x: i32, y: i32) -> bool {
        self.tile(x, y).base == Some(Base::Airfield) && self.structure_owner(x, y) == Some(owner)
    }

    pub fn can_airlift(&self, unit: &Unit, destination: &City) -> bool {
        destination.owner == unit.owner
            && self.has_airlift_building(destination)
            && self.can_depart_by_airlift(unit, (destination.x, destination.y))
    }

    /// Whether `unit` may be airlifted to its nation's Airfield on (x, y)
    /// (`0x5d20cc`).
    pub fn can_airlift_to_airfield(&self, unit: &Unit, (x, y): (i32, i32)) -> bool {
        self.map_wrap.normalize(x, y) == Some((x, y))
            && self.owns_airfield(unit.owner, x, y)
            && self
                .tile_units_ordered(x, y)
                .all(|other| other.owner == unit.owner)
            && self.can_depart_by_airlift(unit, (x, y))
    }

    /// Its nation's Airfields `unit` may be airlifted to now.
    pub fn airlift_airfields(&self, unit: &Unit) -> Vec<(i32, i32)> {
        self.structures
            .keys()
            .copied()
            .filter(|&at| self.can_airlift_to_airfield(unit, at))
            .collect()
    }

    pub(in crate::sim) fn airlift(&mut self, id: UnitId, destination: CityId) -> bool {
        let (Some(unit), Some(city)) = (self.unit_by_id(id), self.city_by_id(destination)) else {
            return false;
        };
        if !self.can_airlift(unit, city) {
            return false;
        }
        let (to, name) = ((city.x, city.y), city.name.clone());
        self.finish_airlift(id, to, &name);
        true
    }

    pub(in crate::sim) fn airlift_to_airfield(&mut self, id: UnitId, to: (i32, i32)) -> bool {
        if self
            .unit_by_id(id)
            .is_none_or(|unit| !self.can_airlift_to_airfield(unit, to))
        {
            return false;
        }
        self.finish_airlift(id, to, "an Airfield");
        true
    }

    fn finish_airlift(&mut self, id: UnitId, (x, y): (i32, i32), name: &str) {
        let Some(index) = self.unit_index_by_id(id) else {
            return;
        };
        let unit = &mut self.units[index];
        let owner = unit.owner;
        let from = (unit.x, unit.y);
        (unit.x, unit.y) = (x, y);
        unit.transport = None;
        unit.moves_left = 0;
        unit.moved = true;
        unit.state = UnitState::Idle;
        unit.clear_work();
        self.list_order.unit(unit);
        self.record_transport_change(id, None);
        // One departure a turn for each Airport or Airfield; arrivals are free.
        if let Some(city) = self.cities.iter_mut().find(|c| (c.x, c.y) == from) {
            city.airlift_used = true;
        } else {
            self.airfields_used.insert(from);
        }
        self.refresh_diplomatic_contact_at(owner, x, y);
        self.refresh_visibility();
        if self.is_viewer(owner) {
            self.add_event(format!("A unit was airlifted to {name}."));
        }
    }

    /// Whether `unit` may drop from where it stands (`0x5d0040`): it has spent
    /// no movement this turn, and the city has an Airport or the tile an Airfield.
    /// A Helicopter drops whoever is aboard.
    pub(crate) fn can_begin_paradrop(&self, unit: &Unit) -> bool {
        if unit.kind.is_fixed_wing_aircraft() {
            return unit.moves_left > 0
                && self.cargo_count(unit.id) > 0
                && self.aircraft_on_base(unit);
        }
        // Retain the existing restriction on a peaceful foreign launch
        // site until the ownership cases are established independently.
        let source = self.tile(unit.x, unit.y);
        if source.owner.is_some_and(|other| {
            other != unit.owner && self.pact(unit.owner, other) == crate::sim::Pact::Peace
        }) {
            return false;
        }
        // Unit_can_airdrop checks movement spent, so a free rail step
        // leaves the drop available even though the unit changed tiles.
        unit.kind
            .conquests_rule()
            .has_capability(Capability::Paradrop)
            && !unit.paradropped
            && unit.moves_left > 0
            && unit.moves_left >= self.unit_move_rate(unit)
            && unit.work_left == 0
            && unit.transport.is_none()
            && self.cargo_count(unit.id) == 0
            && self.city_at(unit.x, unit.y).map_or_else(
                || source.base == Some(Base::Airfield),
                |city| self.has_airlift_building(city),
            )
    }

    /// Whether a person may pick the tile (`0x5d1fd0`): in range, and neither
    /// water it knows of nor held by a foreign unit it sees. Anything may be
    /// waiting on a tile it has not explored.
    fn paradrop_tile_legal(&self, unit: &Unit, x: i32, y: i32) -> bool {
        self.known_tile_for(unit.owner, x, y)
            .is_none_or(|tile| !tile.terrain.is_water())
            && !self.units.iter().any(|other| {
                (other.x, other.y) == (x, y)
                    && other.owner != unit.owner
                    && self.unit_visible_to(unit.owner, other)
            })
    }

    /// Rival paratroopers landing where we can see them: `MADEAIRDROP`.
    pub(in crate::sim) fn report_airdrop(&mut self, owner: usize, x: i32, y: i32) {
        if self.is_viewer(owner) || !self.viewer_sees_at(x, y) {
            return;
        }
        let adjective = self.civilization_adjective(owner);
        self.add_event(format!("{adjective} Paratroopers have landed!"));
        self.in_script_words("MADEAIRDROP", &[("$CIVADJ0", adjective)]);
        self.caption_last_notice_at(x, y);
    }

    pub(in crate::sim) fn paradrop(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return false;
        };
        if !self.can_begin_paradrop(&unit) {
            return false;
        }
        let x = x.rem_euclid(self.map_wrap.width());
        let away = self.map_distance(unit.x, unit.y, x, y);
        if !(0..self.map_wrap.height()).contains(&y)
            || !(1..=unit.kind.operational_range()).contains(&away)
            // A computer nation asks nothing more (`0x452f41`).
            || !self.is_classic(unit.owner) && !self.paradrop_tile_legal(&unit, x, y)
        {
            if self.is_viewer(unit.owner) {
                self.add_event("Paratroopers cannot land there.");
            }
            return false;
        }
        if unit.kind.is_fixed_wing_aircraft() {
            return self.drop_passengers(&unit, (x, y));
        }
        self.land_from_the_air(&unit, (x, y))
    }

    /// A Helicopter flies to the tile past whatever guards it, drops everyone
    /// aboard there and comes back (`0x5d04b0`, `0x5d01a0`).
    fn drop_passengers(&mut self, helicopter: &Unit, (x, y): (i32, i32)) -> bool {
        let id = helicopter.id;
        let passengers: Vec<Unit> = self
            .units
            .iter()
            .filter(|unit| unit.transport == Some(id))
            .cloned()
            .collect();
        if self.try_anti_aircraft_defense(id, x, y).is_some()
            || !self.try_air_superiority_interceptions(id, (x, y))
        {
            if self.unit_by_id(id).is_none() {
                // They fell with it, far from the city it left.
                let aboard = passengers.iter().map(|unit| unit.id).collect();
                self.remove_units_with_cargo_because(
                    aboard,
                    crate::sim::lifecycle::UnitRemoval::CargoLost,
                );
            }
            self.refresh_visibility();
            self.check_game_over_by(&[helicopter.owner]);
            return true;
        }
        if let Some(live) = self.units.iter_mut().find(|unit| unit.id == id) {
            live.moves_left = 0;
            live.moved = true;
            live.state = UnitState::Idle;
            live.order = None;
        }
        self.goto_orders.cancel(id);
        for passenger in passengers {
            if let Some(index) = self.unit_index_by_id(passenger.id) {
                self.set_transport(index, None);
                self.land_from_the_air(&passenger, (x, y));
            }
        }
        true
    }

    fn land_from_the_air(&mut self, unit: &Unit, (x, y): (i32, i32)) -> bool {
        let id = unit.id;
        // Over water it is lost (`0x5d02ad`).
        if self.tile(x, y).terrain.is_water() {
            self.show_map_circle_to_player(unit.owner, x, y, unit.kind);
            if self.is_viewer(unit.owner) {
                self.add_event(format!(
                    "Your {} paradropped into the {} and was lost.",
                    unit.kind.name(),
                    self.tile(x, y).terrain.name()
                ));
                self.in_script_words("AIRDROPFAILED", &[]);
                self.caption_last_notice_at(x, y);
            }
            self.remove_units_with_cargo(vec![id]);
            self.refresh_visibility();
            self.check_game_over_by(&[unit.owner]);
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent {
                    to: Some((x, y)),
                    succeeded: false,
                    ..military_observation::AirMissionEvent::new(unit, "paradrop", (unit.x, unit.y))
                });
            }
            return true;
        }

        let city_owner = self.city_at(x, y).map(|city| city.owner);
        let occupiers: Vec<_> = self
            .units
            .iter()
            .filter(|enemy| (enemy.x, enemy.y) == (x, y) && unit.owner != enemy.owner)
            .cloned()
            .collect();
        let hostile_city = city_owner.is_some_and(|owner| unit.owner != owner);
        // Any foreign city holds its own ground, garrisoned or not
        // (`0x57a1ea`): a drop never takes one.
        if hostile_city || !occupiers.is_empty() {
            self.show_map_circle_to_player(unit.owner, x, y, unit.kind);
            let mut main_victim = None;
            let mut secondary_victim = None;
            if let Some(owner) = city_owner.filter(|&owner| unit.owner != owner) {
                if self.at_war(unit.owner, owner) {
                    secondary_victim = Some(owner);
                } else {
                    main_victim = Some(owner);
                }
            }
            if main_victim.is_none() {
                for enemy in &occupiers {
                    if !self.at_war(unit.owner, enemy.owner) {
                        main_victim = Some(enemy.owner);
                        break;
                    }
                    secondary_victim.get_or_insert(enemy.owner);
                }
            }
            let victim = main_victim.or(secondary_victim);
            // A failed drop never moves the troop onto the map. Resolve
            // direct encounters on the landing tile before removing it.
            if let Some(city) = city_owner {
                self.make_diplomatic_contact(unit.owner, city);
            }
            for defender in &occupiers {
                if self.shows_its_nation_to(unit.owner, defender) {
                    self.make_diplomatic_contact(unit.owner, defender.owner);
                }
            }
            if self.is_viewer(unit.owner) {
                self.add_event("Paratroopers were lost landing on enemy units.");
                self.in_script_words("AIRDROPFAILED", &[]);
                self.caption_last_notice_at(x, y);
            }
            self.remove_units_with_cargo(vec![id]);
            self.refresh_visibility();
            self.check_game_over_by(&[unit.owner]);
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent {
                    to: Some((x, y)),
                    target_owner: victim,
                    succeeded: false,
                    ..military_observation::AirMissionEvent::new(unit, "paradrop", (unit.x, unit.y))
                });
            }
            return true;
        }

        if let Some(paratroopers) = self.units.iter_mut().find(|unit| unit.id == id) {
            paratroopers.paradropped = true;
        }
        let actual_owner = self.tile(x, y).owner;
        // Landing takes every move (`0x5d0498`).
        if !self.enter_tile(id, x, y, i32::MAX, None) {
            return false;
        }
        self.refresh_visibility();
        self.report_airdrop(unit.owner, x, y);
        self.check_game_over_by(&[unit.owner]);
        if self.trace.wants::<military_observation::AirMissionEvent>() {
            self.trace_air_mission(military_observation::AirMissionEvent {
                to: Some((x, y)),
                target_owner: city_owner.or(actual_owner),
                ..military_observation::AirMissionEvent::new(unit, "paradrop", (unit.x, unit.y))
            });
        }
        true
    }
}
