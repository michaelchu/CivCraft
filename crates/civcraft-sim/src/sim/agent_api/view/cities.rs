//! The seat's own cities in detail (its city screens), its rates, a mood
//! forecast at other rates, and its empire's output under each government
//! it may adopt. Only the seat's own cities are read, whole.

use super::SeatView;
pub use crate::rules::engine_rules::PublishedBuildingEffects;
pub use crate::sim::cities::GrowthRules;
use crate::sim::economy::EconomicRates;
use crate::sim::{Building, City, CityId, Government, Simulation, Specialist};

/// Nominal published city-level output bonuses and content faces for `building`
/// under `government`, read from the campaign's authoritative effect table.
///
/// This returns static nominal contributions only (independent of live city
/// state, obsolescence, active wonders, or mutual-exclusion replacement);
/// see [`PublishedBuildingEffects`] and
/// `RulesetData::published_building_effects` for the exact requirement contract.
pub fn published_building_effects(
    building: Building,
    government: Option<Government>,
) -> PublishedBuildingEffects {
    crate::rules::engine_rules::RulesetData::campaign_default()
        .published_building_effects(building, government.map(Government::name))
}

/// One of the seat's cities as its city screen shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CityDetails {
    pub id: CityId,
    pub size: i32,
    /// Food in store, and the food the city needs to grow.
    pub food_stored: i32,
    pub food_box: i32,
    /// How the store turns into citizens, and the size the city cannot pass.
    pub growth: GrowthRules,
    /// The city has fresh water, so it never needs an Aqueduct.
    pub fresh_water: bool,
    /// Food left each turn after citizens and units eat (negative when
    /// starving; 0 in disorder).
    pub food_surplus: i32,
    /// Shields in the production box, and shields added each turn after
    /// unit upkeep (0 output in disorder).
    pub shields_stored: i32,
    pub shield_surplus: i32,
    /// The Civil Engineers' separate store and what they add to it each turn
    /// while the city builds an improvement, a wonder or a spaceship part
    /// (`Production::takes_engineers`). It counts towards those items only.
    pub engineer_shields: i32,
    pub engineer_output: i32,
    /// Trade after corruption.
    pub trade: i32,
    pub mood: CityMood,
    pub buildings: Vec<Building>,
    /// Tiles worked by citizens, the centre not included.
    pub worked_tiles: Vec<(i32, i32)>,
    /// Specialists by kind, in `Specialist::ALL` order (scientist, taxman,
    /// entertainer, policeman, civil engineer): the index
    /// `Command::Specialist` takes, which refuses one whose
    /// `Specialist::prerequisite` the seat does not know.
    pub specialists: [i32; 5],
}

/// A city's citizens by mood, at some rates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CityMood {
    pub city: CityId,
    pub happy: i32,
    pub content: i32,
    pub unhappy: i32,
    pub angry: i32,
    /// In civil disorder: fewer happy than unhappy (angry counting twice).
    pub disorder: bool,
    /// Luxury the city gets at these rates.
    pub luxury: i32,
}

/// The seat's empire output per turn under one government, its citizens
/// left where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GovernmentEstimate {
    pub government: Government,
    pub food: i32,
    pub shields: i32,
    pub trade: i32,
}

/// Support slots for the seat's current cities and units under one government.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitSupport {
    /// None when all units are supported without limit.
    pub free: Option<i32>,
    /// Only units that count against the national allowance.
    pub eligible: i32,
    pub price: i32,
}

impl UnitSupport {
    /// Total gold per turn with this many extra support-eligible units.
    pub fn gold_with(self, extra: i32) -> i32 {
        let Some(free) = self.free else { return 0 };
        self.eligible
            .saturating_add(extra)
            .saturating_sub(free)
            .max(0)
            .saturating_mul(self.price)
    }
}

/// A one-turn projection at fixed population, work assignments and production.
/// It excludes balance-dependent interest, new builds and one-off payments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BudgetForecast {
    pub science: i32,
    pub city_gold: i32,
    pub coinage: i32,
    pub deal_gold: i32,
    pub building_upkeep: i32,
    pub unit_upkeep: i32,
    pub disordered_cities: usize,
}

impl BudgetForecast {
    /// Treasury change, counting each unit exactly once including homeless units.
    pub fn net_gold(self) -> i32 {
        self.city_gold + self.coinage + self.deal_gold - self.building_upkeep - self.unit_upkeep
    }
}

