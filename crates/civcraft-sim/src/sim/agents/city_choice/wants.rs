//! How many units of each role a city would like (`0x42f997-0x430e95`).

use super::facts::{Facts, LARGE, Roles};
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{Base, City, Production, Simulation, Unit, UnitId, UnitKind};

fn wanted_artillery(city: &City) -> i32 {
    i32::from(city.size > 12)
}

impl Simulation {
    pub(super) fn unit_wants(&mut self, city: &City, facts: &Facts) -> Roles {
        let mut want = Roles::default();
        want[Role::Offense] = self.wanted_attackers(city, facts);
        want[Role::Defense] = self.wanted_defenders(city, facts);
        if facts.defenders() >= 2 {
            self.want_field_units(city, facts, &mut want);
        }
        self.want_ships(city, facts, &mut want);
        want[Role::Terraform] = self.wanted_workers(city, facts);
        want[Role::Settle] = self.wanted_settlers(city, facts);
        self.cap_wants(&mut want);
        want
    }

    /// While more than one fighter is wanted, nothing but Workers, Settlers
    /// and naval transports may be wanted more. With none wanted, one is.
    fn cap_wants(&mut self, want: &mut Roles) {
        let fighters = want[Role::Offense].max(want[Role::Defense]);
        if fighters > 1 {
            for role in [
                Role::Artillery,
                Role::Explore,
                Role::Army,
                Role::CruiseMissile,
                Role::AirBombard,
                Role::AirDefense,
                Role::NavalPower,
                Role::AirTransport,
                Role::NavalCarrier,
                Role::Leader,
                Role::TacticalNuke,
                Role::Icbm,
                Role::NavalMissileTransport,
                Role::Flag,
                Role::King,
            ] {
                want[role] = want[role].min(fighters);
            }
        } else if fighters < 1 {
            let role = if self.rand_below(2) == 0 {
                Role::Offense
            } else {
                Role::Defense
            };
            want[role] = 1;
        }
    }

    fn wanted_attackers(&self, city: &City, facts: &Facts) -> i32 {
        let lands = self.landmasses();
        let cities = facts.landmass_cities;
        let land = lands.at(city.x, city.y);
        let mut want = i32::from(facts.trains_troops)
            + cities / if facts.rivals > 0 { 1 } else { 2 }
            + i32::from(facts.here[Role::NavalTransport] > 0)
            + i32::from(self.nearest_to_a_camp(city))
            + i32::from(facts.enemy_near);
        if self.best_city_defender(city).is_none() {
            want += cities + facts.landmass[Role::Settle] + 1;
        }
        want += self
            .units
            .iter()
            .filter(|unit| unit.owner == facts.owner && unit.kind.has_ai_strategy(Role::Army))
            .filter(|unit| lands.at(unit.x, unit.y) == land)
            .map(|army| self.unit_transport_capacity(army) as i32 - 1)
            .sum::<i32>();
        want += cities * (i32::from(facts.target) + i32::from(facts.invaded));
        want - facts.landmass[Role::Offense]
    }

    fn wanted_defenders(&self, city: &City, facts: &Facts) -> i32 {
        let lands = self.landmasses();
        let owner = facts.owner;
        let land = lands.at(city.x, city.y);
        let on_land = |role: Role| {
            self.units
                .iter()
                .filter(|unit| {
                    unit.owner == owner
                        && unit.kind.has_ai_strategy(role)
                        && lands.at(unit.x, unit.y) == land
                })
                .count() as i32
        };
        let colonies = self
            .colonies
            .iter()
            .filter(|colony| colony.owner == owner && lands.at(colony.x, colony.y) == land)
            .count() as i32;
        let half = facts.landmass_cities / 2;
        let field = i32::from(facts.trains_troops)
            + half * (i32::from(facts.target) + i32::from(facts.invaded))
            + i32::from(self.worth_exploring(facts, land) && facts.cities > 1)
            + colonies
            + 2 * self.structures_on(owner, land, Base::Airfield)
            + self.structures_on(owner, land, Base::RadarTower)
            + on_land(Role::Army)
            + facts.unescorted_settlers
            + facts.landmass[Role::Settle]
            + facts.landmass[Role::Army]
            + facts.landmass[Role::Flag]
            + i32::from(facts.enemy_near)
            + i32::from(facts.here[Role::NavalTransport] > 0)
            + self.spare_units(city, land, Role::Artillery)
            - self.spare_units(city, land, Role::Defense);
        let garrison = facts.missing.min(2) + facts.desired - facts.defenders();
        garrison.max(field)
    }

