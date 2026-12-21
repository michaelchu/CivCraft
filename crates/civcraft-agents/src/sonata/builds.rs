//! E9 for the items that are not units: what a building is worth to a city,
//! by category, and the city's best building under the posture.
//!
//! Values are per-turn yield equivalents (a food, shield or trade point is
//! 1, a content face `CONTENT_VALUE`, a culture point `CULTURE_VALUE`), read
//! from the city screen ([`SeatView::city_details`]) and the seat's rates.
//! The effects are the game's published ones (a Marketplace adds half to tax
//! and luxury, a Temple makes one content, and so on); they are not read
//! from the rules, so a building the table does not name is worth only its
//! culture.

use super::civilization::Strategy;
use super::constants::{
    BARRACKS_WARNED_VALUE, CONTENT_VALUE, CULTURE_VALUE, DEFENCE_WAR_WEIGHT, DEFENCE_WEIGHT,
    MAX_BUILD_TURNS, UPKEEP_WEIGHT, WALLS_FRONT_VALUE, WALLS_WARNED_VALUE, WONDER_MIN_SHIELDS,
    WONDER_VALUE,
};
use super::geometry::Grid;
use super::memory::Posture;
use civcraft_sim::agent_api::{
    Building, CityDetails, CityId, Government, GrowthRules, OwnCity, Production,
    PublishedBuildingEffects, SeatView, Terrain, published_building_effects,
};

/// A city's current comparative advantage. Its assignment can change while
/// the existing production queue keeps the shields already invested.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Specialty {
    Frontier,
    Resource,
    Settlers,
    Arsenal,
    Port,
    Culture,
    Industry,
    Research,
    Trade,
    #[default]
    Growth,
}

/// E9's categories for buildings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Category {
    Growth,
    Production,
    Science,
    Gold,
    Culture,
    Happiness,
    Wonder,
    Military,
    /// Walls and barracks for a city on a menacing rival's front (wave 5B):
    /// weighted in every posture, as a war comes to us whatever we chose.
    Defence,
}

/// E9's `posture_weight(category)`.
pub(crate) fn posture_weight(posture: Posture, category: Category) -> f64 {
    use Category::{
        Culture, Defence, Gold, Growth, Happiness, Military, Production, Science, Wonder,
    };
    match (posture, category) {
        (Posture::War, Defence) => DEFENCE_WAR_WEIGHT,
        (_, Defence) => DEFENCE_WEIGHT,
        (Posture::Expand, Growth) => 1.2,
        (Posture::Expand, Production) => 1.0,
        (Posture::Expand, Science | Gold) => 0.8,
        (Posture::Expand, Culture) => 0.5,
        (Posture::Expand, Wonder) => 0.4,
        (Posture::Build, Science) => 1.2,
        (Posture::Build, Culture) => 0.8,
        (Posture::War, Growth | Science) => 0.6,
        (Posture::War, Culture | Wonder) => 0.3,
        (Posture::War, Military) => 1.5,
        (Posture::Recover, Growth) => 0.5,
        (Posture::Recover, Happiness | Gold) => 1.5,
        (Posture::Recover, Science) => 0.3,
        (Posture::Recover, Culture) => 0.2,
        (Posture::Recover, Wonder) => 0.0,
        (_, Military) => 0.0,
        _ => 1.0,
    }
}

/// What E9 needs to know of one of our cities.
#[cfg_attr(test, derive(Default))]
#[derive(Clone, Debug)]
pub(crate) struct CityState {
    pub(super) strategy: Strategy,
    id: Option<CityId>,
    pub(super) specialty: Option<Specialty>,
    pub(super) unroaded: usize,
    pub(super) resource_site: bool,
    /// Only legal choices and the existing queue need a shield estimate.
    shield_prices: Vec<(Building, i32)>,
    pub(crate) size: i32,
    pub(crate) trade: i32,
    pub(crate) shield_surplus: i32,
    pub(crate) shields_stored: i32,
    /// The Civil Engineers' store and points a turn, for buildings only.
    pub(crate) engineer_shields: i32,
    pub(crate) engineer_output: i32,
    pub(crate) food_surplus: i32,
    pub(crate) food_stored: i32,
    pub(crate) growth: GrowthRules,
    /// Citizens a content face would help: unhappy beyond the happy, angry
    /// counting twice, plus entertainers who could go back to work.
    pub(crate) unrest: i32,
    pub(crate) buildings: Vec<Building>,
    /// The game's upkeep for each building type here, by building index.
    pub(crate) upkeep: Vec<i32>,
    pub(crate) fresh_water: bool,
    pub(crate) coastal: bool,
    /// Worked water tiles.
    pub(crate) water_worked: i32,
    /// Per-turn value before upkeep, interpolated with the legacy heuristic.
    courthouse: f64,
    /// Avoid spending the distance benefit of a second centre on the Palace.
    centre_discount: f64,
}

