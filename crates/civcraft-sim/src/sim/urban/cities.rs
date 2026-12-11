//! City lifecycle and turn processing, including production and population changes.

use crate::sim::UnitId;
pub(in crate::sim) mod observations;

use crate::rules::engine_rules::ActionId;
use crate::sim::CityId;
#[cfg(test)]
use crate::sim::MapWrap;
use crate::sim::{
    BARBARIANS, Building, City, EffectKind, Government, Simulation, Tech, Unit, UnitKind,
    VisualEvent, lifecycle, notifications, percent_of, research_observation, trace,
};

mod production;
use crate::rules::Genus;

impl Simulation {
    // Toroidal fixture convenience; gameplay uses the campaign-aware methods below.
    #[cfg(test)]
    pub fn city_radius(city: &City) -> impl Iterator<Item = (i32, i32, i32, i32)> + use<> {
        Self::city_radius_at(city.x, city.y)
    }

    #[cfg(test)]
    pub(in crate::sim) fn city_radius_at(
        x: i32,
        y: i32,
    ) -> impl Iterator<Item = (i32, i32, i32, i32)> {
        MapWrap::X.city_radius(x, y)
    }

    pub(crate) fn map_city_radius(
        &self,
        city: &City,
    ) -> impl Iterator<Item = (i32, i32, i32, i32)> + use<> {
        self.map_city_radius_at(city.x, city.y)
    }
    pub(in crate::sim) fn map_city_radius_at(
        &self,
        x: i32,
        y: i32,
    ) -> impl Iterator<Item = (i32, i32, i32, i32)> + use<> {
        self.map_wrap.city_radius(x, y)
    }

    pub fn can_found_at(&self, x: i32, y: i32) -> bool {
        if !self.tile(x, y).terrain.allows_city() {
            return false;
        }
        self.cities.iter().all(|c| {
            self.map_distance(x, y, c.x, c.y)
                >= crate::sim::economy::ruleset::CityEconomySettings::campaign().city_min_distance
        })
    }

    pub(in crate::sim) fn city_name(&self, owner: usize) -> String {
        if let Some(civilization_id) = self.players[owner].civilization_id.as_deref()
            && let Some(name) =
                crate::rules::civilizations::next_city_name(civilization_id, |name| {
                    self.cities
                        .iter()
                        .any(|city| city.name.eq_ignore_ascii_case(name))
                })
        {
            return name;
        }
        // Rebels/barbarians retain their own identity, without borrowing a nation.
        for number in 1.. {
            let name = format!("{} {number}", self.players[owner].name);
            if !self
                .cities
                .iter()
                .any(|city| city.name.eq_ignore_ascii_case(&name))
            {
                return name;
            }
        }
        unreachable!()
    }

