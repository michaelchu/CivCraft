//! The City Governor's order sheet and what it builds, as Civ III lays them out.

use super::{Building, CityGovernor, GovernorOrders, HUMAN, Production, Simulation, UnitKind};
use crate::rules::Genus;

/// The rows of the popup: seven on General, then one per kind of production.
pub(crate) const ROWS: usize = 22;
pub(super) const MANAGE_PRODUCTION: usize = 4;
const NO_WONDERS: usize = 5;
const NO_SMALL_WONDERS: usize = 6;
pub(crate) const FIRST_CATEGORY: usize = 7;
pub(crate) const CATEGORIES: usize = 15;

// The kinds, in the order Civ III lists them.
const OFFENSE: usize = 0;
const DEFENSE: usize = 1;
const ARTILLERY: usize = 2;
const SETTLERS: usize = 3;
const WORKERS: usize = 4;
const NAVAL: usize = 5;
const AIR: usize = 6;
const GROWTH: usize = 7;
const SHIELDS: usize = 8;
const HAPPINESS: usize = 9;
const SCIENCE: usize = 10;
const WEALTH: usize = 11;
const TRADE: usize = 12;
const EXPLORATION: usize = 13;
const CULTURE: usize = 14;

/// A value per row: No or Yes on the General rows, and Never, Sometimes or
/// Often on the others.
pub(crate) type GovernorSheet = [u8; ROWS];

/// Which cities an order is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scope {
    #[default]
    City,
    All,
    Continent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ProductionOrders {
    manage: bool,
    no_wonders: bool,
    no_small_wonders: bool,
    priority: [u8; CATEGORIES],
    /// How often the governor has picked each kind, to share its turns out.
    served: [u32; CATEGORIES],
}

impl Default for ProductionOrders {
    fn default() -> Self {
        let mut priority = [1; CATEGORIES];
        priority[SETTLERS] = 0;
        priority[WORKERS] = 0;
        Self {
            manage: false,
            no_wonders: false,
            no_small_wonders: false,
            priority,
            served: [0; CATEGORIES],
        }
    }
}

impl ProductionOrders {
    fn allows(&self, building: Building) -> bool {
        match building.data().genus {
            Genus::Improvement => true,
            Genus::GreatWonder => !self.no_wonders,
            Genus::SmallWonder => !self.no_small_wonders && building != Building::PALACE,
            Genus::Special | Genus::Convert => false,
        }
    }
}

/// Whether a building serves a kind. One can serve several.
fn serves(building: Building, category: usize) -> bool {
    use Building as B;
    let name = building.data().name;
    let listed = |list: &[B]| list.contains(&building);
    match category {
        GROWTH => listed(&[
            B::GRANARY,
            B::AQUEDUCT,
            B::HOSPITAL,
            B::HARBOR,
            B::PYRAMIDS,
            B::LONGEVITY,
        ]),
        SHIELDS => listed(&[
            B::FACTORY,
            B::MFG_PLANT,
            B::POWER_PLANT,
            B::HYDRO_PLANT,
            B::NUCLEAR_PLANT,
            B::SOLAR_PLANT,
            B::OFFSHORE_PLATFORM,
            B::IRON_WORKS,
            B::HOOVER_DAM,
        ]),
        HAPPINESS => listed(&[
            B::TEMPLE,
            B::CATHEDRAL,
            B::COLOSSEUM,
            B::POLICE_STATION,
            B::HANGING_GARDENS,
            B::JS_BACHS_CATHEDRAL,
            B::SISTINE_CHAPEL,
            B::SHAKESPEARES_THEATER,
            B::CURE_FOR_CANCER,
            B::ORACLE,
            B::UNIVERSAL_SUFFRAGE,
        ]),
        SCIENCE => listed(&[
            B::LIBRARY,
            B::UNIVERSITY,
            B::RESEARCH_LAB,
            B::GREAT_LIBRARY,
            B::COPERNICUS_OBSERVATORY,
            B::ISAAC_NEWTONS_COLLEGE,
            B::THEORY_OF_EVOLUTION,
            B::SETI_PROGRAM,
        ]),
        WEALTH => listed(&[
            B::MARKETPLACE,
            B::BANK,
            B::STOCK_EXCHANGE,
            B::COURTHOUSE,
            B::WALL_STREET,
            B::A_SMITHS_TRADING_CO,
            B::FORBIDDEN_PALACE,
        ]),
        TRADE => listed(&[B::AIRPORT, B::HARBOR, B::COLOSSUS]) || name == "Commercial Dock",
        EXPLORATION => listed(&[B::LIGHTHOUSE, B::MAGELLANS_EXPEDITION]),
        CULTURE => building.data().culture_per_turn > 0,
        _ => false,
    }
}

