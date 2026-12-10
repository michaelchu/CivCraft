//! The Cultural Advisor: what each city's culture comes from.

use super::super::{CityId, Simulation};
use crate::rules::Genus;

pub struct CultureSource {
    pub name: &'static str,
    /// The year it began producing culture here, when that was recorded.
    pub since: Option<i32>,
    pub per_turn: i64,
}

pub struct CultureCity {
    pub id: CityId,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub culture: i64,
    /// The culture at which the border next grows.
    pub next_border: Option<i64>,
    pub border_radius: i32,
    pub per_turn: i64,
    /// The rating's parts: they add up to `per_turn`.
    pub improvements: i64,
    pub wonders: i64,
    pub faith: i64,
    pub sources: Vec<CultureSource>,
}

pub struct CultureView {
    pub total: i64,
    pub year: i32,
    pub cities: Vec<CultureCity>,
    pub era: usize,
}

impl Simulation {
    pub fn culture_view(&self, owner: usize) -> CultureView {
        let mobilized = self.players[owner].mobilized;
        let cities = self
            .cities_owned_by(owner)
            .map(|city| {
                let culture = self.city_culture_score(city);
                let (mut improvements, mut wonders) = (0, 0);
                let sources = city
                    .buildings
                    .iter()
                    .copied()
                    .filter(|building| {
                        // A captured building gives nothing but is still there.
                        let data = building.data();
                        data.genus != Genus::Special && data.culture_per_turn > 0
                    })
                    .map(|building| {
                        let mut per_turn = self.culture_building_history(city, building);
                        if mobilized {
                            per_turn /= 2;
                        }
                        if matches!(
                            building.data().genus,
                            Genus::GreatWonder | Genus::SmallWonder
                        ) {
                            wonders += per_turn;
                        } else {
                            improvements += per_turn;
                        }
                        CultureSource {
                            name: building.data().name,
                            since: city
                                .culture_buildings
                                .iter()
                                .find(|record| record.building == building)
                                .map(|record| record.active_since_year),
                            per_turn,
                        }
                    })
                    .collect();
                CultureCity {
                    id: city.city_id(),
                    name: city.name.clone(),
                    x: city.x,
                    y: city.y,
                    culture,
                    next_border: crate::sim::culture::next_city_culture_border_threshold(culture),
                    border_radius: crate::sim::culture::city_culture_border_radius(culture),
                    per_turn: self.city_culture_per_turn(city),
                    improvements,
                    wonders,
                    faith: i64::from(self.religion.religion_culture(city)),
                    sources,
                }
            })
            .collect();
        CultureView {
            total: self.civilization_culture(owner),
            year: self.year,
            cities,
            era: self.advisor_era(owner),
        }
    }
}