    /// Whether the landmass is large, not fully known, and unexplored by any
    /// unit of the nation.
    fn worth_exploring(&self, facts: &Facts, land: Option<usize>) -> bool {
        !facts.exploring
            && facts.landmass_tiles >= LARGE
            && self
                .continent_labels()
                .iter()
                .enumerate()
                .any(|(index, &label)| {
                    let (x, y) = self.map_wrap.position(index);
                    Some(label) == land && self.known_tile_for(facts.owner, x, y).is_none()
                })
    }

    /// A city of more than twelve keeps one artillery unit, and lets any
    /// beyond that go (`0x457458`).
    pub(in crate::sim) fn keeps_artillery_in_city(&self, unit: &Unit) -> bool {
        self.city_at(unit.x, unit.y).is_some_and(|city| {
            let here = self.units.iter().filter(|other| {
                other.owner == unit.owner
                    && (other.x, other.y) == (unit.x, unit.y)
                    && other.kind.has_ai_strategy(Role::Artillery)
            });
            city.owner == unit.owner && here.count() as i32 <= wanted_artillery(city)
        })
    }

    /// Units of `role` the landmass has beyond what its cities should hold:
    /// those outside them, and each city's surplus. `None` counts the nation.
    fn spare_units(&self, choosing: &City, land: Option<usize>, role: Role) -> i32 {
        let owner = choosing.owner;
        // Fetched once: every city and unit of the nation is asked about.
        let labels = land.map(|_| self.continent_labels());
        let in_play = |x, y| match (&labels, land) {
            (Some(labels), Some(land)) => land != 0 && labels[self.map_wrap.index(x, y)] == land,
            _ => true,
        };
        let cities: Vec<&City> = self
            .cities_owned_by(owner)
            .filter(|city| in_play(city.x, city.y))
            .collect();
        let units = || {
            self.units.iter().filter(|unit| {
                unit.owner == owner && unit.kind.has_ai_strategy(role) && in_play(unit.x, unit.y)
            })
        };
        let mut spare = units().count() as i32;
        for city in &cities {
            let here = units()
                .filter(|unit| (unit.x, unit.y) == (city.x, city.y))
                .count() as i32;
            let ordered = i32::from(
                city.id != choosing.id
                    && matches!(city.production, Production::Unit(kind) if self.ordered_roles(city.id,kind) & (1 << role as u32) != 0),
            );
            let desired = match role {
                Role::Artillery => wanted_artillery(city),
                Role::AirDefense => i32::from(city.size > 6),
                _ => self.wanted_garrison(city, self.cities_owned_by(owner).count() as i32),
            };
            spare += (here + ordered - desired).max(0) - here;
        }
        spare
    }

    /// 0x50b3e0 returns one city per landmass. Tied camps follow map
    /// order, then tied cities follow city slot order.
    pub(super) fn nearest_to_a_camp(&self, city: &City) -> bool {
        let lands = self.landmasses();
        let land = lands.at(city.x, city.y);
        self.camps
            .iter()
            .filter_map(|camp| {
                let (x, y) = camp.at;
                if lands.at(x, y) != land {
                    return None;
                }
                self.cities_owned_by(city.owner)
                    .filter(|other| lands.at(other.x, other.y) == land)
                    .map(|other| (self.civ3_distance(x, y, other.x, other.y), other.id))
                    .filter(|&(distance, _)| distance < 10)
                    .min_by_key(|&(distance, _)| distance)
                    .map(|(distance, id)| ((distance, self.map_wrap.index(x, y)), id))
            })
            .min_by_key(|&(key, _)| key)
            .is_some_and(|(_, id)| id == city.id)
    }

