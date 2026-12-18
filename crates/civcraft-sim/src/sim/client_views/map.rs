//! Map, minimap, and world rendering projections.

use super::super::observed_map::ObservedCity;
use super::super::{City, CityId, Simulation, Unit, UnitId};
use super::{
    Base, Building, Production, Resource, Terrain, TerrainBase, UnitContextView, UnitDress,
    UnitKind, UnitState, WorkKind,
};

/// City identity needed by the minimap, with civilization color already resolved.
pub struct MinimapCityView {
    pub id: CityId,
    pub x: i32,
    pub y: i32,
    pub owner: usize,
}

pub struct MinimapTileView {
    pub terrain: Terrain,
    pub owner: Option<usize>,
    pub seen: bool,
    pub visible: bool,
}

/// Display-ready tile state for the map painter. Strategic resources are
/// filtered here so the renderer does not need to query campaign rules.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderTileView {
    pub terrain: Terrain,
    pub base_terrain: TerrainBase,
    pub resource: Option<Resource>,
    pub hut: bool,
    pub colony: bool,
    /// A burned city: 0, 1 or 2 by its size.
    pub ruins: Option<u8>,
    pub river_edges: u8,
    pub road: bool,
    pub railroad: bool,
    pub irrigation: bool,
    pub pollution: bool,
    pub fallout: bool,
    pub craters: bool,
    /// A volcano in sight giving warning.
    pub smoking: bool,
    pub base: Option<Base>,
    pub mine: bool,
    pub seen: bool,
    pub visible: bool,
}

/// Something built on or affecting a tile that the Terrain Info panel lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileFeature {
    River,
    Road,
    Railroad,
    Irrigation,
    Mine,
    Pollution,
    Fallout,
    Craters,
    Ruins,
    Hut,
}

/// What the Terrain Info card says about a tile.
pub struct TileInfoView {
    pub terrain: Terrain,
    /// The resource, if the player can see it.
    pub resource: Option<Resource>,
    pub base: Option<Base>,
    pub features: Vec<TileFeature>,
    pub food: i32,
    pub shields: i32,
    pub gold: i32,
    pub defense_bonus: i32,
    pub movement_cost: i32,
    pub owner_name: Option<String>,
    pub city_name: Option<String>,
}

/// Displayable city identity and appearance, derived from the current or last
/// observed city state without exposing a campaign `City` record.
#[derive(Clone)]
pub struct RenderedCityView {
    pub id: CityId,
    pub name: String,
    pub owner: usize,
    pub x: i32,
    pub y: i32,
    pub size: i32,
    pub civilization_id: Option<String>,
    pub art_style: u8,
    pub art_era: u8,
    pub disorder: bool,
    pub resisting: bool,
    /// One of ours holding We Love the King Day.
    pub celebrating: bool,
    pub walled: bool,
    /// Buildings Civ III marks beside the city on the map.
    pub harbor: bool,
    pub barracks: bool,
    pub airport: bool,
    pub capital: bool,
    pub palace: bool,
    /// The city wears Civ III's espionage shield: our Intelligence Agency, or
    /// a rival's capital we have an embassy or a spy in.
    pub espionage: bool,
    /// Own cities only.
    pub growth: Option<CityGrowth>,
    pub production: Option<CityProduction>,
}

/// How an own city's food box is going, for its map banner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CityGrowth {
    /// Full, and the city may not grow.
    Blocked,
    Turns(i32),
    /// Turns until the city starves.
    Famine(i32),
    Stagnant,
}

/// What an own city is making, for its map banner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CityProduction {
    /// A conversion such as Coinage, which has no completion time.
    Converting(Production),
    /// `turns` is `None` when the item cannot be finished.
    Item {
        production: Production,
        turns: Option<i32>,
    },
}

