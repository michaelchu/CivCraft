//! The seat's own cities in detail (its city screens), its rates, a mood
//! forecast at other rates, and its empire's output under each government
//! it may adopt. Only the seat's own cities are read, whole.

use super::SeatView;
use crate::sim::{Building, City, CityId, Government, Simulation, Specialist};

/// One of the seat's cities as its city screen shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CityDetails {
    pub id: CityId,
    pub size: i32,
    /// Food in store, and the food the city needs to grow.
    pub food_stored: i32,
    pub food_box: i32,
    /// Food left each turn after citizens and units eat (negative when
    /// starving; at most 0 in disorder).
    pub food_surplus: i32,
    /// Shields in the production box, and shields added each turn after
    /// unit upkeep (0 output in disorder).
    pub shields_stored: i32,
    pub shield_surplus: i32,
    /// Trade after corruption.
    pub trade: i32,
    pub mood: CityMood,
    pub buildings: Vec<Building>,
    /// Tiles worked by citizens, the centre not included.
    pub worked_tiles: Vec<(i32, i32)>,
    /// Specialists by kind, in `Specialist::ALL` order (scientist, taxman,
    /// entertainer, policeman, civil engineer): the index
    /// `Command::Specialist` takes.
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

impl<'a> SeatView<'a> {
    /// The seat's science, tax and luxury rates, in percent.
    pub fn rates(&self) -> [i32; 3] {
        self.sim.players[self.seat].rates
    }

    /// The highest single rate the seat's government allows.
    pub fn max_rate(&self) -> i32 {
        self.government().max_rate()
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
            food_surplus: forecast.food_surplus(city.size, forecast.support.food),
            shields_stored: city.shields,
            shield_surplus: forecast.shield_surplus(),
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
        let max = self.max_rate();
        if rates.iter().sum::<i32>() != 100
            || !rates
                .iter()
                .all(|&rate| (0..=max).contains(&rate) && rate % 10 == 0)
        {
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

    /// The gold the seat's units would cost each turn under `government`:
    /// the game's own count of units beyond the government's free support
    /// (the difficulty's free support for a computer seat included).
    pub fn unit_gold_under(&self, government: Government) -> i32 {
        let _profile = self.profile();
        self.sim
            .national_unit_gold_upkeep_for_government(self.seat, government)
            .paid
            .iter()
            .map(|&(_, cost)| cost)
            .sum()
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
    trade += sim.trade_route_income(city, None);
    sim.finalize_city_outputs(city, (food, shields, trade), government, None)
}

#[cfg(test)]
mod tests;