fn valid_rates(rates: [i32; 3], max: i32) -> bool {
    EconomicRates::from_array(rates).is_some_and(|split| split.within_cap(max))
}

/// Split nonnegative trade into science, tax and luxury before bonuses and
/// specialists. This only does arithmetic, so no government cap applies.
/// Invalid rates and values too large to multiply by 100 return None.
pub fn allocate_trade(trade: i32, rates: [i32; 3]) -> Option<[i32; 3]> {
    let allocation = EconomicRates::from_array(rates)?.allocate(trade)?;
    Some([allocation.science, allocation.tax, allocation.luxury])
}

impl<'a> SeatView<'a> {
    /// The seat's science, tax and luxury rates, in percent.
    pub fn rates(&self) -> [i32; 3] {
        self.sim.players[self.seat].rates
    }

    /// The highest single rate the seat's government allows.
    pub fn max_rate(&self) -> i32 {
        self.government().max_rate()
    }

    /// Gold the seat pays now to hurry one of its cities' order, as the
    /// city screen asks; `None` where gold cannot hurry it.
    pub fn hurry_gold(&self, city: CityId) -> Option<i32> {
        let _profile = self.profile();
        let city = self
            .sim
            .city_by_id(city)
            .filter(|city| city.owner == self.seat)?;
        self.sim.rush_cost(city)
    }

    /// One of the seat's own cities in detail; `None` for another's.
    pub fn city_details(&self, city: CityId) -> Option<CityDetails> {
        let _profile = self.profile();
        let sim = self.sim;
        let city = sim
            .city_by_id(city)
            .filter(|city| city.owner == self.seat)?;
        let forecast = sim.city_forecast(city);
        Some(CityDetails {
            id: city.id,
            size: city.size,
            food_stored: city.food,
            food_box: sim.city_growth_box(city),
            growth: sim.growth_rules(city),
            fresh_water: sim.has_fresh_water(city.x, city.y),
            food_surplus: forecast.food_surplus(city),
            shields_stored: city.shields,
            shield_surplus: forecast.shield_surplus(),
            engineer_shields: city.engineer_shields,
            engineer_output: city.engineer_output(),
            trade: forecast.trade,
            mood: city_mood(sim, city, forecast.luxury),
            buildings: city.buildings.clone(),
            worked_tiles: worked_tiles(city),
            specialists: Specialist::ALL.map(|specialist| city.specialist(specialist)),
        })
    }

    /// Each of the seat's cities' mood if its rates were `rates` (science,
    /// tax, luxury), worked out without changing the game. `None` when
    /// `Command::SetRates` would refuse them: not summing to 100, not in
    /// steps of ten, or above the government's maximum.
    pub fn mood_forecast(&self, rates: [i32; 3]) -> Option<Vec<CityMood>> {
        let _profile = self.profile();
        if !valid_rates(rates, self.max_rate()) {
            return None;
        }
        let sim = self.sim;
        Some(
            sim.cities
                .iter()
                .filter(|city| city.owner == self.seat)
                .map(|city| {
                    let luxury = sim.city_forecast_at_rates(city, rates).luxury;
                    city_mood(sim, city, luxury)
                })
                .collect(),
        )
    }

    /// Remaining shields and trade at a known site, given the seat's
    /// estimate of potential yields at a particular size. Includes a new
    /// city's rank, capital and trade link to it, and size penalty. No buildings except
    /// the first city's Palace. Does not check whether founding is legal.
    pub fn site_output(
        &self,
        x: i32,
        y: i32,
        size: i32,
        shields: i32,
        trade: i32,
    ) -> Option<(i32, i32)> {
        let _profile = self.profile();
        let (x, y) = self.on_map(x, y)?;
        self.known_tile(x, y)?;
        // Keep multiplication in the size penalty in bounds, even for a
        // caller passing synthetic values rather than tile yields.
        if !(1..=255).contains(&size) || !(0..=i32::MAX / 256).contains(&trade) || shields < 0 {
            return None;
        }
        let mut city = City::new(
            CityId::VIRTUAL_MAX,
            self.seat,
            x,
            y,
            String::new(),
            self.sim.turn,
        );
        city.size = size;
        if self.sim.cities_owned_by(self.seat).next().is_none() {
            city.buildings.push(Building::PALACE);
        }
        Some(
            self.sim
                .city_output_after_waste(&city, shields, trade, self.government()),
        )
    }

