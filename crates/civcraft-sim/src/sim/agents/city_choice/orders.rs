//! What a computer city does about its order between choices: each turn
//! before its shields are added (`0x435960`), when war is declared
//! (`0x438480`) and when another city finishes its wonder (`0x4387a0`).

use crate::rules::Genus;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{Building, City, CityId, Production, Simulation, UnitKind};

/// How near an enemy unit alarms a city, and one without any defender.
const ALARM_STEPS: i32 = 3;
const DEFENSELESS_ALARM_STEPS: i32 = 4;

impl Simulation {
    /// The city's turn, after its growth and before its shields are added.
    pub(in crate::sim) fn manage_city_order(&mut self, city_id: CityId) {
        let Some(city) = self.city_by_id(city_id).cloned() else {
            return;
        };
        for plant in self.outdone_plants(&city) {
            self.sell_building(city.owner, city_id, plant);
        }
        if self.city_defense_alarm(&city) {
            self.answer_threat(city_id);
            self.upgrade_fighters(city_id);
        }
        self.hurry_city_order(city_id);
    }

    pub(in crate::sim) fn city_defense_alarm(&self, city: &City) -> bool {
        let steps = if self.city_defenders(city).next().is_none() {
            DEFENSELESS_ALARM_STEPS
        } else {
            ALARM_STEPS
        };
        self.enemy_in_sight(city, steps)
    }

    fn defenders_and_want(&self, city: &City) -> (i32, i32) {
        let cities = self.cities_owned_by(city.owner).count() as i32;
        (
            self.city_defenders(city).count() as i32,
            self.wanted_garrison(city, cities),
        )
    }

    /// Drafts, turns to fighters and hurries them while an enemy is in sight.
    fn answer_threat(&mut self, city_id: CityId) {
        let Some(owner) = self.city_by_id(city_id).map(|city| city.owner) else {
            return;
        };
        while self
            .city_by_id(city_id)
            .is_some_and(|city| self.short_of_defenders(city))
            && self.draft(owner, city_id)
        {}
        let Some(city) = self.city_by_id(city_id).cloned() else {
            return;
        };
        let (defenders, desired) = self.defenders_and_want(&city);
        if let Some(order) = self.alarm_order(&city, defenders, desired) {
            self.change_production(city_id, order);
        }
        let Some(city) = self.city_by_id(city_id).cloned() else {
            return;
        };
        if self.hurry_alarm_order(&city, defenders < desired) {
            self.rush_production(owner, city_id);
        }
    }

    fn alarm_order(&self, city: &City, defenders: i32, desired: i32) -> Option<Production> {
        let owner = city.owner;
        let fighter = if defenders < desired {
            self.best_city_defender(city)
        } else if self.attackers_on_landmass(city) < 2 * self.cities_on_landmass(city) + 1 {
            self.best_city_attacker(city)
        } else if defenders < desired + 1 {
            self.best_city_defender(city)
        } else {
            None
        };
        let empty = !self
            .units
            .iter()
            .any(|unit| unit.owner == owner && (unit.x, unit.y) == (city.x, city.y));
        let order = Production::Unit(fighter?);
        (empty || city.shields < 2 * self.production_cost(owner, order)).then_some(order)
    }

    fn hurry_alarm_order(&self, city: &City, short: bool) -> bool {
        let calm = city.whip_turns < 20 * if city.entertainers() > 0 { 2 } else { 8 };
        matches!(city.production, Production::Unit(kind) if is_fighter(kind))
            && self.turns_to_finish(city) > 1
            && (short
                || (city.build_progress() > 0 && (calm || !self.hurries_by_force(city.owner))))
    }

    /// Quote the city's response without drafting, buying or changing its order.
    pub(in crate::sim) fn alarm_rush_price(&self, city: &City) -> Option<i32> {
        if !self.city_defense_alarm(city) {
            return None;
        }
        let (defenders, desired) = self.defenders_and_want(city);
        let mut projected = city.clone();
        if let Some(order) = self.alarm_order(city, defenders, desired)
            && self.can_change_production(city, order)
        {
            projected.shields = self.shields_after_switch(city, order);
            projected.production = order;
        }
        if !self.hurry_alarm_order(&projected, defenders < desired) {
            return None;
        }
        self.rush_cost(&projected)
    }

    fn cities_on_landmass(&self, city: &City) -> i32 {
        let lands = self.landmasses();
        let land = lands.at(city.x, city.y);
        self.cities_owned_by(city.owner)
            .filter(|other| lands.at(other.x, other.y) == land)
            .count() as i32
    }

    fn attackers_on_landmass(&self, city: &City) -> i32 {
        let lands = self.landmasses();
        let land = lands.at(city.x, city.y);
        self.units
            .iter()
            .filter(|unit| {
                unit.owner == city.owner
                    && unit.kind.has_ai_strategy(Role::Offense)
                    && lands.at(unit.x, unit.y) == land
            })
            .count() as i32
    }

    /// The attacker the city would build (`0x436740`): the strongest, then
    /// the cheapest.
    pub(in crate::sim) fn best_city_attacker(&self, city: &City) -> Option<UnitKind> {
        let attackers = UnitKind::all().filter(|kind| kind.has_ai_strategy(Role::Offense));
        self.buildable_units(city, attackers)
            .into_iter()
            .min_by_key(|&kind| {
                (
                    std::cmp::Reverse(kind.conquests_rule().attack),
                    self.production_cost(city.owner, Production::Unit(kind)),
                )
            })
    }

