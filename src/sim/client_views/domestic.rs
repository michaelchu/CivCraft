//! The Domestic Advisor's city list and treasury summary.

use super::super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Citizen {
    Content,
    Happy,
    Angry,
    Unhappy,
    Entertainer,
    Scientist,
    Taxman,
}

pub(crate) struct CityListRow {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) food: i32,
    pub(crate) shields: i32,
    pub(crate) gold: i32,
    pub(crate) science: i32,
    pub(crate) luxury: i32,
    pub(crate) culture: i64,
    pub(crate) citizens: Vec<Citizen>,
    pub(crate) disorder: bool,
    pub(crate) producing: &'static str,
    /// `None` when the city is not accumulating toward it.
    pub(crate) turns: Option<i32>,
}

pub(crate) struct DomesticView {
    pub(crate) cities: Vec<CityListRow>,
    pub(crate) city_income: i32,
    pub(crate) interest: i32,
    pub(crate) maintenance: i32,
    pub(crate) unit_costs: i32,
    pub(crate) treasury: i32,
    /// 0 ancient through 3 modern, for the portraits.
    pub(crate) era: usize,
}

impl Simulation {
    pub(crate) fn domestic_view(&self, owner: usize) -> DomesticView {
        let era = match self.research_era(owner) {
            crate::rules::TechEra::Ancient => 0,
            crate::rules::TechEra::MiddleAges => 1,
            crate::rules::TechEra::Industrial => 2,
            crate::rules::TechEra::Modern => 3,
        };
        let (mut city_income, mut maintenance) = (0, 0);
        let cities: Vec<_> = self
            .cities_owned_by(owner)
            .map(|city| {
                let forecast = self.city_forecast(city);
                city_income += forecast.gold;
                maintenance += forecast.building_upkeep;
                let (happy, unhappy, angry) = self.city_feelings(city, forecast.luxury);
                let working = city.size - city.specialists.iter().sum::<i32>();
                let content = (working - happy - unhappy - angry).max(0);
                let [scientists, taxmen, entertainers] = city.specialists;
                let citizens = [
                    (Citizen::Happy, happy),
                    (Citizen::Content, content),
                    (Citizen::Unhappy, unhappy),
                    (Citizen::Angry, angry),
                    (Citizen::Entertainer, entertainers),
                    (Citizen::Scientist, scientists),
                    (Citizen::Taxman, taxmen),
                ]
                .into_iter()
                .flat_map(|(kind, count)| std::iter::repeat_n(kind, count.max(0) as usize))
                .take(city.size.max(0) as usize)
                .collect();
                let shields = forecast.shield_surplus();
                let missing = self.production_cost(owner, city.production) - city.shields;
                let converts = matches!(city.production, Production::Building(building)
                    if building.data().genus == crate::rules::Genus::Convert);
                CityListRow {
                    id: city.id,
                    name: city.name.clone(),
                    food: forecast.food_surplus(city.size, forecast.support.food),
                    shields,
                    gold: forecast.gold,
                    science: forecast.science,
                    luxury: forecast.luxury,
                    culture: self.city_culture_per_turn(city),
                    citizens,
                    disorder: forecast.disorder,
                    producing: city.production.name(),
                    turns: (!converts && shields > 0)
                        .then(|| ((missing.max(1) + shields - 1) / shields).max(1)),
                }
            })
            .collect();
        let treasury = self.players[owner].gold;
        let wall_street = self
            .cities_owned_by(owner)
            .filter(|city| city.has_building(Building::BANK))
            .count()
            >= 5
            && self
                .cities_owned_by(owner)
                .any(|city| city.has_building(Building::WALL_STREET));
        DomesticView {
            cities,
            city_income,
            interest: if wall_street { treasury.max(0) / 20 } else { 0 },
            maintenance,
            unit_costs: self
                .national_unit_gold_upkeep(owner)
                .paid
                .iter()
                .map(|&(_, cost)| cost)
                .sum(),
            treasury,
            era,
        }
    }
}
