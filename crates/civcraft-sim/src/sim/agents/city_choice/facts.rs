//! What the scores ask about the city, its landmass and its nation
//! (`0x42ee71-0x42f76a`). Units other cities have on order count as built.

use crate::rules::{Building, city_build::Effect, city_build::build_record};
use crate::sim::disband_choice::is_combat_unit;
use crate::sim::research::MIN_RESEARCH_TURNS;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{
    BARBARIANS, Base, City, Production, Simulation, TradeShare, Unit, economy::CityForecast,
};

/// How many sea or land tiles make a landmass or a sea a large one.
pub(super) const LARGE: i32 = 75;

/// A count for each unit role.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Roles([i32; 20]);

impl Roles {
    /// Adds one unit with these roles.
    fn count(&mut self, roles: u32) {
        for (role, count) in self.0.iter_mut().enumerate() {
            *count += i32::from(roles >> role & 1 != 0);
        }
    }
}

impl std::ops::Index<Role> for Roles {
    type Output = i32;
    fn index(&self, role: Role) -> &i32 {
        &self.0[role as usize]
    }
}

impl std::ops::IndexMut<Role> for Roles {
    fn index_mut(&mut self, role: Role) -> &mut i32 {
        &mut self.0[role as usize]
    }
}

pub(super) struct Facts {
    pub(super) owner: usize,
    pub(super) capital: bool,
    /// The nation's cities, and those on this landmass.
    pub(super) cities: i32,
    pub(super) landmass_cities: i32,
    pub(super) landmass_tiles: i32,
    /// Nations with a city on this landmass.
    pub(super) rivals: i32,
    /// Nations it is at war with or plans a war on.
    pub(super) enemies: i32,
    /// Nations it has met.
    pub(super) known: i32,
    pub(super) here: Roles,
    pub(super) landmass: Roles,
    pub(super) unescorted_settlers: i32,
    pub(super) exploring: bool,
    pub(super) sea: Roles,
    pub(super) nation: Roles,
    /// On order in the nation's other cities.
    pub(super) ordered: Roles,
    /// Unescorted ships afloat on this city's sea (additional role 8 demand).
    pub(super) afloat: Roles,
    /// Tiles of the largest sea beside the city, 0 inland.
    pub(super) sea_tiles: i32,
    /// Whether that is the largest sea of the map.
    pub(super) main_sea: bool,
    /// Foreign cities on that sea.
    pub(super) sea_foreign: i32,
    /// A city to attack, and an enemy on the nation's land, on this landmass.
    pub(super) target: bool,
    pub(super) invaded: bool,
    pub(super) enemy_near: bool,
    /// Enemy aircraft that can bombard one of our cities.
    pub(super) bombers: i32,
    /// The garrison the city should have, and how many up-to-date defenders
    /// it lacks.
    pub(super) desired: i32,
    pub(super) missing: i32,
    pub(super) trains_troops: bool,
    pub(super) trains_ships: bool,
    pub(super) trains_aircraft: bool,
    pub(super) forecast: CityForecast,
    pub(super) food_surplus: i32,
    /// What corruption and waste leave of the worked tiles' output.
    pub(super) net_shields: i32,
    pub(super) net_commerce: i32,
    pub(super) wasted_shields: i32,
    pub(super) lost_commerce: i32,
    pub(super) income: i32,
    /// Research takes longer than its minimum.
    pub(super) slow_research: bool,
    /// Taxed above its research, which is slow.
    pub(super) poor: bool,
    pub(super) unit_budget_veto: bool,
    /// A building must raise the size limit before the city can grow.
    pub(super) needs_room: bool,
    /// Linked to the capital; the capital itself is.
    pub(super) linked: bool,
}

impl Facts {
    pub(super) fn safe(&self) -> bool {
        !self.target && !self.invaded
    }

    pub(super) fn at_peace(&self) -> bool {
        self.enemies == 0
    }

    pub(super) fn defenders(&self) -> i32 {
        self.here[Role::Defense]
    }
}

impl Simulation {
    /// Every aircraft of a nation at war that can bombard and reaches any of
    /// our cities (`0x44bd40`), fighters included. Only an Invisible one is
    /// left out; fog hides none.
    pub(super) fn enemy_bombers_in_reach(&self, owner: usize) -> i32 {
        self.units
            .iter()
            .filter(|unit| {
                let rule = unit.kind.conquests_rule();
                unit.kind.is_aircraft()
                    && unit.kind.bombard_strength() > 0
                    && !unit.kind.is_invisible()
                    && self.at_war(owner, unit.owner)
                    && self.cities_owned_by(owner).any(|city| {
                        self.civ3_distance(unit.x, unit.y, city.x, city.y) <= rule.operational_range
                    })
            })
            .count() as i32
    }
}