/// The kind a unit is, and how good it is at that.
fn unit_role(kind: UnitKind) -> Option<(usize, i32)> {
    if kind == UnitKind::Army || kind.is_nuclear_weapon() || kind.is_missile() {
        return None;
    }
    let stats = kind.stats();
    let bombard = kind.bombard_strength();
    Some(if stats.can_found {
        (SETTLERS, 0)
    } else if stats.can_work {
        (WORKERS, 0)
    } else if matches!(kind, UnitKind::Scout | UnitKind::Explorer) {
        (EXPLORATION, stats.moves)
    } else if kind.is_aircraft() {
        (AIR, stats.attack + bombard)
    } else if kind.is_naval() {
        (NAVAL, stats.attack + stats.defense)
    } else if stats.attack == 0 && bombard > 0 {
        (ARTILLERY, bombard)
    } else if stats.attack > stats.defense {
        (OFFENSE, stats.attack)
    } else if stats.defense > 0 {
        (DEFENSE, stats.defense)
    } else {
        return None;
    })
}

impl Simulation {
    pub(crate) fn governor_sheet(&self, id: u32) -> GovernorSheet {
        let citizens = self
            .governors
            .cities
            .get(&id)
            .copied()
            .unwrap_or_default()
            .orders();
        let production = self
            .governors
            .production
            .get(&id)
            .copied()
            .unwrap_or_default();
        let mut sheet = [0; ROWS];
        for (row, value) in [
            citizens.moods,
            citizens.food,
            citizens.production,
            citizens.commerce,
            production.manage,
            production.no_wonders,
            production.no_small_wonders,
        ]
        .into_iter()
        .enumerate()
        {
            sheet[row] = u8::from(value);
        }
        sheet[FIRST_CATEGORY..].copy_from_slice(&production.priority);
        sheet
    }

    fn set_governor_sheet(&mut self, id: u32, sheet: GovernorSheet) {
        let citizens = GovernorOrders {
            moods: sheet[0] != 0,
            food: sheet[1] != 0,
            production: sheet[2] != 0,
            commerce: sheet[3] != 0,
        };
        // Orders already being carried out keep their settings.
        if self
            .governors
            .cities
            .get(&id)
            .copied()
            .unwrap_or_default()
            .orders()
            != citizens
        {
            self.governors.cities.insert(id, citizens.governor());
        }
        let orders = self.governors.production.entry(id).or_default();
        orders.manage = sheet[MANAGE_PRODUCTION] != 0;
        orders.no_wonders = sheet[NO_WONDERS] != 0;
        orders.no_small_wonders = sheet[NO_SMALL_WONDERS] != 0;
        orders.priority.copy_from_slice(&sheet[FIRST_CATEGORY..]);
    }

    /// The popup's O: this city takes the whole sheet, and each row also
    /// goes to the other cities in its scope.
    pub(super) fn order_governor(
        &mut self,
        id: u32,
        values: GovernorSheet,
        scopes: [Scope; ROWS],
        default_for_new: bool,
    ) -> bool {
        let Some(city) = self.city_by_id(id).filter(|city| city.owner == HUMAN) else {
            return false;
        };
        if values
            .iter()
            .enumerate()
            .any(|(row, &value)| value > if row < FIRST_CATEGORY { 1 } else { 2 })
        {
            return false;
        }
        let land = self.continent_labels();
        let home = land[self.map_wrap.index(city.x, city.y)];
        let others: Vec<_> = self
            .cities
            .iter()
            .filter(|other| other.owner == HUMAN && other.id != id)
            .map(|other| {
                let near = land[self.map_wrap.index(other.x, other.y)] == home;
                (other.id, near)
            })
            .collect();
        self.set_governor_sheet(id, values);
        for (other, near) in others {
            let mut sheet = self.governor_sheet(other);
            let before = sheet;
            for row in 0..ROWS {
                if scopes[row] == Scope::All || (scopes[row] == Scope::Continent && near) {
                    sheet[row] = values[row];
                }
            }
            if sheet != before {
                self.set_governor_sheet(other, sheet);
            }
        }
        if default_for_new {
            self.governors.default = Some(values);
        }
        true
    }

    /// A newly founded city's orders: the default, or moods managed.
    pub(super) fn found_governor(&mut self, id: u32) {
        let owner = self.city_by_id(id).map(|city| city.owner);
        // With the preference on, the capital's orders are the default for a new city.
        let capital = owner
            .filter(|_| self.human_build_preferences.capital_governor_default)
            .and_then(|owner| self.capital_of(owner))
            .map(|capital| capital.id)
            .filter(|&capital| capital != id);
        let sheet = match capital {
            Some(capital) => self.governor_sheet(capital),
            None => self.governors.default.unwrap_or_else(|| {
                let mut sheet = self.governor_sheet(id);
                sheet[0] = 1;
                sheet
            }),
        };
        self.governors.cities.insert(id, CityGovernor::default());
        self.set_governor_sheet(id, sheet);
    }