/// Unit data consumed by world rendering and animation selection.
#[derive(Clone)]
pub struct RenderedUnitView {
    pub id: UnitId,
    pub kind: UnitKind,
    pub owner: usize,
    pub dress: UnitDress,
    pub x: i32,
    pub y: i32,
    pub facing: u8,
    pub transport: Option<UnitId>,
    pub is_transporter: bool,
    pub work_kind: Option<WorkKind>,
    /// What a worker on a clearing job is clearing.
    pub clearing: Option<Terrain>,
    pub state: UnitState,
    pub moves_left: i32,
    pub movement_rate: i32,
    pub hp: i32,
    pub max_hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub visible: bool,
    pub context: Option<UnitContextView>,
}

impl Simulation {
    pub fn territory_border_owner_view(&self, x: i32, y: i32) -> Option<usize> {
        self.viewer_has_seen_at(x, y)
            .then_some(self.tile(x, y).owner)
            .flatten()
    }

    // Used only beneath the fog mask, including its one-tile terrain fringe.
    pub fn territory_geometry_owner_view(&self, x: i32, y: i32) -> Option<usize> {
        self.tile(x, y).owner
    }

    /// Every tile's `render_tile_view`, in map index order, for a client
    /// that caches the whole map instead of rebuilding tiles every frame.
    pub(in crate::sim) fn render_tile_grid(&self) -> Vec<RenderTileView> {
        (0..self.tiles.len())
            .map(|index| {
                let (x, y) = self.map_wrap.position(index);
                self.render_tile_view(x, y)
            })
            .collect()
    }

    pub fn minimap_tile_view(&self, x: i32, y: i32) -> MinimapTileView {
        let known = self.viewer_known_tile(x, y);
        let tile = known.unwrap_or_else(|| self.tile(x, y));
        MinimapTileView {
            terrain: tile.terrain,
            owner: self.territory_border_owner_view(x, y),
            seen: known.is_some(),
            // `tile` is the live tile only while in sight; a memory snapshot is
            // never visible, so this equals the viewer's live sight either way.
            visible: self.viewer_sees_at(x, y),
        }
    }

    pub fn render_tile_view(&self, x: i32, y: i32) -> RenderTileView {
        let known = self.viewer_known_tile(x, y);
        let tile = known.unwrap_or_else(|| self.tile(x, y));
        RenderTileView {
            terrain: tile.terrain,
            base_terrain: tile.base_terrain,
            resource: tile
                .active_resource()
                .filter(|&resource| self.resource_visible_to(self.viewer(), resource)),
            hut: tile.hut,
            // Colonies live outside tile memory. Owned colonies stay known,
            // but foreign ones can only be observed while the tile is in sight.
            colony: known.is_some()
                && if self.viewer_sees_at(x, y) {
                    self.has_colony_at(x, y)
                } else {
                    self.is_colony_of(x, y, self.viewer())
                },
            // A snapshot is returned only for a seen tile, so `tile.seen` and
            // the live human `seen` agree in every branch.
            ruins: self
                .ruins_at(x, y)
                .filter(|_| self.viewer_has_seen_at(x, y)),
            river_edges: tile.river_edges,
            road: tile.road,
            railroad: tile.railroad,
            irrigation: tile.irrigation,
            pollution: tile.pollution,
            fallout: tile.fallout,
            craters: tile.craters,
            smoking: self.viewer_sees_at(x, y) && self.volcanoes.is_smoking((x, y)),
            base: tile.base,
            mine: tile.mine,
            seen: known.is_some(),
            visible: self.viewer_sees_at(x, y),
        }
    }