    /// What only a city with two defenders looks at.
    pub(super) fn want_field_units(&self, city: &City, facts: &Facts, want: &mut Roles) {
        let land = self.landmass(city.x, city.y);
        let metropolis = city.size > 12;
        let third = facts.landmass_cities / 3;
        let airport = i32::from(facts.trains_aircraft);

        want[Role::Artillery] = (i32::from(metropolis) - facts.here[Role::Artillery]).max(
            third * (i32::from(facts.rivals > 0) + i32::from(facts.target))
                - self.spare_units(city, land, Role::Artillery),
        );
        if !self.is_human_controlled(city.owner) && self.worth_exploring(facts, land) {
            want[Role::Explore] =
                i32::from(facts.landmass_cities > 2) - facts.landmass[Role::Explore];
        }
        if facts.rivals > 0
            && facts.landmass_cities < facts.landmass[Role::Offense]
            && facts.landmass_cities < facts.landmass[Role::Defense]
        {
            want[Role::Army] = 2;
        }
        if metropolis {
            want[Role::CruiseMissile] =
                1 + i32::from(facts.capital) + i32::from(facts.sea_foreign > 0)
                    - facts.here[Role::CruiseMissile];
        }
        want[Role::AirBombard] = facts.cities / 2 + airport - facts.nation[Role::AirBombard];
        want[Role::AirDefense] = (i32::from(city.size > 6) - facts.here[Role::AirDefense])
            .max(airport + facts.bombers - self.spare_units(city, None, Role::AirDefense));
        want[Role::AirTransport] = facts.cities / 16 + airport - facts.nation[Role::AirTransport];

        let large_sea = facts.sea_tiles >= LARGE;
        if facts.sea_foreign > 0 && facts.trains_ships {
            let war = if facts.at_peace() { 2 } else { 1 };
            let pond = if large_sea { 1 } else { 8 };
            want[Role::NavalPower] = facts.cities / (war * pond) + 1 - facts.sea[Role::NavalPower];
            if self.can_build_role(city, Role::NavalPower) {
                // 0x4301a6 adds unescorted ships afloat a second time.
                want[Role::NavalPower] += facts.afloat[Role::NavalTransport]
                    + facts.afloat[Role::NavalCarrier]
                    + facts.sea[Role::NavalTransport]
                    + facts.sea[Role::NavalCarrier];
            }
        }

        want[Role::Leader] = 1;
        want[Role::Flag] = 1;
        want[Role::King] = 1;
        let arsenal = |role| self.largest_human_arsenal(facts.owner, role);
        if large_sea && facts.sea_foreign > 0 && facts.here[Role::TacticalNuke] == 0 {
            let theirs = arsenal(Role::TacticalNuke);
            let goal = if facts.main_sea {
                facts.cities.min(theirs.max(facts.cities / 8 + 1))
            } else {
                i32::from(theirs > 1)
            };
            want[Role::TacticalNuke] = goal - facts.sea[Role::TacticalNuke];
        }
        if 2 * facts.nation[Role::Icbm] >= facts.cities * facts.here[Role::Icbm] {
            let goal = arsenal(Role::Icbm).max(facts.cities / 8 + 1);
            want[Role::Icbm] = facts.cities.min(goal) - facts.nation[Role::Icbm];
        }
        if facts.trains_ships {
            want[Role::NavalMissileTransport] =
                facts.sea[Role::TacticalNuke] - facts.sea[Role::NavalMissileTransport];
        }
    }

    /// 0x44c060 counts live weapons and current orders per human rival.
    /// Tactical and infinite-range maxima can belong to different players.
    pub(super) fn largest_human_arsenal(&self, observer: usize, role: Role) -> i32 {
        use crate::rules::unit_capabilities::Capability;
        let matches = |kind: UnitKind| {
            kind.is_nuclear_weapon()
                && kind
                    .conquests_rule()
                    .has_capability(Capability::InfiniteRange)
                    == (role == Role::Icbm)
        };
        (0..self.civilization_count)
            .filter(|&owner| owner != observer && self.is_human_controlled(owner))
            .map(|owner| {
                let live = self
                    .units
                    .iter()
                    .filter(|unit| unit.owner == owner && matches(unit.kind))
                    .count();
                let ordered = self
                    .cities_owned_by(owner)
                    .filter(
                        |city| matches!(city.production, Production::Unit(kind) if matches(kind)),
                    )
                    .count();
                (live + ordered) as i32
            })
            .max()
            .unwrap_or(0)
    }

    fn can_build_role(&self, city: &City, role: Role) -> bool {
        !self
            .buildable_units(
                city,
                UnitKind::all().filter(|kind| kind.has_ai_strategy(role)),
            )
            .is_empty()
    }

    fn want_ships(&self, city: &City, facts: &Facts, want: &mut Roles) {
        let large_sea = facts.sea_tiles >= LARGE;
        let harbor = i32::from(facts.trains_ships);
        let transports = facts.sea[Role::NavalTransport];
        let sites = self.city_sites(facts.owner, self.landmass(city.x, city.y));
        let busy = !facts.at_peace() || transports > 0 || self.free_land_near(city) >= 14;
        if large_sea && facts.defenders() > i32::from(busy) {
            want[Role::NavalTransport] = if facts.main_sea {
                let room = facts.cities < 2 * self.optimal_cities(facts.owner) && sites.anywhere;
                1 + harbor * (facts.cities / 4)
                    + if room { 2 } else { 0 }
                    + if transports == 0 { facts.cities } else { 0 }
                    - transports
            } else {
                harbor - transports
            };
        }
        if large_sea
            && facts.defenders() > 1
            && facts.sea_foreign > 0
            && facts.trains_ships
            && facts.nation[Role::AirBombard] + facts.nation[Role::AirDefense]
                > 4 * facts.nation[Role::NavalCarrier]
        {
            want[Role::NavalCarrier] = facts.cities / if facts.main_sea { 8 } else { 16 }
                + i32::from(facts.main_sea)
                - facts.sea[Role::NavalCarrier];
        }
        if !self.can_build_role(city, Role::NavalPower) {
            let roles = [
                Role::NavalTransport,
                Role::NavalCarrier,
                Role::NavalMissileTransport,
            ];
            let share = want[Role::NavalPower] / 4
                + roles.iter().map(|&role| want[role].min(0)).sum::<i32>();
            for role in roles {
                want[role] += share;
            }
        }
    }