    /// What a managed city builds next, if its governor has anything to offer.
    /// The kind furthest behind its share goes first; Often has two shares.
    pub(super) fn take_governor_choice(&mut self, id: u32) -> Option<Production> {
        let orders = *self.governors.production.get(&id)?;
        let city = self.city_by_id(id)?;
        if !orders.manage || city.owner != HUMAN || self.players[HUMAN].ai {
            return None;
        }
        let units: Vec<_> = self
            .buildable_units(city, UnitKind::all())
            .into_iter()
            .filter(|&kind| {
                self.can_produce(city, Production::Unit(kind)) && city.size > kind.stats().pop_cost
            })
            .filter_map(|kind| unit_role(kind).map(|role| (kind, role)))
            .collect();
        let buildings: Vec<_> = Building::all()
            .filter(|&building| {
                orders.allows(building)
                    && self.building_blocker(city, building).is_none()
                    && !(building.data().genus == Genus::SmallWonder
                        && self
                            .cities
                            .iter()
                            .any(|c| c.owner == city.owner && c.has_building(building)))
            })
            .collect();
        // The strongest unit of a kind, or else its cheapest building.
        let best = |category: usize| {
            units
                .iter()
                .filter(|(_, (role, _))| *role == category)
                .max_by_key(|(kind, (_, strength))| (*strength, kind.stats().cost))
                .map(|(kind, _)| Production::Unit(*kind))
                .or_else(|| {
                    buildings
                        .iter()
                        .filter(|&&building| serves(building, category))
                        .min_by_key(|building| building.data().cost)
                        .map(|&building| Production::Building(building))
                })
        };
        let (category, choice) = (0..CATEGORIES)
            .filter(|&category| orders.priority[category] > 0)
            .filter_map(|category| best(category).map(|choice| (category, choice)))
            .min_by(|&(a, _), &(b, _)| {
                let share =
                    |c: usize| f64::from(orders.served[c] + 1) / f64::from(orders.priority[c]);
                share(a).total_cmp(&share(b))
            })?;
        self.governors.production.get_mut(&id)?.served[category] += 1;
        Some(choice)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, Terrain};
    use super::*;

