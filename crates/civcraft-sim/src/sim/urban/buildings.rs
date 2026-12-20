//! Building completion, availability, and effects.

use super::spaceship;
use crate::rules::native::{HurryMethod, LABOR_RULES};
use crate::rules::{Genus, Requirement};
use crate::sim::{
    BARBARIANS, Building, City, Government, Production, Resource, Simulation, Tech, Terrain,
    UnitKind, trace,
};
use crate::sim::{CityId, PLAYER_SLOTS};

/// Why a city cannot hurry its build, each with its Civ III line
/// (`script.txt`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HurryRefusal {
    /// `GOVERNMENT_CANNOT_HURRY`: in anarchy.
    Revolt,
    /// `HURRY_UNAVAILABLE`: the government has no way to hurry.
    Government,
    /// `HURRY_RESISTANCE`.
    Resistance,
    /// `HURRY_CIVIL_DISORDER`.
    Disorder,
    /// `HURRY_CANNOT`: the Palace, a wonder, Wealth or a spaceship part.
    Cannot,
    /// `HURRY_NOT_NECESSARY`: the box is already full.
    NotNecessary,
    /// `HURRY_NOT_ENOUGH_PEOPLE`: more than half the city's citizens.
    NotEnoughPeople,
    /// `HURRY_NOT_ENOUGH_GOLD`: the gold it would cost.
    NotEnoughGold(i32),
}

/// How `government` hurries production: `conquests.biq` GOVT `hurrying`, as
/// recorded in the native government table.
fn hurry_method(government: Government) -> HurryMethod {
    crate::rules::native::governments()
        .governments
        .get(government.index())
        .map_or(HurryMethod::None, |record| record.hurry_method)
}

impl City {
    /// Forced labor of `citizens` lengthens the city's one resentment timer.
    pub(in crate::sim) fn resent_whip(&mut self, citizens: i32) {
        self.whip_turns += LABOR_RULES.turn_penalty_for_whip * citizens;
    }

    /// Citizens unhappy over forced labor now: one for every 20 turns left
    /// on the timer, or part of them.
    pub(in crate::sim) fn whip_unhappy(&self) -> i32 {
        Self::resentful_citizens(self.whip_turns, LABOR_RULES.turn_penalty_for_whip)
    }
}

/// Hurrying costs double while nothing is stored for the order; the Civil
/// Engineers' store counts as stored.
fn empty_box_factor(city: &City) -> i32 {
    if city.build_progress() <= 0 { 2 } else { 1 }
}

/// The resource a building `Resource` requirement index names; the order is
/// `RESOURCE_TARGETS` in `rules/native/buildings.rs`.
pub(in crate::sim) fn requirement_resource(id: usize) -> Option<Resource> {
    [
        Resource::Aluminum,
        Resource::Coal,
        Resource::Horses,
        Resource::Iron,
        Resource::Oil,
        Resource::Rubber,
        Resource::Saltpeter,
        Resource::Uranium,
        Resource::Ivory,
    ]
    .get(id)
    .copied()
}

impl Simulation {
    pub(crate) fn great_wonder_available(&self, building: Building) -> bool {
        building.data().genus == Genus::GreatWonder && !self.completed_wonders.contains(&building)
    }

    pub(crate) fn can_change_production(&self, city: &City, target: Production) -> bool {
        // A hurried city cannot turn its stock to a wonder, the Palace or a
        // spaceship part until it has finished something (`0x4c7818`).
        let locked = city.bought_production
            && city.shields > 1
            && target != city.production
            && matches!(target, Production::Building(building)
                if !matches!(building.data().genus, Genus::Improvement | Genus::Convert));
        !locked && self.can_produce(city, target)
    }

    /// The shields `city` still lacks for its order, or why the order cannot
    /// be hurried at any price, checked in the original's order. Hurrying
    /// something the city cannot build is refused without a Civ III line.
    fn hurry_shields(&self, city: &City) -> Result<i32, Option<HurryRefusal>> {
        if !self.can_produce(city, city.production) {
            return Err(None);
        }
        if self.city_forecast(city).disorder {
            return Err(Some(HurryRefusal::Disorder));
        }
        if city.resisting() > 0 {
            return Err(Some(HurryRefusal::Resistance));
        }
        // The Palace, every wonder, Wealth and the spaceship parts.
        if matches!(city.production, Production::Building(building)
            if building.data().genus != Genus::Improvement)
        {
            return Err(Some(HurryRefusal::Cannot));
        }
        let government = self.players[city.owner].government;
        if hurry_method(government) == HurryMethod::None {
            return Err(Some(if government == Government::during_revolution() {
                HurryRefusal::Revolt
            } else {
                HurryRefusal::Government
            }));
        }
        let missing = self.production_cost(city.owner, city.production) - city.build_progress();
        if missing <= 0 {
            return Err(Some(HurryRefusal::NotNecessary));
        }
        Ok(missing)
    }

    /// Why `city` cannot hurry its build, when Civ III has a line for it.
    pub fn hurry_refusal(&self, city: &City) -> Option<HurryRefusal> {
        if let Err(refusal) = self.hurry_shields(city) {
            return refusal;
        }
        if let Some(cost) = self.rush_cost(city) {
            return (cost > self.players[city.owner].gold)
                .then_some(HurryRefusal::NotEnoughGold(cost));
        }
        self.pop_rush_cost(city)
            .is_none()
            .then_some(HurryRefusal::NotEnoughPeople)
    }

    /// Gold hurrying, for governments with `conquests.biq` GOVT `hurrying` =
    /// 2 (Paid Labor: Monarchy, Republic and Democracy). Each missing shield
    /// costs RULE `shieldCostInGold`, twice that with nothing stored, and a
    /// computer seat pays its share of it (`hurry_price`).
    pub fn rush_cost(&self, city: &City) -> Option<i32> {
        if hurry_method(self.players[city.owner].government) != HurryMethod::Gold {
            return None;
        }
        let missing = self.hurry_shields(city).ok()?;
        let cost = LABOR_RULES.shield_cost_in_gold * missing * empty_box_factor(city);
        Some(self.hurry_price(city, cost))
    }

    /// Forced-labor (population) hurrying, for governments with
    /// `conquests.biq` GOVT `hurrying` = 1 (Forced Labor: Despotism,
    /// Communism, Fascism and Feudalism; Conquests Civilopedia
    /// `GCON_Hurry_Production`, Civilopedia.txt line 1536). Anarchy has
    /// `hurrying` = 0 and cannot hurry. Each citizen is worth RULE
    /// `citizenValueInShields`, rounded up, then doubled with nothing stored;
    /// a city gives at most half its citizens, rounded down.
    pub fn pop_rush_cost(&self, city: &City) -> Option<i32> {
        if hurry_method(self.players[city.owner].government) != HurryMethod::Population {
            return None;
        }
        let missing = self.hurry_shields(city).ok()?;
        let per_citizen = LABOR_RULES.citizen_value_in_shields;
        let citizens = (missing + per_citizen - 1) / per_citizen * empty_box_factor(city);
        let citizens = self.hurry_price(city, citizens).max(1);
        (citizens <= city.size / 2).then_some(citizens)
    }

    pub(in crate::sim) fn rush_production(&mut self, owner: usize, id: CityId) -> bool {
        self.try_rush_production(owner, id).is_ok()
    }

    /// As with hurry_shields, a silent refusal has no Civ III reason.
    pub(in crate::sim) fn try_rush_production(
        &mut self,
        owner: usize,
        id: CityId,
    ) -> Result<(), Option<HurryRefusal>> {
        let Some(index) = self
            .cities
            .iter()
            .position(|city| city.id == id && city.owner == owner)
        else {
            return Err(None);
        };
        if let Some(cost) = self.rush_cost(&self.cities[index]) {
            if cost > self.players[owner].gold {
                return Err(Some(HurryRefusal::NotEnoughGold(cost)));
            }
            self.players[owner].gold -= cost;
            let needed = self.production_cost(owner, self.cities[index].production);
            let city = &mut self.cities[index];
            city.fill_production(needed);
            city.bought_production = true;
            self.trace.emit(
                self.turn,
                || vec![trace::Entity::City(id), trace::Entity::Civilization(owner)],
                || super::cities::observations::ProductionRushed {
                    item: city.production.name().into(),
                    gold: cost,
                    citizens: 0,
                },
            );
            let message = format!(
                "{} rushed {} for {cost} gold.",
                city.name,
                city.production.name()
            );
            if self.is_viewer(owner) {
                self.add_event(message);
            }
            return Ok(());
        }
        let Some(citizens) = self.pop_rush_cost(&self.cities[index]) else {
            return Err(self.hurry_refusal(&self.cities[index]));
        };
        for _ in 0..citizens {
            let nation = self.reduce_city_population_of(index, None);
            self.diplomacy.remember_dead_of(nation, owner);
        }
        let needed = self.production_cost(owner, self.cities[index].production);
        let city = &mut self.cities[index];
        city.resent_whip(citizens);
        city.fill_production(needed);
        city.bought_production = true;
        self.trace.emit(
            self.turn,
            || vec![trace::Entity::City(id), trace::Entity::Civilization(owner)],
            || super::cities::observations::ProductionRushed {
                item: city.production.name().into(),
                gold: 0,
                citizens,
            },
        );
        let message = format!(
            "{} rushed {} by sacrificing {citizens} citizen{}.",
            city.name,
            city.production.name(),
            if citizens == 1 { "" } else { "s" }
        );
        if self.is_viewer(owner) {
            self.add_event(message);
        }
        Ok(())
    }