impl CityState {
    pub(crate) fn read(
        view: &SeatView<'_>,
        grid: Grid,
        city: &OwnCity,
        capital: Option<(i32, i32)>,
        corruption_weight: f64,
    ) -> Option<Self> {
        let details = view.city_details(city.id)?;
        let mut state = Self::from_details(view, grid, city, &details, capital);
        if corruption_weight > 0.0 {
            if let Some((shields, trade)) = view.courthouse_gain(city.id) {
                let recovered = f64::from(shields + trade);
                state.courthouse += corruption_weight * (recovered - state.courthouse);
            }
            if state.has(Building::PALACE) {
                state.centre_discount = corruption_weight;
            }
        }
        Some(state)
    }

    pub(crate) fn from_details(
        view: &SeatView<'_>,
        grid: Grid,
        city: &OwnCity,
        details: &CityDetails,
        capital: Option<(i32, i32)>,
    ) -> Self {
        let centre = (city.x, city.y);
        let mut resource_site = false;
        let neighbours: Vec<Terrain> = grid
            .ring(centre, 1)
            .into_iter()
            .filter_map(|(x, y)| view.tile(x, y))
            .map(|tile| {
                resource_site |= tile.owner == Some(view.seat())
                    && !tile.road
                    && !tile.railroad
                    && !tile.terrain.is_water()
                    && tile
                        .resource
                        .is_some_and(|r| r.is_strategic() || r.is_luxury());
                tile.terrain
            })
            .collect();
        let mood = details.mood;
        // Anarchy charges for no building, but a building outlasts it.
        // Despotism charges the full price.
        let government = match view.government() {
            Government::ANARCHY => Government::DESPOTISM,
            government => government,
        };
        let upkeep = view
            .building_prices_under(city.id, government)
            .expect("one of the seat's own cities");
        let mut unroaded = 0;
        let water_worked = details
            .worked_tiles
            .iter()
            .filter_map(|&(x, y)| view.tile(x, y))
            .filter(|tile| {
                let water = tile.terrain.is_water();
                unroaded += usize::from(!water && !tile.road && !tile.railroad);
                water
            })
            .count() as i32;
        Self {
            strategy: Strategy::read(view),
            id: Some(city.id),
            specialty: None,
            unroaded,
            resource_site,
            shield_prices: city
                .build_choices
                .iter()
                .chain([&city.production])
                .filter_map(|choice| match *choice {
                    Production::Building(b) => Some((b, view.building_shields(b))),
                    _ => None,
                })
                .collect(),
            size: details.size,
            trade: details.trade,
            shield_surplus: details.shield_surplus,
            shields_stored: details.shields_stored,
            engineer_shields: details.engineer_shields,
            engineer_output: details.engineer_output,
            food_surplus: details.food_surplus,
            food_stored: details.food_stored,
            growth: details.growth,
            unrest: (mood.unhappy + 2 * mood.angry - mood.happy).max(0) + details.specialists[2],
            buildings: details.buildings.clone(),
            upkeep,
            fresh_water: details.fresh_water,
            coastal: neighbours
                .iter()
                .any(|terrain| matches!(terrain, Terrain::Coast | Terrain::Sea | Terrain::Ocean)),
            water_worked,
            courthouse: 0.3
                * f64::from(details.trade)
                * f64::from(capital.map_or(0, |cap| grid.distance(cap, centre)).min(12))
                / 12.0,
            centre_discount: 0.0,
        }
    }