    /// A grassland world with one human city and no units.
    fn world() -> (Simulation, u32) {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 12, 24);
        let id = game.cities[0].id;
        game.cities[0].size = 3;
        (game, id)
    }

    fn order(game: &mut Simulation, id: u32, changes: &[(usize, u8)], scope: Scope, keep: bool) {
        let mut values = game.governor_sheet(id);
        let mut scopes = [Scope::City; ROWS];
        for &(row, value) in changes {
            values[row] = value;
            scopes[row] = scope;
        }
        assert!(game.apply(Command::OrderGovernor {
            city_id: id,
            values,
            scopes,
            default_for_new: keep,
        }));
    }

    /// Orders that build only the given kinds.
    fn only(wanted: &[(usize, u8)]) -> Vec<(usize, u8)> {
        let mut changes: Vec<_> = (0..CATEGORIES).map(|c| (FIRST_CATEGORY + c, 0)).collect();
        changes.push((MANAGE_PRODUCTION, 1));
        changes.extend(wanted.iter().map(|&(c, v)| (FIRST_CATEGORY + c, v)));
        changes
    }

    #[test]
    fn a_new_sheet_builds_nothing_by_itself_and_skips_settlers_and_workers() {
        let (game, id) = world();
        let sheet = game.governor_sheet(id);
        assert_eq!(sheet[MANAGE_PRODUCTION], 0);
        assert_eq!(sheet[FIRST_CATEGORY + SETTLERS], 0);
        assert_eq!(sheet[FIRST_CATEGORY + WORKERS], 0);
        assert_eq!(sheet[FIRST_CATEGORY + OFFENSE], 1);
    }

    #[test]
    fn an_order_for_all_cities_changes_only_that_row_elsewhere() {
        let (mut game, id) = world();
        game.create_city(HUMAN, 18, 24);
        let other = game.cities[1].id;
        order(&mut game, other, &[(1, 1)], Scope::City, false);
        order(&mut game, id, &[(2, 1)], Scope::All, false);
        let sheet = game.governor_sheet(other);
        assert_eq!((sheet[1], sheet[2]), (1, 1));
        assert!(game.governor_controls(other));
    }

    #[test]
    fn a_continental_order_stays_on_its_own_land() {
        let (mut game, id) = world();
        game.create_city(HUMAN, 18, 24);
        game.create_city(HUMAN, 30, 24);
        let (near, far) = (game.cities[1].id, game.cities[2].id);
        let width = game.map_wrap.width();
        let height = game.map_wrap.height();
        for y in 0..height {
            for x in [24, 25, width - 2, width - 1, 0] {
                game.tile_mut(x, y).terrain = Terrain::Ocean;
            }
        }
        order(&mut game, id, &[(1, 1)], Scope::Continent, false);
        assert_eq!(game.governor_sheet(near)[1], 1);
        assert_eq!(game.governor_sheet(far)[1], 0);
    }

    #[test]
    fn the_default_setting_is_given_to_cities_founded_later() {
        let (mut game, id) = world();
        let mut changes = only(&[(SCIENCE, 2)]);
        changes.push((3, 1));
        order(&mut game, id, &changes, Scope::City, true);
        let settler = game.spawn_unit(HUMAN, UnitKind::Settler, 18, 24);
        assert!(game.apply(Command::FoundCity(settler)));
        let new = game.cities[1].id;
        assert_eq!(game.governor_sheet(new), game.governor_sheet(id));
    }

    #[test]
    fn the_capital_default_gives_new_cities_the_capitals_orders() {
        let (mut game, id) = world();
        game.cities[0].buildings.push(Building::PALACE);
        let mut changes = only(&[(SCIENCE, 2)]);
        changes.push((3, 1));
        order(&mut game, id, &changes, Scope::City, false);
        game.human_build_preferences.capital_governor_default = true;
        let settler = game.spawn_unit(HUMAN, UnitKind::Settler, 18, 24);
        assert!(game.apply(Command::FoundCity(settler)));
        let new = game.cities[1].id;
        assert_eq!(game.governor_sheet(new), game.governor_sheet(id));
    }

    /// A managed city finishing a unit: with the repeat preference it keeps the
    /// unit, and without it the governor picks the next build.
    #[test]
    fn the_repeat_preference_keeps_a_finished_unit_over_the_governor() {
        let mut outcomes = Vec::new();
        for repeat in [false, true] {
            let (mut game, id) = world();
            order(&mut game, id, &only(&[(SETTLERS, 2)]), Scope::City, false);
            let city = game.cities.iter_mut().find(|c| c.id == id).unwrap();
            city.production = Production::Unit(UnitKind::Warrior);
            city.shields = 1000;
            game.human_build_preferences.repeat_units = repeat;
            assert!(game.apply(Command::EndTurn));
            let production = game.cities.iter().find(|c| c.id == id).unwrap().production;
            assert_eq!(game.built_units_for_human, vec![id]);
            outcomes.push(production);
        }
        assert_ne!(outcomes[0], Production::Unit(UnitKind::Warrior));
        assert_eq!(outcomes[1], Production::Unit(UnitKind::Warrior));
    }

    #[test]
    fn an_unmanaged_city_gets_no_choice() {
        let (mut game, id) = world();
        assert_eq!(game.take_governor_choice(id), None);
    }

    #[test]
    fn often_is_served_twice_as_much_as_sometimes() {
        let (mut game, id) = world();
        order(
            &mut game,
            id,
            &only(&[(DEFENSE, 2), (SETTLERS, 1)]),
            Scope::City,
            false,
        );
        let chosen: Vec<_> = (0..6)
            .map(|_| game.take_governor_choice(id).unwrap())
            .collect();
        let settlers = chosen
            .iter()
            .filter(|&&item| item == Production::Unit(UnitKind::Settler))
            .count();
        assert_eq!(settlers, 2);
    }

    #[test]
    fn wonder_bans_keep_wonders_off_the_list() {
        let orders = ProductionOrders {
            no_wonders: true,
            no_small_wonders: true,
            ..Default::default()
        };
        assert!(!orders.allows(Building::PYRAMIDS));
        assert!(!orders.allows(Building::WALL_STREET));
        assert!(orders.allows(Building::LIBRARY));
        assert!(ProductionOrders::default().allows(Building::PYRAMIDS));
    }

    #[test]
    fn a_managed_city_moves_on_to_the_governors_choice() {
        let (mut game, id) = world();
        order(&mut game, id, &only(&[(SETTLERS, 1)]), Scope::City, false);
        game.cities[0].production = Production::Unit(UnitKind::Warrior);
        game.cities[0].shields = 500;
        game.process_player_cities(HUMAN);
        assert_eq!(
            game.cities[0].production,
            Production::Unit(UnitKind::Settler)
        );
    }

    #[test]
    fn production_orders_survive_a_save() {
        let (mut game, id) = world();
        order(&mut game, id, &only(&[(CULTURE, 2)]), Scope::City, true);
        let path = std::env::temp_dir().join(format!("governor-sheet-{}", std::process::id()));
        game.save_campaign(&path).unwrap();
        let loaded = Simulation::load_campaign(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.governor_sheet(id), game.governor_sheet(id));
        assert_eq!(loaded.governors.default, game.governors.default);
    }
}