    // Conquests 0x4bc030 and 0x576010: outside shields are accepted only
    // for units and ordinary improvements. The engineers' store is separate.
    pub(in crate::sim) fn outside_shield_room(&self, city: &City) -> Option<i32> {
        if matches!(city.production, Production::Building(b) if b.data().genus != Genus::Improvement)
        {
            return None;
        }
        Some(
            self.production_cost(city.owner, city.production)
                .saturating_sub(city.shields)
                .max(0),
        )
    }

    /// Forests (0x463f1a) and disbanding (0x5caee4) mark the order even
    /// when the production box has no more room.
    pub(in crate::sim) fn add_salvaged_shields(&mut self, index: usize, amount: i32) -> i32 {
        let Some(room) = self.outside_shield_room(&self.cities[index]) else {
            return 0;
        };
        if amount <= 0 {
            return 0;
        }
        let added = room.min(amount);
        self.cities[index].bought_production = true;
        self.cities[index].shields += added;
        added
    }

    // Civilopedia TECH_Recycling. Both sale paths (0x4b43ba, 0x4c8ca6)
    // credit the production box without setting the hurry flag.
    pub(in crate::sim) fn recycling_shields(&self, city: &City, building: Building) -> i32 {
        if !self.has_tech(city.owner, Tech::RECYCLING) {
            return 0;
        }
        self.outside_shield_room(city)
            .unwrap_or(0)
            .min(self.production_cost(city.owner, Production::Building(building)) / 4)
    }

    pub(in crate::sim) fn recycle_building(&mut self, index: usize, building: Building) {
        let added = self.recycling_shields(&self.cities[index], building);
        self.cities[index].shields += added;
    }

    pub(crate) fn building_sale_price(city: &City, building: Building) -> Option<i32> {
        (!city.sold_building
            && building.data().genus == Genus::Improvement
            && city.buildings.contains(&building))
        .then_some((building.data().cost / 4).max(1))
    }

    pub(in crate::sim) fn sell_building(
        &mut self,
        owner: usize,
        id: CityId,
        building: Building,
    ) -> bool {
        let Some(index) = self
            .city_index_by_id(id)
            .filter(|&i| self.cities[i].owner == owner)
        else {
            return false;
        };
        let city = &mut self.cities[index];
        let Some(price) = Self::building_sale_price(city, building) else {
            return false;
        };
        city.buildings.retain(|&built| built != building);
        city.forget_culture_building(building);
        city.sold_building = true;
        self.ai.advisor_cache.memos().clear_connected_resources();
        self.players[owner].gold += price;
        let message = format!(
            "{} sold {} for {price} gold.",
            city.name,
            building.data().name
        );
        self.recycle_building(index, building);
        if self.is_viewer(owner) {
            self.add_event(message);
        }
        true
    }

    pub fn can_produce(&self, city: &City, target: Production) -> bool {
        match target {
            Production::Unit(kind) => self.unit_buildable(city, kind),
            Production::Building(building) => self.building_blocker(city, building).is_none(),
        }
    }

    pub(crate) fn production_successor(&self, city: &City, kind: UnitKind) -> Option<UnitKind> {
        self.buildable_unit_successor(city, kind)
    }

    /// Obsolescence for city production: a unit is only obsoleted in `city`
    /// if a successor in its upgrade chain is both unlocked for the player
    /// and has its required strategic resources connected to `city`.
    pub(in crate::sim) fn buildable_unit_successor(
        &self,
        city: &City,
        kind: UnitKind,
    ) -> Option<UnitKind> {
        self.buildable_unit_successor_with(city, kind, &mut |resource| {
            self.resource_connected_to_city(city, resource)
        })
    }

    fn buildable_unit_successor_with(
        &self,
        city: &City,
        kind: UnitKind,
        connected: &mut impl FnMut(Resource) -> bool,
    ) -> Option<UnitKind> {
        let mut next = kind.obsolete_by();
        let mut best = None;
        while let Some(candidate) = next {
            if self.unit_available(city.owner, candidate)
                && Self::unit_resources_available(candidate, connected)
            {
                best = Some(candidate);
            }
            next = candidate.obsolete_by();
        }
        best
    }

    pub(in crate::sim) fn unit_buildable(&self, city: &City, kind: UnitKind) -> bool {
        self.unit_buildable_with(city, kind, &mut |resource| {
            self.resource_connected_to_city(city, resource)
        })
    }

    fn unit_buildable_with(
        &self,
        city: &City,
        kind: UnitKind,
        connected: &mut impl FnMut(Resource) -> bool,
    ) -> bool {
        self.unit_available(city.owner, kind)
            && Self::unit_resources_available(kind, connected)
            && self
                .buildable_unit_successor_with(city, kind, connected)
                .is_none()
            && (kind.unit_class().buildable_in_any_city()
                || kind.is_aircraft()
                || self.is_port(city))
            && self.army_city_access(city, kind)
    }

    /// Armies are built only in a city with the Military Academy (Conquests
    /// BLDG flag `buildArmiesWithoutLeader`), and only while the owner is under
    /// the Army cap. Every other kind passes.
    pub(in crate::sim) fn army_city_access(&self, city: &City, kind: UnitKind) -> bool {
        kind != UnitKind::Army
            || (city.has_building(Building::MILITARY_ACADEMY) && self.army_cap_open(city.owner))
    }

    /// The subset of `kinds` the city can build, in order. Outside an advisor
    /// pass this floods the city's trade network once for all of them rather
    /// than once per unit type and resource.
    pub(in crate::sim) fn buildable_units(
        &self,
        city: &City,
        kinds: impl IntoIterator<Item = UnitKind>,
    ) -> Vec<UnitKind> {
        if self.ai.advisor_cache.active() {
            return kinds
                .into_iter()
                .filter(|&kind| self.unit_buildable(city, kind))
                .collect();
        }
        let mut connected: Option<Vec<Resource>> = None;
        let mut has = |resource: Resource| {
            connected
                .get_or_insert_with(|| self.city_connected_resources(city))
                .contains(&resource)
        };
        kinds
            .into_iter()
            .filter(|&kind| self.unit_buildable_with(city, kind, &mut has))
            .collect()
    }

    fn unit_resources_available(
        kind: UnitKind,
        connected: &mut impl FnMut(Resource) -> bool,
    ) -> bool {
        kind.required_resources().into_iter().all(connected)
    }

    pub(in crate::sim) fn resource_connected_to_city(
        &self,
        city: &City,
        resource: Resource,
    ) -> bool {
        let center = self.tile(city.x, city.y);
        if center.active_resource() == Some(resource) {
            return true;
        }
        // The early-exit search below knows nothing of imports.
        if self.ai.advisor_cache.memos_active()
            || self
                .diplomacy
                .imported_resources(city.owner)
                .contains(&resource)
        {
            return self.connected_resources(city).contains(&resource);
        }
        let mut connected = false;
        self.walk_resource_network(city, |x, y, tile, hub| {
            if self.trade_tile_counts(city.owner, x, y, tile, hub)
                && tile.active_resource() == Some(resource)
            {
                connected = true;
                return std::ops::ControlFlow::Break(());
            }
            std::ops::ControlFlow::Continue(())
        });
        connected
    }

    /// Whether the resource on a tile the trade network reached gives its
    /// owner's cities the resource: the tile is the owner's, with a road or a
    /// city, or it carries the owner's colony and a road joins it to the city.
    fn trade_tile_counts(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        tile: &crate::sim::Tile,
        hub: bool,
    ) -> bool {
        tile.owner == Some(owner) && (tile.road || hub)
            || tile.road && self.is_colony_of(x, y, owner)
    }

    /// Whether `resource` reaches the city over its trade network (Civ III
    /// domestic trade, imports included). Read-only, for views and reports.
    pub fn city_has_connected_resource(&self, city_id: CityId, resource: Resource) -> bool {
        self.city(city_id)
            .is_some_and(|city| self.resource_connected_to_city(city, resource))
    }

    /// Every resource on the city's trade network. While advisors run, the
    /// network is flooded once per city and pass instead of once per question.
    pub(in crate::sim) fn connected_resources(&self, city: &City) -> std::sync::Arc<[Resource]> {
        if !self.ai.advisor_cache.memos_active() {
            return self.city_connected_resources(city).into();
        }
        let memos = self.ai.advisor_cache.memos();
        memos.connected_resources(city.id).unwrap_or_else(|| {
            let connected: std::sync::Arc<[Resource]> = self.city_connected_resources(city).into();
            memos.remember_connected_resources(city.id, connected.clone());
            connected
        })
    }

    /// Every resource `resource_connected_to_city` would report for `city`,
    /// found with one flood of its trade network.
    fn city_connected_resources(&self, city: &City) -> Vec<Resource> {
        let (found, reached) = self.city_resource_flood(city);
        let mut found: Vec<_> = found.into_iter().map(|(resource, _)| resource).collect();
        let imports = self.diplomacy.imported_resources(city.owner);
        if !imports.is_empty()
            && self
                .capital_of(city.owner)
                .is_some_and(|capital| reached[self.map_wrap.index(capital.x, capital.y)])
        {
            for resource in imports {
                if !found.contains(&resource) {
                    found.push(resource);
                }
            }
        }
        found
    }

    /// The tiles of resources the city's trade network reaches and draws on.
    pub(in crate::sim) fn connected_resource_tiles(
        &self,
        city: &City,
    ) -> Vec<(i32, i32, Resource)> {
        let mut tiles = Vec::new();
        self.walk_resource_network(city, |x, y, tile, hub| {
            if ((x, y) == (city.x, city.y) || self.trade_tile_counts(city.owner, x, y, tile, hub))
                && let Some(resource) = tile.active_resource()
            {
                tiles.push((x, y, resource));
            }
            std::ops::ControlFlow::Continue(())
        });
        tiles
    }