    /// The gold this building costs, or would cost, here each turn.
    pub(crate) fn upkeep(&self, building: Building) -> i32 {
        self.upkeep[building.0]
    }

    fn has(&self, building: Building) -> bool {
        self.buildings.contains(&building)
    }
}

/// The empire-wide facts E9 reads.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EmpireState {
    pub(crate) investment: super::economy::investment::Forecast,
    pub(crate) victory: super::victory::Plan,
    pub(crate) posture: Posture,
    /// Science, tax and luxury, in percent.
    pub(crate) rates: [i32; 3],
    /// Gold per turn the treasury can still give to new upkeep (E15).
    pub(crate) spare_gold: i32,
    /// The city can start a Great Wonder under the current expansion plan
    /// and no other city is building one.
    pub(crate) wonder_allowed: bool,
    /// A wall or barracks would serve the garrison (the plan layer's call).
    pub(crate) exposed: bool,
    /// The city's front (wave 5B): the menace, 0 to 2, of the most
    /// menacing rival with a city within `HOLD_DISTANCE` (E7).
    pub(crate) front: u8,
    /// Wave 6B: a menacing rival fields an attacker stronger than our best
    /// defender (`defense::outclassed`): walls on any front are worth what
    /// they are worth on a warned one.
    pub(crate) outclassed: bool,
}

/// Per-turn value of a building's published gold and luxury output bonuses.
/// Preserves the exact `(pct / 100.0) * trade * (tax + luxury) / 100.0`
/// floating-point expression when both modifiers are equal, and evaluates tax
/// and luxury contributions independently when they differ.
fn trade_bonus_value(effects: PublishedBuildingEffects, trade: f64, tax: f64, luxury: f64) -> f64 {
    if effects.gold_bonus_pct == effects.luxury_bonus_pct {
        (f64::from(effects.gold_bonus_pct) / 100.0) * trade * (tax + luxury) / 100.0
    } else {
        (f64::from(effects.gold_bonus_pct) / 100.0) * trade * tax / 100.0
            + (f64::from(effects.luxury_bonus_pct) / 100.0) * trade * luxury / 100.0
    }
}

/// Content faces from a building, valued for the city's unrest now and a
/// little for growth to come.
fn happiness(city: &CityState, faces: i32) -> f64 {
    CONTENT_VALUE * (f64::from(faces.min(city.unrest)) + 0.3 * f64::from(faces))
}

