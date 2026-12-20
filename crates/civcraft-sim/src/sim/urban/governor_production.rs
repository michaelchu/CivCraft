//! The City Governor's orders and what it builds, as Civ III defines them.

use crate::rules::Genus;
use crate::sim::CityId;
use crate::sim::{Building, CityGovernor, GovernorOrders, Production, Simulation, UnitKind};

/// An order on the governor's General page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneralOrder {
    ManageMoods,
    EmphasizeFood,
    EmphasizeProduction,
    EmphasizeCommerce,
    ManageProduction,
    NoWonders,
    NoSmallWonders,
}

const GENERAL_ORDERS: usize = 7;

impl GeneralOrder {
    pub const ALL: [Self; GENERAL_ORDERS] = [
        Self::ManageMoods,
        Self::EmphasizeFood,
        Self::EmphasizeProduction,
        Self::EmphasizeCommerce,
        Self::ManageProduction,
        Self::NoWonders,
        Self::NoSmallWonders,
    ];
}

/// A kind of production the governor can be told to favor, in the order
/// Civ III lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductionKind {
    Offense,
    Defense,
    Artillery,
    Settlers,
    Workers,
    Naval,
    Air,
    Growth,
    Shields,
    Happiness,
    Science,
    Wealth,
    Trade,
    Exploration,
    Culture,
}

const CATEGORIES: usize = 15;

impl ProductionKind {
    pub const ALL: [Self; CATEGORIES] = [
        Self::Offense,
        Self::Defense,
        Self::Artillery,
        Self::Settlers,
        Self::Workers,
        Self::Naval,
        Self::Air,
        Self::Growth,
        Self::Shields,
        Self::Happiness,
        Self::Science,
        Self::Wealth,
        Self::Trade,
        Self::Exploration,
        Self::Culture,
    ];
}

/// How often the governor builds a kind of production. Often has twice the
/// share of Sometimes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frequency {
    Never,
    Sometimes,
    Often,
}

impl Frequency {
    pub const ALL: [Self; 3] = [Self::Never, Self::Sometimes, Self::Often];

    /// Turns out of the governor's rotation: 0, 1 or 2.
    fn shares(self) -> u8 {
        self as u8
    }

    fn from_shares(shares: u8) -> Option<Self> {
        Self::ALL.get(usize::from(shares)).copied()
    }
}

/// One of the governor's orders, wherever the client shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GovernorSetting {
    General(GeneralOrder),
    Produce(ProductionKind),
}

impl GovernorSetting {
    pub fn all() -> impl Iterator<Item = Self> {
        let general = GeneralOrder::ALL.into_iter().map(Self::General);
        general.chain(ProductionKind::ALL.into_iter().map(Self::Produce))
    }
}

/// A city's governor orders: Yes or No for each General order, and how
/// often to build each kind of production.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(into = "SavedSheet", try_from = "SavedSheet")]
pub struct GovernorSheet {
    general: [bool; GENERAL_ORDERS],
    produce: [Frequency; CATEGORIES],
}

impl GovernorSheet {
    pub fn order(&self, order: GeneralOrder) -> bool {
        self.general[order as usize]
    }

    pub fn set_order(&mut self, order: GeneralOrder, value: bool) {
        self.general[order as usize] = value;
    }

    pub fn frequency(&self, kind: ProductionKind) -> Frequency {
        self.produce[kind as usize]
    }

    pub fn set_frequency(&mut self, kind: ProductionKind, value: Frequency) {
        self.produce[kind as usize] = value;
    }

    fn copy_setting(&mut self, from: &Self, setting: GovernorSetting) {
        match setting {
            GovernorSetting::General(order) => self.set_order(order, from.order(order)),
            GovernorSetting::Produce(kind) => self.set_frequency(kind, from.frequency(kind)),
        }
    }
}

/// The save format of a [`GovernorSheet`], unchanged from when the sheet was
/// stored row by row: the General orders as 0 or 1 in [`GeneralOrder::ALL`]
/// order, then each kind's shares (0 to 2) in [`ProductionKind::ALL`] order.
type SavedSheet = [u8; GENERAL_ORDERS + CATEGORIES];

