//! City lifecycle and turn processing, including production and population changes.

use super::conversion::{CONQUEST_IMMUNITY, SETTLED_IMMUNITY};
use crate::sim::UnitId;
pub(in crate::sim) mod observations;

use crate::sim::CityId;
#[cfg(test)]
use crate::sim::MapWrap;
use crate::sim::state::war_damage::damage;
use crate::sim::{
    BARBARIANS, Building, City, Government, Simulation, Tech, Unit, UnitKind, VisualEvent,
    lifecycle, notifications, percent_of, trace,
};

mod growth;
mod production;
use crate::rules::Genus;
pub use growth::GrowthRules;
pub(in crate::sim) use production::population_cap_building;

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
        // A person may, which is war; computers never do.
        let foreign = self
            .tile(unit.x, unit.y)
            .owner
            .is_some_and(|owner| owner != unit.owner && !self.at_war(owner, unit.owner));
        if foreign
            && (!self.is_human_controlled(unit.owner) || self.peace_broken_on_land(unit).is_none())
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
        // Declared while the Settler still counts as ours.
        if let Some(them) = self.peace_broken_on_land(&unit) {
            self.cancel_pact(unit.owner, them);
        }
        self.publish_visual_event(VisualEvent::FoundCity { unit: unit.clone() });
        self.trace
            .unit_removed(self.turn, &unit, lifecycle::UnitRemoval::FoundedCity);
        self.units.remove(index);
        self.diplomacy
            .remember_dead_of(unit.nationality, unit.owner);
        self.discard_unit_ai(unit_id);
        self.ai.memory.settlement_targets.remove(&unit_id);
        let city_id = self.create_city(unit.owner, unit.x, unit.y);
        let city_index = self
            .city_index_by_id(city_id)
            .expect("create_city adds the city it returns");
        let city = &mut self.cities[city_index];
        let name = city.name.clone();
        city.add_citizen_nationality(unit.nationality, 1);
        if self.is_viewer(unit.owner) && self.is_interactive_viewer(unit.owner) {
            self.found_governor(city_id);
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
        if self.is_human_controlled(owner)
            && let Some(clock) = &mut self.turnless
        {
            clock.add_city(id);
        }
        self.cities.push(city);
        self.trace
            .city_created(self.turn, self.cities.last().unwrap());
        self.list_order.city(self.cities.last().unwrap());
        self.conquests.ruins.remove(&(x, y));
        // Trees do not survive a founding (`0x572b61`), and give no shields.
        if matches!(
            self.tile(x, y).terrain,
            crate::sim::Terrain::Forest | crate::sim::Terrain::Jungle
        ) {
            let ground = self.forests.planted.get(&(x, y)).copied();
            let ground = ground.unwrap_or_else(|| {
                crate::sim::terrain_work::ground_beneath(
                    self.tile(x, y),
                    crate::sim::Terrain::Grassland,
                )
            });
            self.alter_terrain(x, y, ground);
        }
        let tile = self.tile_mut(x, y);
        tile.base = None;
        self.lay_city_road(self.cities.len() - 1);
        self.rebuild_city_ownership_for_city_event(id);
        self.refresh_visibility();
        self.refresh_diplomatic_contact_at(owner, x, y);
        let index = self.cities.len() - 1;
        self.settle_allegiance(index, SETTLED_IMMUNITY);
        // Before the city chooses its first order (0x4b58af, 0x4b5a7b).
        if first_city && let Some(bonus) = self.ai_handicaps(owner) {
            for (defend, count) in [(true, bonus.ai_defenders), (false, bonus.ai_attackers)] {
                for _ in 0..count {
                    if let Some(kind) = self.free_city_fighter(&self.cities[index], defend) {
                        let unit = self.spawn_unit(owner, kind, x, y);
                        if defend {
                            self.note_free_defender(unit, kind);
                        }
                    }
                }
            }
            for (kind, count) in [
                (UnitKind::Settler, bonus.ai_settlers),
                (UnitKind::Worker, bonus.ai_workers),
            ] {
                for _ in 0..count {
                    self.spawn_unit(owner, kind, x, y);
                }
            }
        }
        if owner != BARBARIANS
            && let Some(kind) = self.cheap_garrison_unit(&self.cities[index])
        {
            self.cities[index].production = crate::sim::Production::Unit(kind);
        }
        id
    }

    /// First-city grants and the defender after a conversion (0x436740, 0x436840).
    /// Attack ties keep the first prototype. A tied defensive record replaces it.
    pub(super) fn free_city_fighter(&self, city: &City, defend: bool) -> Option<UnitKind> {
        use crate::sim::unit_catalog::UnitAiStrategy::{Defense, Offense};
        let candidates = UnitKind::all().filter(|&kind| {
            kind.has_ai_strategy(Offense) || (defend && kind.has_ai_strategy(Defense))
        });
        let units = self.buildable_units(city, candidates);
        let rank = |kind: UnitKind| {
            let stat = if defend {
                kind.stats().defense
            } else {
                kind.stats().attack
            };
            (
                stat,
                -self.production_cost(city.owner, crate::sim::Production::Unit(kind)),
            )
        };
        units.into_iter().reduce(|best, next| {
            let better = rank(next).cmp(&rank(best));
            if better.is_gt() || (better.is_eq() && defend && next.has_ai_strategy(Defense)) {
                next
            } else {
                best
            }
        })
    }

    /// Founding and completed builds with an empty queue (0x438c98).
    /// Transfers and impossible orders call the full contest instead.
    fn cheap_garrison_unit(&self, city: &City) -> Option<UnitKind> {
        use crate::sim::{Pact, Production, unit_catalog::UnitAiStrategy};
        let owner = city.owner;
        let defenders = self
            .units
            .iter()
            .filter(|u| {
                (u.x, u.y) == (city.x, city.y)
                    && u.kind.unit_class().is_ground()
                    && self.unit_defense_strength(u) > 0
            })
            .take(2)
            .count();
        if defenders > 0
            && (defenders != 1
                || city.size != 1
                || city.food != 0
                || self.cities_owned_by(owner).count() > 2
                || self.city_forecast(city).shields <= 1
                || (0..self.civilization_count).any(|other| {
                    other != owner
                        && self.player_alive(other)
                        && (self.contacted_pact(owner, other) == Some(Pact::War)
                            || self.plans_war_on(owner, other))
                }))
        {
            return None;
        }
        // 0x42da80 takes the cheapest across the two PRTO passes. Defense
        // wins ties, then the earlier catalog entry.
        let eligible = UnitKind::all().filter(|&kind| {
            kind.has_ai_strategy(UnitAiStrategy::Defense)
                || kind.has_ai_strategy(UnitAiStrategy::Offense)
        });
        self.buildable_units(city, eligible)
            .into_iter()
            .min_by_key(|&kind| {
                (
                    self.production_cost(owner, Production::Unit(kind)),
                    !kind.has_ai_strategy(UnitAiStrategy::Defense),
                )
            })
    }

    /// Every city tile has a road nobody built, and a railroad while the
    /// city's owner knows Steam Power; no Iron or Coal is asked for
    /// (`0x4b5624`, `0x570fa3`, `0x56a680`).
    pub(in crate::sim) fn lay_city_road(&mut self, city_index: usize) {
        let city = &self.cities[city_index];
        let (x, y) = (city.x, city.y);
        let railroad = self.has_tech(city.owner, Tech::STEAM_POWER);
        let tile = self.tile_mut(x, y);
        tile.road = true;
        tile.railroad = railroad;
    }

    /// A Settler or Worker inside a city may join it (`0x5d0e39`, Civilopedia
    /// `PRTO_Worker`) while the food lasts and there is room for a citizen.
    pub(crate) fn can_join_city(&self, unit: &Unit, city: &City) -> bool {
        unit.kind
            .conquests_rule()
            .has_capability(crate::rules::unit_capabilities::Capability::JoinCity)
            && unit.owner == city.owner
            && unit.moves_left > 0
            && (unit.x, unit.y) == (city.x, city.y)
            && city.size < self.city_size_limit(city)
            && self.city_forecast(city).food_surplus(city) >= 0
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
        // Citizens past the size limit are lost (`0x5c2320`).
        let room = self.city_size_limit(&self.cities[index]) - self.cities[index].size;
        let population = unit.kind.stats().pop_cost.min(room);
        let city = &mut self.cities[index];
        city.add_population(population, unit.nationality);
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

    pub(in crate::sim) fn remove_city_because(
        &mut self,
        city_id: CityId,
        reason: lifecycle::CityRemoval,
        by_owner: Option<usize>,
    ) {
        let Some(index) = self.city_index_by_id(city_id) else {
            return;
        };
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
        self.conversions.city_gone(removed.id);
        self.rebuild_city_ownership_for_city_event(removed.id);
        self.choose_all_land_targets();
    }

    /// GOVT forceResettlement (Fascism only). 0x568d70 uses the initial tier.
    pub(in crate::sim) fn force_resettlement(&mut self, city_index: usize) {
        let city = &self.cities[city_index];
        if self.players[city.owner].government != Government::FASCISM {
            return;
        }
        let leaving = (1 + crate::rules::native::city_size_tier(city.size)).min(city.size - 1);
        for _ in 0..leaving {
            self.reduce_city_population(city_index);
        }
    }

    pub(in crate::sim) fn reduce_city_population(&mut self, city_index: usize) {
        self.reduce_city_population_of(city_index, None);
    }

    /// Takes one citizen, of `nation` if given, from a city of more than one.
    /// Returns its nationality.
    pub(in crate::sim) fn reduce_city_population_of(
        &mut self,
        city_index: usize,
        nation: Option<usize>,
    ) -> usize {
        let city = &self.cities[city_index];
        if let Some(nation) = nation {
            let present = if nation == city.owner {
                city.domestic_citizens() > 0
            } else {
                city.foreign_citizens
                    .iter()
                    .any(|&(n, count)| n == nation && count > 0)
            };
            if !present {
                return city.owner;
            }
        }
        self.shrink_and_adjust_food(city_index, 1);
        let lost = self.remove_random_citizen(city_index, 1, nation);
        debug_assert!(self.cities[city_index].domestic_citizens() >= 0);
        self.rebuild_city_ownership_for_city_event(self.cities[city_index].id);
        lost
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
        if self.cities[index].has_building(Building::PALACE) {
            self.conversions.capital_lost(original, id);
        }
        self.preserve_city_culture_on_transfer(index, buyer);
        self.trace
            .city_transferred(self.turn, &self.cities[index], buyer, reason);
        self.governors.cities.remove(&id);
        self.governors.production.remove(&id);
        self.cities[index].transfer_citizens(buyer, self.turn);
        // Propaganda and conversion enter the same involuntary transfer path
        // (0x5324a3, 0x570b93, 0x571329). A negotiated handover keeps both clocks.
        if matches!(
            reason,
            lifecycle::TransferReason::Propaganda | lifecycle::TransferReason::Conversion
        ) && !(self.is_human_controlled(original) && self.is_human_controlled(buyer))
        {
            self.cities[index].halve_resentment();
        }
        // 0x5714c8 checks the receiving government for every transfer.
        self.force_resettlement(index);
        self.list_order.city(&self.cities[index]);
        self.lose_buildings_with_city(index, false);
        if first_city {
            self.cities[index].buildings.push(Building::PALACE);
            self.cities[index].record_culture_building(Building::PALACE, buyer, self.year);
        }
        self.lay_city_road(index);

        self.transfer_city_garrison(id, original, buyer, center, reason);

        if !self.can_produce(&self.cities[index], self.cities[index].production) {
            let next = self.replacement_production(buyer, id);
            self.set_production(index, next);
        }
        self.settle_allegiance(index, SETTLED_IMMUNITY);
        self.rebuild_city_ownership_for_city_event(id);
        self.refresh_diplomatic_contact_at(buyer, center.0, center.1);
        self.refresh_visibility();
        self.choose_all_land_targets();
    }

    /// Check before relocating the attacker. A battle can consume its
    /// last movement point and still let it enter the defeated city.
    pub(in crate::sim) fn can_take_city(&self, unit: &Unit, city: &City) -> bool {
        self.at_war(unit.owner, city.owner)
            && self.can_overrun(unit)
            && unit.kind.can_occupy_city()
            && (unit.kind.has_marine_attack()
                || (unit.transport.is_none()
                    && self.unit_can_survive_at_tile(unit, unit.x, unit.y)))
            && !self.any_unit_at(city.x, city.y, |other| self.guards_its_tile(other))
    }

    pub(in crate::sim) fn capture_city_if_needed(&mut self, unit_id: UnitId, x: i32, y: i32) {
        let Some(unit) = self.unit_by_id(unit_id).cloned() else {
            return;
        };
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
        // Barbarians sack a city and move on; they never keep one.
        if unit.owner == BARBARIANS {
            self.barbarians_sack_city(unit_id, city_index);
            return;
        }
        let old_owner = self.cities[city_index].owner;
        let city_id = self.cities[city_index].id;
        let city_name = self.cities[city_index].name.clone();
        self.diplomacy
            .record_war_damage(unit.owner, old_owner, damage::CITY_TAKEN);
        let had_palace = self.cities[city_index].has_building(Building::PALACE);
        // As in Civ III, the ship under construction is lost with the capital.
        if had_palace {
            self.destroy_spaceship(old_owner, unit.owner);
        }

        // Gold is counted before anything is lost, and a city that is then
        // destroyed pays it too (`0x5703a1`).
        let city = &self.cities[city_index];
        let loot = self.city_loot(city);
        let destroyed = city.falls_with_its_citizen(unit.owner);
        let welcomed = city.welcomes(unit.owner);
        let ravaged = !city.has_citizens_of(unit.owner);
        self.players[unit.owner].gold = self.players[unit.owner].gold.saturating_add(loot);
        self.players[old_owner].gold -= loot;

        if destroyed {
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
                            ("$NUM0", loot.to_string()),
                        ],
                    );
                }
            }
            return;
        }

        // Capturing a city grants no technology (Civ III; owner decision
        // 2026-12-11), so there is no conquest technology roll here.

        let first_city_for_taker = !self.cities.iter().any(|city| city.owner == unit.owner);
        let center = (x, y);

        self.trace.city_transferred(
            self.turn,
            &self.cities[city_index],
            unit.owner,
            lifecycle::TransferReason::Conquest,
        );
        self.preserve_city_culture_on_transfer(city_index, unit.owner);
        self.cities[city_index].transfer_citizens(unit.owner, self.turn);
        self.list_order.city(&self.cities[city_index]);

        self.transfer_conquered_city_units(city_id, old_owner, unit.owner, center);

        self.lose_buildings_with_city(city_index, ravaged);
        // Handle the Palace separately from ordinary city improvements.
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
        if had_palace {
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

        // The original empties the food and shield boxes (`0x5712ee`): no write to the Civil Engineers'
        // store was found in its capture code, so the captor keeps that store.
        self.cities[city_index].shields = 0;
        self.cities[city_index].food = 0;
        let city_id = self.cities[city_index].id;
        if !(self.is_human_controlled(unit.owner) && self.is_human_controlled(old_owner)) {
            self.cities[city_index].halve_resentment();
        }
        self.lay_city_road(city_index);
        if !welcomed && self.cities[city_index].size > 1 {
            self.reduce_city_population(city_index);
            self.diplomacy
                .record_war_damage(unit.owner, old_owner, damage::CAPTURE_DEATH);
        }
        self.force_resettlement(city_index);
        self.start_resistance(city_index);
        self.settle_allegiance(city_index, CONQUEST_IMMUNITY);
        if had_palace {
            self.conversions.capital_lost(old_owner, city_id);
        }
        if !self.can_produce(&self.cities[city_index], self.cities[city_index].production) {
            let next = self.replacement_production(unit.owner, city_id);
            self.set_production(city_index, next);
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
        self.transfer_city_garrison(
            city_id,
            old_owner,
            new_owner,
            center,
            lifecycle::TransferReason::Conquest,
        );
    }

    // Ownership changes at the city tile. A home reference elsewhere is
    // bookkeeping only and must never transfer or destroy a field army.
    fn transfer_city_garrison(
        &mut self,
        city_id: CityId,
        old_owner: usize,
        new_owner: usize,
        center: (i32, i32),
        reason: lifecycle::TransferReason,
    ) {
        for unit in &mut self.units {
            if unit.home_city == Some(city_id) && (unit.x, unit.y) == center {
                unit.home_city = None;
            } else if unit.home_city == Some(city_id) {
                unit.home_city = self
                    .cities
                    .iter()
                    .find(|c| c.owner == unit.owner && (c.x, c.y) == (unit.x, unit.y))
                    .map(|c| c.id);
                if unit.home_city.is_some() {
                    unit.home_order = self.ids.next_home_order();
                }
            }
        }
        let occupants: Vec<_> = self
            .tile_units_ordered(center.0, center.1)
            .map(|u| u.id)
            .collect();
        // Process the seller's passengers independently of ships, but keep
        // Army members with their Army (0x5710c4). Split mixed ownership first.
        for &id in &occupants {
            if let Some(index) = self.unit_index_by_id(id) {
                let unit = &self.units[index];
                if let Some(carrier) = unit.transport
                    && self.unit_by_id(carrier).is_none_or(|c| {
                        c.owner != unit.owner
                            || (unit.owner == old_owner && c.kind != UnitKind::Army)
                    })
                {
                    self.set_transport(index, None);
                }
            }
        }
        let capital = self.capital_of(old_owner).map(|city| (city.x, city.y));
        let mut visitors = Vec::new();
        for id in occupants {
            let Some(unit) = self.unit_by_id(id) else {
                continue;
            };
            if unit.owner == new_owner {
                continue;
            }
            if unit.owner != old_owner {
                visitors.push((unit.transport.is_some(), id));
                continue;
            }
            if unit.transport.is_some() {
                continue;
            }
            let destination = match (reason, capital) {
                (lifecycle::TransferReason::Trade, Some(home)) if unit.kind.is_naval() => {
                    self.sold_city_ship_destination(center, home, old_owner)
                }
                (lifecycle::TransferReason::Trade, home) => home,
                _ => None,
            };
            if let Some(at) = destination {
                self.relocate_stack(id, at);
            } else {
                self.remove_units_with_cargo_because(vec![id], lifecycle::UnitRemoval::CityLost);
            }
        }
        // The stock seller loop excludes visitors. Use the border refuge
        // policy after the previous owner's stacks have left the city.
        // A ship stranded on land releases its passengers. Resolve carriers
        // first, then check which passengers still need a destination.
        visitors.sort_by_key(|&(aboard, _)| aboard);
        for (_, id) in visitors {
            if self
                .unit_by_id(id)
                .is_some_and(|u| u.transport.is_none() && (u.x, u.y) == center)
            {
                self.seek_refuge(id);
            }
        }
    }

    fn sold_city_ship_destination(
        &self,
        center: (i32, i32),
        home: (i32, i32),
        seller: usize,
    ) -> Option<(i32, i32)> {
        let seas = self.ocean_labels();
        let mut sizes = vec![0usize; seas.len() + 1];
        for &label in seas.iter() {
            sizes[label] += 1;
        }
        let area = |x, y| sizes[seas[self.map_wrap.index(x, y)]];
        if self
            .map_wrap
            .eight_way_neighbors(home.0, home.1)
            .any(|(x, y)| self.tile(x, y).terrain.is_water() && area(x, y) > 20)
        {
            return Some(home);
        }
        // Steam 0x5e79fc. Start NE and retain the first equal-sized sea.
        (1..=8)
            .filter_map(|dir| {
                self.map_wrap
                    .eight_way_neighbor(center.0, center.1, dir % 8)
            })
            .filter(|&(x, y)| {
                self.tile(x, y).terrain.is_water()
                    && !self.any_unit_at(x, y, |other| other.owner != seller)
            })
            .min_by_key(|&(x, y)| std::cmp::Reverse(area(x, y)))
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
        self.ruleset_city_tile_yields(
            city,
            (x, y),
            self.tile(x, y),
            is_center,
            granted,
            government,
        )
    }

    pub(in crate::sim) fn city_yields_with_tech(
        &self,
        city: &City,
        granted: Option<Tech>,
    ) -> (i32, i32, i32) {
        let (food, shields, trade) = self.city_gross_yields_with_tech(city, granted);
        self.finalize_city_outputs(
            city,
            (food, shields, trade),
            self.players[city.owner].government,
            granted,
        )
    }

    /// Worked-tile output before city-wide output effects and trade routes.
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
}

#[cfg(test)]
mod tests;