    /// The resources on the city's trade network, with how many tiles of each,
    /// and the tiles the network reaches.
    pub(in crate::sim) fn city_resource_flood(
        &self,
        city: &City,
    ) -> (Vec<(Resource, i32)>, Vec<bool>) {
        let mut found: Vec<(Resource, i32)> = Vec::new();
        let reached = self.walk_resource_network(city, |x, y, tile, hub| {
            if ((x, y) == (city.x, city.y) || self.trade_tile_counts(city.owner, x, y, tile, hub))
                && let Some(resource) = tile.active_resource()
            {
                match found.iter_mut().find(|(known, _)| *known == resource) {
                    Some((_, copies)) => *copies += 1,
                    None => found.push((resource, 1)),
                }
            }
            std::ops::ControlFlow::Continue(())
        });
        (found, reached)
    }

    /// Whether its owner's trade network joins `city`, which may be a
    /// hypothetical one, to the capital. A city needs no road of its own: one
    /// beside it is enough, as when the walk starts there.
    pub(in crate::sim) fn trade_network_joins(&self, capital: &City, city: &City) -> bool {
        let walk = || -> std::sync::Arc<[bool]> {
            self.walk_resource_network(capital, |_, _, _, _| std::ops::ControlFlow::Continue(()))
                .into()
        };
        let reached = if self.ai.advisor_cache.active() {
            let memos = self.ai.advisor_cache.memos();
            memos.trade_network(capital.id).unwrap_or_else(|| {
                let reached = walk();
                memos.remember_trade_network(capital.id, reached.clone());
                reached
            })
        } else {
            walk()
        };
        std::iter::once((city.x, city.y))
            .chain(self.map_wrap.eight_way_neighbors(city.x, city.y))
            .any(|(x, y)| reached[self.map_wrap.index(x, y)])
    }