impl From<GovernorSheet> for SavedSheet {
    fn from(sheet: GovernorSheet) -> Self {
        let general = sheet.general.map(u8::from);
        let produce = sheet.produce.map(Frequency::shares);
        std::array::from_fn(|at| match at.checked_sub(GENERAL_ORDERS) {
            None => general[at],
            Some(kind) => produce[kind],
        })
    }
}

impl TryFrom<SavedSheet> for GovernorSheet {
    type Error = String;

    fn try_from(saved: SavedSheet) -> Result<Self, String> {
        let (general, produce) = saved.split_at(GENERAL_ORDERS);
        let mut sheet = Self {
            general: [false; GENERAL_ORDERS],
            produce: [Frequency::Never; CATEGORIES],
        };
        for (slot, &value) in sheet.general.iter_mut().zip(general) {
            *slot = match value {
                0 => false,
                1 => true,
                _ => return Err(format!("governor order {value} is not 0 or 1")),
            };
        }
        for (slot, &value) in sheet.produce.iter_mut().zip(produce) {
            *slot = Frequency::from_shares(value)
                .ok_or_else(|| format!("governor production share {value} is above 2"))?;
        }
        Ok(sheet)
    }
}

/// Which cities an order is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    City,
    All,
    Continent,
}

/// The cities each of a sheet's orders goes to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GovernorScopes {
    general: [Scope; GENERAL_ORDERS],
    produce: [Scope; CATEGORIES],
}

impl std::ops::Index<GovernorSetting> for GovernorScopes {
    type Output = Scope;

    fn index(&self, setting: GovernorSetting) -> &Scope {
        match setting {
            GovernorSetting::General(order) => &self.general[order as usize],
            GovernorSetting::Produce(kind) => &self.produce[kind as usize],
        }
    }
}

