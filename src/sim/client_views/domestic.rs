//! The Domestic Advisor's city list and treasury summary.

use super::super::{Building, City, Production, Simulation};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Citizen {
    Content,
    Happy,
    Angry,
    Unhappy,
    Entertainer,
    Scientist,
    Taxman,
    /// A citizen of this civilization who will not work for the captor.
    Resister(usize),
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
    /// Whether the city is building a Great Wonder, as opposed to a unit or other building.
    pub(crate) producing_great_wonder: bool,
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
    /// 0 ancient through 3 modern: the row of the advisors' portraits.
    pub(in crate::sim) fn advisor_era(&self, owner: usize) -> usize {
        match self.research_era(owner) {
            crate::rules::TechEra::Ancient => 0,
            crate::rules::TechEra::MiddleAges => 1,
            crate::rules::TechEra::Industrial => 2,
            crate::rules::TechEra::Modern => 3,
        }
    }

    /// Turns until `city` finishes what it is making at `shields` a turn.
    pub(in crate::sim) fn production_turns(&self, city: &City, shields: i32) -> Option<i32> {
        if matches!(city.production, Production::Building(building)
            if building.data().genus == crate::rules::Genus::Convert)
        {
            return None;
        }
        // Stored shields can finish a project with no new income.
        let missing = self.production_cost(city.owner, city.production) - city.shields;
        if missing <= shields.max(0) {
            Some(1)
        } else {
            (shields > 0).then(|| (missing + shields - 1) / shields)
        }
    }

    pub(crate) fn domestic_view(&self, owner: usize) -> DomesticView {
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
                ]
                .into_iter()
                .flat_map(|(kind, count)| std::iter::repeat_n(kind, count.max(0) as usize));
                let citizens = resisters.chain(others).collect();
                let shields = forecast.shield_surplus();
                let converts = matches!(city.production, Production::Building(building)
                    if building.data().genus == crate::rules::Genus::Convert);
                // Coinage turns the stock and this turn's shields into gold.
                if converts && self.can_produce(city, city.production) {
                    city_income += (city.shields + shields).max(0);
                }
                let turns = self.production_turns(city, shields);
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
            .filter(|city| city.has_building(Building::BANK))
            .count()
            >= 5
            && self
                .cities_owned_by(owner)
                .any(|city| city.has_building(Building::WALL_STREET));
        let unit_costs: i32 = self
            .national_unit_gold_upkeep(owner)
            .paid
            .iter()
            .map(|&(_, cost)| cost)
            .sum();
        // Wall Street pays on the balance left after income and upkeep.
        let balance = treasury + city_income - maintenance - unit_costs;
        DomesticView {
            cities,
            city_income,
            interest: if wall_street { balance.max(0) / 20 } else { 0 },
            maintenance,
            unit_costs,
            treasury,
            era,
        }
    }
}
