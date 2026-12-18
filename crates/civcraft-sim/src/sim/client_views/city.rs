//! City management and city context projections.

use super::super::worklist::WORKLIST_LIMIT;
use super::super::{CityId, Simulation};
use super::{Building, CityGovernor, Production, Resource, UnitKind};

/// One luxury reaching a city.
#[derive(Clone)]
pub struct CityLuxury {
    pub resource: Resource,
    pub copies: i32,
    /// Citizens this one adds, which grows down the list with a Marketplace.
    pub faces: i32,
}

/// City management data with all model lookups and production rules resolved.
pub struct CityManagerView {
    pub id: CityId,
    pub name: String,
    pub owner: usize,
    pub x: i32,
    pub y: i32,
    pub era_index: usize,
    /// 0 to 4: American, European, Roman, Mideast, Asian.
    pub culture_group: usize,
    pub size: i32,
    pub founded_year: i32,
    pub wasted_shields: i32,
    pub corrupted_commerce: i32,
    pub culture: i64,
    pub culture_per_turn: i64,
    pub next_border_threshold: Option<i64>,
    pub food: i32,
    /// The shield box and what it gains a turn; `progress_on` adds the Civil
    /// Engineers.
    pub shields: i32,
    pub shield_net: i32,
    pub engineer_shields: i32,
    pub engineer_output: i32,
    pub production: Production,
    pub production_name: String,
    pub production_cost: i32,
    pub governor: CityGovernor,
    /// The governor's orders.
    pub sheet: super::super::GovernorSheet,
    pub worklist: Vec<CityWorklistItemView>,
    pub food_net: i32,
    pub disorder: bool,
    /// Food the citizens eat: in disorder, all the city makes.
    pub food_eaten: i32,
    pub growth_box: i32,
    pub growth_limited: bool,
    pub rush_cost: Option<i32>,
    pub pop_rush_cost: Option<i32>,
    /// Why the build cannot be hurried, in Civ III's terms.
    pub hurry_refusal: Option<crate::sim::urban::buildings::HurryRefusal>,
    pub can_draft: bool,
    pub treasury: i32,
    pub luxuries: Vec<CityLuxury>,
    pub buildings: Vec<BuildingProductionView>,
    pub units: Vec<UnitProductionView>,
    pub map_tiles: Vec<CityMapTileView>,
}

impl CityManagerView {
    /// The shields that count towards `production` now, and those added a turn.
    pub fn progress_on(&self, production: Production) -> (i32, i32) {
        if production.takes_engineers() {
            (
                self.shields + self.engineer_shields,
                self.shield_net + self.engineer_output,
            )
        } else {
            (self.shields, self.shield_net)
        }
    }
}

pub struct CityWorklistItemView {
    pub production: Production,
    pub name: String,
    pub target: Production,
    pub target_name: String,
    pub available: bool,
}

pub struct BuildingProductionView {
    pub building: Building,
    pub name: &'static str,
    /// Shields this city's owner pays, after trait and difficulty discounts.
    pub cost: i32,
    pub blocker: Option<String>,
    pub built: bool,
    pub can_change: bool,
    pub can_queue: bool,
    pub sale_price: Option<i32>,
    pub sale_shields: i32,
}

pub struct UnitProductionView {
    pub kind: UnitKind,
    pub cost: i32,
    pub available: bool,
    pub can_change: bool,
    pub can_queue: bool,
}

pub struct CityMapTileView {
    pub dx: i32,
    pub dy: i32,
    pub x: i32,
    pub y: i32,
    pub is_city: bool,
    pub seen: bool,
    pub worked: bool,
    /// Inside the city's workable area: its own tile, a worked tile, or a
    /// tile the city could put a citizen on right now.
    pub workable: bool,
    /// Another city is working this tile; Civ III draws a dark double
    /// border on it, and it lies outside the workable area until that city frees it.
    pub worked_elsewhere: bool,
    pub can_assign: bool,
    pub yields: (i32, i32, i32),
}