impl std::ops::IndexMut<GovernorSetting> for GovernorScopes {
    fn index_mut(&mut self, setting: GovernorSetting) -> &mut Scope {
        match setting {
            GovernorSetting::General(order) => &mut self.general[order as usize],
            GovernorSetting::Produce(kind) => &mut self.produce[kind as usize],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProductionOrders {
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
        priority[ProductionKind::Settlers as usize] = 0;
        priority[ProductionKind::Workers as usize] = 0;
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
fn serves(building: Building, kind: ProductionKind) -> bool {
    use Building as B;
    let name = building.data().name;
    let listed = |list: &[B]| list.contains(&building);
    match kind {
        ProductionKind::Growth => listed(&[
            B::GRANARY,
            B::AQUEDUCT,
            B::HOSPITAL,
            B::HARBOR,
            B::PYRAMIDS,
            B::LONGEVITY,
        ]),
        ProductionKind::Shields => listed(&[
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
        ProductionKind::Happiness => listed(&[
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
        ProductionKind::Science => listed(&[
            B::LIBRARY,
            B::UNIVERSITY,
            B::RESEARCH_LAB,
            B::GREAT_LIBRARY,
            B::COPERNICUS_OBSERVATORY,
            B::ISAAC_NEWTONS_COLLEGE,
            B::THEORY_OF_EVOLUTION,
            B::SETI_PROGRAM,
        ]),
        ProductionKind::Wealth => listed(&[
            B::MARKETPLACE,
            B::BANK,
            B::STOCK_EXCHANGE,
            B::COURTHOUSE,
            B::WALL_STREET,
            B::A_SMITHS_TRADING_CO,
            B::FORBIDDEN_PALACE,
        ]),
        ProductionKind::Trade => {
            listed(&[B::AIRPORT, B::HARBOR, B::COLOSSUS]) || name == "Commercial Dock"
        }
        ProductionKind::Exploration => listed(&[B::LIGHTHOUSE, B::MAGELLANS_EXPEDITION]),
        ProductionKind::Culture => building.data().culture_per_turn > 0,
        _ => false,
    }
}

/// The kind a unit is, and how good it is at that.
pub(in crate::sim) fn unit_role(kind: UnitKind) -> Option<(ProductionKind, i32)> {
    if kind == UnitKind::Army || kind.is_nuclear_weapon() || kind.is_missile() {
        return None;
    }
    let stats = kind.stats();
    let bombard = kind.bombard_strength();
    Some(if stats.can_found {
        (ProductionKind::Settlers, 0)
    } else if stats.can_work {
        (ProductionKind::Workers, 0)
    } else if matches!(kind, UnitKind::Scout | UnitKind::Explorer) {
        (ProductionKind::Exploration, stats.moves)
    } else if kind.is_aircraft() {
        (ProductionKind::Air, stats.attack + bombard)
    } else if kind.is_naval() {
        (ProductionKind::Naval, stats.attack + stats.defense)
    } else if stats.attack == 0 && bombard > 0 {
        (ProductionKind::Artillery, bombard)
    } else if stats.attack > stats.defense {
        (ProductionKind::Offense, stats.attack)
    } else if stats.defense > 0 {
        (ProductionKind::Defense, stats.defense)
    } else {
        return None;
    })
}

impl Simulation {
    pub(crate) fn governor_sheet(&self, id: CityId) -> GovernorSheet {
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
        let mut sheet = GovernorSheet {
            general: [false; GENERAL_ORDERS],
            produce: [Frequency::Never; CATEGORIES],
        };
        for order in GeneralOrder::ALL {
            let value = match order {
                GeneralOrder::ManageMoods => citizens.moods,
                GeneralOrder::EmphasizeFood => citizens.food,
                GeneralOrder::EmphasizeProduction => citizens.production,
                GeneralOrder::EmphasizeCommerce => citizens.commerce,
                GeneralOrder::ManageProduction => production.manage,
                GeneralOrder::NoWonders => production.no_wonders,
                GeneralOrder::NoSmallWonders => production.no_small_wonders,
            };
            sheet.set_order(order, value);
        }
        for kind in ProductionKind::ALL {
            let shares = production.priority[kind as usize];
            sheet.set_frequency(
                kind,
                Frequency::from_shares(shares).unwrap_or(Frequency::Often),
            );
        }
        sheet
    }

    fn set_governor_sheet(&mut self, id: CityId, sheet: GovernorSheet) {
        let citizens = GovernorOrders {
            moods: sheet.order(GeneralOrder::ManageMoods),
            food: sheet.order(GeneralOrder::EmphasizeFood),
            production: sheet.order(GeneralOrder::EmphasizeProduction),
            commerce: sheet.order(GeneralOrder::EmphasizeCommerce),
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
        orders.manage = sheet.order(GeneralOrder::ManageProduction);
        orders.no_wonders = sheet.order(GeneralOrder::NoWonders);
        orders.no_small_wonders = sheet.order(GeneralOrder::NoSmallWonders);
        orders.priority = sheet.produce.map(Frequency::shares);
    }

    /// The popup's O: this city takes the whole sheet, and each row also
    /// goes to the other cities in its scope.
    pub(in crate::sim) fn order_governor(
        &mut self,
        id: CityId,
        values: GovernorSheet,
        scopes: GovernorScopes,
        default_for_new: bool,
    ) -> bool {
        let Some(city) = self
            .city_by_id(id)
            .filter(|city| self.is_viewer(city.owner))
        else {
            return false;
        };
        let land = self.continent_labels();
        let home = land[self.map_wrap.index(city.x, city.y)];
        let others: Vec<_> = self
            .cities
            .iter()
            .filter(|other| self.is_viewer(other.owner) && other.id != id)
            .map(|other| {
                let near = land[self.map_wrap.index(other.x, other.y)] == home;
                (other.id, near)
            })
            .collect();
        self.set_governor_sheet(id, values);
        for (other, near) in others {
            let mut sheet = self.governor_sheet(other);
            let before = sheet;
            for setting in GovernorSetting::all() {
                let scope = scopes[setting];
                if scope == Scope::All || (scope == Scope::Continent && near) {
                    sheet.copy_setting(&values, setting);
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
    pub(in crate::sim) fn found_governor(&mut self, id: CityId) {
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
                sheet.set_order(GeneralOrder::ManageMoods, true);
                sheet
            }),
        };
        self.governors.cities.insert(id, CityGovernor::default());
        self.set_governor_sheet(id, sheet);
    }

    /// What a managed city builds next, if its governor has anything to offer.
    /// The kind furthest behind its share goes first; Often has two shares.
    pub(in crate::sim) fn take_governor_choice(&mut self, id: CityId) -> Option<Production> {
        let orders = *self.governors.production.get(&id)?;
        let city = self.city_by_id(id)?;
        if !orders.manage || !self.is_interactive_viewer(city.owner) {
            return None;
        }
        let units: Vec<_> = self
            .buildable_units(city, UnitKind::all())
            .into_iter()
            .filter(|&kind| city.size > kind.stats().pop_cost)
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
        let best = |category: ProductionKind| {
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
        let (category, choice) = ProductionKind::ALL
            .into_iter()
            .filter(|&category| orders.priority[category as usize] > 0)
            .filter_map(|category| best(category).map(|choice| (category, choice)))
            .min_by(|&(a, _), &(b, _)| {
                let share = |c: ProductionKind| {
                    let c = c as usize;
                    f64::from(orders.served[c] + 1) / f64::from(orders.priority[c])
                };
                share(a).total_cmp(&share(b))
            })?;
        self.governors.production.get_mut(&id)?.served[category as usize] += 1;
        Some(choice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::CityId;
    use crate::sim::HUMAN;
    use crate::sim::{Command, Terrain};
    use GeneralOrder as G;
    use GovernorSetting::{General, Produce};
    use ProductionKind as K;

    /// A grassland world with one human city and no units.
    fn world() -> (Simulation, CityId) {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 12, 24);
        let id = game.cities[0].id;
        game.cities[0].size = 3;
        (game, id)
    }

    /// Sets one order: 0 or 1 for a General order, 0 to 2 for a kind.
    fn set(sheet: &mut GovernorSheet, setting: GovernorSetting, value: u8) {
        match setting {
            General(order) => sheet.set_order(order, value != 0),
            Produce(kind) => sheet.set_frequency(kind, Frequency::ALL[usize::from(value)]),
        }
    }

    fn order(
        game: &mut Simulation,
        id: CityId,
        changes: &[(GovernorSetting, u8)],
        scope: Scope,
        keep: bool,
    ) {
        let mut values = game.governor_sheet(id);
        let mut scopes = GovernorScopes::default();
        for &(setting, value) in changes {
            set(&mut values, setting, value);
            scopes[setting] = scope;
        }
        assert!(game.apply(Command::OrderGovernor {
            city_id: id,
            values,
            scopes,
            default_for_new: keep,
        }));
    }

    /// Orders that build only the given kinds.
    fn only(wanted: &[(ProductionKind, u8)]) -> Vec<(GovernorSetting, u8)> {
        let mut changes: Vec<_> = K::ALL.into_iter().map(|k| (Produce(k), 0)).collect();
        changes.push((General(G::ManageProduction), 1));
        changes.extend(wanted.iter().map(|&(k, v)| (Produce(k), v)));
        changes
    }

    #[test]
    fn a_new_sheet_builds_nothing_by_itself_and_skips_settlers_and_workers() {
        let (game, id) = world();
        let sheet = game.governor_sheet(id);
        assert!(!sheet.order(G::ManageProduction));
        assert_eq!(sheet.frequency(K::Settlers), Frequency::Never);
        assert_eq!(sheet.frequency(K::Workers), Frequency::Never);
        assert_eq!(sheet.frequency(K::Offense), Frequency::Sometimes);
    }

    #[test]
    fn an_order_for_all_cities_changes_only_that_row_elsewhere() {
        let (mut game, id) = world();
        game.create_city(HUMAN, 18, 24);
        let other = game.cities[1].id;
        order(
            &mut game,
            other,
            &[(General(G::EmphasizeFood), 1)],
            Scope::City,
            false,
        );
        order(
            &mut game,
            id,
            &[(General(G::EmphasizeProduction), 1)],
            Scope::All,
            false,
        );
        let sheet = game.governor_sheet(other);
        assert!(sheet.order(G::EmphasizeFood) && sheet.order(G::EmphasizeProduction));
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
        let food = General(G::EmphasizeFood);
        order(&mut game, id, &[(food, 1)], Scope::Continent, false);
        assert!(game.governor_sheet(near).order(G::EmphasizeFood));
        assert!(!game.governor_sheet(far).order(G::EmphasizeFood));
    }

    #[test]
    fn the_default_setting_is_given_to_cities_founded_later() {
        let (mut game, id) = world();
        let mut changes = only(&[(K::Science, 2)]);
        changes.push((General(G::EmphasizeCommerce), 1));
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
        let mut changes = only(&[(K::Science, 2)]);
        changes.push((General(G::EmphasizeCommerce), 1));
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
            order(
                &mut game,
                id,
                &only(&[(K::Settlers, 2)]),
                Scope::City,
                false,
            );
            let city = game.cities.iter_mut().find(|c| c.id == id).unwrap();
            city.production = Production::Unit(UnitKind::Warrior);
            city.shields = 1000;
            game.human_build_preferences.repeat_units = repeat;
            assert!(game.apply(Command::EndTurn));
            let production = game.cities.iter().find(|c| c.id == id).unwrap().production;
            assert_eq!(game.human_notifications.built_units.len(), 1);
            assert_eq!(game.human_notifications.built_units[0].city, id);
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
            &only(&[(K::Defense, 2), (K::Settlers, 1)]),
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
    fn governor_requires_population_to_survive_a_settler_build() {
        let (mut game, id) = world();
        order(
            &mut game,
            id,
            &only(&[(K::Settlers, 1)]),
            Scope::City,
            false,
        );
        let settler = UnitKind::Settler;
        game.cities[0].size = settler.stats().pop_cost;
        assert!(game.unit_buildable(&game.cities[0], settler));
        assert_eq!(game.take_governor_choice(id), None);
        game.cities[0].size += 1;
        assert_eq!(
            game.take_governor_choice(id),
            Some(Production::Unit(settler))
        );
    }

    #[test]
    fn a_managed_city_moves_on_to_the_governors_choice() {
        let (mut game, id) = world();
        order(
            &mut game,
            id,
            &only(&[(K::Settlers, 1)]),
            Scope::City,
            false,
        );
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
        order(&mut game, id, &only(&[(K::Culture, 2)]), Scope::City, true);
        let path = std::env::temp_dir().join(format!("governor-sheet-{}", std::process::id()));
        game.save_campaign(&path).unwrap();
        let loaded = Simulation::load_campaign(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.governor_sheet(id), game.governor_sheet(id));
        assert_eq!(loaded.governors.default, game.governors.default);
    }

    #[test]
    fn a_sheet_keeps_its_saved_layout() {
        let (mut game, id) = world();
        let mut changes = only(&[(K::Offense, 2), (K::Culture, 1)]);
        changes.push((General(G::NoWonders), 1));
        order(&mut game, id, &changes, Scope::City, false);
        let saved = SavedSheet::from(game.governor_sheet(id));
        assert_eq!(
            saved,
            [
                0, 0, 0, 0, 1, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1
            ]
        );
        assert_eq!(GovernorSheet::try_from(saved), Ok(game.governor_sheet(id)));
        let mut bad = saved;
        bad[0] = 2;
        assert!(GovernorSheet::try_from(bad).is_err());
        bad = saved;
        bad[21] = 3;
        assert!(GovernorSheet::try_from(bad).is_err());
    }
}