    /// What the Terrain Info panel says about a tile the player has seen.
    pub fn tile_info_view(&self, x: i32, y: i32) -> Option<TileInfoView> {
        let tile = self.viewer_known_tile(x, y)?;
        // Output depends on who works the tile, so ask the nearest own city.
        // Before the first one, give what the land yields by nature.
        let nearest = self
            .cities
            .iter()
            .filter(|city| self.is_viewer(city.owner))
            .min_by_key(|city| self.map_distance(city.x, city.y, x, y));
        let (food, shields, gold) = if let Some(city) = nearest {
            self.ruleset_city_tile_yields(
                city,
                (x, y),
                tile,
                (city.x, city.y) == (x, y),
                None,
                self.players[city.owner].government,
            )
        } else {
            let resource = tile
                .active_resource()
                .filter(|&resource| self.resource_visible_to(self.viewer(), resource));
            tile.terrain.yields_with_resource(resource, tile.river)
        };
        let resource = tile
            .active_resource()
            .filter(|&resource| self.resource_visible_to(self.viewer(), resource));
        let features = [
            (tile.river, TileFeature::River),
            (tile.road, TileFeature::Road),
            (tile.railroad, TileFeature::Railroad),
            (tile.irrigation, TileFeature::Irrigation),
            (tile.mine, TileFeature::Mine),
            (tile.pollution, TileFeature::Pollution),
            (tile.fallout, TileFeature::Fallout),
            (tile.craters, TileFeature::Craters),
            (self.ruins_at(x, y).is_some(), TileFeature::Ruins),
            (tile.hut, TileFeature::Hut),
        ]
        .into_iter()
        .filter(|&(present, _)| present)
        .map(|(_, feature)| feature)
        .collect();
        let owner_name = tile
            .owner
            .and_then(|owner| self.players.get(owner))
            .map(|player| player.name.clone());
        let city_name = self.city_at(x, y).map(|city| city.name.clone());
        Some(TileInfoView {
            terrain: tile.terrain,
            resource,
            base: tile.base,
            features,
            food,
            shields,
            gold,
            defense_bonus: tile.terrain.defense_bonus(),
            movement_cost: tile.terrain.movement_cost(),
            owner_name,
            city_name,
        })
    }

    pub fn minimap_city_views(&self) -> Vec<MinimapCityView> {
        self.render_city_markers()
            .into_iter()
            .map(|city| self.minimap_city_view(city.city_id(), city.x, city.y, city.owner))
            .collect()
    }

    pub fn minimap_city_override_view(&self, city: &RenderedCityView) -> MinimapCityView {
        MinimapCityView {
            id: city.id,
            x: city.x,
            y: city.y,
            owner: city.owner,
        }
    }

    fn minimap_city_view(&self, id: CityId, x: i32, y: i32, owner: usize) -> MinimapCityView {
        MinimapCityView { id, x, y, owner }
    }

    pub fn rendered_city_views(&self) -> Vec<RenderedCityView> {
        self.render_cities()
            .iter()
            .map(|observed| self.rendered_city_view_from_observed(observed))
            .collect()
    }

    pub fn rendered_city_views_in(
        &self,
        tiles: &std::collections::HashSet<(i32, i32)>,
    ) -> Vec<RenderedCityView> {
        self.render_cities_where(|city| tiles.contains(&(city.x, city.y)))
            .iter()
            .map(|observed| self.rendered_city_view_from_observed(observed))
            .collect()
    }

    pub fn rendered_unit_views_in(
        &self,
        tiles: &std::collections::HashSet<(i32, i32)>,
    ) -> Vec<RenderedUnitView> {
        self.units
            .iter()
            .filter(|unit| tiles.contains(&(unit.x, unit.y)) && self.unit_visible_to_viewer(unit))
            .map(|unit| self.rendered_unit_view(unit))
            .collect()
    }

    pub(crate) fn rendered_city_override_view(&self, city: &City) -> RenderedCityView {
        let observed = self.observed_city(city);
        self.rendered_city_view_from_observed(&observed)
    }

    pub fn rendered_unit_views(&self) -> Vec<RenderedUnitView> {
        self.units
            .iter()
            .filter(|unit| self.unit_visible_to_viewer(unit))
            .map(|unit| self.rendered_unit_view(unit))
            .collect()
    }

    pub fn rendered_unit_override_view(&self, unit: &Unit) -> RenderedUnitView {
        let mut view = self.rendered_unit_view(unit);
        view.context = Some(self.unit_context_view(unit));
        view
    }