impl Simulation {
    pub fn city_has_resource_view(&self, city_id: CityId, resource: Resource) -> bool {
        self.city(city_id).is_some_and(|city| {
            self.resource_visible_to(city.owner, resource)
                && self.resource_connected_to_city(city, resource)
        })
    }

    /// The city's Civ III pollution points (buildings plus population), one
    /// warning sign each.
    pub fn city_pollution_view(&self, city_id: CityId) -> i32 {
        self.city(city_id)
            .map_or(0, |city| Self::city_pollution(city).total())
    }

    pub fn city_manager_view(&self, city_id: CityId) -> Option<CityManagerView> {
        let city = self.city(city_id)?;
        let forecast = self.city_forecast(city);
        let (wasted_shields, corrupted_commerce) = self.city_waste_and_corruption(city);
        let governor = self
            .governors
            .cities
            .get(&city.id)
            .copied()
            .unwrap_or_default();
        let units = UnitKind::all()
            .map(|kind| {
                let production = Production::Unit(kind);
                UnitProductionView {
                    kind,
                    cost: kind.stats().cost,
                    available: self.can_produce(city, production),
                    can_change: self.can_change_production(city, production),
                    can_queue: city.worklist.len() < WORKLIST_LIMIT
                        && self.can_produce(city, production),
                }
            })
            .collect();
        let buildings = Building::all()
            .filter(|&building| !self.building_excluded(building))
            .map(|building| {
                let data = building.data();
                let production = Production::Building(building);
                let blocker = self.building_blocker(city, building);
                BuildingProductionView {
                    building,
                    name: data.name,
                    cost: self.production_cost(city.owner, production),
                    built: city.buildings.contains(&building),
                    can_change: blocker.is_none() && self.can_change_production(city, production),
                    can_queue: city.worklist.len() < WORKLIST_LIMIT
                        && self.can_produce(city, production),
                    sale_price: Self::building_sale_price(city, building),
                    sale_shields: self.recycling_shields(city, building),
                    blocker,
                }
            })
            .collect();
        let worklist = city
            .worklist
            .iter()
            .copied()
            .map(|production| {
                let target = self.worklist_replacement(city, production);
                CityWorklistItemView {
                    production,
                    name: production.name().to_owned(),
                    target,
                    target_name: target.name().to_owned(),
                    available: self.can_produce(city, target),
                }
            })
            .collect();
        let city_map_tiles =
            self.map_city_radius(city)
                .map(|(dx, dy, x, y)| {
                    let tile = self.viewer_known_tile(x, y);
                    let is_city = (dx, dy) == (0, 0);
                    let worked = city.worked_tiles.contains(&(x, y));
                    let worked_elsewhere = tile.is_some()
                        && self.cities.iter().any(|other| {
                            other.id != city.id && other.worked_tiles.contains(&(x, y))
                        });
                    CityMapTileView {
                        dx,
                        dy,
                        x,
                        y,
                        is_city,
                        seen: tile.is_some(),
                        worked,
                        workable: is_city
                            || worked
                            || (tile.is_some() && self.can_assign_city_tile(city, x, y)),
                        worked_elsewhere,
                        // Under a governor the click asks first
                        // (`CANCELGOVCITIZENS`).
                        can_assign: !is_city
                            && (worked
                                || (city.total_specialists() > 0
                                    && self.can_assign_city_tile(city, x, y))),
                        yields: tile.map_or((0, 0, 0), |tile| {
                            self.ruleset_city_tile_yields(
                                city,
                                (x, y),
                                tile,
                                is_city,
                                None,
                                self.players[city.owner].government,
                            )
                        }),
                    }
                })
                .collect();
        // Civ III luxury identities in the order of their icons, using the
        // existing city resource-supply network.
        let copies = self.city_resource_flood(city).0;
        let marketplace = city.has_building(Building::MARKETPLACE);
        let faces = |count| crate::sim::economy::luxury_faces(count, marketplace);
        let luxuries = [
            Resource::Wine,
            Resource::Furs,
            Resource::Dyes,
            Resource::Incense,
            Resource::Spice,
            Resource::Ivory,
            Resource::Silk,
            Resource::Gems,
        ]
        .into_iter()
        .filter(|&resource| self.resource_connected_to_city(city, resource))
        .zip(1..)
        .map(|(resource, nth)| CityLuxury {
            resource,
            // An import is not on the network's own tiles.
            copies: copies
                .iter()
                .find(|&&(found, _)| found == resource)
                .map_or(1, |&(_, count)| count),
            faces: faces(nth) - faces(nth - 1),
        })
        .collect();
        Some(CityManagerView {
            id: city.city_id(),
            name: city.name.clone(),
            owner: city.owner,
            x: city.x,
            y: city.y,
            era_index: self.research_era(city.owner).index(),
            culture_group: self.players[city.owner]
                .civilization_id
                .as_deref()
                .and_then(crate::rules::civilizations::by_id)
                .map(|civilization| civilization.culture_group_index)
                .unwrap_or(1)
                .clamp(0, 4) as usize,
            size: city.size,
            founded_year: self.year_at_turn(city.founded_turn),
            wasted_shields,
            corrupted_commerce,
            culture: self.city_culture_score(city),
            culture_per_turn: self.city_culture_per_turn(city),
            next_border_threshold: crate::sim::culture::next_city_culture_border_threshold(
                self.city_culture_score(city),
            ),
            food: city.food,
            shields: city.shields,
            shield_net: forecast.shield_surplus(),
            engineer_shields: city.engineer_shields,
            engineer_output: city.engineer_output(),
            production: city.production,
            production_name: city.production.name().to_owned(),
            production_cost: self.production_cost(city.owner, city.production),
            sheet: self.governor_sheet(city.id),
            governor,
            worklist,
            food_net: forecast.food_surplus(city),
            disorder: forecast.disorder,
            food_eaten: if forecast.disorder {
                forecast.food
            } else {
                city.food_eaten()
            },
            growth_box: self.city_growth_box(city),
            growth_limited: city.size >= self.city_size_limit(city),
            rush_cost: self.rush_cost(city),
            pop_rush_cost: self.pop_rush_cost(city),
            hurry_refusal: self.hurry_refusal(city),
            can_draft: self.can_draft(city),
            treasury: self.players[city.owner].gold,
            luxuries,
            buildings,
            units,
            map_tiles: city_map_tiles,
        })
    }
}