    /// Breadth-first walk of a city's trade network, as its owner sees it
    /// (`0x58a680`): roads on any land but that of a nation at war with the
    /// owner, jumping between Harbors on water its trade may cross (see
    /// `harbor_network`) and between Airports on explored tiles. Cities of
    /// nations not at war with it are links too. `visit` gets each reached
    /// tile, whether one of the owner's cities stands on it, and may stop the
    /// walk early. Returns the tiles reached so far, indexed by
    /// `map_wrap.index`.
    fn walk_resource_network(
        &self,
        city: &City,
        mut visit: impl FnMut(i32, i32, &crate::sim::Tile, bool) -> std::ops::ControlFlow<()>,
    ) -> Vec<bool> {
        // A walk asks about the same few nations at every tile: look each up
        // in the treaty table once.
        let known: [std::cell::Cell<Option<bool>>; PLAYER_SLOTS] =
            std::array::from_fn(|_| std::cell::Cell::new(None));
        let open = |other: usize| match known.get(other) {
            Some(slot) => slot.get().unwrap_or_else(|| {
                let answer = !self.trade_closed(city.owner, other);
                slot.set(Some(answer));
                answer
            }),
            None => !self.trade_closed(city.owner, other),
        };
        // Which city stands on each tile. City tiles are unique; filling in
        // reverse keeps the first of the list should two ever share one.
        const NO_CITY: u32 = u32::MAX;
        let mut city_on = vec![NO_CITY; self.tiles.len()];
        for (slot, other) in self.cities.iter().enumerate().rev() {
            city_on[self.map_wrap.index(other.x, other.y)] = slot as u32;
        }
        let mut reached = vec![false; self.tiles.len()];
        let mut queue = std::collections::VecDeque::new();
        reached[self.map_wrap.index(city.x, city.y)] = true;
        queue.push_back((city.x, city.y));

        // Harbor links depend on which water bodies the owner may cross.
        // Label it on the first Harbor reached; expand each body once.
        let mut harbor_water: Option<std::sync::Arc<[Option<u32>]>> = None;
        let mut expanded_water: Vec<u32> = Vec::new();
        let mut air_network_expanded = false;
        while let Some((x, y)) = queue.pop_front() {
            let here = self.map_wrap.index(x, y);
            let hub = self
                .cities
                .get(city_on[here] as usize)
                .filter(|candidate| open(candidate.owner));
            let own = hub.is_some_and(|hub| hub.owner == city.owner);
            if visit(x, y, &self.tiles[here], own).is_break() {
                break;
            }
            if let Some(hub) = hub {
                if hub.has_building(Building::HARBOR) {
                    let labels =
                        harbor_water.get_or_insert_with(|| self.trade_water_labels(city.owner));
                    for body in self.harbor_water_labels_beside(labels, hub.x, hub.y) {
                        if expanded_water.contains(&body) {
                            continue;
                        }
                        expanded_water.push(body);
                        for peer in self.cities.iter().filter(|peer| {
                            open(peer.owner)
                                && peer.has_building(Building::HARBOR)
                                && self.map_wrap.eight_way_neighbors(peer.x, peer.y).any(
                                    |(nx, ny)| labels[self.map_wrap.index(nx, ny)] == Some(body),
                                )
                        }) {
                            let idx = self.map_wrap.index(peer.x, peer.y);
                            if !reached[idx] {
                                reached[idx] = true;
                                queue.push_back((peer.x, peer.y));
                            }
                        }
                    }
                }
                if !air_network_expanded && hub.has_building(Building::AIRPORT) {
                    air_network_expanded = true;
                    for peer in self.cities.iter().filter(|peer| {
                        open(peer.owner)
                            && peer.has_building(Building::AIRPORT)
                            && self.tile(peer.x, peer.y).known_by[city.owner]
                    }) {
                        let idx = self.map_wrap.index(peer.x, peer.y);
                        if !reached[idx] {
                            reached[idx] = true;
                            queue.push_back((peer.x, peer.y));
                        }
                    }
                }
            }
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let index = self.map_wrap.index(nx, ny);
                let next = &self.tiles[index];
                if next.road && !reached[index] && next.owner.is_none_or(&open) {
                    reached[index] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
        reached
    }

    pub(in crate::sim) fn building_requirement_met(
        &self,
        city: &City,
        requirement: Requirement,
        present: bool,
        granted: Option<Tech>,
    ) -> bool {
        let nearby = || {
            std::iter::once(self.tile(city.x, city.y)).chain(
                self.map_wrap
                    .eight_way_neighbors(city.x, city.y)
                    .map(|(x, y)| self.tile(x, y)),
            )
        };
        let matches = match requirement {
            Requirement::Tech(id) => {
                granted == Some(Tech(id)) || self.has_tech(city.owner, Tech(id))
            }
            Requirement::Improvement(id) => city.buildings.contains(&Building(id)),
            Requirement::River => nearby().any(|tile| tile.river),
            Requirement::FreshWater => self.has_fresh_water(city.x, city.y),
            Requirement::Sea => nearby()
                .any(|tile| matches!(tile.terrain, Terrain::Coast | Terrain::Sea | Terrain::Ocean)),
            Requirement::Water => nearby().any(|tile| tile.terrain.is_water()),
            Requirement::MinSize(size) => city.size >= size,
            // 0x576b99: half the map size's optimal number, rounded down.
            Requirement::OwnerHalfOptimalCities => {
                self.cities_owned_by(city.owner).count() as i32 >= self.half_optimal_cities()
            }
            Requirement::Government(index) => self.players[city.owner].government.0 == index,
            Requirement::OwnerBuildingCount(id, count) => {
                self.cities
                    .iter()
                    .filter(|other| other.owner == city.owner && other.has_building(Building(id)))
                    .count()
                    >= count
            }
            Requirement::OwnerArmyCount(count) => {
                self.units
                    .iter()
                    .filter(|unit| unit.owner == city.owner && unit.kind == UnitKind::Army)
                    .count()
                    >= count
            }
            Requirement::OwnerArmyVictory => self.players[city.owner].leadership.won_with_army,
            // Civ III: a resource requirement is met by a resource connected to
            // the city, the same test units use, not only by one in its radius.
            Requirement::Resource(id) => requirement_resource(id)
                .is_some_and(|resource| self.resource_connected_to_city(city, resource)),
            Requirement::ResourceInCityRadius(id) => {
                requirement_resource(id).is_some_and(|resource| {
                    self.resource_visible_to(city.owner, resource)
                        && self
                            .map_city_radius(city)
                            .any(|(_, _, x, y)| self.tile(x, y).active_resource() == Some(resource))
                })
            }
        };
        matches == present
    }

    pub(in crate::sim) fn building_is_obsolete(
        &self,
        city: &City,
        building: Building,
        granted: Option<Tech>,
    ) -> bool {
        // Selected BLDG entries expire when the owner learns the
        // obsoleting advance. Forecasts may grant it one turn early.
        if crate::rules::native::building_rule(building.0).is_some_and(|r| r.selected_obsolescence)
        {
            return building
                .data()
                .obsolete
                .iter()
                .find_map(|&(condition, present)| match condition {
                    Requirement::Tech(index) if present => Tech::from_index(index),
                    _ => None,
                })
                .is_some_and(|advance| {
                    granted == Some(advance) || self.has_tech(city.owner, advance)
                });
        }
        building
            .data()
            .obsolete
            .iter()
            .any(|&(requirement, present)| {
                self.building_requirement_met(city, requirement, present, granted)
            })
    }

    /// Apollo and the ship parts are left out of a campaign without a space race.
    pub(in crate::sim) fn building_excluded(&self, building: Building) -> bool {
        (building == Building::APOLLO_PROGRAM || spaceship_part(building).is_some())
            && !self.victory_enabled(crate::rules::engine_rules::VictoryCondition::SpaceRace)
    }

    pub(crate) fn building_blocker(&self, city: &City, building: Building) -> Option<String> {
        self.building_blocker_with_tech(city, building, None)
    }

    pub(in crate::sim) fn building_blocker_with_tech(
        &self,
        city: &City,
        building: Building,
        granted: Option<Tech>,
    ) -> Option<String> {
        let data = building.data();
        if self.building_excluded(building) {
            return Some("The space race is off".into());
        }
        if city.buildings.contains(&building) {
            return Some("Built".into());
        }
        if self.players[city.owner].mobilized && !built_in_wartime(building) {
            return Some("Mobilized for war".into());
        }
        if data.genus == Genus::GreatWonder && self.completed_wonders.contains(&building) {
            return Some("Wonder already completed".into());
        }
        if data.genus == Genus::SmallWonder
            && self
                .cities
                .iter()
                .any(|other| other.owner == city.owner && other.has_building(building))
        {
            return Some("Small Wonder already completed by this civilization".into());
        }
        if let Some((part, limit)) = spaceship_part(building) {
            if !self.has_apollo(city.owner) {
                return Some("Needs the Apollo Program".into());
            }
            if city.owner == BARBARIANS || self.space_race.ship(city.owner).built[part] >= limit {
                return Some("Spaceship part unavailable".into());
            }
        }
        let met = |&(requirement, present)| {
            self.building_requirement_met(city, requirement, present, granted)
        };
        if let Some(&(requirement, _)) = data.obsolete.iter().find(|&req| met(req)) {
            return Some(format!("Obsolete with {}", requirement_name(requirement)));
        }
        data.requirements
            .iter()
            .find(|&req| !met(req))
            .map(|&(requirement, present)| {
                let name = requirement_name(requirement);
                if present {
                    format!("Needs {name}")
                } else {
                    format!("Blocked by {name}")
                }
            })
    }

    pub(in crate::sim) fn finish_building(
        &mut self,
        city_id: CityId,
        owner: usize,
        building: Building,
        shields: i32,
    ) {
        match building.data().genus {
            Genus::Convert => {
                self.players[owner].gold += self.wealth_gold(owner, shields);
                return;
            }
            Genus::Special => {
                if let Some((part, _)) = spaceship_part(building) {
                    self.complete_space_part(owner, part);
                }
                return;
            }
            Genus::GreatWonder => self.completed_wonders.push(building),
            Genus::SmallWonder => {
                for city in self.cities.iter_mut().filter(|city| city.owner == owner) {
                    city.buildings.retain(|&built| built != building);
                    city.forget_culture_building(building);
                }
            }
            Genus::Improvement => {}
        }
        let city = self
            .cities
            .iter_mut()
            .find(|city| city.id == city_id)
            .unwrap();
        city.buildings.push(building);
        city.record_culture_building(building, owner, self.year);
        self.ai.advisor_cache.memos().clear_connected_resources();
        if building == Building::GREAT_LIBRARY {
            self.apply_great_library(owner);
        }
        self.wonder_gifts.start(building, self.turn);
        if building == Building::THEORY_OF_EVOLUTION {
            self.grant_current_advance(owner);
            self.grant_current_advance(owner);
        }
        if building.data().genus == Genus::GreatWonder {
            self.wonder_completed(city_id, owner, building);
            self.golden_age_from_wonders(owner);
        }
    }
}

fn requirement_name(requirement: Requirement) -> String {
    match requirement {
        Requirement::Tech(id) => Tech(id).name().into(),
        Requirement::Improvement(id) => Building(id).data().name.into(),
        Requirement::River => "a nearby river".into(),
        Requirement::FreshWater => "fresh water".into(),
        Requirement::Sea => "a sea coast".into(),
        Requirement::Water => "nearby sea or lake".into(),
        Requirement::MinSize(size) => format!("city size {size}"),
        Requirement::OwnerHalfOptimalCities => "more cities".into(),
        Requirement::Government(index) => Government(index).name().into(),
        Requirement::OwnerArmyCount(count) => format!("{count} armies"),
        Requirement::OwnerArmyVictory => "a victorious Army".into(),
        Requirement::OwnerBuildingCount(id, count) => {
            format!("{count} {} buildings", Building(id).data().name)
        }
        Requirement::ResourceInCityRadius(id) => format!(
            "{} in the city radius",
            requirement_resource(id).map_or("resource", |resource| resource.name())
        ),
        Requirement::Resource(id) => format!(
            "{} connected to the city",
            requirement_resource(id).map_or_else(
                || "resource".to_owned(),
                |resource| resource.name().to_owned()
            )
        ),
    }
}

/// Whether a mobilized nation may build it (`0x576bd6`): what conquests.biq
/// BLDG marks `militaryInstallation`, Wealth, the United Nations and the
/// spaceship parts.
fn built_in_wartime(building: Building) -> bool {
    MILITARY_INSTALLATIONS.contains(&building)
        || matches!(building, Building::COINAGE | Building::UNITED_NATIONS)
        || spaceship_part(building).is_some()
}

const MILITARY_INSTALLATIONS: [Building; 19] = [
    Building::BARRACKS,
    Building::CITY_WALLS,
    Building::SAM_BATTERY,
    Building::COASTAL_DEFENSE,
    Building::HARBOR,
    Building::AIRPORT,
    Building::CIVIL_DEFENSE,
    Building::GREAT_WALL,
    Building::SUN_TZUS_WAR_ACADEMY,
    Building::LEONARDOS_WORKSHOP,
    Building::MANHATTAN_PROJECT,
    Building::STATUE_OF_ZEUS,
    Building::KNIGHTS_TEMPLAR,
    Building::INTERNET,
    Building::MILITARY_ACADEMY,
    Building::PENTAGON,
    Building::SDI_DEFENSE,
    Building::INTELLIGENCE_AGENCY,
    Building::BATTLEFIELD_MEDICINE,
];

pub(in crate::sim) fn spaceship_part(building: Building) -> Option<(usize, usize)> {
    spaceship::SPACE_PART_PROJECTS
        .iter()
        .enumerate()
        .find_map(|(part, &(project, limit))| (project == building).then_some((part, limit)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Command;

    use crate::sim::HUMAN;

    fn building(name: &str) -> Building {
        Building::all()
            .find(|building| building.data().name == name)
            .unwrap()
    }

    #[test]
    fn researched_building_completes_and_unlocks_its_successor() {
        assert_eq!(Building::all().count(), 83);
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let settler = game
            .units
            .iter()
            .find(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Settler)
            .unwrap()
            .clone();
        assert!(game.apply(Command::FoundCity(settler.unit_id())));
        let id = game.cities[0].id;
        let library = building("Library");
        let university = Production::Building(building("University"));
        let target = Production::Building(library);
        assert!(!game.apply(Command::Produce(id, target)));
        game.discover(HUMAN, Tech::LITERATURE);
        game.discover(HUMAN, Tech::EDUCATION);
        assert!(!game.can_produce(&game.cities[0], university));
        assert!(game.apply(Command::Produce(id, target)));
        game.cities[0].shields = target.cost();
        let units = game.units.len();
        game.process_cities();
        assert_eq!(game.units.len(), units);
        assert!(game.cities[0].buildings.contains(&library));
        // Library raises science. The Palace leaves tax revenue unchanged.
        assert_eq!(game.city_trade(&game.cities[0], 10), [9, 4, 0]);
        assert_eq!(game.building_upkeep(&game.cities[0]), library.data().upkeep);
        assert!(!game.can_produce(&game.cities[0], target));
        assert!(game.apply(Command::Produce(id, university)));
    }

    #[test]
    fn strategic_resource_requirements_need_a_connected_resource() {
        let map = crate::test_support::seeded_map();
        let (x, y) = map.starts[0];
        let mut game = Simulation::new(map);
        game.create_city(HUMAN, x, y);
        let neighbors: Vec<_> = game.map_wrap.eight_way_neighbors(x, y).collect();
        for &(nx, ny) in &neighbors {
            let tile = game.tile_mut(nx, ny);
            tile.terrain = Terrain::Plains;
            tile.resource = None;
        }
        for name in ["Industrialization", "Mathematics"] {
            game.discover(HUMAN, Tech::all().find(|tech| tech.name() == name).unwrap());
        }
        let factory = building("Factory");
        let zeus = building("Statue of Zeus");
        let blocked =
            |game: &Simulation, building| game.building_blocker(&game.cities[0], building);
        // Civ III: a Factory needs Iron and the Statue of Zeus needs Ivory.
        assert!(blocked(&game, factory).is_some());
        assert!(blocked(&game, zeus).is_some());
        // The resource counts once its tile is owned and road-connected.
        let (ix, iy) = neighbors[0];
        {
            let tile = game.tile_mut(ix, iy);
            tile.terrain = Terrain::Hills;
            tile.resource = Some(Resource::Iron);
            tile.owner = Some(HUMAN);
        }
        assert!(blocked(&game, factory).is_some());
        game.tile_mut(ix, iy).road = true;
        assert!(blocked(&game, factory).is_none());
        // One resource does not satisfy the other building's requirement.
        assert!(blocked(&game, zeus).is_some());
        let (vx, vy) = neighbors[1];
        {
            let tile = game.tile_mut(vx, vy);
            tile.resource = Some(Resource::Ivory);
            tile.owner = Some(HUMAN);
            tile.road = true;
        }
        assert!(blocked(&game, zeus).is_none());
    }

    #[test]
    fn coastal_and_aqueduct_requirements_distinguish_lakes_sea_and_rivers() {
        let map = crate::test_support::seeded_map();
        let (x, y) = map.starts[0];
        let mut game = Simulation::new(map);
        game.create_city(HUMAN, x, y);
        let adjacent: Vec<_> = game.map_wrap.eight_way_neighbors(x, y).collect();
        for (nx, ny) in std::iter::once((x, y)).chain(adjacent.iter().copied()) {
            let tile = game.tile_mut(nx, ny);
            tile.terrain = Terrain::Plains;
            tile.river = false;
        }
        for name in ["Map Making", "Construction"] {
            game.discover(HUMAN, Tech::all().find(|tech| tech.name() == name).unwrap());
        }
        let harbor = building("Harbor");
        let aqueduct = building("Aqueduct");
        // A diagonal Civ III neighbor also satisfies city-local terrain rules.
        let (nx, ny) = adjacent[1];
        assert!(game.building_blocker(&game.cities[0], aqueduct).is_none());
        game.tile_mut(nx, ny).terrain = Terrain::Lake;
        game.tile_mut(x, y).river = true;
        assert_eq!(
            game.building_blocker(&game.cities[0], harbor).as_deref(),
            Some("Needs a sea coast")
        );
        // A city beside fresh water never needs an Aqueduct (Civ III).
        assert!(game.building_blocker(&game.cities[0], aqueduct).is_some());
        game.tile_mut(nx, ny).terrain = Terrain::Sea;
        assert!(game.building_blocker(&game.cities[0], harbor).is_none());
        assert!(game.building_blocker(&game.cities[0], aqueduct).is_some());
    }

    #[test]
    fn batch_unit_choices_match_individual_production_checks() {
        let check = |game: &Simulation| {
            let city = &game.cities[0];
            let expected: Vec<_> = UnitKind::all()
                .filter(|&kind| game.can_produce(city, Production::Unit(kind)))
                .collect();
            assert_eq!(game.buildable_units(city, UnitKind::all()), expected);
        };
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].buildings.push(Building::MILITARY_ACADEMY);
        check(&game); // Army cap closed.
        for x in [4, 12, 28] {
            game.create_city(HUMAN, x, 36);
        }
        game.tile_mut(11, 20).terrain = Terrain::Coast;
        for name in ["Map Making", "Iron Working", "Feudalism"] {
            game.discover(HUMAN, Tech::all().find(|tech| tech.name() == name).unwrap());
        }
        check(&game);
        // Imported iron can unlock a successor and obsolete its predecessor.
        game.add_deal(crate::sim::diplomacy::deals::Deal {
            parties: (HUMAN, 1),
            resources: [Vec::new(), vec![Resource::Iron]],
            started: game.turn,
            ..Default::default()
        });
        assert!(game.resource_connected_to_city(&game.cities[0], Resource::Iron));
        check(&game);
    }

    #[test]
    fn added_unit_resource_requirements_need_owned_road_connected_resources() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        let city = game.cities[0].clone();
        assert!(!Simulation::unit_resources_available(
            UnitKind::Privateer,
            &mut |resource| game.resource_connected_to_city(&city, resource)
        ));
        let (iron_x, iron_y) = game.map_wrap.offset(city.x, city.y, 1, 0).unwrap();
        let iron = game.tile_mut(iron_x, iron_y);
        iron.terrain = Terrain::Hills;
        iron.resource = Some(Resource::Iron);
        iron.owner = Some(HUMAN);
        iron.road = true;
        let (salt_x, salt_y) = game.map_wrap.offset(city.x, city.y, -1, 0).unwrap();
        let salt = game.tile_mut(salt_x, salt_y);
        salt.terrain = Terrain::Desert;
        salt.resource = Some(Resource::Saltpeter);
        salt.owner = Some(HUMAN);
        salt.road = true;
        assert!(Simulation::unit_resources_available(
            UnitKind::Privateer,
            &mut |resource| game.resource_connected_to_city(&city, resource)
        ));
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_wonder_catalog_uses_small_wonder_uniqueness_for_apollo_and_sdi() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        game.create_city(HUMAN, 20, 20);
        assert_eq!(Building::all().count(), 83);
        assert_eq!(Building::APOLLO_PROGRAM.data().genus, Genus::SmallWonder);
        assert_eq!(Building::SDI_DEFENSE.data().genus, Genus::SmallWonder);
        game.cities[0].buildings.push(Building::APOLLO_PROGRAM);
        assert_eq!(
            game.building_blocker(&game.cities[1], Building::APOLLO_PROGRAM)
                .as_deref(),
            Some("Small Wonder already completed by this civilization")
        );
    }

    #[test]
    fn missing_conquests_culture_wonders_use_appended_catalog_ids_and_source_requirements() {
        assert_eq!(Building::SISTINE_CHAPEL.data().name, "Sistine Chapel");
        assert_eq!(Building::SISTINE_CHAPEL.data().cost, 600);
        assert_eq!(Building::SISTINE_CHAPEL.data().genus, Genus::GreatWonder);
        assert!(
            Building::SISTINE_CHAPEL
                .data()
                .requirements
                .contains(&(Requirement::Tech(Tech::THEOLOGY.0), true))
        );

        assert_eq!(Building::KNIGHTS_TEMPLAR.data().name, "Knights Templar");
        assert_eq!(Building::KNIGHTS_TEMPLAR.data().cost, 300);
        assert_eq!(Building::KNIGHTS_TEMPLAR.data().genus, Genus::GreatWonder);
        assert!(
            Building::KNIGHTS_TEMPLAR
                .data()
                .requirements
                .contains(&(Requirement::Tech(Tech::CHIVALRY.0), true))
        );
        assert!(
            Building::KNIGHTS_TEMPLAR
                .data()
                .obsolete
                .contains(&(Requirement::Tech(Tech::STEAM_POWER.0), true))
        );
    }

    #[test]
    fn great_wonder_cannot_finish_in_two_cities() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let starts = crate::test_support::seeded_map().starts;
        let wonder = building("Pyramids");
        let target = Production::Building(wonder);
        for (owner, (x, y)) in starts.into_iter().take(2).enumerate() {
            game.create_city(owner, x, y);
            for &(requirement, present) in wonder.data().requirements {
                if let Requirement::Tech(id) = requirement
                    && present
                {
                    game.discover(owner, Tech(id));
                }
            }
            let id = game.cities[owner].id;
            assert!(game.change_production(id, target));
            game.cities[owner].shields = target.cost();
        }
        game.process_cities();
        assert_eq!(
            game.cities
                .iter()
                .filter(|city| city.buildings.contains(&wonder))
                .count(),
            1
        );
        assert!(!game.can_produce(&game.cities[1], target));
    }
}

#[cfg(test)]
mod transaction_tests {
    use super::*;
    use crate::sim::Command;