    /// Additional shields and trade a Courthouse saves on the current
    /// worked tiles. Also works in reverse to value keeping an existing one.
    /// Its upkeep is separate. Only the seat's own cities can be queried.
    pub fn courthouse_gain(&self, id: CityId) -> Option<(i32, i32)> {
        let _profile = self.profile();
        let city = self.sim.city_by_id(id).filter(|c| c.owner == self.seat)?;
        let mut alternative = city.clone();
        let (with, without) = if city.has_building(Building::COURTHOUSE) {
            alternative.buildings.retain(|&b| b != Building::COURTHOUSE);
            (city, &alternative)
        } else {
            alternative.buildings.push(Building::COURTHOUSE);
            (&alternative, city)
        };
        let (_, shields, trade) = self.sim.city_yields_with_tech(with, None);
        let (_, original_shields, original_trade) = self.sim.city_yields_with_tech(without, None);
        Some((shields - original_shields, trade - original_trade))
    }

    /// The seat's own budget at a legal rate split. Its current rates always
    /// have a forecast, even when a revolution has locked the sliders.
    pub fn budget_at_rates(&self, rates: [i32; 3]) -> Option<BudgetForecast> {
        let _profile = self.profile();
        if rates != self.rates()
            && (self.government() == Government::during_revolution()
                || !valid_rates(rates, self.max_rate()))
        {
            return None;
        }
        let mut budget = BudgetForecast {
            deal_gold: self.sim.diplomacy.net_deal_gold(self.seat),
            unit_upkeep: self.unit_gold_under(self.government()),
            ..BudgetForecast::default()
        };
        for city in self
            .sim
            .cities
            .iter()
            .filter(|city| city.owner == self.seat)
        {
            let forecast = self.sim.city_forecast_at_rates(city, rates);
            budget.city_gold += forecast.gold;
            budget.science += forecast.science;
            budget.coinage += self.sim.forecast_coinage(city, &forecast);
            budget.building_upkeep += forecast.building_upkeep;
            budget.disordered_cities += usize::from(forecast.disorder);
        }
        budget.science = self.sim.with_age_of_science(self.seat, budget.science);
        Some(budget)
    }

    /// Recurring budget with today's workforce under another government.
    /// Re-evaluates corruption, tax bonuses, specialists, martial law,
    /// weariness and upkeep. No one-off output from stockpiled shields.
    pub fn recurring_budget_under(
        &self,
        government: Government,
        rates: [i32; 3],
    ) -> Option<BudgetForecast> {
        let _profile = self.profile();
        if government == Government::during_revolution()
            || !valid_rates(rates, government.max_rate())
        {
            return None;
        }
        let sim = self.sim;
        let mut budget = BudgetForecast {
            deal_gold: sim.diplomacy.net_deal_gold(self.seat),
            unit_upkeep: self.unit_gold_under(government),
            ..BudgetForecast::default()
        };
        for city in sim.cities_owned_by(self.seat) {
            let (_, _, trade) = city_output_under(sim, city, government);
            let [science, gold, luxury] =
                sim.split_city_trade_under(city, trade, rates, government);
            if sim.city_disorder_under(city, luxury, government) {
                budget.disordered_cities += 1;
            } else {
                budget.city_gold += gold;
                budget.science += science;
            }
            budget.building_upkeep += sim.building_upkeep_under(city, government);
        }
        budget.science = sim.with_age_of_science(self.seat, budget.science);
        Some(budget)
    }

    /// The seat's empire food, shields and trade per turn under its current
    /// government and each one it may change to, by the game's own tile and
    /// city output rules (government tile penalties, corruption and waste).
    /// Citizens stay on the tiles they work now; unit support, celebration
    /// and the anarchy on the way are not counted.
    pub fn government_estimates(&self) -> Vec<GovernmentEstimate> {
        let _profile = self.profile();
        let current = self.government();
        let mut governments = vec![current];
        governments.extend(
            self.available_governments()
                .into_iter()
                .filter(|&government| government != current),
        );
        governments
            .into_iter()
            .map(|government| self.estimate_under(government))
            .collect()
    }

