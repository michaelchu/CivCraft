//! The demographics screen and the five greatest cities.

use super::super::{BARBARIANS, Building, City, Production, Simulation, Tech};

use super::RenderedCityView;

/// The demographics rows, in the order Civ III lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Statistic {
    Approval,
    Population,
    Gnp,
    Goods,
    Land,
    Literacy,
    Disease,
    Pollution,
    LifeExpectancy,
    FamilySize,
    MilitaryService,
    Income,
    Productivity,
}

impl Statistic {
    pub(crate) const ALL: [Self; 13] = [
        Self::Approval,
        Self::Population,
        Self::Gnp,
        Self::Goods,
        Self::Land,
        Self::Literacy,
        Self::Disease,
        Self::Pollution,
        Self::LifeExpectancy,
        Self::FamilySize,
        Self::MilitaryService,
        Self::Income,
        Self::Productivity,
    ];

    fn lower_is_better(self) -> bool {
        matches!(
            self,
            Self::Disease | Self::Pollution | Self::MilitaryService
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Figure {
    pub(crate) value: i64,
    /// Our place among the living civilizations; 1 is best.
    pub(crate) rank: usize,
}

pub(crate) struct GreatCity {
    pub(crate) city: RenderedCityView,
    pub(crate) wonders: Vec<&'static str>,
}

pub(crate) struct DemographicsView {
    /// One for each of `Statistic::ALL`.
    pub(crate) figures: [Figure; 13],
    pub(crate) cities: Vec<GreatCity>,
}

impl DemographicsView {
    pub(crate) fn figure(&self, statistic: Statistic) -> Figure {
        self.figures[statistic as usize]
    }
}

/// Square miles in one tile of land.
const TILE_SQUARE_MILES: i64 = 100;
const GREAT_CITIES: usize = 5;

impl Simulation {
    pub(crate) fn demographics_view(&self, owner: usize) -> DemographicsView {
        let own = self.demographics(owner);
        let rivals: Vec<[i64; 13]> = (0..self.players.len())
            .filter(|&other| other != owner && other != BARBARIANS && self.player_alive(other))
            .map(|other| self.demographics(other))
            .collect();
        let figures = Statistic::ALL.map(|statistic| {
            let index = statistic as usize;
            let value = own[index];
            let better = rivals.iter().filter(|rival| {
                if statistic.lower_is_better() {
                    rival[index] < value
                } else {
                    rival[index] > value
                }
            });
            Figure {
                value,
                rank: 1 + better.count(),
            }
        });
        DemographicsView {
            figures,
            cities: self.great_cities(),
        }
    }

    /// One civilization's figures, in the order of `Statistic::ALL`. Civ III
    /// does not publish how it reckons them, so these are CivCraft's own.
    fn demographics(&self, owner: usize) -> [i64; 13] {
        let (mut citizens, mut approving, mut people) = (0, 0, 0);
        let (mut trade, mut shields, mut surplus) = (0, 0, 0);
        let (mut illness, mut pollution, mut cities, mut watered) = (0, 0, 0, 0);
        for city in self.cities_owned_by(owner) {
            let forecast = self.city_forecast(city);
            let (_, unhappy, angry) = self.city_feelings(city, forecast.luxury);
            let size = i64::from(city.size);
            citizens += size;
            approving += (size - i64::from(unhappy + angry)).max(0);
            people += size * (size + 1) * 5000;
            trade += i64::from(forecast.trade);
            shields += i64::from(forecast.shields);
            surplus += i64::from(forecast.food_surplus(city.size, forecast.support.food));
            illness += i64::from(self.city_disease_risk(city));
            pollution += i64::from(self.pollution_risk(city, forecast.shields));
            watered += i64::from(city.has_building(Building::AQUEDUCT));
            cities += 1;
        }
        let per = |total: i64, count: i64| if count == 0 { 0 } else { total / count };
        let land = self
            .tiles
            .iter()
            .filter(|tile| tile.owner == Some(owner) && !tile.terrain.is_water())
            .count() as i64;
        let soldiers = self
            .units
            .iter()
            .filter(|unit| unit.owner == owner && unit.kind.is_military())
            .count() as i64;
        // City illness is in tenths of a percent.
        let disease = (per(illness, cities) + 5) / 10;
        let life = 30
            + 8 * self.research_era(owner).index() as i64
            + per(10 * watered, cities)
            + 8 * i64::from(self.has_tech(owner, Tech::MEDICINE))
            + 5 * i64::from(self.has_active_wonder(owner, Building::CURE_FOR_CANCER))
            - disease
            - per(pollution, cities * 10).min(10);
        [
            per(100 * approving, citizens),
            people,
            trade,
            shields,
            land * TILE_SQUARE_MILES,
            i64::from(self.literacy_score(owner)),
            disease,
            pollution,
            if cities == 0 { 0 } else { life.clamp(20, 90) },
            if cities == 0 {
                0
            } else {
                (1 + per(surplus, cities)).clamp(1, 9)
            },
            (per(10 * soldiers + citizens / 2, citizens)).min(20),
            per(trade * 100_000, people),
            per((trade + shields) * 100, citizens),
        ]
    }

    /// The most cultured cities in the world, the larger first among equals.
    fn great_cities(&self) -> Vec<GreatCity> {
        let mut cities: Vec<(&City, i64)> = self
            .cities
            .iter()
            .filter(|city| city.owner != BARBARIANS)
            .map(|city| (city, self.city_culture_score(city)))
            .collect();
        cities.sort_by_key(|&(city, culture)| (-culture, -city.size, city.id));
        cities
            .into_iter()
            .take(GREAT_CITIES)
            .map(|(city, _)| {
                let mut view = self.rendered_city_override_view(city);
                // Only the name goes on this screen's label.
                view.growth_label = None;
                view.production_label = None;
                view.disorder = false;
                view.espionage = false;
                let wonders = city
                    .buildings
                    .iter()
                    // Civ III leaves the Palace out of these pictures.
                    .filter(|&&building| {
                        building != Building::PALACE
                            && matches!(
                                building.data().genus,
                                crate::rules::Genus::SmallWonder | crate::rules::Genus::GreatWonder
                            )
                    })
                    .map(|&building| Production::Building(building).name())
                    .collect();
                GreatCity {
                    city: view,
                    wonders,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{HUMAN, Terrain};
    use super::*;
    use crate::sim::diplomacy::war_planning_game;

    #[test]
    fn people_are_counted_as_civ_iii_counts_them_and_ranked_among_the_living() {
        let mut game = war_planning_game();
        game.cities[0].size = 3;
        game.cities[1].size = 5;
        let view = game.demographics_view(HUMAN);
        let people = view.figure(Statistic::Population);
        assert_eq!((people.value, people.rank), (60_000, 2));
        game.cities[0].size = 5;
        assert_eq!(
            game.demographics_view(HUMAN)
                .figure(Statistic::Population)
                .rank,
            1,
            "equals share the higher rank"
        );
    }

    #[test]
    fn less_disease_ranks_higher() {
        let mut game = war_planning_game();
        let (x, y) = (game.cities[0].x, game.cities[0].y);
        game.cities[0].size = 12;
        game.tile_mut(x, y).terrain = Terrain::Jungle;
        let view = game.demographics_view(HUMAN);
        let disease = view.figure(Statistic::Disease);
        assert!(disease.value > 0);
        assert!(disease.rank > 1);
    }

    #[test]
    fn the_greatest_cities_are_the_most_cultured_then_the_largest() {
        let mut game = war_planning_game();
        game.cities[0].size = 2;
        game.cities[1].size = 4;
        game.cities[2].history = 500;
        game.cities[2].buildings.push(Building::PYRAMIDS);
        game.cities[2].buildings.push(Building::TEMPLE);
        let view = game.demographics_view(HUMAN);
        let ids: Vec<u32> = view.cities.iter().map(|city| city.city.id).collect();
        assert_eq!(ids[0], game.cities[2].id);
        assert_eq!(
            view.cities[0].wonders,
            [Production::Building(Building::PYRAMIDS).name()]
        );
        let place = |id| ids.iter().position(|&other| other == id).unwrap();
        assert!(place(game.cities[1].id) < place(game.cities[0].id));
        assert!(view.cities.len() <= 5);
    }
}