    fn wanted_workers(&mut self, city: &City, facts: &Facts) -> i32 {
        let guards = facts.defenders()
            + if facts.at_peace() {
                facts.here[Role::Offense]
            } else {
                0
            };
        if guards <= 0
            || facts.here[Role::Terraform] > 0
            || (facts.cities <= 1 && facts.nation[Role::Terraform] > 0)
            || facts.ordered[Role::Terraform] > facts.cities / 8
            || facts.enemy_near
        {
            return 0;
        }
        let Some(worked) = self.city_land_to_improve(city) else {
            return 0;
        };
        let workers = facts.landmass[Role::Terraform];
        5 * facts.landmass_cities / 4 + if workers == 0 { 2 } else { 0 } - workers
            + i32::from(!facts.linked && facts.landmass_cities > 1)
            + i32::from(worked)
    }

    /// Whether a Worker would find a job on the city's land, and if so
    /// whether the best is on a tile a citizen works.
    fn city_land_to_improve(&mut self, city: &City) -> Option<bool> {
        let land = self.landmass(city.x, city.y);
        let roadless: Vec<bool> = self
            .map_city_radius(city)
            .filter(|&(_, _, x, y)| {
                let tile = self.tile(x, y);
                tile.owner == Some(city.owner)
                    && !tile.road
                    && self.landmass(x, y) == land
                    && self.city_at(x, y).is_none()
            })
            .map(|(_, _, x, y)| city.worked_tiles.contains(&(x, y)))
            .collect();
        if !roadless.is_empty() {
            return Some(roadless.contains(&true));
        }
        let worker: Unit = self.make_unit(
            UnitId::VIRTUAL,
            city.owner,
            UnitKind::Worker,
            city.x,
            city.y,
        );
        self.improvement_on_worked_land(&worker)
    }

    fn wanted_settlers(&self, city: &City, facts: &Facts) -> i32 {
        let land = self.landmass(city.x, city.y);
        let sites = self.city_sites(facts.owner, land);
        let peaceful_site = facts.at_peace() && sites.here;
        let settlers = facts.landmass[Role::Settle];
        let escorts = facts.defenders()
            + if peaceful_site {
                facts.here[Role::Offense]
            } else {
                0
            };
        let soldiers = facts.landmass[Role::Offense] + facts.landmass[Role::Defense];
        let at_once = (facts.cities / 2).max(if facts.at_peace() { 3 } else { 1 });
        if escorts <= 0
            || facts.cities + facts.nation[Role::Settle] >= 2 * self.optimal_cities(facts.owner)
            || !sites.anywhere
            || settlers > facts.landmass_cities
            || soldiers < facts.landmass_cities + settlers - i32::from(facts.at_peace())
            || facts.ordered[Role::Settle] >= at_once
            || facts.here[Role::Settle] > i32::from(peaceful_site)
            || (!facts.at_peace() && facts.unescorted_settlers > 1)
            || (facts.enemy_near
                && (facts.defenders() < facts.desired
                    || facts.landmass[Role::Offense] < facts.landmass_cities))
            || facts.landmass_tiles <= 10
        {
            return 0;
        }
        let free = self.free_land_near(city);
        let base = match (sites.here, facts.at_peace()) {
            (true, true) => 6,
            (true, false) => 3,
            (false, _) => 1,
        };
        base + i32::from(free >= 7)
            + i32::from(free >= 28)
            + i32::from(facts.here[Role::NavalTransport] > 0)
            - settlers
    }

    /// 0x42ebdd checks native rings 3 and 4 outside all city work areas
    /// (tile bit 17), including culturally claimed but unworkable land.
    pub(super) fn free_land_near(&self, city: &City) -> i32 {
        let lands = self.landmasses();
        let land = lands.at(city.x, city.y);
        self.tiles_round((city.x, city.y), 81)
            .filter(|&(order, index)| {
                if order < 25 || self.tiles[index].terrain.is_water() {
                    return false;
                }
                let at = self.map_wrap.position(index);
                lands.at(at.0, at.1) == land && !self.in_city_work_area(at)
            })
            .count() as i32
    }

    pub(super) fn city_sites(&self, owner: usize, land: Option<usize>) -> Sites {
        let (here, anywhere) = self.free_city_sites(owner, land);
        Sites { here, anywhere }
    }
}

/// Where the nation could still found a city.
pub(super) struct Sites {
    /// On this landmass.
    pub(super) here: bool,
    pub(super) anywhere: bool,
}