    /// The seat's empire output under any government, Anarchy included (the
    /// cost of the anarchy a revolution passes through), by the same rules as
    /// [`Self::government_estimates`].
    pub fn government_estimate(&self, government: Government) -> GovernmentEstimate {
        let _profile = self.profile();
        self.estimate_under(government)
    }

    fn estimate_under(&self, government: Government) -> GovernmentEstimate {
        let sim = self.sim;
        let (mut food, mut shields, mut trade) = (0, 0, 0);
        for city in sim.cities.iter().filter(|city| city.owner == self.seat) {
            let (f, s, t) = city_output_under(sim, city, government);
            food += f;
            shields += s;
            trade += t;
        }
        GovernmentEstimate {
            government,
            food,
            shields,
            trade,
        }
    }

    /// National support includes the difficulty allowance and exempts units
    /// that the rules exclude from support. No other seat is consulted.
    pub fn unit_support_under(&self, government: Government) -> UnitSupport {
        let _profile = self.profile();
        UnitSupport {
            free: self
                .sim
                .free_unit_support(self.seat, government)
                .map(|n| i32::try_from(n).unwrap_or(i32::MAX)),
            eligible: self
                .sim
                .units
                .iter()
                .filter(|unit| unit.owner == self.seat && unit.uses_support())
                .count() as i32,
            price: Simulation::excess_unit_cost(government),
        }
    }

    /// The gold the seat's units would cost each turn under `government`:
    /// the game's own count of units beyond the government's free support
    /// (the difficulty's free support for a computer seat included).
    pub fn unit_gold_under(&self, government: Government) -> i32 {
        let _profile = self.profile();
        self.sim
            .national_unit_gold_upkeep_for_government(self.seat, government)
            .total()
    }

    /// The gold the seat's buildings would cost each turn under `government`.
    pub fn building_gold_under(&self, government: Government) -> i32 {
        let _profile = self.profile();
        self.sim
            .cities_owned_by(self.seat)
            .map(|city| self.sim.building_upkeep_under(city, government))
            .sum()
    }

    /// The gold each building type costs, or would cost once built, in one of
    /// the seat's cities under `government`, by building index.
    pub fn building_prices_under(&self, city: CityId, government: Government) -> Option<Vec<i32>> {
        let _profile = self.profile();
        let city = self
            .sim
            .city_by_id(city)
            .filter(|city| city.owner == self.seat)?;
        Some(self.sim.building_prices_under(city, government))
    }

    /// The turns of anarchy a revolution started now is expected to last:
    /// the mean of the game's random length for the seat (its city count and
    /// traits, and the difficulty's cap for a computer seat), 0 when an
    /// effect removes anarchy.
    pub fn expected_anarchy_turns(&self) -> i32 {
        let _profile = self.profile();
        self.sim.expected_anarchy_turns(self.seat)
    }
}

fn worked_tiles(city: &City) -> Vec<(i32, i32)> {
    city.worked_tiles
        .iter()
        .take(city.tile_workers().max(0) as usize)
        .copied()
        .collect()
}

fn city_mood(sim: &Simulation, city: &City, luxury: i32) -> CityMood {
    let (happy, unhappy, angry) = sim.city_feelings(city, luxury);
    let working =
        (city.size - (city.total_specialists() + city.resisting()).clamp(0, city.size)).max(0);
    let content = (working - happy - unhappy - angry).max(0);
    CityMood {
        city: city.id,
        happy,
        content,
        unhappy,
        angry,
        disorder: sim.city_mood(city, luxury).0,
        luxury,
    }
}

/// The city's food, shields and trade under `government`, by the same steps
/// as `city_yields_with_tech`: worked tiles and centre, route trade, then
/// the city-wide output rules.
fn city_output_under(sim: &Simulation, city: &City, government: Government) -> (i32, i32, i32) {
    let (mut food, mut shields, mut trade) =
        sim.city_tile_yields_under_government(city, city.x, city.y, true, None, government);
    for (x, y) in worked_tiles(city) {
        let (f, s, t) = sim.city_tile_yields_under_government(city, x, y, false, None, government);
        food += f;
        shields += s;
        trade += t;
    }
    sim.finalize_city_outputs(city, (food, shields, trade), government, None)
}

#[cfg(test)]
mod tests;