    use crate::sim::HUMAN;

    #[test]
    fn foreign_nationality_preserves_rush_cost_and_command_effects() {
        let mut domestic = Simulation::new(crate::test_support::seeded_map());
        domestic.players[HUMAN].government = Government::MONARCHY;
        domestic.create_city(HUMAN, 24, 15);
        domestic.turn += 1;
        let id = domestic.cities[0].id;
        let expected_cost = domestic
            .rush_cost(&domestic.cities[0])
            .expect("rushable domestic fixture");
        domestic.players[HUMAN].gold = expected_cost + 17;
        let mut foreign = domestic.clone();
        foreign.cities[0].foreign_citizens = vec![(1, 1)];
        assert_eq!(foreign.rush_cost(&foreign.cities[0]), Some(expected_cost));
        for game in [&mut domestic, &mut foreign] {
            assert!(game.apply(Command::RushProduction(id)));
            assert_eq!(game.cities[0].shields, game.cities[0].production.cost());
            assert!(game.cities[0].bought_production);
            assert_eq!(game.players[HUMAN].gold, 17);
            assert!(
                !game.apply(Command::RushProduction(id)),
                "nothing is left to pay for"
            );
        }
    }

    #[test]
    fn rush_fills_shield_stock_at_reference_prices() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for (_, _, x, y) in Simulation::city_radius_at(24, 15) {
            let tile = game.tile_mut(x, y);
            tile.terrain = Terrain::Grassland;
            tile.road = true;
            tile.river = true;
            tile.irrigation = true;
        }
        game.tile_mut(24, 15).terrain = Terrain::Grassland;
        game.players[HUMAN].government = Government::MONARCHY;
        game.create_city(HUMAN, 24, 15);
        let id = game.cities[0].id;
        // The turn it is founded, too.
        assert_eq!(game.rush_cost(&game.cities[0]), Some(80));
        game.players[HUMAN].gold = 79;
        assert!(!game.apply(Command::RushProduction(id)));
        assert_eq!(game.cities[0].shields, 0);

        game.players[HUMAN].known.push(Tech::POTTERY);
        assert!(game.apply(Command::Produce(
            id,
            Production::Building(Building::GRANARY)
        )));
        let price = Building::GRANARY.data().cost * 8;
        assert_eq!(game.rush_cost(&game.cities[0]), Some(price));
        game.players[HUMAN].gold = price;
        assert!(game.apply(Command::RushProduction(id)));
        assert_eq!(game.players[HUMAN].gold, 0);
        assert!(!game.cities[0].has_building(Building::GRANARY));
        assert!(!game.apply(Command::RushProduction(id)));
        game.process_cities();
        assert!(game.cities[0].has_building(Building::GRANARY));
        assert!(game.apply(Command::Produce(id, Production::Unit(UnitKind::Warrior))));
    }