/// What `building` is worth to the city per turn, and its category; `None`
/// for a building E9 does not choose (spaceship parts, the Palace, wonders
/// that only enable others).
pub(crate) fn value(
    building: Building,
    city: &CityState,
    empire: &EmpireState,
) -> Option<(Category, f64)> {
    use Category::{
        Culture, Defence, Gold, Growth, Happiness, Military, Production, Science, Wonder,
    };
    let data = building.data();
    let [science, tax, luxury] = empire.rates.map(f64::from);
    let trade = f64::from(city.trade);
    let shields = f64::from(city.shield_surplus.max(0));
    let food = f64::from(city.food_surplus.max(0));
    let growing = city.food_surplus > 0;
    let effects = published_building_effects(building, None);
    if let Some(value) = empire.victory.project(building) {
        return Some((Wonder, value));
    }
    let (category, value) = match building {
        Building::TEMPLE | Building::COLOSSEUM | Building::CATHEDRAL => {
            (Happiness, happiness(city, effects.make_content))
        }
        Building::MARKETPLACE => (
            Gold,
            // Published tax bonus, plus Sonata's
            // heuristic extra content face when luxury spending is active.
            trade_bonus_value(effects, trade, tax, luxury)
                + if luxury > 0.0 {
                    happiness(city, 1)
                } else {
                    0.0
                },
        ),
        Building::BANK | Building::STOCK_EXCHANGE => {
            (Gold, trade_bonus_value(effects, trade, tax, luxury))
        }
        Building::LIBRARY | Building::UNIVERSITY | Building::RESEARCH_LAB => (
            Science,
            (f64::from(effects.science_bonus_pct) / 100.0) * trade * science / 100.0,
        ),
        Building::GRANARY => (
            Growth,
            if growing && city.size < 12 {
                1.0 + 0.5 * food
            } else {
                0.0
            },
        ),
        Building::AQUEDUCT => (
            Growth,
            if city.fresh_water {
                0.0
            } else if city.size >= 5 && growing {
                4.0 + food
            } else if city.size >= 4 {
                1.0
            } else {
                0.0
            },
        ),
        Building::HOSPITAL => (
            Growth,
            if city.size >= 11 && growing {
                4.0 + food
            } else {
                0.0
            },
        ),
        Building::HARBOR => (
            Growth,
            2.0 * f64::from(city.water_worked) + if city.coastal { 0.5 } else { 0.0 },
        ),
        Building::COMMERCIAL_DOCK => (Gold, f64::from(city.water_worked)),
        Building::COURTHOUSE => (Gold, city.courthouse),
        Building::FACTORY
        | Building::MFG_PLANT
        | Building::POWER_PLANT
        | Building::HYDRO_PLANT
        | Building::SOLAR_PLANT
        | Building::NUCLEAR_PLANT => (
            Production,
            (f64::from(effects.shield_bonus_pct) / 100.0) * shields,
        ),
        Building::MASS_TRANSIT | Building::RECYCLING_CENTER => {
            (Growth, if city.size > 12 { 1.0 } else { 0.0 })
        }
        Building::CITY_WALLS => match empire.front {
            0 => (Military, if empire.exposed { 3.0 } else { 0.0 }),
            1 if !empire.outclassed => (Defence, WALLS_FRONT_VALUE),
            _ => (Defence, WALLS_WARNED_VALUE),
        },
        Building::BARRACKS if empire.front >= 2 => (Defence, BARRACKS_WARNED_VALUE),
        Building::BARRACKS => (Military, 2.0),
        _ => match genus(building) {
            Genus::Great => {
                if city.shield_surplus < WONDER_MIN_SHIELDS || !empire.wonder_allowed {
                    return None;
                }
                (Wonder, WONDER_VALUE)
            }
            Genus::Small => (Culture, 1.0),
            Genus::Improvement => (Culture, 0.0),
            Genus::Other => return None,
        },
    };
    let culture = CULTURE_VALUE * f64::from(data.culture_per_turn);
    Some((category, value + culture))
}

/// A building's kind in the catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Genus {
    Improvement,
    Small,
    Great,
    Other,
}

/// The building's genus, compared with buildings of known kind (the
/// catalog's own type is not in the agent interface).
pub(crate) fn genus(building: Building) -> Genus {
    let genus = building.data().genus;
    if genus == Building::PYRAMIDS.data().genus {
        Genus::Great
    } else if genus == Building::HEROIC_EPIC.data().genus {
        Genus::Small
    } else if genus == Building::TEMPLE.data().genus {
        Genus::Improvement
    } else {
        Genus::Other
    }
}

