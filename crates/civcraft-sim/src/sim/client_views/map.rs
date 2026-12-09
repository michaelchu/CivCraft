//! Map, minimap, and world rendering projections.

use super::super::observed_map::ObservedCity;
use super::super::{City, HUMAN, Simulation, Unit};
use super::{
    Building, MinimapCityView, MinimapTileView, Production, RenderTileView, RenderedCityView,
    RenderedUnitView, TileInfoView,
};

impl Simulation {
    pub fn territory_border_owner_view(&self, x: i32, y: i32) -> Option<usize> {
        let tile = self.tile(x, y);
        tile.seen.then_some(tile.owner).flatten()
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
        let known = self.human_known_tile(x, y);
        let tile = known.unwrap_or_else(|| self.tile(x, y));
        MinimapTileView {
            terrain: tile.terrain,
            owner: self.territory_border_owner_view(x, y),
            seen: known.is_some(),
            visible: tile.visible,
        }
    }

    pub fn render_tile_view(&self, x: i32, y: i32) -> RenderTileView {
        let known = self.human_known_tile(x, y);
        let tile = known.unwrap_or_else(|| self.tile(x, y));
        RenderTileView {
            terrain: tile.terrain,
            base_terrain: tile.base_terrain,
            resource: tile
                .active_resource()
                .filter(|&resource| self.resource_visible_to(HUMAN, resource)),
            hut: tile.hut,
            ruins: self.ruins_at(x, y).filter(|_| tile.seen),
            river_edges: tile.river_edges,
            road: tile.road,
            railroad: tile.railroad,
            irrigation: tile.irrigation,
            farmland: tile.farmland,
            pollution: tile.pollution,
            fallout: tile.fallout,
            craters: tile.craters,
            smoking: self.tile(x, y).visible && self.volcanoes.is_smoking((x, y)),
            base: tile.base,
            mine: tile.mine,
            oil_well: tile.oil_well,
            oil_platform: tile.oil_platform,
            seen: known.is_some(),
            visible: tile.visible,
        }
    }

    /// What the Terrain Info panel says about a tile the player has seen.
    pub fn tile_info_view(&self, x: i32, y: i32) -> Option<TileInfoView> {
        let tile = self.human_known_tile(x, y)?;
        let mut names = vec![tile.terrain.name().to_owned()];
        // Output depends on who works the tile, so ask the nearest own city.
        // Before the first one, give what the land yields by nature.
        let nearest = self
            .cities
            .iter()
            .filter(|city| city.owner == HUMAN)
            .min_by_key(|city| self.map_distance(city.x, city.y, x, y));
        let (food, shields, gold) = if let Some(city) = nearest {
            let celebrating = self.base_city_celebrating(city);
            self.ruleset_city_tile_yields(
                city,
                (x, y),
                tile,
                (city.x, city.y) == (x, y),
                celebrating,
                None,
                self.players[city.owner].government,
            )
        } else {
            let resource = tile
                .active_resource()
                .filter(|&resource| self.resource_visible_to(HUMAN, resource));
            tile.terrain.yields_with_resource(resource, tile.river)
        };
        if let Some(resource) = tile
            .active_resource()
            .filter(|&resource| self.resource_visible_to(HUMAN, resource))
        {
            names.push(resource.name().to_owned());
        }
        if let Some(base) = tile.base {
            names.push(format!("{base:?}"));
        }
        let features = [
            (tile.river, "River"),
            (tile.road, "Road"),
            (tile.railroad, "Railroad"),
            (tile.irrigation, "Irrigation"),
            (tile.farmland, "Farmland"),
            (tile.mine, "Mine"),
            (tile.oil_well, "Oil well"),
            (tile.oil_platform, "Offshore platform"),
            (tile.pollution, "Pollution"),
            (tile.fallout, "Fallout"),
            (tile.craters, "Craters"),
        ]
        .into_iter()
        .filter(|&(present, _)| present)
        .map(|(_, name)| name.to_owned());
        names.extend(features);
        Some(TileInfoView {
            names,
            food,
            shields,
            gold,
        })
    }