    /// The audit's worked example, with a dearer unit for its improvement so
    /// that our own penalty for changing category stays out of it.
    #[test]
    fn a_new_city_may_hurry_and_hurry_again_what_it_switches_to() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.players[HUMAN].government = Government::REPUBLIC;
        game.players[HUMAN].known = vec![Tech::WARRIOR_CODE];
        game.create_city(HUMAN, 24, 15);
        game.players[HUMAN].gold = 1_000;
        let id = game.cities[0].id;
        game.cities[0].production = Production::Unit(UnitKind::Warrior);
        assert!(game.apply(Command::RushProduction(id)));
        assert_eq!(game.players[HUMAN].gold, 1_000 - 80);
        let dearer = UnitKind::all()
            .find(|&kind| {
                let target = Production::Unit(kind);
                kind.stats().pop_cost == 0
                    && game.production_cost(HUMAN, target) >= 20
                    && game.can_produce(&game.cities[0], target)
            })
            .expect("a dearer unit");
        assert!(game.apply(Command::Produce(id, Production::Unit(dearer))));
        assert_eq!(game.cities[0].shields, 10, "what was paid for stays");
        let rest = game.production_cost(HUMAN, Production::Unit(dearer)) - 10;
        assert!(game.apply(Command::RushProduction(id)));
        assert_eq!(game.players[HUMAN].gold, 1_000 - 80 - 4 * rest);
        assert!(!game.apply(Command::RushProduction(id)));
        assert_eq!(
            game.hurry_refusal(&game.cities[0]),
            Some(HurryRefusal::NotNecessary)
        );
    }

    /// A hurried city's stock cannot go into a wonder, the Palace or a
    /// spaceship part until something is finished.
    #[test]
    fn a_hurried_city_cannot_switch_to_a_wonder() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.players[HUMAN].government = Government::REPUBLIC;
        game.players[HUMAN].known = Tech::all().collect();
        game.players[HUMAN].gold = 1_000;
        game.create_city(HUMAN, 24, 15);
        game.create_city(HUMAN, 30, 15);
        let id = game.cities[1].id;
        let small_wonder = Building::all()
            .find(|&building| {
                building.data().genus == Genus::SmallWonder
                    && game.can_produce(&game.cities[1], Production::Building(building))
            })
            .expect("a Small Wonder");
        let wonders = [Building::PYRAMIDS, small_wonder].map(Production::Building);
        let open = |game: &Simulation| {
            wonders.map(|wonder| game.can_change_production(&game.cities[1], wonder))
        };
        game.cities[1].production = Production::Building(Building::BARRACKS);
        assert_eq!(open(&game), [true, true]);
        assert!(game.apply(Command::RushProduction(id)));
        assert_eq!(open(&game), [false, false]);
        for other in [Building::TEMPLE, Building::COINAGE] {
            assert!(game.can_change_production(&game.cities[1], Production::Building(other)));
        }
        // With next to nothing in stock there is nothing to protect.
        let mut spent = game.clone();
        spent.cities[1].shields = 1;
        assert_eq!(open(&spent), [true, true]);
        game.process_cities();
        assert_eq!(game.cities[1].shields, 0, "the Barracks are finished");
        game.cities[1].shields = 50;
        assert_eq!(open(&game), [true, true]);
    }

    /// Each refused hurry names Civ III's reason (`script.txt` `HURRY_*`).
    #[test]
    fn a_refused_hurry_says_why() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for (_, _, x, y) in Simulation::city_radius_at(24, 15) {
            game.tile_mut(x, y).terrain = Terrain::Grassland;
        }
        game.players[HUMAN].government = Government::MONARCHY;
        game.create_city(HUMAN, 24, 15);
        let refusal = |game: &Simulation| game.hurry_refusal(&game.cities[0]);
        game.players[HUMAN].gold = 0;
        let cost = game.rush_cost(&game.cities[0]).unwrap();
        assert_eq!(refusal(&game), Some(HurryRefusal::NotEnoughGold(cost)));
        game.players[HUMAN].gold = cost;
        assert_eq!(refusal(&game), None);

        let needed = game.production_cost(HUMAN, game.cities[0].production);
        game.cities[0].shields = needed;
        assert_eq!(refusal(&game), Some(HurryRefusal::NotNecessary));
        game.cities[0].shields = 0;

        game.players[HUMAN].government = Government::during_revolution();
        assert_eq!(refusal(&game), Some(HurryRefusal::Revolt));
        game.players[HUMAN].government = Government::DESPOTISM;
        // A size-1 city has no citizen to give.
        assert_eq!(refusal(&game), Some(HurryRefusal::NotEnoughPeople));
    }

    #[test]
    fn recycling_returns_a_quarter_of_the_owners_cost_without_marking_the_order() {
        let mut game = Simulation::empty_grassland_world();
        game.create_city(HUMAN, 10, 20);
        let building = Building::BARRACKS;
        let id = game.cities[0].id;
        game.cities[0].buildings.push(building);
        game.cities[0].production = Production::Unit(UnitKind::Settler);
        assert_eq!(game.recycling_shields(&game.cities[0], building), 0);
        game.players[HUMAN].known.push(Tech::RECYCLING);
        let refund = game.production_cost(HUMAN, Production::Building(building)) / 4;
        assert!(refund > 0);
        assert!(game.sell_building(HUMAN, id, building));
        assert_eq!(game.cities[0].shields, refund);
        assert!(!game.cities[0].bought_production);
        game.cities[0].shields = game.production_cost(HUMAN, game.cities[0].production) - 1;
        assert_eq!(game.recycling_shields(&game.cities[0], building), 1);
    }

    #[test]
    fn only_regular_buildings_can_be_sold_and_only_one_per_turn() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for (_, _, x, y) in Simulation::city_radius_at(10, 20) {
            game.tile_mut(x, y).terrain = Terrain::Grassland;
        }
        game.create_city(HUMAN, 10, 20);
        let id = game.cities[0].id;
        game.cities[0]
            .buildings
            .extend([Building::GRANARY, Building::TEMPLE]);
        let gold = game.players[HUMAN].gold;
        assert!(!game.apply(Command::SellBuilding(id, Building::PALACE)));
        assert!(game.apply(Command::SellBuilding(id, Building::TEMPLE)));
        assert!(!game.cities[0].has_building(Building::TEMPLE));
        assert_eq!(
            game.players[HUMAN].gold,
            gold + Building::TEMPLE.data().cost / 4
        );
        assert!(!game.apply(Command::SellBuilding(id, Building::GRANARY)));
        game.process_cities();
        assert!(game.apply(Command::SellBuilding(id, Building::GRANARY)));
    }

    #[test]
    fn unit_obsolescence_requires_successor_resources() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.tile_mut(10, 20).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 10, 20);
        game.players[HUMAN].known.extend([
            Tech::MOTORIZED_TRANSPORTATION,
            Tech::SYNTHETIC_FIBERS,
            Tech::REFINING,
            Tech::REPLACEABLE_PARTS,
            Tech::ROCKETRY,
        ]);
        let neighbors: Vec<_> = game.map_wrap.eight_way_neighbors(10, 20).collect();
        for &(x, y) in &neighbors[..3] {
            let tile = game.tile_mut(x, y);
            tile.owner = Some(HUMAN);
            tile.road = true;
        }
        game.tile_mut(neighbors[0].0, neighbors[0].1).terrain = Terrain::Desert;
        game.tile_mut(neighbors[0].0, neighbors[0].1).resource = Some(Resource::Oil);
        game.tile_mut(neighbors[1].0, neighbors[1].1).terrain = Terrain::Jungle;
        game.tile_mut(neighbors[1].0, neighbors[1].1).resource = Some(Resource::Rubber);

        // Without Aluminum, Modern Armor is unbuildable so Tank must remain buildable.
        assert!(game.unit_buildable(&game.cities[0], UnitKind::Tank));
        assert!(!game.unit_buildable(&game.cities[0], UnitKind::ModernArmor));

        // Connecting Aluminum unlocks Modern Armor and obsoletes Tank.
        game.tile_mut(neighbors[2].0, neighbors[2].1).terrain = Terrain::Hills;
        game.tile_mut(neighbors[2].0, neighbors[2].1).resource = Some(Resource::Aluminum);
        assert!(game.unit_buildable(&game.cities[0], UnitKind::ModernArmor));
        assert!(!game.unit_buildable(&game.cities[0], UnitKind::Tank));
    }

    #[test]
    fn harbor_and_airport_share_strategic_resources_across_water() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.tile_mut(10, 20).terrain = Terrain::Grassland;
        game.tile_mut(30, 20).terrain = Terrain::Desert;
        game.create_city(HUMAN, 10, 20);
        game.create_city(HUMAN, 30, 20);
        game.players[HUMAN].known.push(Tech::REFINING);
        game.tile_mut(30, 20).resource = Some(Resource::Oil);
        // Two one-tile islands in an open ocean.
        for index in 0..game.tiles.len() {
            if ![(10, 20), (30, 20)].contains(&game.map_wrap.position(index)) {
                game.tiles[index].terrain = Terrain::Ocean;
                game.tiles[index].road = false;
            }
            game.tiles[index].known_by.set(HUMAN, true);
        }

        // Separate landmasses with no port or airport cannot share Oil.
        assert!(!game.resource_connected_to_city(&game.cities[0], Resource::Oil));

        // Connecting both cities with Harbors shares Oil across water, once
        // the owner may cross ocean (Navigation; see harbor_network).
        game.players[HUMAN].known.push(Tech::NAVIGATION);
        game.cities[0].buildings.push(Building::HARBOR);
        game.cities[1].buildings.push(Building::HARBOR);
        assert!(game.resource_connected_to_city(&game.cities[0], Resource::Oil));

        // Replacing ports with Airports also shares Oil.
        game.cities[0].buildings.clear();
        game.cities[1].buildings.clear();
        game.cities[0].buildings.push(Building::AIRPORT);
        game.cities[1].buildings.push(Building::AIRPORT);
        assert!(game.resource_connected_to_city(&game.cities[0], Resource::Oil));
    }

    #[test]
    fn civil_defense_and_commercial_dock_follow_the_civ3_pedia() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        game.players[HUMAN].known = Tech::all().collect();
        let civil = Building::CIVIL_DEFENSE;
        assert_eq!(
            game.building_blocker(&game.cities[0], civil).as_deref(),
            Some("Needs Barracks")
        );
        game.cities[0].buildings.push(Building::BARRACKS);
        assert_eq!(game.building_blocker(&game.cities[0], civil), None);
        let dock = Building::COMMERCIAL_DOCK;
        assert_ne!(
            game.building_blocker(&game.cities[0], dock).as_deref(),
            None
        );
        assert_eq!(crate::rules::native::settlement_defense(3, false, true), 50);
        let mut water = game.tile(11, 20).clone();
        water.terrain = Terrain::Coast;
        let commerce = |game: &Simulation| {
            game.ruleset_city_tile_yields(
                &game.cities[0],
                (11, 20),
                &water,
                false,
                None,
                crate::sim::Government::MONARCHY,
            )
            .2
        };
        let before = commerce(&game);
        game.cities[0].buildings.push(dock);
        assert_eq!(commerce(&game), before + 1);
    }

    #[test]
    fn spaceship_parts_need_apollo_and_connected_strategic_resources() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        game.players[HUMAN].known = Tech::all().collect();
        let casing = Building::SS_EXTERIOR_CASING;
        assert_eq!(
            game.building_blocker(&game.cities[0], casing).as_deref(),
            Some("Needs the Apollo Program")
        );
        game.cities[0].buildings.push(Building::APOLLO_PROGRAM);
        assert!(
            game.building_blocker(&game.cities[0], casing)
                .is_some_and(|reason| reason.contains("connected to the city"))
        );
        // Each of the ten parts has its own record; none repeats.
        let parts: std::collections::BTreeSet<_> = spaceship::SPACE_PART_PROJECTS
            .iter()
            .map(|(part, _)| part.0)
            .collect();
        assert_eq!(parts.len(), 10);
    }

    #[test]
    fn conquests_rush_cost_and_what_can_never_be_hurried() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.players[HUMAN].government = Government::MONARCHY;
        game.create_city(HUMAN, 10, 20);
        game.turn += 1;
        game.players[HUMAN].known = Tech::all().collect();

        // 0 shields invested -> 8g per missing shield.
        game.cities[0].production = Production::Building(Building::GRANARY);
        game.cities[0].shields = 0;
        assert_eq!(
            game.rush_cost(&game.cities[0]),
            Some(Building::GRANARY.data().cost * 8)
        );

        // >0 shields invested -> 4g per missing shield.
        game.cities[0].shields = 10;
        assert_eq!(
            game.rush_cost(&game.cities[0]),
            Some((Building::GRANARY.data().cost - 10) * 4)
        );

        // The worked example: 60 shields cost 480 gold from nothing and 200
        // with 10 stored, the Civil Engineers' store included.
        game.cities[0].production = Production::Building(Building::GRANARY);
        assert_eq!(Building::GRANARY.data().cost, 60);
        game.cities[0].shields = 0;
        assert_eq!(game.rush_cost(&game.cities[0]), Some(480));
        game.cities[0].engineer_shields = 10;
        assert_eq!(game.rush_cost(&game.cities[0]), Some(200));
        game.cities[0].engineer_shields = 0;

        // No wonder, Palace, spaceship part or Wealth can be hurried.
        game.cities[0].buildings.push(Building::APOLLO_PROGRAM);
        game.cities[0].shields = 10;
        game.cities[0].buildings.retain(|&b| b != Building::PALACE);
        for never in Building::all().filter(|b| b.data().genus != Genus::Improvement) {
            game.cities[0].production = Production::Building(never);
            assert_eq!(game.rush_cost(&game.cities[0]), None, "{never:?}");
            let refusal = game.hurry_refusal(&game.cities[0]);
            assert!(
                matches!(refusal, None | Some(HurryRefusal::Cannot)),
                "{never:?}"
            );
        }
        for named in [Building::PYRAMIDS, Building::COINAGE] {
            game.cities[0].production = Production::Building(named);
            assert_eq!(
                game.hurry_refusal(&game.cities[0]),
                Some(HurryRefusal::Cannot)
            );
        }
    }

    /// Disorder and resisters stop every order, improvements included.
    /// conquests.biq BLDG `militaryInstallation`, Wealth, the United Nations
    /// and spaceship parts, and nothing else.
    #[test]
    fn a_mobilized_nation_builds_nothing_for_peacetime() {
        #[derive(serde::Deserialize)]
        struct Record {
            name: String,
            flags: Vec<String>,
        }
        let records: Vec<Record> = serde_json::from_str(include_str!(
            "../../../../../tests/fixtures/civ3_building_records.json"
        ))
        .unwrap();
        let military = |record: &Record| record.flags.iter().any(|f| f == "militaryInstallation");
        assert_eq!(
            records.iter().filter(|record| military(record)).count(),
            MILITARY_INSTALLATIONS.len()
        );
        for building in Building::all() {
            if let Some(record) = records.iter().find(|r| r.name == building.data().name) {
                let listed = MILITARY_INSTALLATIONS.contains(&building);
                assert_eq!(listed, military(record), "{}", record.name);
            }
        }
        let mut game = Simulation::flat_world(crate::sim::Terrain::Grassland);
        game.create_city(HUMAN, 10, 20);
        game.players[HUMAN].known = Tech::all().collect();
        let can = |game: &Simulation, building| {
            game.can_produce(&game.cities[0], Production::Building(building))
        };
        assert!(can(&game, Building::TEMPLE) && can(&game, Building::BARRACKS));
        game.players[HUMAN].mobilized = true;
        assert!(!can(&game, Building::TEMPLE));
        assert!(can(&game, Building::BARRACKS) && can(&game, Building::COINAGE));
        assert!(game.can_produce(&game.cities[0], Production::Unit(UnitKind::Worker)));
    }

    #[test]
    fn disorder_and_resisters_block_every_hurry() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.players[HUMAN].government = Government::MONARCHY;
        game.create_city(HUMAN, 10, 20);
        game.turn += 1;
        game.players[HUMAN].known = Tech::all().collect();
        game.players[HUMAN].gold = 10_000;
        let orders = [
            Production::Building(Building::GRANARY),
            Production::Unit(UnitKind::Worker),
        ];
        for order in orders {
            game.cities[0].production = order;
            assert!(game.rush_cost(&game.cities[0]).is_some());
        }
        game.cities[0].size = 4;
        game.cities[0].whip_turns = 80;
        assert!(game.city_forecast(&game.cities[0]).disorder);
        for order in orders {
            game.cities[0].production = order;
            assert_eq!(game.rush_cost(&game.cities[0]), None);
            assert_eq!(
                game.hurry_refusal(&game.cities[0]),
                Some(HurryRefusal::Disorder)
            );
        }
        game.cities[0].whip_turns = 0;
        game.cities[0].size = 1;
        game.cities[0].foreign_citizens = vec![(1, 1)];
        game.cities[0].resisters = vec![(1, 1)];
        for order in orders {
            game.cities[0].production = order;
            assert_eq!(game.rush_cost(&game.cities[0]), None);
        }
    }

    /// The worked example: 60 missing shields are 6 citizens from nothing,
    /// so a size 12 city, and 50 are 3, so size 6.
    #[test]
    fn forced_labor_takes_at_most_half_the_city() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.players[HUMAN].government = Government::DESPOTISM;
        game.create_city(HUMAN, 10, 20);
        game.turn += 1;
        game.players[HUMAN].known = Tech::all().collect();
        // Calm whatever its size, so only the price decides.
        game.players[HUMAN].rates = [0, 0, 100];
        game.cities[0].buildings.extend([
            Building::TEMPLE,
            Building::CATHEDRAL,
            Building::COLOSSEUM,
            Building::MARKETPLACE,
        ]);
        game.cities[0].specialists = [0, 0, 12];
        game.cities[0].production = Production::Building(Building::GRANARY);
        for (stored, size, citizens) in [
            (0, 11, None),
            (0, 12, Some(6)),
            (10, 5, None),
            (10, 6, Some(3)),
            (10, 7, Some(3)),
            (50, 2, Some(1)),
            (50, 1, None),
        ] {
            game.cities[0].shields = stored;
            game.cities[0].size = size;
            game.cities[0].worked_tiles.clear();
            game.cities[0].specialists = [0, 0, size];
            assert!(!game.city_forecast(&game.cities[0]).disorder, "size {size}");
            assert_eq!(
                game.pop_rush_cost(&game.cities[0]),
                citizens,
                "{stored} stored, size {size}"
            );
        }
    }

    /// One timer: each citizen adds 20 turns, and one citizen is unhappy for
    /// every 20 turns left on it.
    #[test]
    fn forced_labor_resentment_runs_on_one_timer() {
        let faces = |rushes: &[(i32, i32)], turns: i32| {
            let mut game = Simulation::new(crate::test_support::seeded_map());
            game.create_city(HUMAN, 10, 20);
            let city = &mut game.cities[0];
            let mut runs: Vec<(i32, i32)> = Vec::new();
            for turn in 0..turns {
                for &(_, citizens) in rushes.iter().filter(|&&(at, _)| at == turn) {
                    city.resent_whip(citizens);
                }
                let unhappy = city.whip_unhappy();
                match runs.last_mut() {
                    Some((last, length)) if *last == unhappy => *length += 1,
                    _ => runs.push((unhappy, 1)),
                }
                city.whip_turns = (city.whip_turns - 1).max(0);
            }
            runs
        };
        assert_eq!(faces(&[(0, 1)], 25), [(1, 20), (0, 5)]);
        assert_eq!(faces(&[(0, 2)], 45), [(2, 20), (1, 20), (0, 5)]);
        assert_eq!(faces(&[(0, 3)], 65), [(3, 20), (2, 20), (1, 20), (0, 5)]);
        assert_eq!(
            faces(&[(0, 1), (10, 1)], 45),
            [(1, 10), (2, 10), (1, 20), (0, 5)]
        );
    }

    #[test]
    fn pop_rushing_under_despotism_feudalism_communism_and_fascism_rules() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.turn += 1;
        game.players[HUMAN].known = Tech::all().collect();
        game.players[HUMAN].gold = 10_000;
        // Enough luxury to keep the city calm: disorder blocks every hurry.
        game.players[HUMAN].rates = [0, 0, 100];
        game.cities[0].buildings.push(Building::TEMPLE);
        let id = game.cities[0].id;

        // Gold-rushing is allowed under Monarchy, Republic and Democracy
        // (conquests.biq GOVT `hurrying` = 2).
        for gov in [
            Government::MONARCHY,
            Government::REPUBLIC,
            Government::DEMOCRACY,
        ] {
            game.players[HUMAN].government = gov;
            game.cities[0].production = Production::Building(Building::GRANARY);
            game.cities[0].shields = 0;
            game.cities[0].size = 5;
            assert!(game.rush_cost(&game.cities[0]).is_some());
            assert_eq!(game.pop_rush_cost(&game.cities[0]), None);
        }

        // Anarchy disallows both.
        game.players[HUMAN].government = Government::during_revolution();
        assert_eq!(game.rush_cost(&game.cities[0]), None);
        assert_eq!(game.pop_rush_cost(&game.cities[0]), None);

        // Despotism, Feudalism, Communism and Fascism use pop-rushing (20
        // shields/citizen) and disallow gold-rushing: conquests.biq GOVT
        // `hurrying` = 1 (forced labor); Civilopedia.txt line 1536 lists the
        // same four governments.
        let granary_cost = game.production_cost(HUMAN, Production::Building(Building::GRANARY));
        let shields_for_two_pop = granary_cost - 35;
        for gov in [
            Government::DESPOTISM,
            Government::FEUDALISM,
            Government::COMMUNISM,
            Government::FASCISM,
        ] {
            game.players[HUMAN].government = gov;
            game.cities[0].production = Production::Building(Building::GRANARY);
            game.cities[0].shields = shields_for_two_pop;
            game.cities[0].size = 4;
            game.cities[0].bought_production = false;
            assert_eq!(game.rush_cost(&game.cities[0]), None);
            assert_eq!(game.pop_rush_cost(&game.cities[0]), Some(2));

            // A city gives at most half its citizens, rounded down.
            game.cities[0].size = 3;
            assert_eq!(game.pop_rush_cost(&game.cities[0]), None);

            // Cannot rush Great Wonders.
            game.cities[0].size = 10;
            game.cities[0].production = Production::Building(Building::PYRAMIDS);
            assert_eq!(game.pop_rush_cost(&game.cities[0]), None);

            // Cannot pop-rush if city is in resistance.
            game.cities[0].production = Production::Building(Building::GRANARY);
            game.cities[0].foreign_citizens = vec![(1, 1)];
            game.cities[0].resisters = vec![(1, 1)];
            assert_eq!(game.pop_rush_cost(&game.cities[0]), None);
            game.cities[0].resisters.clear();
            game.cities[0].foreign_citizens.clear();
        }

        // Execute pop-rush and verify population loss, shields filled, and 20-turn unhappiness.
        game.players[HUMAN].government = Government::DESPOTISM;
        game.cities[0].production = Production::Building(Building::GRANARY);
        game.cities[0].shields = shields_for_two_pop;
        game.cities[0].size = 4;
        game.cities[0].bought_production = false;
        assert!(game.apply(Command::RushProduction(id)));
        assert_eq!(game.cities[0].size, 2);
        assert_eq!(game.cities[0].shields, Building::GRANARY.data().cost);
        assert!(game.cities[0].bought_production);
        assert_eq!(game.players[HUMAN].gold, 10_000);
        assert_eq!(game.cities[0].whip_turns, 40);
        assert_eq!(game.temporarily_unhappy(&game.cities[0]), 2);
        game.process_cities();
        assert_eq!(game.cities[0].whip_turns, 39);
    }
}