    // Settling eligibility belongs to the simulation so UI and AI see the
    // same restrictions as the command.
    pub(in crate::sim) fn founding_blocker(&self, unit: &Unit) -> Option<&'static str> {
        if unit.moves_left <= 0 {
            return Some("The settler has no movement remaining.");
        }
        if self
            .tile(unit.x, unit.y)
            .owner
            .is_some_and(|owner| owner != unit.owner && !self.at_war(owner, unit.owner))
        {
            return Some("A treaty prevents settling on that tile.");
        }
        if !unit.kind.stats().can_found
            || unit.transport.is_some()
            || !self.can_found_at(unit.x, unit.y)
        {
            return Some("A city must be on land and at least 3 tiles from another city.");
        }
        None
    }

    pub(in crate::sim) fn found_city(&mut self, unit_id: UnitId) -> bool {
        let Some(index) = self.unit_index_by_id(unit_id) else {
            return false;
        };
        let unit = self.units[index].clone();
        if let Some(reason) = self.founding_blocker(&unit) {
            if self.is_viewer(unit.owner) {
                self.add_event(reason);
                // Civ III's words, for the two it has.
                let too_near = !self.cities.iter().all(|city| {
                    self.map_distance(unit.x, unit.y, city.x, city.y)
                        >= crate::sim::economy::ruleset::CityEconomySettings::campaign()
                            .city_min_distance
                });
                if unit.moves_left <= 0 {
                    self.in_script_words("ALREADYMOVED", &[]);
                } else if too_near && reason.starts_with("A city must") {
                    self.in_script_words("SETTLEMENTTOONEAR", &[]);
                }
            }
            return false;
        }
        let nearest_city = self
            .cities
            .iter()
            .map(|city| (self.map_distance(unit.x, unit.y, city.x, city.y), city.id))
            .min();
        self.publish_visual_event(VisualEvent::FoundCity { unit: unit.clone() });
        self.trace
            .unit_removed(self.turn, &unit, lifecycle::UnitRemoval::FoundedCity);
        self.units.remove(index);
        self.discard_unit_ai(unit_id);
        self.ai.memory.settlement_targets.remove(&unit_id);
        let city_id = self.create_city(unit.owner, unit.x, unit.y);
        let city_index = self
            .city_index_by_id(city_id)
            .expect("create_city adds the city it returns");
        let city = &mut self.cities[city_index];
        let name = city.name.clone();
        city.add_citizen_nationality(unit.nationality, 1);
        if self.is_viewer(unit.owner) {
            if self.is_interactive_viewer(unit.owner) {
                self.found_governor(city_id);
            }
            self.add_event(format!(
                "{name} founded. Its people begin training Warriors."
            ));
            self.in_script_words(
                "SETTLEMENT_FOUNDED",
                &[
                    ("$CITY0", name.clone()),
                    ("$DATE1", crate::sim::year_label(self.year)),
                ],
            );
        }
        self.trace.emit(
            self.turn,
            || {
                vec![
                    trace::Entity::Unit(unit_id),
                    trace::Entity::City(city_id),
                    trace::Entity::Civilization(unit.owner),
                ]
            },
            || crate::sim::settlement::observations::CityFounded {
                x: unit.x,
                y: unit.y,
                name: name.clone(),
                nearest_city_id: nearest_city.map(|(_, id)| id),
                nearest_city_distance: nearest_city.map(|(distance, _)| distance),
            },
        );
        self.refresh_visibility();
        true
    }

    /// Founds a city row for `owner` at `(x, y)` and returns its new id.
    pub(in crate::sim) fn create_city(&mut self, owner: usize, x: i32, y: i32) -> CityId {
        let name = self.city_name(owner);
        let id = self.ids.next_city_id();
        self.city_records.record_founder(id, owner);
        let first_city = !self.cities.iter().any(|city| city.owner == owner);
        let mut city = City::new(id, owner, x, y, name, self.turn);
        city.specialists = [0, 0, 1];
        if first_city && owner != BARBARIANS {
            city.buildings.push(Building::PALACE);
            city.record_culture_building(Building::PALACE, owner, self.year);
        }
        self.cities.push(city);
        self.trace
            .city_created(self.turn, self.cities.last().unwrap());
        self.list_order.city(self.cities.last().unwrap());
        self.conquests.ruins.remove(&(x, y));
        let tile = self.tile_mut(x, y);
        tile.base = None;
        self.rebuild_city_ownership_for_city_event(id);
        self.refresh_visibility();
        self.refresh_diplomatic_contact_at(owner, x, y);
        id
    }

    pub(crate) fn can_join_city(&self, unit: &Unit, city: &City) -> bool {
        unit.kind == UnitKind::Settler
            && unit.owner == city.owner
            && unit.moves_left > 0
            && self.map_wrap.step_distance(unit.x, unit.y, city.x, city.y) <= 1
            && city.size + unit.kind.stats().pop_cost <= self.city_size_limit(city)
    }

    pub(in crate::sim) fn join_city(&mut self, unit_id: UnitId, city_id: CityId) -> bool {
        let Some(unit) = self.unit_by_id(unit_id).cloned() else {
            return false;
        };
        let Some(index) = self
            .cities
            .iter()
            .position(|city| city.id == city_id && self.can_join_city(&unit, city))
        else {
            return false;
        };
        let population = unit.kind.stats().pop_cost;
        let city = &mut self.cities[index];
        city.size += population;
        city.add_citizen_nationality(unit.nationality, population);
        *city.entertainers_mut() += population;
        let name = city.name.clone();
        let kind = unit.kind;
        let owner = unit.owner;
        self.remove_units_with_cargo_because(vec![unit_id], lifecycle::UnitRemoval::JoinedCity);
        self.rebuild_city_ownership_for_city_event(city_id);
        self.refresh_visibility();
        if self.is_viewer(owner) {
            self.add_event(format!(
                "{} joined {name}, adding {population} population.",
                kind.name()
            ));
        }
        true
    }

    pub(in crate::sim) fn apply_combat_population_loss(&mut self, attacker: &Unit, x: i32, y: i32) {
        self.apply_civilian_casualties(attacker, x, y, ActionId::Attack);
    }

    pub(in crate::sim) fn reduce_city_population_from_bombard(
        &mut self,
        city_id: CityId,
        attacker_owner: usize,
    ) -> bool {
        let Some(index) = self.city_index_by_id(city_id) else {
            return false;
        };
        if self.cities[index].size <= 1 {
            return false;
        }
        let city_name = self.cities[index].name.clone();
        self.reduce_city_population(index);
        if self.is_viewer(attacker_owner) || self.is_viewer(self.cities[index].owner) {
            self.add_event(format!("{city_name} lost one citizen during bombardment."));
            if self.is_viewer(self.cities[index].owner) {
                self.in_script_words("POPDESTROYED", &[("$CITY0", city_name)]);
            }
        }
        true
    }

    fn apply_civilian_casualties(
        &mut self,
        attacker: &Unit,
        x: i32,
        y: i32,
        action: crate::rules::engine_rules::ActionId,
    ) {
        let class = crate::sim::movement_rules::MovementRules::campaign()
            .unit_class_movement_data_for_kind(attacker.kind)
            .expect("campaign C2C3 unit class mapping is complete");
        if !crate::sim::combat_rules::selected().killcitizen || !class.kills_citizens {
            return;
        }
        let Some(index) = self
            .cities
            .iter()
            .position(|city| (city.x, city.y) == (x, y))
        else {
            return;
        };
        let city = self.cities[index].clone();
        let context = crate::sim::action_rules::SimulationRequirementContext::for_city_at(
            self,
            &city,
            Some((x, y)),
        )
        .with_unit_preserving_owner(attacker)
        .with_action(action);
        if context.effect(EffectKind::UnitNoLosePop) > 0 {
            return;
        }

        let event = (self.is_viewer(attacker.owner) || self.is_viewer(city.owner))
            .then(|| format!("{} lost one citizen during {action}.", city.name));
        if city.size <= 1 {
            self.remove_city_because(
                city.id,
                lifecycle::CityRemoval::PopulationLoss,
                Some(attacker.owner),
            );
        } else {
            self.reduce_city_population(index);
        }
        if let Some(event) = event {
            self.add_event(event);
        }
    }

    pub(in crate::sim) fn remove_city_because(
        &mut self,
        city_id: CityId,
        reason: lifecycle::CityRemoval,
        by_owner: Option<usize>,
    ) {
        let Some(index) = self.city_index_by_id(city_id) else {
            return;
        };
        self.religion.remove_city_religion(city_id);
        self.release_city_support(city_id);
        let removed = self.cities.remove(index);
        self.preserve_city_culture_on_destruction(&removed);
        self.trace
            .city_destroyed(self.turn, &removed, reason, by_owner);
        for unit in self
            .units
            .iter_mut()
            .filter(|unit| unit.home_city == Some(city_id))
        {
            unit.home_city = None;
        }
        self.city_records.forget(removed.id);
        self.rebuild_city_ownership_for_city_event(removed.id);
    }

    pub(in crate::sim) fn reduce_city_population(&mut self, city_index: usize) {
        let granary = self.city_has_granary(&self.cities[city_index]);
        let city = &mut self.cities[city_index];
        debug_assert!(city.size > 1);
        city.size -= 1;
        city.food = city.food.min(Self::growth_box_with(city.size, granary));
        city.remove_citizen_assignments(1, self.map_wrap);
        self.remove_citizen_nationalities(city_index, 1);
        self.rebuild_city_ownership_for_city_event(self.cities[city_index].id);
    }

    pub(in crate::sim) fn transfer_traded_city(&mut self, city_index: usize, buyer: usize) {
        self.transfer_city_because(city_index, buyer, lifecycle::TransferReason::Trade);
    }

    pub(in crate::sim) fn transfer_city_because(
        &mut self,
        index: usize,
        buyer: usize,
        reason: lifecycle::TransferReason,
    ) {
        let original = self.cities[index].owner;
        let id = self.cities[index].id;
        let center = (self.cities[index].x, self.cities[index].y);
        let first_city = !self.cities.iter().any(|city| city.owner == buyer);
        let leaders = self.leaders_of(original);
        self.preserve_city_culture_on_transfer(index, buyer);
        self.trace
            .city_transferred(self.turn, &self.cities[index], buyer, reason);
        self.governors.cities.remove(&id);
        self.governors.production.remove(&id);
        self.cities[index].transfer_citizens(buyer);
        self.list_order.city(&self.cities[index]);
        self.cities[index]
            .buildings
            .retain(|building| building.data().genus != Genus::SmallWonder);
        self.cities[index].retain_existing_culture_buildings();
        if first_city {
            self.cities[index].buildings.push(Building::PALACE);
            self.cities[index].record_culture_building(Building::PALACE, buyer, self.year);
        }

        let mut affected = std::collections::BTreeSet::from([center]);
        let transfer_units = self.city_transfer_unit_ids(id, original);
        for unit_id in transfer_units {
            let unit = self
                .units
                .iter_mut()
                .find(|unit| unit.id == unit_id)
                .unwrap();
            let stationed = (unit.x, unit.y) == center;
            if !stationed && unit.home_city != Some(id) {
                continue;
            }
            if !stationed
                && let Some(home) = self
                    .cities
                    .iter()
                    .find(|city| city.owner == original && (city.x, city.y) == (unit.x, unit.y))
            {
                unit.home_city = Some(home.id);
                continue;
            }
            affected.insert((unit.x, unit.y));
            self.trace.unit_transferred(self.turn, unit, buyer, reason);
            unit.owner = buyer;
            self.list_order.unit(unit);
            unit.home_city = unit.home_city.map(|_| id);
            unit.automated = false;
            unit.clear_work();
        }
        self.remove_leaders_that_changed_owner(&leaders);

        let displaced: Vec<_> = self
            .units
            .iter()
            .filter(|unit| {
                affected.contains(&(unit.x, unit.y))
                    && (buyer != unit.owner
                        || unit.transport.is_some_and(|id| {
                            self.units
                                .iter()
                                .any(|carrier| carrier.id == id && unit.owner != carrier.owner)
                        }))
            })
            .map(|unit| unit.id)
            .collect();
        for unit in displaced {
            self.bounce_traded_city_unit(unit);
        }

        if !self.can_produce(&self.cities[index], self.cities[index].production) {
            self.cities[index].production = self.choose_ai_production_mut(buyer, id);
        }
        self.rebuild_city_ownership_for_city_event(id);
        self.refresh_diplomatic_contact_at(buyer, center.0, center.1);
        self.refresh_visibility();
    }

    fn bounce_traded_city_unit(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return;
        };
        let mut destinations = Vec::new();
        for (x, y, distance) in self.map_wrap.tiles_within_steps(unit.x, unit.y, 2) {
            if distance == 0 {
                continue;
            }
            if self.movement_cost_for(&unit, x, y).is_some()
                && (!unit.kind.is_aircraft() || self.refuel_site(unit.owner, unit.kind, x, y))
                && self
                    .cities
                    .iter()
                    .all(|city| (city.x, city.y) != (x, y) || unit.owner == city.owner)
                && self
                    .units
                    .iter()
                    .all(|other| (other.x, other.y) != (x, y) || unit.owner == other.owner)
            {
                destinations.push((x, y));
            }
        }
        if destinations.is_empty() {
            let cargo: Vec<_> = self
                .units
                .iter()
                .filter(|unit| unit.transport == Some(id))
                .map(|unit| unit.id)
                .collect();
            for passenger in cargo {
                self.bounce_traded_city_unit(passenger);
            }
            self.remove_units_with_cargo(vec![id]);
            return;
        }
        let (x, y) = destinations[self.rand_below(destinations.len() as i32) as usize];
        let unit = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
        (unit.x, unit.y) = (x, y);
        unit.transport = None;
        unit.clear_work();
        self.list_order.unit(unit);
        self.move_cargo(id, x, y);
    }

    pub(in crate::sim) fn city_conquest_action_for_unit(
        &self,
        unit: &Unit,
        city: &City,
    ) -> Option<ActionId> {
        [ActionId::ConquerCityShrink, ActionId::ConquerCityShrink2]
            .into_iter()
            .find(
                |&action| match self.action_available_for_unit_against_city(unit, action, city) {
                    Ok(available) => available,
                    Err(error) => {
                        debug_assert!(false, "could not evaluate C2C3 action {action}: {error:?}");
                        false
                    }
                },
            )
    }

    pub(in crate::sim) fn capture_city_if_needed(&mut self, unit_id: UnitId, x: i32, y: i32) {
        let Some(unit) = self.unit_by_id(unit_id).cloned() else {
            return;
        };
        // Movement calls this only after a selected Conquer City action was
        // enabled against the destination while the actor was still on its
        // source tile. The forced action's Tile requirement cannot be
        // re-evaluated after the actor has entered the city center.
        if unit.transport.is_some() {
            return;
        }
        let Some(city_index) = self.cities.iter().position(|city| {
            city.x == x
                && city.y == y
                && city.owner != unit.owner
                && self.at_war(city.owner, unit.owner)
        }) else {
            return;
        };
        let old_owner = self.cities[city_index].owner;
        let city_id = self.cities[city_index].id;
        let city_name = self.cities[city_index].name.clone();
        let city_size = self.cities[city_index].size;
        let had_palace = self.cities[city_index].has_building(Building::PALACE);
        // As in Civ III, the ship under construction is lost with the capital.
        if had_palace {
            self.destroy_spaceship(old_owner, unit.owner);
        }

        // citytools.c destroys a size-one city before transferring it or
        // awarding its gold. The same path also clears its supported units.
        if city_size <= 1 {
            self.remove_city_because(city_id, lifecycle::CityRemoval::Conquest, Some(unit.owner));
            self.conquests.ruins.insert((x, y), 0);
            self.refresh_visibility();
            if self.is_viewer(unit.owner) || self.is_viewer(old_owner) {
                self.add_contextual_notification(
                    format!("{} destroyed {city_name}.", self.players[unit.owner].name),
                    notifications::NotificationCategory::City,
                    notifications::NotificationPriority::Important,
                    Some(city_id),
                    None,
                );
                if self.is_viewer(old_owner) {
                    self.in_script_words(
                        "THEY_DESTROY_CITY_GOLD",
                        &[
                            ("$CITY1", city_name),
                            ("$CIVNOUN2", self.civilization_noun(unit.owner)),
                            ("$NUM0", "0".to_owned()),
                        ],
                    );
                }
            }
            return;
        }

        let defender_gold = self.players[old_owner].gold.max(0);
        let loot = (self.rand_below(defender_gold / 20 + 1)
            + defender_gold.saturating_mul(city_size) / 200)
            .min(defender_gold);
        self.players[unit.owner].gold = self.players[unit.owner].gold.saturating_add(loot);
        self.players[old_owner].gold -= loot;

        // citytools.c tries the conquest technology effect after loot and
        // before transferring the city. The selected C2C3 effect is 100%.
        let city_for_effect = self.cities[city_index].clone();
        let conquest_tech_pct =
            crate::sim::action_rules::SimulationRequirementContext::for_city_at(
                self,
                &city_for_effect,
                Some((x, y)),
            )
            .with_unit_preserving_owner(&unit)
            .effect(EffectKind::ConquestTechPct);
        if i64::from(self.rand_below(100)) < conquest_tech_pct {
            self.steal_conquest_technology(unit.owner, old_owner);
        }

        let first_city_for_taker = !self.cities.iter().any(|city| city.owner == unit.owner);
        let center = (x, y);

        // The former owner's ledger keeps accumulated city points. Captured
        // cultural buildings produce only if the original builder recaptures.
        self.trace.city_transferred(
            self.turn,
            &self.cities[city_index],
            unit.owner,
            lifecycle::TransferReason::Conquest,
        );
        self.preserve_city_culture_on_transfer(city_index, unit.owner);
        self.cities[city_index].transfer_citizens(unit.owner);
        self.convert_conquest_citizens(city_index);
        self.cities[city_index]
            .buildings
            .retain(|building| building.data().genus != Genus::SmallWonder);
        self.cities[city_index].retain_existing_culture_buildings();
        self.list_order.city(&self.cities[city_index]);

        self.transfer_conquered_city_units(city_id, old_owner, unit.owner, center);
        self.resolve_city_transfer_stacks(old_owner, unit.owner);

        // transfer_city() razes ordinary improvements after removing small
        // wonders. Great wonders survive; C2C3 supplies razechance = 10.
        // Culture-producing buildings (`culture_per_turn > 0`) are always
        // destroyed: owner decision 2026-12-11 (community description, no
        // numbers; AGENTS.md "Civ III evidence pass decisions").
        let raze_chance = (crate::sim::combat_rules::selected().razechance
            + i32::from(unit.owner == BARBARIANS) * 30)
            .clamp(0, 100);
        let mut buildings = std::mem::take(&mut self.cities[city_index].buildings);
        buildings.sort_by_key(|building| building.0);
        let mut kept_buildings = Vec::with_capacity(buildings.len());
        for building in buildings {
            if building.data().genus == Genus::GreatWonder
                || (building.data().genus != Genus::SmallWonder
                    && building.data().culture_per_turn <= 0
                    && self.rand_below(100) >= raze_chance)
            {
                kept_buildings.push(building);
            }
        }
        self.cities[city_index].buildings = kept_buildings;
        self.cities[city_index].retain_existing_culture_buildings();
        // Palace has the selected SaveSmallWonder flag in C2C3. Other
        // small-wonder save flags are not present in this catalog.
        if first_city_for_taker && unit.owner != BARBARIANS {
            if !self.cities[city_index].has_building(Building::PALACE) {
                self.cities[city_index].buildings.push(Building::PALACE);
            }
            self.cities[city_index].record_culture_building(
                Building::PALACE,
                unit.owner,
                self.year,
            );
        }
        if had_palace && crate::sim::combat_rules::selected().savepalace {
            let old_city_ids = self
                .player_cities_ordered(old_owner)
                .map(|city| city.id)
                .collect::<Vec<_>>();
            if !old_city_ids.is_empty() {
                let chosen_city = old_city_ids[self.rand_below(old_city_ids.len() as i32) as usize];
                if let Some(city) = self.cities.iter_mut().find(|city| city.id == chosen_city)
                    && !city.has_building(Building::PALACE)
                {
                    city.buildings.push(Building::PALACE);
                    city.record_culture_building(Building::PALACE, old_owner, self.year);
                }
            }
        }

        self.cities[city_index].shields = 0;
        self.cities[city_index].production_before_switch = None;
        self.cities[city_index].protected_shields = 0;
        let city_id = self.cities[city_index].id;
        self.refresh_city_advice(city_id);
        self.reduce_city_population(city_index);
        let Some(city_index) = self.city_index_by_id(city_id) else {
            return;
        };
        self.start_resistance(city_index);
        if !self.can_produce(&self.cities[city_index], self.cities[city_index].production) {
            self.cities[city_index].production = self.choose_ai_production_mut(unit.owner, city_id);
        }
        self.rebuild_city_ownership_for_city_event(city_id);
        self.refresh_diplomatic_contact_at(unit.owner, x, y);
        self.refresh_visibility();
        if self.is_viewer(unit.owner) || self.is_viewer(old_owner) {
            self.add_contextual_notification(
                format!(
                    "{} captured {city_name} from {} and looted {loot} gold.",
                    self.players[unit.owner].name, self.players[old_owner].name,
                ),
                notifications::NotificationCategory::City,
                notifications::NotificationPriority::Important,
                Some(city_id),
                None,
            );
        }
        let notice = self.last_notification_id();
        let wonder = self.cities[city_index]
            .buildings
            .iter()
            .copied()
            .find(|building| building.data().genus == Genus::GreatWonder);
        self.dispose_of_captured_city(city_id, unit.owner, old_owner, loot);
        // Civ III tells the loser once: a razed city has its own words.
        if self.is_viewer(old_owner) && self.city_is_held_by(city_id, unit.owner) {
            let mut values = vec![
                ("$CITY1", city_name),
                ("$CIVNOUN2", self.civilization_noun(unit.owner)),
                ("$NUM0", loot.to_string()),
            ];
            let tag = if let Some(wonder) = wonder {
                values.push(("$WONDER3", wonder.data().name.to_owned()));
                "CITY_LOST_WITH_WONDER"
            } else {
                "THEY_CAPTURE_CITY_GOLD"
            };
            self.in_script_words_at(notice, tag, &values);
        }
        self.announce_destroyed_civs(&[unit.owner, old_owner]);
    }

    fn transfer_conquered_city_units(
        &mut self,
        city_id: CityId,
        old_owner: usize,
        new_owner: usize,
        center: (i32, i32),
    ) {
        let ids = self.city_transfer_unit_ids(city_id, old_owner);
        let supported_ids = self
            .units
            .iter()
            .filter(|unit| unit.owner == old_owner && unit.home_city == Some(city_id))
            .map(|unit| unit.id)
            .collect::<std::collections::HashSet<_>>();
        let center_ids = self
            .tile_units_ordered(center.0, center.1)
            .map(|unit| unit.id)
            .collect::<Vec<_>>();
        let rehome_center_ids = center_ids
            .iter()
            .filter_map(|id| {
                self.unit_by_id(*id).and_then(|unit| {
                    (unit.owner == old_owner
                        && (unit.home_city.is_some() || supported_ids.contains(id)))
                    .then_some(*id)
                })
            })
            .collect::<std::collections::HashSet<_>>();

        // transfer_city() first detaches the captured city's support list.
        // This leaves a Unique GameLoss unit that bounces from the center
        // homeless, instead of letting the later release pass destroy it.
        for unit in self
            .units
            .iter_mut()
            .filter(|unit| supported_ids.contains(&unit.id))
        {
            unit.home_city = None;
        }

        // citytools.c::transfer_city_units first handles every unit standing
        // on the transferred city's center, including units whose home city
        // is elsewhere and units with no home city.
        for id in &center_ids {
            let Some(unit) = self.unit_by_id(*id).cloned() else {
                continue;
            };
            if unit.kind.is_fixed_wing_aircraft()
                && unit.owner != new_owner
                && new_owner != unit.owner
            {
                self.remove_units_with_cargo_because(
                    vec![unit.id],
                    lifecycle::UnitRemoval::CityLost,
                );
                continue;
            }
            if unit.owner == old_owner {
                let rehome = rehome_center_ids.contains(id);
                self.transfer_city_center_unit(&unit, new_owner, city_id, rehome);
            } else if unit.owner != new_owner {
                // Every third party's units leave a captured city; Civ III
                // allies share no cities.
                self.bounce_unit(unit.id);
            }
        }

        let mut lost = Vec::new();
        for id in ids {
            // The center stack was resolved above. A GameLoss unique unit may
            // have bounced and retained its old ID, so skip all original
            // center IDs even when they still exist.
            if center_ids.contains(&id) {
                continue;
            }
            let Some(unit) = self.unit_by_id(id).cloned() else {
                continue;
            };
            if let Some(home) = self.cities.iter().find(|city| {
                city.id != city_id
                    && city.owner == old_owner
                    && (city.x, city.y) == (unit.x, unit.y)
            }) {
                if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) {
                    unit.home_city = Some(home.id);
                    unit.home_order = self.ids.next_home_order();
                }
            } else {
                lost.push(id);
            }
        }
        if !lost.is_empty() {
            self.remove_units_with_cargo(lost);
        }
        self.release_city_support_except(city_id, Some(new_owner));
    }

    fn transfer_city_center_unit(
        &mut self,
        unit: &Unit,
        new_owner: usize,
        city_id: CityId,
        rehome: bool,
    ) {
        let caps = crate::sim::native_unit_rules::get(unit.kind);
        let unique_conflict = caps.unique
            && self.units.iter().any(|other| {
                other.id != unit.id && other.owner == new_owner && other.kind == unit.kind
            });
        if unique_conflict {
            if caps.game_loss {
                self.bounce_unit(unit.id);
            } else {
                self.remove_units_with_cargo(vec![unit.id]);
            }
            return;
        }

        if let Some(transferred) = self
            .units
            .iter_mut()
            .find(|candidate| candidate.id == unit.id)
        {
            // citytools.c::transfer_unit routes city ownership changes through
            // unit_change_homecity_handling(), which preserves unit identity.
            self.trace.unit_transferred(
                self.turn,
                transferred,
                new_owner,
                lifecycle::TransferReason::Conquest,
            );
            transferred.owner = new_owner;
            transferred.home_city = rehome.then_some(city_id);
            if rehome {
                transferred.home_order = self.ids.next_home_order();
            }
            self.list_order.unit(transferred);
        }
    }

    fn resolve_city_transfer_stacks(&mut self, giver: usize, taker: usize) {
        // Freeciv citytools.c::transfer_city calls resolve_unit_stacks after
        // transfer_city_units: illegal city occupants are bounced first,
        // then mixed stacks are resolved once for each participant.
        self.throw_units_from_nonallied_cities(giver);
        self.throw_units_from_nonallied_cities(taker);
        self.resolve_city_transfer_stack_conflicts(giver, taker);
        self.resolve_city_transfer_stack_conflicts(taker, giver);
    }

    fn throw_units_from_nonallied_cities(&mut self, owner: usize) {
        // Match unittools.c::throw_units_from_illegal_cities' unload pass:
        // cargo that is not allied to the carrier owner is unloaded when it
        // can physically exist on the city tile.
        let carrier_ids = self
            .player_units_ordered(owner)
            .filter(|carrier| {
                self.cargo_count(carrier.id) > 0
                    && self
                        .city_at(carrier.x, carrier.y)
                        .is_some_and(|city| owner != city.owner)
            })
            .map(|carrier| carrier.id)
            .collect::<Vec<_>>();
        for carrier_id in carrier_ids {
            let Some(carrier) = self.unit_by_id(carrier_id).cloned() else {
                continue;
            };
            let cargo_ids = self
                .cargo_units_ordered(carrier_id)
                .map(|cargo| cargo.id)
                .collect::<Vec<_>>();
            for cargo_id in cargo_ids {
                let Some(cargo) = self.unit_by_id(cargo_id).cloned() else {
                    continue;
                };
                if owner != cargo.owner
                    && self.unit_can_survive_at_tile(&cargo, carrier.x, carrier.y)
                    && let Some(index) = self.unit_index_by_id(cargo_id)
                {
                    self.set_transport(index, None);
                }
            }
        }

        // Then bounce the owner's units from cities they no longer have
        // access to. Cargo on an owner-controlled carrier moves with it.
        let unit_ids = self
            .player_units_ordered(owner)
            .map(|unit| unit.id)
            .collect::<Vec<_>>();
        for id in unit_ids {
            let Some(unit) = self.unit_by_id(id).cloned() else {
                continue;
            };
            let Some(city) = self.city_at(unit.x, unit.y) else {
                continue;
            };
            if owner == city.owner {
                continue;
            }
            let carried_by_own_unit = unit.transport.is_some_and(|carrier_id| {
                self.unit_by_id(carrier_id)
                    .is_some_and(|carrier| carrier.owner == owner)
            });
            if !carried_by_own_unit {
                self.bounce_unit(id);
            }
        }
    }

    fn resolve_city_transfer_stack_conflicts(&mut self, owner: usize, other: usize) {
        let unit_ids = self
            .player_units_ordered(owner)
            .map(|unit| unit.id)
            .collect::<Vec<_>>();
        for id in unit_ids {
            let Some(unit) = self.unit_by_id(id).cloned() else {
                continue;
            };
            let (x, y) = (unit.x, unit.y);
            let has_nonallied_unit = self
                .tile_units_ordered(x, y)
                .any(|occupant| self.unit_is_nonallied_to(occupant, owner));
            if !has_nonallied_unit {
                continue;
            }

            // Freeciv bounces both transfer participants from mixed stacks,
            // plus any third-party unit that cannot survive at the tile.
            let occupants = self
                .tile_units_ordered(x, y)
                .map(|occupant| occupant.id)
                .collect::<Vec<_>>();
            for occupant_id in occupants {
                let Some(occupant) = self.unit_by_id(occupant_id).cloned() else {
                    continue;
                };
                if occupant.owner == owner
                    || occupant.owner == other
                    || !self.unit_can_survive_at_tile(&occupant, x, y)
                {
                    self.bounce_unit(occupant_id);
                }
            }
        }
    }

    fn steal_conquest_technology(&mut self, taker: usize, victim: usize) {
        let settings = *crate::sim::research::campaign_research_settings();
        let eligible = Tech::all()
            .filter(|&tech| {
                tech.is_researchable_advance()
                    && self.has_tech(victim, tech)
                    && !self.has_tech(taker, tech)
                    && (settings.tech_steal_allow_holes || self.tech_available(taker, tech))
            })
            .collect::<Vec<_>>();
        let stolen = if eligible.is_empty() {
            (self.players[victim].future_techs > self.players[taker].future_techs)
                .then_some(Tech::FUTURE)
        } else {
            Some(eligible[self.rand_below(eligible.len() as i32) as usize])
        };
        let Some(tech) = stolen else {
            return;
        };

        if settings.tech_lost_donor_percent > 0
            && (settings.tech_trade_loss_allow_holes
                || self.players[victim]
                    .known
                    .iter()
                    .all(|&known| !known.catalog_prerequisites().unwrap_or(&[]).contains(&tech)))
            && self.rand_below(100) < settings.tech_lost_donor_percent
        {
            self.trace.technology_changed(
                self.turn,
                victim,
                tech,
                research_observation::TechnologyAction::Lost,
                research_observation::TechnologySource::TransferLoss,
                Some(taker),
            );
            if tech == Tech::FUTURE {
                self.players[victim].future_techs -= 1;
            } else {
                self.players[victim].known.retain(|&known| known != tech);
                self.handle_government_tech_loss(victim, tech);
            }
        }

        if !self.technology_transfer_succeeds(settings.tech_lost_recv_percent) {
            return;
        }

        let was_researching = self.players[taker].researching == tech;
        let free_bulbs = self.players[taker].research;
        // Freeciv's engine default GAME_DEFAULT_CONQUERCOST is 0 for this
        // pinned ruleset; it is not a C2C3 ruleset field.
        self.apply_research_penalty(taker, tech, 0);
        self.discover_with_source(
            taker,
            tech,
            research_observation::TechnologySource::Conquest,
            Some(victim),
        );
        if was_researching {
            let next = self.choose_research_target(taker);
            self.choose_research_tech(taker, next, free_bulbs);
        }
    }

    pub(crate) fn city_yields(&self, city: &City) -> (i32, i32, i32) {
        self.city_yields_with_tech(city, None)
    }

    pub(in crate::sim) fn city_tile_yields(
        &self,
        city: &City,
        x: i32,
        y: i32,
        is_center: bool,
        granted: Option<Tech>,
    ) -> (i32, i32, i32) {
        self.city_tile_yields_under_government(
            city,
            x,
            y,
            is_center,
            granted,
            self.players[city.owner].government,
        )
    }

    pub(in crate::sim) fn city_tile_yields_under_government(
        &self,
        city: &City,
        x: i32,
        y: i32,
        is_center: bool,
        granted: Option<Tech>,
        government: Government,
    ) -> (i32, i32, i32) {
        let celebrating = self.base_city_celebrating(city);
        self.ruleset_city_tile_yields(
            city,
            (x, y),
            self.tile(x, y),
            is_center,
            celebrating,
            granted,
            government,
        )
    }

    pub(in crate::sim) fn city_yields_with_tech(
        &self,
        city: &City,
        granted: Option<Tech>,
    ) -> (i32, i32, i32) {
        let (food, shields, mut trade) = self.city_gross_yields_with_tech(city, granted);
        trade += self.trade_route_income(city, granted);
        self.finalize_city_outputs(
            city,
            (food, shields, trade),
            self.players[city.owner].government,
            granted,
        )
    }

    /// Worked-tile output before city-wide output effects and trade routes.
    /// Freeciv's Simple route-revenue setting uses this citizen-base trade.
    pub(in crate::sim) fn city_gross_yields_with_tech(
        &self,
        city: &City,
        granted: Option<Tech>,
    ) -> (i32, i32, i32) {
        let (mut food, mut shields, mut trade) =
            self.city_tile_yields(city, city.x, city.y, true, granted);
        for &(x, y) in city.worked_tiles.iter().take(city.tile_workers() as usize) {
            let (f, s, t) = self.city_tile_yields(city, x, y, false, granted);
            food += f;
            shields += s;
            trade += t;
        }
        (food, shields, trade)
    }

    /// Freeciv `city_granary_size`: the native granary table entry for
    /// `size`, scaled by `foodbox_percent`. The table's Town/City/Metropolis
    /// steps follow conquests.biq RULE `maxCity1Size`/`maxCity2Size`. This is
    /// the base box; a city's own box is [`Self::city_growth_box`].
    pub fn growth_box(size: i32) -> i32 {
        if size <= 0 {
            return 0;
        }
        let settings = crate::sim::economy::ruleset::CityEconomySettings::campaign();
        let base = crate::rules::native::economy().city.granary_food(size);
        percent_of(base, settings.foodbox_percent).max(1)
    }

    /// The food box of a size, halved by a Granary: conquests.biq BLDG
    /// Granary flag `doublesCityGrowthRate` (Civilopedia mirror: the Granary
    /// halves the food needed to grow). Replaces Freeciv's 50% carry-over.
    pub fn growth_box_with(size: i32, granary: bool) -> i32 {
        let base = Self::growth_box(size);
        if granary && base > 0 {
            (base / 2).max(1)
        } else {
            base
        }
    }

    /// Whether `city` has a working Granary. This is the one place that says
    /// so; a granted Granary (a wonder acting as one on its continent) belongs
    /// here too.
    pub(crate) fn city_has_granary(&self, city: &City) -> bool {
        let own = city.has_building(Building::GRANARY)
            && crate::sim::unit::action_rules::selected_building_is_obsolete(
                self,
                city,
                Building::GRANARY,
                None,
            ) != Some(true);
        // conquests.biq BLDG Pyramids `gain_on_continent` = Granary: the wonder
        // acts as a Granary in each of its owner's cities on its continent.
        own || self.has_active_wonder_on_continent(city.owner, Building::PYRAMIDS, city.x, city.y)
    }

    /// The food `city` needs to grow from its current size.
    pub fn city_growth_box(&self, city: &City) -> i32 {
        Self::growth_box_with(city.size, self.city_has_granary(city))
    }
}

#[cfg(test)]
mod tests;
