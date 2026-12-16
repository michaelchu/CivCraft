//! The Domestic Advisor's city list and treasury summary.

use super::super::economy::CityForecast;
use super::super::{Building, City, CityId, Production, Simulation};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Citizen {
    Content,
    Happy,
    Angry,
    Unhappy,
    Entertainer,
    Scientist,
    Taxman,
    Policeman,
    CivilEngineer,
    /// A citizen of this civilization who will not work for the captor.
    Resister(usize),
}

pub struct CityListRow {
    pub id: CityId,
    pub name: String,
    pub food: i32,
    pub shields: i32,
    pub gold: i32,
    pub science: i32,
    pub luxury: i32,
    pub culture: i64,
    pub citizens: Vec<Citizen>,
    pub disorder: bool,
    pub producing: &'static str,
    /// Whether the city is building a Great Wonder, as opposed to a unit or other building.
    pub producing_great_wonder: bool,
    /// `None` when the city is not accumulating toward it.
    pub turns: Option<i32>,
}

pub struct DomesticView {
    pub cities: Vec<CityListRow>,
    pub city_income: i32,
    pub interest: i32,
    pub maintenance: i32,
    pub unit_costs: i32,
    pub treasury: i32,
    /// 0 ancient through 3 modern, for the portraits.
    pub era: usize,
    /// Turns of anarchy left, while it lasts.
    pub anarchy_turns: Option<i32>,
}

impl Simulation {
    /// 0 ancient through 3 modern: the row of the advisors' portraits.
    pub(in crate::sim) fn advisor_era(&self, owner: usize) -> usize {
        match self.research_era(owner) {
            crate::rules::TechEra::Ancient => 0,
            crate::rules::TechEra::MiddleAges => 1,
            crate::rules::TechEra::Industrial => 2,
            crate::rules::TechEra::Modern => 3,
        }
    }

    /// Turns until `city` finishes what it is making.
    pub(in crate::sim) fn production_turns(
        &self,
        city: &City,
        forecast: &CityForecast,
    ) -> Option<i32> {
        if matches!(city.production, Production::Building(building)
            if building.data().genus == crate::rules::Genus::Convert)
        {
            return None;
        }
        let shields = forecast.build_rate(city, city.production);
        // Stored shields can finish a project with no new income.
        let missing = self.production_cost(city.owner, city.production) - city.build_progress();
        if missing <= shields.max(0) {
            Some(1)
        } else {
            (shields > 0).then(|| (missing + shields - 1) / shields)
        }
    }

    pub fn domestic_view(&self, owner: usize) -> DomesticView {
        let era = self.advisor_era(owner);
        let (mut city_income, mut maintenance) = (0, 0);
        let cities: Vec<_> = self
            .cities_owned_by(owner)
            .map(|city| {
                let forecast = self.city_forecast(city);
                city_income += forecast.gold;
                maintenance += forecast.building_upkeep;
                let (happy, unhappy, angry) = self.city_feelings(city, forecast.luxury);
                // Confused citizens add unhappiness without leaving their old
                // mood, so fit the moods into the workers there are.
                let working = city.tile_workers();
                let angry = angry.clamp(0, working);
                let unhappy = unhappy.clamp(0, working - angry);
                let happy = happy.clamp(0, working - angry - unhappy);
                let content = working - happy - unhappy - angry;
                let [scientists, taxmen, entertainers] = city.specialists;
                let policemen = city.policemen();
                let civil_engineers = city.civil_engineers();
                let resisters = city.resister_cohorts().flat_map(|(nation, count)| {
                    std::iter::repeat_n(Citizen::Resister(nation), count.max(0) as usize)
                });
                let others = [
                    (Citizen::Happy, happy),
                    (Citizen::Content, content),
                    (Citizen::Unhappy, unhappy),
                    (Citizen::Angry, angry),
                    (Citizen::Entertainer, entertainers),
                    (Citizen::Scientist, scientists),
                    (Citizen::Taxman, taxmen),
                    (Citizen::Policeman, policemen),
                    (Citizen::CivilEngineer, civil_engineers),
                ]
                .into_iter()
                .flat_map(|(kind, count)| std::iter::repeat_n(kind, count.max(0) as usize));
                let citizens = resisters.chain(others).collect();
                let shields = forecast.build_rate(city, city.production);
                let converts = matches!(city.production, Production::Building(building)
                    if building.data().genus == crate::rules::Genus::Convert);
                // Coinage turns the stock and this turn's shields into gold.
                if converts && self.can_produce(city, city.production) {
                    city_income += (city.shields + shields).max(0);
                }
                let turns = self.production_turns(city, &forecast);
                CityListRow {
                    id: city.city_id(),
                    name: city.name.clone(),
                    food: forecast.food_surplus(city),
                    shields,
                    gold: forecast.gold,
                    science: self.with_age_of_science(owner, forecast.science),
                    luxury: forecast.luxury,
                    culture: self.city_culture_per_turn(city),
                    citizens,
                    disorder: forecast.disorder,
                    producing: city.production.name(),
                    producing_great_wonder: matches!(
                        city.production,
                        Production::Building(building)
                            if building.data().genus == crate::rules::Genus::GreatWonder
                    ),
                    turns,
                }
            })
            .collect();
        let treasury = self.players[owner].gold;
        let wall_street = self
            .cities_owned_by(owner)
            .filter(|city| city.has_building(Building::STOCK_EXCHANGE))
            .count()
            >= 5
            && self
                .cities_owned_by(owner)
                .any(|city| city.has_building(Building::WALL_STREET));
        let unit_costs = self.national_unit_gold(owner);
        // Wall Street pays on the balance left after income and upkeep.
        let balance = treasury + city_income - maintenance - unit_costs;
        DomesticView {
            cities,
            city_income,
            interest: if wall_street {
                super::super::turn::wall_street_interest(balance)
            } else {
                0
            },
            maintenance,
            unit_costs,
            treasury,
            era,
            anarchy_turns: (self.players[owner].government
                == super::super::Government::during_revolution())
            .then(|| {
                self.players[owner]
                    .revolution_turn
                    .map_or(1, |end| (end - self.turn).max(1))
            }),
        }
    }
}