impl Simulation {
    /// Whether `owner` is at war with `other` or plans a war on it.
    pub(in crate::sim::agents) fn treats_as_enemy(&self, owner: usize, other: usize) -> bool {
        owner != other
            && other != BARBARIANS
            && self.player_alive(other)
            && (self.at_war(owner, other) && self.has_contact(owner, other)
                || self.plans_war_on(owner, other))
    }

    pub(super) fn city_has_effect(&self, city: &City, effect: Effect) -> bool {
        city.buildings
            .iter()
            .any(|&building| build_record(building).has(effect))
    }

    /// The largest sea beside the city: its label and its tiles.
    pub(in crate::sim::agents) fn city_sea(&self, city: &City) -> Option<(usize, i32)> {
        let seas = self.ocean_labels();
        let size = |sea| seas.iter().filter(|&&label| label == sea).count() as i32;
        self.seas_beside(city, &seas)
            .into_iter()
            .map(|sea| (sea, size(sea)))
            .max_by_key(|&(sea, size)| (size, std::cmp::Reverse(sea)))
    }

    pub(in crate::sim::agents) fn seas_beside(&self, city: &City, seas: &[usize]) -> Vec<usize> {
        let mut beside: Vec<usize> = self
            .map_wrap
            .eight_way_neighbors(city.x, city.y)
            .map(|(x, y)| seas[self.map_wrap.index(x, y)])
            .filter(|&sea| sea != 0)
            .collect();
        beside.sort_unstable();
        beside.dedup();
        beside
    }

    /// The unit veto (0x4355af, 0x439950) compares full cost with four
    /// turns of science. Stored research and the price of excess units
    /// do not affect this check.
    pub(super) fn unit_budget_constrained(&self, owner: usize, science: i32) -> bool {
        let player = &self.players[owner];
        player.researching.is_researchable_advance()
            && (science <= 0
                || self.target_cost(owner, player.researching)
                    > science.saturating_mul(MIN_RESEARCH_TURNS))
            && self
                .free_unit_support(owner, player.government)
                .is_some_and(|slots| {
                    self.units
                        .iter()
                        .filter(|unit| unit.owner == owner && unit.uses_support())
                        .count() as i64
                        >= slots
                })
    }