#[cfg(test)]
mod city_luxury_tests {
    use super::super::super::HUMAN;
    use super::super::Terrain;
    use super::*;

    #[test]
    fn city_luxuries_require_an_owned_road_connection_and_exclude_other_resources() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.cities.clear();
        sim.units.clear();
        for tile in &mut sim.tiles {
            tile.resource = None;
            tile.road = false;
        }
        sim.create_city(HUMAN, 10, 20);
        let city_id = sim.cities[0].city_id();
        let (x, y) = sim.map_wrap.eight_way_neighbor(10, 20, 2).unwrap();
        let tile = sim.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.owner = Some(HUMAN);
        tile.resource = Some(Resource::Wine);
        assert!(sim.city_manager_view(city_id).unwrap().luxuries.is_empty());
        sim.tile_mut(x, y).road = true;
        assert_eq!(
            sim.city_manager_view(city_id)
                .unwrap()
                .luxuries
                .iter()
                .map(|luxury| (luxury.resource, luxury.copies, luxury.faces))
                .collect::<Vec<_>>(),
            vec![(Resource::Wine, 1, 1)]
        );
        sim.tile_mut(x, y).owner = Some(1);
        assert!(sim.city_manager_view(city_id).unwrap().luxuries.is_empty());
        let tile = sim.tile_mut(x, y);
        tile.owner = Some(HUMAN);
        tile.resource = Some(Resource::Horses);
        assert!(sim.city_manager_view(city_id).unwrap().luxuries.is_empty());
    }
}