    fn rendered_unit_view(&self, unit: &Unit) -> RenderedUnitView {
        let stats = unit.kind.stats();
        RenderedUnitView {
            id: unit.unit_id(),
            kind: unit.kind,
            owner: unit.owner,
            dress: self.unit_dress(unit),
            x: unit.x,
            y: unit.y,
            facing: unit.facing,
            transport: unit.transport,
            is_transporter: unit.kind.transport_capacity() > 0,
            work_kind: unit.work_kind,
            clearing: (unit.work_kind == Some(WorkKind::Cultivate))
                .then(|| self.tile(unit.x, unit.y).terrain),
            state: unit.state,
            moves_left: unit.moves_left,
            movement_rate: self.unit_move_rate(unit),
            hp: unit.hp,
            max_hp: unit.max_hit_points(),
            attack: self.unit_attack_strength(unit),
            defense: if unit.kind == UnitKind::Army {
                self.army_defense_value(unit).unwrap_or(stats.defense)
            } else {
                stats.defense
            },
            visible: self.unit_visible_to_viewer(unit),
            context: None,
        }
    }

    pub(super) fn rendered_city_view_from_observed(
        &self,
        observed: &ObservedCity,
    ) -> RenderedCityView {
        let city = &observed.city;
        let (growth, production) = if self.is_viewer(city.owner) {
            let forecast = self.city_forecast(city);
            let capacity = self.city_growth_box(city);
            let surplus = forecast.food_surplus(city);
            let can_grow = city.size < self.city_size_limit(city);
            let growth = if city.food + surplus >= capacity && !can_grow {
                CityGrowth::Blocked
            } else if city.food + surplus >= capacity {
                CityGrowth::Turns(1)
            } else if surplus > 0 {
                CityGrowth::Turns((capacity - city.food + surplus - 1) / surplus)
            } else if surplus < 0 {
                CityGrowth::Famine(1 - city.food / surplus)
            } else {
                CityGrowth::Stagnant
            };
            let production = match city.production {
                Production::Building(building)
                    if building.data().genus == crate::rules::Genus::Convert =>
                {
                    CityProduction::Converting(city.production)
                }
                _ => {
                    let available = match city.production {
                        Production::Building(building)
                            if building.data().genus == crate::rules::Genus::GreatWonder =>
                        {
                            self.great_wonder_available(building)
                        }
                        _ => true,
                    };
                    let turns = if available {
                        let cost = self.production_cost(city.owner, city.production);
                        let surplus = forecast.build_rate(city, city.production);
                        let progress = city.build_progress();
                        if progress >= cost {
                            Some(1)
                        } else if surplus > 0 {
                            Some((cost - progress - 1) / surplus + 1)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                    .filter(|turns| *turns <= 999);
                    CityProduction::Item {
                        production: city.production,
                        turns,
                    }
                }
            };
            (Some(growth), Some(production))
        } else {
            (None, None)
        };
        RenderedCityView {
            id: city.city_id(),
            name: city.name.clone(),
            owner: city.owner,
            x: city.x,
            y: city.y,
            size: city.size,
            civilization_id: self.players[city.owner].civilization_id.clone(),
            art_style: observed.art_style,
            art_era: observed.art_era,
            disorder: observed.disorder,
            resisting: city.resisting() > 0,
            celebrating: self.is_viewer(city.owner) && self.city_records.is_celebrating(city.id),
            walled: city.buildings.contains(&Building::CITY_WALLS),
            harbor: city.buildings.contains(&Building::HARBOR),
            barracks: city.buildings.contains(&Building::BARRACKS),
            airport: city.buildings.contains(&Building::AIRPORT),
            capital: city.buildings.contains(&Building::PALACE)
                || city.buildings.contains(&Building::FORBIDDEN_PALACE),
            palace: city.buildings.contains(&Building::PALACE),
            espionage: self.shows_espionage_shield(city),
            growth,
            production,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{UnitKind, UnitLook};
    use super::*;
    use crate::sim::HUMAN;

    #[test]
    fn captured_workers_and_scientific_leaders_get_their_own_looks() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        let own = sim.spawn_unit(HUMAN, UnitKind::Worker, 20, 24);
        let slave = sim.spawn_unit(HUMAN, UnitKind::Worker, 20, 24);
        let soldier = sim.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        let general = sim.spawn_unit(HUMAN, UnitKind::Leader, 20, 24);
        let scientist = sim.spawn_unit(HUMAN, UnitKind::Leader, 20, 24);
        for unit in &mut sim.units {
            if unit.id == slave || unit.id == soldier {
                unit.nationality = 1;
            }
            unit.scientific = unit.id == scientist;
        }
        for (id, look) in [
            (own, UnitLook::Plain),
            (slave, UnitLook::Enslaved),
            (soldier, UnitLook::Plain),
            (general, UnitLook::Plain),
            (scientist, UnitLook::Scientist),
        ] {
            let unit = sim.unit_by_id(id).unwrap().clone();
            assert_eq!(sim.rendered_unit_override_view(&unit).dress.look, look);
            assert_eq!(sim.unit_context_view(&unit).dress.look, look);
        }
    }

    #[test]
    fn viewport_projections_preserve_visible_entities_and_city_labels() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        sim.create_city(HUMAN, 40, 24);
        sim.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        sim.spawn_unit(1, UnitKind::Warrior, 10, 10);
        let tiles = std::collections::HashSet::from([(20, 24), (10, 10)]);
        let all_cities = sim.rendered_city_views();
        let expected: Vec<_> = all_cities
            .iter()
            .filter(|city| tiles.contains(&(city.x, city.y)))
            .map(|city| (city.id, &city.name, &city.growth, &city.production))
            .collect();
        let filtered = sim.rendered_city_views_in(&tiles);
        let actual: Vec<_> = filtered
            .iter()
            .map(|city| (city.id, &city.name, &city.growth, &city.production))
            .collect();
        assert!(!actual.is_empty());
        assert_eq!(actual, expected);
        let expected: Vec<_> = sim
            .rendered_unit_views()
            .iter()
            .filter(|unit| tiles.contains(&(unit.x, unit.y)))
            .map(|unit| (unit.id, unit.hp, unit.movement_rate, unit.visible))
            .collect();
        let actual: Vec<_> = sim
            .rendered_unit_views_in(&tiles)
            .iter()
            .map(|unit| (unit.id, unit.hp, unit.movement_rate, unit.visible))
            .collect();
        assert!(!actual.is_empty());
        assert_eq!(actual, expected);
        assert!(sim.rendered_city_views_in(&Default::default()).is_empty());
        assert!(sim.rendered_unit_views_in(&Default::default()).is_empty());
    }

    #[test]
    fn foreign_colonies_are_hidden_outside_current_sight() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (20, 24);
        sim.colonies
            .push(crate::sim::urban::colonies::Colony { x, y, owner: 1 });
        sim.set_viewer_view_at(x, y, true, true);
        sim.remember_visible_viewer_tiles();
        assert!(sim.render_tile_view(x, y).colony);
        sim.set_viewer_view_at(x, y, true, false);
        assert!(!sim.render_tile_view(x, y).colony);
        sim.colonies.last_mut().unwrap().owner = HUMAN;
        assert!(sim.render_tile_view(x, y).colony);
    }

    #[test]
    fn territory_border_owner_tracks_current_claim_on_fogged_known_tiles() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (20, 24);
        sim.create_city(1, x, y);
        assert_eq!(sim.tile(x, y).owner, Some(1));

        sim.set_viewer_view_at(x, y, true, false);
        sim.set_viewer_last_seen_owner_at(x, y, Some(1));

        assert_eq!(sim.territory_border_owner_view(x, y), Some(1));

        // A city loss changes live territory while the tile remains fogged.
        sim.cities.retain(|city| city.owner != 1);
        sim.rebuild_city_ownership();
        assert_eq!(sim.tile(x, y).owner, None);
        assert_eq!(sim.territory_border_owner_view(x, y), None);
    }

    #[test]
    fn territory_border_owner_hides_never_seen_tiles() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (20, 20);
        sim.set_viewer_view_at(x, y, false, false);
        sim.tile_mut(x, y).owner = Some(1);

        assert_eq!(sim.territory_border_owner_view(x, y), None);
    }
}