    pub(super) fn city_facts(&self, city: &City) -> Facts {
        let owner = city.owner;
        let seas = self.ocean_labels();
        let land = self.landmass(city.x, city.y);
        let sea = self.city_sea(city);
        let on_sea = |other: &City| {
            sea.is_some_and(|(sea, _)| self.seas_beside(other, &seas).contains(&sea))
        };
        let own: Vec<&City> = self.cities_owned_by(owner).collect();
        let cities = own.len() as i32;

        let [
            mut here,
            mut landmass,
            mut at_sea,
            mut nation,
            mut ordered,
            mut afloat,
        ] = [Roles::default(); 6];
        let mut unescorted_settlers = 0;
        let mut exploring = false;
        for unit in self.units.iter().filter(|unit| unit.owner == owner) {
            let roles = self.unit_roles(unit);
            nation.count(roles);
            let at = (unit.x, unit.y);
            if at == (city.x, city.y) {
                here.count(roles);
            }
            let place = self.landmass(unit.x, unit.y);
            if place.is_some() && place == land {
                landmass.count(roles);
                // 0x44bf00 counts live charges separately from all orders.
                if unit.kind.has_ai_strategy(Role::Settle) && !self.has_assigned_escort(unit.id) {
                    unescorted_settlers += 1;
                }
                // A non-worker on automatic exploration, regardless of its PRTO role.
                exploring |= unit.automated && !unit.kind.is_worker();
            }
            let Some((sea, _)) = sea else { continue };
            if place.is_none() {
                if seas[self.map_wrap.index(unit.x, unit.y)] == sea {
                    if (roles
                        & ((1 << Role::NavalTransport as u32) | (1 << Role::NavalCarrier as u32)))
                        != 0
                        && !self.has_assigned_escort(unit.id)
                    {
                        afloat.count(roles);
                    }
                    at_sea.count(roles);
                }
            } else if own
                .iter()
                .any(|city| (city.x, city.y) == at && on_sea(city))
            {
                // A live unit in port contributes only naval strategies (0x42f65e).
                for role in crate::sim::agents::ships::SHIP_ROLES {
                    at_sea[role] += (roles >> role as u32 & 1) as i32;
                }
            }
        }
        for other in own.iter().filter(|other| other.id != city.id) {
            let Production::Unit(kind) = other.production else {
                continue;
            };
            let roles = self.ordered_roles(other.id, kind);
            nation.count(roles);
            ordered.count(roles);
            if self.landmass(other.x, other.y) == land {
                landmass.count(roles);
            }
            if on_sea(other) {
                at_sea.count(roles);
            }
        }

        let foreign = || {
            self.cities
                .iter()
                .filter(|other| other.owner != owner && other.owner != BARBARIANS)
        };
        let mut rivals: Vec<usize> = foreign()
            .filter(|other| self.landmass(other.x, other.y) == land)
            .map(|other| other.owner)
            .collect();
        rivals.sort_unstable();
        rivals.dedup();
        let nations = || (0..self.civilization_count).filter(|&other| other != owner);
        let situation = self.disband_situation(owner);
        let labels = self.continent_labels();
        let desired = self.wanted_garrison(city, cities);

        let forecast = self.city_forecast(city);
        let (_, shields, commerce) = self.city_gross_yields_with_tech(city, None);
        let government = self.players[owner].government;
        let (net_shields, net_commerce) =
            self.city_output_after_waste(city, shields, commerce, government);
        let rates = self.players[owner].rates;
        let (income, science) = self.ai_projected_budget_at_rates(owner, rates);
        let slow_research = self
            .research_turns_left(owner, self.players[owner].researching, science)
            .is_none_or(|turns| turns > MIN_RESEARCH_TURNS);
        let unit_budget_veto = income < 0
            && rates[TradeShare::Tax] > rates[TradeShare::Science]
            && self.unit_budget_constrained(owner, science);
        let limit = self.city_size_limit(city);
        Facts {
            owner,
            capital: city.has_building(Building::PALACE),
            cities,
            landmass_cities: own
                .iter()
                .filter(|other| self.landmass(other.x, other.y) == land)
                .count() as i32,
            landmass_tiles: labels.iter().filter(|&&label| Some(label) == land).count() as i32,
            rivals: rivals.len() as i32,
            enemies: nations()
                .filter(|&other| self.treats_as_enemy(owner, other))
                .count() as i32,
            known: nations()
                .filter(|&other| self.player_alive(other) && self.has_contact(owner, other))
                .count() as i32,
            here,
            landmass,
            unescorted_settlers,
            exploring,
            sea: at_sea,
            nation,
            ordered,
            afloat,
            sea_tiles: sea.map_or(0, |(_, tiles)| tiles),
            main_sea: self.main_sea_beside(city).is_some(),
            sea_foreign: foreign().filter(|other| on_sea(other)).count() as i32,
            target: land.is_some_and(|land| situation.targets.contains(&land)),
            invaded: land.is_some_and(|land| situation.invaded.contains(&land)),
            enemy_near: self.enemy_in_sight(city, 3),
            bombers: self.enemy_bombers_in_reach(owner),
            desired,
            missing: self.missing_defenders(city, desired),
            trains_troops: self.active_barracks(city),
            trains_ships: self.city_has_effect(city, Effect::VeteranShips),
            trains_aircraft: self.city_has_effect(city, Effect::VeteranAircraft),
            food_surplus: forecast.food_surplus(city),
            forecast,
            net_shields,
            net_commerce,
            wasted_shields: shields - net_shields,
            lost_commerce: commerce - net_commerce,
            income,
            slow_research,
            unit_budget_veto,
            poor: slow_research && rates[TradeShare::Tax] > rates[TradeShare::Science],
            needs_room: city.size >= limit
                && crate::sim::cities::population_cap_building(limit).is_some(),
            linked: self
                .capital_of(owner)
                .is_some_and(|capital| self.trade_network_joins(capital, city)),
        }
    }

    /// How many of the `desired` defenders are not up to date (`0x42d8c0`):
    /// as strong as the best the city can build.
    fn missing_defenders(&self, city: &City, desired: i32) -> i32 {
        let best = self
            .best_city_defender(city)
            .map_or(0, |kind| kind.conquests_rule().defense);
        let current = self
            .city_defenders(city)
            .filter(|unit| unit.kind.conquests_rule().defense >= best)
            .count() as i32;
        (desired - current).max(0)
    }

    /// Whether a combat unit of a nation at war with the city's stands on its
    /// landmass within `steps`.
    pub(in crate::sim) fn enemy_in_sight(&self, city: &City, steps: i32) -> bool {
        let land = self.landmass(city.x, city.y);
        self.units.iter().any(|unit: &Unit| {
            unit.owner != BARBARIANS
                && self.at_war(city.owner, unit.owner)
                && is_combat_unit(unit.kind)
                && self.map_distance(city.x, city.y, unit.x, unit.y) <= steps
                && self.landmass(unit.x, unit.y) == land
        })
    }

    /// The nation's own structures of one sort on `land`.
    pub(super) fn structures_on(&self, owner: usize, land: Option<usize>, base: Base) -> i32 {
        self.structures
            .iter()
            .filter(|&(&(x, y), &builder)| {
                builder == owner
                    && self.tile(x, y).base == Some(base)
                    && self.landmass(x, y) == land
            })
            .count() as i32
    }
}