    pub fn minimap_city_views(&self) -> Vec<MinimapCityView> {
        self.render_city_markers()
            .into_iter()
            .map(|city| self.minimap_city_view(city.id, city.x, city.y, city.owner))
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

    fn minimap_city_view(&self, id: u32, x: i32, y: i32, owner: usize) -> MinimapCityView {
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
            .filter(|unit| tiles.contains(&(unit.x, unit.y)) && self.unit_visible_to_human(unit))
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
            .filter(|unit| self.unit_visible_to_human(unit))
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
            id: unit.id,
            kind: unit.kind,
            owner: unit.owner,
            dress: self.unit_dress(unit),
            x: unit.x,
            y: unit.y,
            facing: unit.facing,
            transport: unit.transport,
            is_transporter: unit.kind.transport_capacity() > 0,
            work_kind: unit.work_kind,
            state: unit.state,
            moves_left: unit.moves_left,
            movement_rate: self.unit_move_rate(unit),
            hp: unit.hp,
            max_hp: unit.max_hit_points(),
            attack: self.unit_attack_strength(unit),
            defense: self
                .army_combat_member(unit, false)
                .map_or(stats.defense, |u| u.kind.stats().defense),
            visible: self.unit_visible_to_human(unit),
            context: None,
        }
    }

    pub(super) fn rendered_city_view_from_observed(
        &self,
        observed: &ObservedCity,
    ) -> RenderedCityView {
        let city = &observed.city;
        let (growth_label, production_label) = if city.owner == HUMAN {
            let forecast = self.city_forecast(city);
            let capacity = Self::growth_box(city.size);
            let surplus = forecast.food_surplus(city.size, forecast.support.food);
            let can_grow = city.size < self.city_size_limit(city);
            let growth = if city.food + surplus >= capacity && !can_grow {
                "blocked".to_owned()
            } else if city.food + surplus >= capacity {
                "1".to_owned()
            } else if surplus > 0 {
                ((capacity - city.food + surplus - 1) / surplus).to_string()
            } else if surplus < 0 {
                format!("famine {}", 1 - city.food / surplus)
            } else {
                "-".to_owned()
            };
            let production = match city.production {
                Production::Building(building)
                    if building.data().genus == crate::rules::Genus::Convert =>
                {
                    city.production.name().to_owned()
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
                        let surplus = forecast.shield_surplus();
                        if city.shields >= cost {
                            Some(1)
                        } else if surplus > 0 {
                            Some((cost - city.shields - 1) / surplus + 1)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                    .filter(|turns| *turns <= 999);
                    format!(
                        "{} : {}",
                        city.production.name(),
                        turns.map_or_else(|| "-".to_owned(), |turns| turns.to_string())
                    )
                }
            };
            (Some(growth), Some(production))
        } else {
            (None, None)
        };
        RenderedCityView {
            id: city.id,
            name: city.name.clone(),
            owner: city.owner,
            x: city.x,
            y: city.y,
            size: city.size,
            civilization_id: self.players[city.owner].civilization_id.clone(),
            art_style: observed.art_style,
            art_era: observed.art_era,
            disorder: observed.disorder,
            celebrating: city.owner == HUMAN && self.city_records.is_celebrating(city.id),
            walled: city.buildings.contains(&Building::CITY_WALLS),
            harbor: city.buildings.contains(&Building::HARBOR),
            barracks: city.buildings.contains(&Building::BARRACKS),
            airport: city.buildings.contains(&Building::AIRPORT),
            capital: city.buildings.contains(&Building::PALACE)
                || city.buildings.contains(&Building::FORBIDDEN_PALACE),
            espionage: self.shows_espionage_shield(city),
            growth_label,
            production_label,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{UnitKind, UnitLook};
    use super::*;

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
            .map(|city| {
                (
                    city.id,
                    &city.name,
                    &city.growth_label,
                    &city.production_label,
                )
            })
            .collect();
        let filtered = sim.rendered_city_views_in(&tiles);
        let actual: Vec<_> = filtered
            .iter()
            .map(|city| {
                (
                    city.id,
                    &city.name,
                    &city.growth_label,
                    &city.production_label,
                )
            })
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
    fn territory_border_owner_tracks_current_claim_on_fogged_known_tiles() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (20, 24);
        sim.create_city(1, x, y);
        assert_eq!(sim.tile(x, y).owner, Some(1));

        let tile = sim.tile_mut(x, y);
        tile.seen = true;
        tile.visible = false;
        tile.last_seen_owner = Some(1);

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
        let tile = sim.tile_mut(x, y);
        tile.seen = false;
        tile.visible = false;
        tile.owner = Some(1);

        assert_eq!(sim.territory_border_owner_view(x, y), None);
    }
}