/// E9's utility of building `building` in the city: weighted value less
/// upkeep, over the turns it takes. `None` when it should not be built: no
/// value, too slow, or upkeep the treasury cannot carry.
pub(crate) fn utility(
    building: Building,
    city: &CityState,
    empire: &EmpireState,
    current: Production,
) -> Option<f64> {
    assess(building, city, empire, current).ok()
}
pub(super) fn assess(
    building: Building,
    city: &CityState,
    empire: &EmpireState,
    current: Production,
) -> Result<f64, &'static str> {
    let upkeep = city.upkeep(building);
    let (category, value) = value(building, city, empire).ok_or("rule")?;
    let value = if matches!(
        building,
        Building::FORBIDDEN_PALACE | Building::SECRET_POLICE_HQ
    ) && current != Production::Building(building)
    {
        value * (1.0 - city.centre_discount)
    } else {
        value
    };
    let weight = match (city.specialty, category) {
        // An arsenal pays for training before a war. A science centre far
        // from the fighting keeps useful investments open through recovery.
        (Some(Specialty::Arsenal), Category::Military) if building == Building::BARRACKS => 1.5,
        (Some(Specialty::Research), Category::Science) if empire.front == 0 => {
            posture_weight(empire.posture, category).max(1.0)
        }
        _ => posture_weight(empire.posture, category),
    };
    let weighted =
        empire.victory.weight(category) * weight * value - UPKEEP_WEIGHT * f64::from(upkeep);
    if upkeep > 0 && upkeep > empire.spare_gold && !empire.investment.permits(upkeep, weighted) {
        return Err("cash");
    }
    if weighted <= 0.0 {
        return Err("value");
    }
    let stored = if current == Production::Building(building) {
        city.shields_stored
    } else {
        0
    } + city.engineer_shields;
    let cost = city
        .shield_prices
        .iter()
        .find_map(|&(b, price)| (b == building).then_some(price))
        .unwrap_or_else(|| building.data().cost);
    let remaining = f64::from((cost - stored).max(1));
    let rate = (city.shield_surplus + city.engineer_output).max(1);
    let turns = (remaining / f64::from(rate)).ceil();
    if turns > MAX_BUILD_TURNS || !empire.victory.can_finish(turns) {
        return Err("time");
    }
    // Rank only viable investments. Preferences cannot open a budget
    // exception or relax the maximum build time. A cheaper building has
    // already earned its shorter ETA, so never boost a discount itself.
    let strategic = if empire
        .victory
        .culture_city()
        .is_none_or(|id| Some(id) == city.id)
    {
        empire.victory.weighted_building(building)
    } else {
        1.0
    };
    Ok(weighted / turns
        * specialization(city, empire, category)
        * strategic
        * focus(city, category, building))
}

/// Rank viable uses of this city's shields. Examples include a harbour
/// serving a productive port, and a culture-producing Library serving two
/// purposes in a cultural centre. The treasury test above still applies.
fn focus(city: &CityState, category: Category, building: Building) -> f64 {
    use Specialty::*;
    match (city.specialty, category) {
        (Some(Port), _) if matches!(building, Building::HARBOR | Building::COMMERCIAL_DOCK) => 1.65,
        (Some(Culture), _) if building.data().culture_per_turn > 0 => 1.55,
        (Some(Settlers | Growth), Category::Growth)
        | (Some(Research), Category::Science)
        | (Some(Trade), Category::Gold)
        | (Some(Industry), Category::Production)
        | (Some(Arsenal | Frontier), Category::Defence | Category::Military) => 1.5,
        (Some(Frontier | Resource), _) if building.data().culture_per_turn > 0 => 1.25,
        _ => 1.0,
    }
}

fn specialization(city: &CityState, empire: &EmpireState, category: Category) -> f64 {
    let traits = &city.strategy;
    let [science, tax, luxury] = empire.rates;
    let peaceful = matches!(empire.posture, Posture::Expand | Posture::Build);
    let opportunity = match category {
        Category::Science if traits.scientific && peaceful => city.trade * science / 100,
        Category::Gold if traits.commercial => city.trade * (tax + luxury) / 100,
        Category::Happiness if traits.religious => 4 * city.unrest,
        Category::Culture if traits.religious && peaceful && empire.front > 0 => 4,
        Category::Production if traits.industrious && peaceful => city.shield_surplus,
        Category::Growth if traits.agricultural && peaceful => 2 * city.food_surplus,
        Category::Military if traits.militaristic => city.shield_surplus,
        _ => 0,
    };
    1.0 + 0.015 * f64::from(opportunity.clamp(0, 10))
}