/// The wonder rules of docs/civ3-rules-audit/wonders.md.
#[cfg(test)]
mod civ3_wonders {
    use super::*;
    use crate::sim::{Government, HUMAN, Tech, Terrain};

    fn world() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 10);
        game
    }

    fn allows(game: &Simulation, building: Building) -> bool {
        building
            .data()
            .requirements
            .iter()
            .filter(|(requirement, _)| !matches!(requirement, Requirement::Tech(_)))
            .all(|&(requirement, present)| {
                game.building_requirement_met(&game.cities[0], requirement, present, None)
            })
    }

    #[test]
    fn a_wonder_draws_commerce_by_its_age() {
        let mut game = world();
        let trade = |game: &Simulation| game.tourist_commerce(&game.cities[0]);
        game.year = 1300;
        let built = |game: &mut Simulation, building, year| {
            game.cities[0].buildings.push(building);
            game.cities[0].record_culture_building(building, HUMAN, year);
        };
        built(&mut game, Building::TEMPLE, -3000);
        assert_eq!(trade(&game), 0);
        built(&mut game, Building::PYRAMIDS, 300);
        for (first_age, commerce) in [
            (1000, 2),
            (1501, 4),
            (1751, 6),
            (1876, 8),
            (2001, 10),
            (2251, 12),
            (2501, 14),
        ] {
            game.year = 300 + first_age - 1;
            assert_eq!(trade(&game), commerce - 2, "before age {first_age}");
            game.year += 1;
            assert_eq!(trade(&game), commerce, "at age {first_age}");
        }
        game.year = 1301;
        assert_eq!(trade(&game), 2);
        built(&mut game, Building::ORACLE, -500);
        assert_eq!(trade(&game), 8, "six more for 1801 years");
        game.cities[0].buildings.push(Building::PALACE);
        let (_, _, kept) =
            game.finalize_city_outputs(&game.cities[0], (0, 0, 10), Government::DESPOTISM, None);
        assert_eq!(
            kept,
            game.city_output_after_waste(&game.cities[0], 0, 18, Government::DESPOTISM)
                .1,
            "corruption takes its share"
        );
        game.cities[0].buildings.retain(|b| *b != Building::ORACLE);
        assert_eq!(trade(&game), 2);
    }

    #[test]
    fn seti_doubles_science_and_the_iron_works_shields() {
        let mut game = world();
        let percent = |game: &Simulation, output| {
            game.city_output_bonus_percent(&game.cities[0], output, Government::DESPOTISM, None)
        };
        game.cities[0].buildings = vec![Building::SETI_PROGRAM, Building::LIBRARY];
        assert_eq!(percent(&game, "Science"), 250);
        game.cities[0].buildings = vec![Building::IRON_WORKS, Building::FACTORY];
        assert_eq!(percent(&game, "Shield"), 250, "12 shields make 30");
    }

    #[test]
    fn the_iron_works_needs_both_goods_in_the_city_radius() {
        let mut game = world();
        for (x, resource) in [(11, Resource::Iron), (14, Resource::Coal)] {
            for tile in 10..=x {
                game.tile_mut(tile, 10).road = true;
                game.tile_mut(tile, 10).owner = Some(HUMAN);
            }
            game.tile_mut(x, 10).terrain = Terrain::Hills;
            game.tile_mut(x, 10).resource = Some(resource);
            game.players[HUMAN].known.extend(resource.visibility_tech());
        }
        assert!(game.city_has_connected_resource(game.cities[0].id, Resource::Coal));
        assert!(!allows(&game, Building::IRON_WORKS), "Coal is too far away");
        game.tile_mut(10, 11).terrain = Terrain::Hills;
        game.tile_mut(10, 11).resource = Some(Resource::Coal);
        assert!(allows(&game, Building::IRON_WORKS));
    }

    #[test]
    fn small_wonders_need_their_empire() {
        let mut game = world();
        let needed = game.half_optimal_cities();
        for n in 1..needed {
            assert!(!allows(&game, Building::FORBIDDEN_PALACE), "{n} cities");
            game.create_city(HUMAN, 10 + 4 * (n % 6), 10 + 4 * (n / 6));
        }
        assert!(allows(&game, Building::FORBIDDEN_PALACE));

        assert!(!allows(&game, Building::SECRET_POLICE_HQ));
        game.players[HUMAN].government = Government::COMMUNISM;
        assert!(allows(&game, Building::SECRET_POLICE_HQ));

        for city in &mut game.cities[..4] {
            city.buildings.push(Building::SAM_BATTERY);
        }
        assert!(!allows(&game, Building::SDI_DEFENSE), "four are not five");
        game.cities[4].buildings.push(Building::SAM_BATTERY);
        assert!(allows(&game, Building::SDI_DEFENSE));
    }

    #[test]
    fn the_theory_of_evolution_finishes_the_research_in_hand() {
        let mut game = world();
        let open: Vec<Tech> = Tech::all()
            .filter(|&tech| tech != Tech::FUTURE && game.tech_available(HUMAN, tech))
            .collect();
        let dearest = *open
            .iter()
            .max_by_key(|&&tech| game.target_cost(HUMAN, tech))
            .unwrap();
        game.players[HUMAN].researching = dearest;
        let before = game.players[HUMAN].known.len();
        game.grant_current_advance(HUMAN);
        assert!(game.has_tech(HUMAN, dearest));
        game.grant_current_advance(HUMAN);
        assert_eq!(game.players[HUMAN].known.len(), before + 2);
    }
}