    /// Hurries an order with something stored towards it that would take
    /// longer than its reason allows.
    fn hurry_city_order(&mut self, city_id: CityId) {
        let Some(city) = self.city_by_id(city_id) else {
            return;
        };
        let owner = city.owner;
        let patience = 20 * if city.entertainers() > 0 { 1 } else { 4 };
        if city.build_progress() <= 0
            || (self.hurries_by_force(owner) && city.whip_turns >= patience)
        {
            return;
        }
        let turns = self.turns_to_finish(city);
        if self.worth_hurrying(city, turns, self.has_gold_to_spare(owner)) {
            self.rush_production(owner, city_id);
        }
    }

    fn hurries_by_force(&self, owner: usize) -> bool {
        use crate::rules::native::HurryMethod;
        self.players[owner]
            .government
            .native_record()
            .is_some_and(|record| record.hurry_method == HurryMethod::Population)
    }

    /// More than 16 gold a city, and 1000 more to earn interest on with a
    /// Wall Street.
    pub(super) fn has_gold_to_spare(&self, owner: usize) -> bool {
        let cities = self.cities_owned_by(owner).count() as i32;
        self.players[owner].gold > 16 * cities + self.interest_reserve(owner)
    }

    /// Turns until the city finishes its order at its present rate.
    pub(super) fn turns_to_finish(&self, city: &City) -> i32 {
        let missing = self.production_cost(city.owner, city.production) - city.build_progress();
        let rate = self.city_forecast(city).build_rate(city, city.production);
        if missing <= 0 {
            1
        } else if rate <= 0 {
            i32::MAX
        } else {
            (missing + rate - 1) / rate
        }
    }

    /// War is declared: each of the nation's cities chooses again, short of
    /// wonders and spaceship parts, and hurries a fighter it has begun.
    pub(in crate::sim) fn rearm_cities(&mut self, owner: usize) {
        let cities: Vec<CityId> = self
            .player_cities_ordered(owner)
            .map(|city| city.id)
            .collect();
        for city_id in cities {
            let Some(city) = self.city_by_id(city_id) else {
                continue;
            };
            if matches!(city.production, Production::Building(building)
                if !matches!(building.data().genus, Genus::Improvement | Genus::Convert))
            {
                continue;
            }
            if let Some(order) = self.choose_city_order(city_id) {
                self.change_production(city_id, order);
            }
            let Some(city) = self.city_by_id(city_id) else {
                continue;
            };
            if city.build_progress() > 0
                && matches!(city.production, Production::Unit(kind) if is_fighter(kind))
                && self.turns_to_finish(city) > 2
                && (self.hurries_by_force(owner) || self.has_gold_to_spare(owner))
            {
                self.rush_production(owner, city_id);
            }
        }
    }

    /// Another city finished the wonder this one was building. It takes over
    /// the dearest wonder of a city of ours with less stored, which then does
    /// the same; else it builds the dearest thing it can if it has much
    /// stored, or chooses as usual.
    pub(in crate::sim) fn replace_lost_wonder(&mut self, city_id: CityId) {
        let mut next = Some(city_id);
        while let Some(id) = next.take() {
            let Some(city) = self.city_by_id(id) else {
                return;
            };
            let rival = self
                .cities_owned_by(city.owner)
                .filter(|other| other.id != id && other.shields < city.shields)
                .filter(|other| {
                    matches!(other.production, Production::Building(building)
                        if matches!(building.data().genus, Genus::GreatWonder | Genus::SmallWonder))
                        && self.can_change_production(city, other.production)
                })
                .max_by_key(|other| self.production_cost(city.owner, other.production))
                .map(|other| (other.id, other.production));
            if let Some((other, wonder)) = rival {
                self.change_production(id, wonder);
                next = Some(other);
                continue;
            }
            let rate = self.city_forecast(city).shield_surplus();
            let order = (city.shields >= 8 * rate)
                .then(|| self.dearest_order(city))
                .flatten()
                .or_else(|| self.choose_city_order(id));
            if let Some(order) = order {
                self.change_production(id, order);
            }
        }
    }

    /// The most expensive thing the city can build, skipping palaces (and the
    /// Forbidden Palace only in the capital, `0x438640`).
    fn dearest_order(&self, city: &City) -> Option<Production> {
        let is_capital = self
            .capital_of(city.owner)
            .is_some_and(|capital| capital.id == city.id);
        let buildings = Building::all()
            .filter(|building| {
                !matches!(*building, Building::PALACE | Building::COINAGE)
                    && !(*building == Building::FORBIDDEN_PALACE && is_capital)
            })
            .map(Production::Building);
        buildings
            .chain(UnitKind::all().map(Production::Unit))
            .filter(|&order| self.can_change_production(city, order))
            .max_by_key(|&order| self.production_cost(city.owner, order))
    }
}

pub(super) fn is_fighter(kind: UnitKind) -> bool {
    kind.has_ai_strategy(Role::Offense) || kind.has_ai_strategy(Role::Defense)
}