/// The best building the city may build now by E9, if any is worth it.
pub(crate) fn best_building(
    city: &OwnCity,
    state: &CityState,
    empire: &EmpireState,
    reserved: impl Fn(Building) -> bool,
) -> Option<Building> {
    city.build_choices
        .iter()
        .filter_map(|choice| match *choice {
            Production::Building(building)
                if building != Building::COINAGE && building != Building::PALACE =>
            {
                Some(building)
            }
            _ => None,
        })
        .filter(|&building| !state.has(building) && !reserved(building))
        .filter_map(|building| Some((utility(building, state, empire, city.production)?, building)))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.0.cmp(&a.1.0)))
        .map(|(_, building)| building)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_city() -> CityState {
        let mut upkeep = vec![1; 128];
        upkeep[Building::CITY_WALLS.0] = 0;
        CityState {
            strategy: Strategy::default(),
            id: None,
            specialty: None,
            unroaded: 0,
            resource_site: false,
            shield_prices: Vec::new(),
            size: 6,
            trade: 20,
            shield_surplus: 10,
            shields_stored: 0,
            engineer_shields: 0,
            engineer_output: 0,
            food_surplus: 4,
            food_stored: 0,
            growth: GrowthRules::default(),
            unrest: 2,
            buildings: Vec::new(),
            upkeep,
            fresh_water: false,
            coastal: true,
            water_worked: 3,
            courthouse: 2.5,
            centre_discount: 0.0,
        }
    }

    fn sample_empire(posture: Posture, rates: [i32; 3]) -> EmpireState {
        EmpireState {
            investment: Default::default(),
            victory: Default::default(),
            posture,
            rates,
            spare_gold: 10,
            wonder_allowed: true,
            exposed: false,
            front: 0,
            outclassed: false,
        }
    }

    #[test]
    fn published_building_valuations_match_characterization_baseline() {
        let city = sample_city();
        let empire = sample_empire(Posture::Build, [50, 30, 20]);
        let check = |building: Building, expected_cat: Category, expected_val: f64| {
            let (cat, val) = value(building, &city, &empire).expect("valued building");
            assert_eq!(cat, expected_cat, "{building:?}");
            assert!(
                (val - expected_val).abs() < 1e-12,
                "{building:?}: got {val}, expected {expected_val}"
            );
        };

        // Happiness buildings (content faces + culture).
        check(
            Building::TEMPLE,
            Category::Happiness,
            CONTENT_VALUE * (1.0 + 0.3)
                + CULTURE_VALUE * f64::from(Building::TEMPLE.data().culture_per_turn),
        );
        check(
            Building::COLOSSEUM,
            Category::Happiness,
            CONTENT_VALUE * (2.0 + 0.6)
                + CULTURE_VALUE * f64::from(Building::COLOSSEUM.data().culture_per_turn),
        );
        check(
            Building::CATHEDRAL,
            Category::Happiness,
            CONTENT_VALUE * (2.0 + 0.9)
                + CULTURE_VALUE * f64::from(Building::CATHEDRAL.data().culture_per_turn),
        );

        // Trade-multiplying buildings (50% of tax or 50% of science).
        check(
            Building::MARKETPLACE,
            Category::Gold,
            0.5 * 20.0 * 30.0 / 100.0 + CONTENT_VALUE * (1.0 + 0.3),
        );
        check(Building::BANK, Category::Gold, 0.5 * 20.0 * 30.0 / 100.0);
        check(
            Building::STOCK_EXCHANGE,
            Category::Gold,
            0.5 * 20.0 * 30.0 / 100.0,
        );
        for sci in [
            Building::LIBRARY,
            Building::UNIVERSITY,
            Building::RESEARCH_LAB,
        ] {
            check(
                sci,
                Category::Science,
                0.5 * 20.0 * 50.0 / 100.0 + CULTURE_VALUE * f64::from(sci.data().culture_per_turn),
            );
        }

        // Shield-multiplying buildings (50% for standard plants/factory, 100% for nuclear).
        for prod in [
            Building::FACTORY,
            Building::MFG_PLANT,
            Building::POWER_PLANT,
            Building::HYDRO_PLANT,
            Building::SOLAR_PLANT,
        ] {
            check(prod, Category::Production, 0.5 * 10.0);
        }
        check(Building::NUCLEAR_PLANT, Category::Production, 10.0);

        // Marketplace without luxury rate omits the bonus content face.
        let no_lux = sample_empire(Posture::Build, [60, 40, 0]);
        let (_, mkt_no_lux) = value(Building::MARKETPLACE, &city, &no_lux).unwrap();
        assert!((mkt_no_lux - 0.5 * 20.0 * 40.0 / 100.0).abs() < 1e-12);
    }

    #[test]
    fn discounted_shields_reduce_eta_without_changing_affordability() {
        let mut city = sample_city();
        let empire = sample_empire(Posture::Build, [50, 50, 0]);
        let b = Building::LIBRARY;
        let current = Production::Building(b);
        let base = utility(b, &city, &empire, current).unwrap();
        city.shield_prices.push((b, b.data().cost / 2));
        assert_eq!(utility(b, &city, &empire, current), Some(2.0 * base));
        city.strategy.scientific = true;
        assert!(utility(b, &city, &empire, current).unwrap() > 2.0 * base);
        let broke = EmpireState {
            spare_gold: 0,
            ..empire
        };
        assert_eq!(assess(b, &city, &broke, current), Err("cash"));
    }

    #[test]
    fn specialization_needs_real_local_output() {
        let mut city = sample_city();
        let mut empire = sample_empire(Posture::Build, [50, 50, 0]);
        city.strategy.commercial = true;
        city.strategy.scientific = true;
        assert!(specialization(&city, &empire, Category::Gold) > 1.0);
        assert!(specialization(&city, &empire, Category::Science) > 1.0);
        empire.rates = [100, 0, 0];
        assert_eq!(specialization(&city, &empire, Category::Gold), 1.0);
        empire.posture = Posture::War;
        assert_eq!(specialization(&city, &empire, Category::Science), 1.0);
        city.strategy.religious = true;
        assert!(specialization(&city, &empire, Category::Happiness) > 1.0);
        city.unrest = 0;
        assert_eq!(specialization(&city, &empire, Category::Happiness), 1.0);
    }

    #[test]
    fn utility_respects_upkeep_budget_and_posture_weights() {
        let city = sample_city();
        let broke = EmpireState {
            spare_gold: 0,
            ..sample_empire(Posture::Build, [50, 50, 0])
        };
        assert_eq!(
            utility(
                Building::LIBRARY,
                &city,
                &broke,
                Production::Building(Building::COINAGE)
            ),
            None
        );
        let funded = sample_empire(Posture::Build, [50, 50, 0]);
        let u_lib = utility(
            Building::LIBRARY,
            &city,
            &funded,
            Production::Building(Building::COINAGE),
        )
        .unwrap();
        let u_bank = utility(
            Building::BANK,
            &city,
            &funded,
            Production::Building(Building::COINAGE),
        )
        .unwrap();
        assert!(
            u_lib > u_bank,
            "Build posture favors Library over Bank at 50/50"
        );
    }

    #[test]
    fn trade_bonus_value_handles_equal_and_independent_gold_luxury_modifiers() {
        let fx = |gold_bonus_pct, luxury_bonus_pct| PublishedBuildingEffects {
            gold_bonus_pct,
            luxury_bonus_pct,
            ..PublishedBuildingEffects::default()
        };

        // Equal modifiers preserve the exact bit-for-bit expression.
        for (trade, tax, lux) in [(20.0, 30.0, 20.0), (17.0, 40.0, 10.0), (7.0, 60.0, 40.0)] {
            let legacy = 0.5 * trade * (tax + lux) / 100.0;
            assert_eq!(
                trade_bonus_value(fx(50, 50), trade, tax, lux).to_bits(),
                legacy.to_bits()
            );
        }

        // Unequal modifiers apply gold_bonus_pct to tax and luxury_bonus_pct to luxury.
        let mixed = trade_bonus_value(fx(50, 25), 20.0, 40.0, 20.0);
        assert!((mixed - (4.0 + 1.0)).abs() < 1e-12);

        // Zero gold modifier still values luxury spending.
        assert!((trade_bonus_value(fx(0, 50), 20.0, 40.0, 20.0) - 2.0).abs() < 1e-12);
        // Zero luxury modifier still values tax spending.
        assert!((trade_bonus_value(fx(50, 0), 20.0, 40.0, 20.0) - 4.0).abs() < 1e-12);
        // Zero tax or zero luxury spending.
        assert!((trade_bonus_value(fx(75, 25), 20.0, 0.0, 20.0) - 1.0).abs() < 1e-12);
        assert!((trade_bonus_value(fx(75, 25), 20.0, 40.0, 0.0) - 6.0).abs() < 1e-12);
        // Fractional trade and percentages.
        assert!((trade_bonus_value(fx(33, 67), 15.0, 30.0, 10.0) - (1.485 + 1.005)).abs() < 1e-12);
    }
}
