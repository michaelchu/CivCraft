//! Dedicated Civ III world painter and ordered map passes.

use super::super::{
    Assets, Color, Game, TargetingMode, Terrain, TileGeometry, draw_line, draw_rectangle, get_time,
    map_layers, map_view,
};
use super::cache::TileArt;
use super::{
    MapWrap, Rect, TILE_H, TILE_W, Vec2, WORLD_ART_SCALE, unit_draw_priority, vec2,
    visible_world_tiles,
};
use crate::rules::TechEra;
use crate::sim::{Base, RenderedUnitView, UnitState, WorkKind};

fn unit_animation_action(unit: &RenderedUnitView) -> super::super::tileset::UnitArtAction {
    use super::super::tileset::UnitArtAction as Action;
    if let Some(work) = unit.work_kind {
        let pause = get_time().rem_euclid(3.0) >= 2.0;
        return match work {
            WorkKind::Road | WorkKind::Railroad => {
                if pause {
                    Action::PauseRoad
                } else {
                    Action::Road
                }
            }
            WorkKind::Mine => {
                if pause {
                    Action::PauseMine
                } else {
                    Action::Mine
                }
            }
            // Civ III has no pause clip for jungle.
            WorkKind::Cultivate if unit.clearing != Some(Terrain::Forest) => Action::Jungle,
            WorkKind::Plant | WorkKind::Cultivate if pause => Action::PauseForest,
            WorkKind::Cultivate => Action::Forest,
            WorkKind::Plant => Action::Plant,
            WorkKind::Irrigation => {
                if pause {
                    Action::PauseIrrigate
                } else {
                    Action::Irrigate
                }
            }
            WorkKind::BuildBase(Base::Fortress | Base::Barricade) => Action::Fortress,
            WorkKind::BuildBase(_) | WorkKind::Clean(_) | WorkKind::Colony => Action::Build,
            // The source CAPTURE clips depict captured units (and are also
            // used for ICBM launch in the original INI). Pillaging has no
            // corresponding campaign INI state, so keep the unit on its
            // ordinary idle loop instead of reusing an unrelated action.
            WorkKind::Pillage(_) => Action::Fidget,
        };
    }
    match unit.state {
        UnitState::Fortifying => Action::Fortify,
        UnitState::Fortified => Action::FortifyHold,
        UnitState::Idle | UnitState::Sentry => Action::Fidget,
    }
}

fn unit_animation_progress(
    action: super::super::tileset::UnitArtAction,
    selected: bool,
    fortify_started_at: Option<f64>,
) -> (super::super::tileset::UnitArtAction, f32, Option<f32>) {
    use super::super::tileset::UnitArtAction as Action;
    use super::super::{FIDGET_PLAY_SECONDS, FIDGET_REST_SECONDS};

    if action == Action::Fortify {
        return fortify_started_at.map_or((Action::FortifyHold, 0.0, None), |started_at| {
            (
                Action::Fortify,
                (get_time() - started_at).max(0.0) as f32,
                None,
            )
        });
    }

    if action == Action::Fidget {
        if !selected {
            return (Action::Default, 0.0, None);
        }
        // Play one slow gesture, then let the selected unit rest before the
        // next one begins.
        let period_seconds = FIDGET_PLAY_SECONDS + FIDGET_REST_SECONDS;
        let phase = (get_time() as f32).rem_euclid(period_seconds);
        if phase >= FIDGET_PLAY_SECONDS {
            return (Action::Default, 0.0, None);
        }
        return (
            Action::Fidget,
            phase / FIDGET_PLAY_SECONDS,
            Some(FIDGET_PLAY_SECONDS),
        );
    }
    if matches!(action, Action::Default | Action::FortifyHold) {
        (action, 0.0, None)
    } else {
        const AMBIENT_CYCLE_SECONDS: f32 = 3.0;
        let phase = (get_time() as f32 / AMBIENT_CYCLE_SECONDS).fract();
        (action, phase, Some(AMBIENT_CYCLE_SECONDS))
    }
}

/// Projection and viewport for the shared world and city-map rendering pipeline.
#[derive(Clone, Copy)]
pub(in crate::client) struct WorldMapView {
    pub viewport: Rect,
    pub camera: Vec2,
    pub zoom: f32,
    pub interactive: bool,
}
impl WorldMapView {
    pub fn project(self, wrap: MapWrap, x: i32, y: i32) -> Vec2 {
        super::projected_screen_position(wrap, self.viewport, self.camera, self.zoom, x, y)
    }
}

/// Owns the Civ III world-pass orchestration for one frame.
///
/// The map-layer primitives still live on `Game`; keeping the frame inputs in
/// this renderer object gives the Civ III pass a concrete boundary while those
/// primitives are migrated out of the shared world module.
///
/// Draws the map with Civ III art and its diamond projection.
pub(in crate::client) struct WorldPainter<'a> {
    game: &'a Game,
    assets: &'a Assets,
}

/// One of 16 cells from the four diagonal neighbor flags, in the order NW, NE,
/// SW, SE. The Civ III Conquests map routine builds the same index.
pub(super) fn irrigation_sprite_index(diagonals: [bool; 4]) -> usize {
    diagonals
        .into_iter()
        .zip([0x1, 0x2, 0x4, 0x8])
        .fold(0, |index, (irrigated, flag)| {
            index | (usize::from(irrigated) * flag)
        })
}

pub(super) fn route_sprite_index(neighbors: [bool; 8]) -> usize {
    // OpenCiv3 TileOverlayLayer::GetRoadFlag uses the 16x16 atlas's bit order.
    const FLAGS: [usize; 8] = [0x80, 0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40];
    neighbors
        .into_iter()
        .zip(FLAGS)
        .fold(0, |index, (connected, flag)| {
            index | (usize::from(connected) * flag)
        })
}

fn contamination_sprite_index(diagonal_neighbors: [bool; 4], variation: usize) -> usize {
    let mask = diagonal_neighbors
        .into_iter()
        .zip([0x1, 0x2, 0x4, 0x8])
        .fold(0usize, |index, (connected, flag)| {
            index | (usize::from(connected) * flag)
        });
    if mask == 0 {
        variation % 10
    } else {
        // OpenCiv3 reserves the first ten cells for isolated variants, then
        // places the 16 diagonal-connectivity masks in atlas cells 10..=24.
        10 + mask - 1
    }
}

impl<'a> WorldPainter<'a> {
    pub(in crate::client) fn new(game: &'a Game, assets: &'a Assets) -> Self {
        Self { game, assets }
    }

    pub(super) fn draw(&self) {
        let assets = self.assets;
        let view = WorldMapView {
            viewport: Game::viewport_rect(),
            camera: self.game.camera_overview_position(),
            zoom: self.game.play.map_camera.zoom,
            interactive: true,
        };
        self.game.screens.espionage.clear_badges();
        self.draw_view(assets, view, |_| {}, || {});
    }

    pub(super) fn draw_map_base(&self, x: i32, y: i32, center: Vec2, width: f32, height: f32) {
        let game = self.game;
        self.assets
            .art_tileset
            .draw_base(game, x, y, center, vec2(width, height));
    }

    /// One tile's ground, features and resource, without units or cities.
    pub(in crate::client) fn draw_tile_picture(&self, x: i32, y: i32, center: Vec2, size: Vec2) {
        use map_layers::MapLayer;
        self.draw_map_base(x, y, center, size.x, size.y);
        let art = TileArt::new(self.game, x, y, self.assets.art_tileset.has_biome_hills());
        for layer in [
            MapLayer::Deltas,
            MapLayer::Terrain,
            MapLayer::RaisedTerrain,
            MapLayer::Water,
            MapLayer::Roads,
            MapLayer::Special1,
            MapLayer::Resources,
        ] {
            let geometry = TileGeometry::new(center, size.x, size.y);
            self.draw_map_layer(layer, (x, y), geometry, false, &art);
        }
        let tile = self.game.sim.render_tile_view(x, y);
        if let Some(defense) =
            super::super::tileset::TerrainBuilding::defense(tile.base, self.game.human_era())
        {
            self.assets
                .art_tileset
                .draw_terrain_building(defense, center, size);
        }
    }

    fn draw_map_layer(
        &self,
        layer: map_layers::MapLayer,
        (x, y): (i32, i32),
        geometry: TileGeometry,
        has_city: bool,
        art: &TileArt,
    ) {
        match layer {
            map_layers::MapLayer::Blend => {}
            // Relief and trees can overhang a neighboring water diamond.
            // Paint the fan first so those silhouettes occlude it.
            map_layers::MapLayer::Deltas => self.assets.art_tileset.draw_river(
                art.river,
                geometry.center,
                geometry.size(),
                crate::client::rivers::RiverSheet::Delta,
            ),
            map_layers::MapLayer::Terrain | map_layers::MapLayer::RaisedTerrain => {
                let tile = art.tile;
                // Paint peaks and trees together in depth order above inland water.
                let canopy = matches!(tile.terrain, Terrain::Forest | Terrain::Jungle);
                let relief = matches!(
                    tile.terrain,
                    Terrain::Hills | Terrain::Mountains | Terrain::Volcano
                );
                let raised = canopy || relief;
                if raised != (layer == map_layers::MapLayer::RaisedTerrain) {
                    return;
                }
                let wrap = self.game.sim.map_wrap();
                let small = art.small;
                let choice = art.overlay;
                // CivCraft's biome-hill tileset shifts/scales raised overlays away
                // from diagonal river edges; legacy Civ3 tilesets draw them as-is.
                let banks = if raised && self.assets.art_tileset.has_biome_hills() {
                    tile.river_edges & 0xaa
                } else {
                    0
                };
                let size = geometry.size();
                let (center, size) = if banks == 0 {
                    (geometry.center, size)
                } else {
                    let edge = |d: u8| f32::from((banks >> d) & 1);
                    let dx = edge(7) + edge(5) - edge(1) - edge(3);
                    let dy = edge(7) + edge(1) - edge(5) - edge(3);
                    let offset = vec2(dx.clamp(-1., 1.) * 0.08, dy.clamp(-1., 1.) * 0.12);
                    let scale = if relief { 0.86 } else { 0.82 };
                    (geometry.center + size * offset, size * scale)
                };
                self.assets.art_tileset.draw_overlay(
                    tile.terrain,
                    super::super::tileset::TerrainOverlayContext {
                        base_terrain: tile.base_terrain,
                        small: small || (canopy && banks != 0),
                        terrain_yields: self
                            .game
                            .shell
                            .preferences
                            .is_on(crate::client::preferences_screen::Toggle::TerrainYields),
                        seed: self.game.world_seed(),
                        index: wrap.index(x, y),
                        wrap,
                        hilly_neighbors: choice.mask,
                        water_edges: choice.water_edges,
                        plains_hill: choice.hill_soil == Some(crate::world::TerrainBase::Plains),
                        dominant_vegetation: choice.vegetation,
                        snow: choice.snow,
                        detail_variant: choice.detail,
                    },
                    center,
                    size,
                );
            }
            map_layers::MapLayer::Water => self.draw_water_layer(art, geometry, has_city),
            map_layers::MapLayer::Roads => {
                self.draw_road_layer(x, y, geometry, art);
            }
            map_layers::MapLayer::Special1 => self.draw_special1(x, y, geometry, has_city),
            map_layers::MapLayer::Airfields => self.draw_airfield(x, y, geometry),
            map_layers::MapLayer::Contamination => self.draw_tile_contamination(x, y, geometry),
            map_layers::MapLayer::Resources => {
                if let Some(resource) = self.game.sim.render_tile_view(x, y).resource {
                    self.assets.art_tileset.draw_resource(
                        resource,
                        geometry.center,
                        geometry.size(),
                    );
                }
            }
            map_layers::MapLayer::Special2 => self.draw_special2(x, y, geometry),
            map_layers::MapLayer::Grid => {
                let border = if self
                    .game
                    .presentation
                    .playback
                    .border_owner(self.game.sim.map_wrap().index(x, y))
                    .is_some()
                    && art.ground.is_some()
                {
                    self.game.border(x, y, true)
                } else {
                    art.border
                };
                self.game.draw_grid_layer(self.assets, border, geometry);
            }
            map_layers::MapLayer::City => {}
        }
    }

    fn draw_special1(&self, x: i32, y: i32, geometry: TileGeometry, has_city: bool) {
        use super::super::tileset::TerrainBuilding;
        let game = self.game;
        let assets = self.assets;
        let tile = game.sim.render_tile_view(x, y);
        let art = &assets.art_tileset;
        if tile.mine {
            art.draw_terrain_building(TerrainBuilding::Mine, geometry.center, geometry.size());
        }
        if tile.smoking {
            assets.art_tileset.draw_volcano_smoke(
                get_time(),
                geometry.center,
                geometry.size().x / TILE_W,
            );
        }
        if let Some(ruin) = tile.ruins
            && !has_city
        {
            assets.art_tileset.draw_ruins(
                ruin,
                geometry.center,
                geometry.size().x / TILE_W * WORLD_ART_SCALE,
            );
        }
        if tile.colony {
            art.draw_terrain_building(
                TerrainBuilding::Colony(game.human_era()),
                geometry.center,
                geometry.size(),
            );
        }
        if tile.hut {
            assets
                .art_tileset
                .draw_village(x, y, geometry.center, geometry.size());
        }
    }

    fn draw_tile_contamination(&self, x: i32, y: i32, geometry: TileGeometry) {
        let game = self.game;
        let assets = self.assets;
        let tile = game.sim.render_tile_view(x, y);
        let contamination_index = |pollution: bool| {
            let diagonal_directions = [7, 1, 3, 5]; // NW, NE, SE, SW
            let diagonals = diagonal_directions.map(|direction| {
                game.sim
                    .map_wrap()
                    .eight_way_neighbor(x, y, direction)
                    .is_some_and(|(nx, ny)| {
                        let neighbor = game.sim.render_tile_view(nx, ny);
                        neighbor.seen
                            && if pollution {
                                neighbor.pollution || neighbor.fallout
                            } else {
                                neighbor.craters
                            }
                    })
            });
            let variation = x
                .wrapping_mul(37)
                .wrapping_add(y.wrapping_mul(13))
                .unsigned_abs() as usize;
            contamination_sprite_index(diagonals, variation)
        };
        if tile.craters {
            assets.art_tileset.draw_contamination(
                true,
                contamination_index(false),
                geometry.center,
                geometry.size(),
            );
        }
        if tile.pollution || tile.fallout {
            assets.art_tileset.draw_contamination(
                false,
                contamination_index(true),
                geometry.center,
                geometry.size(),
            );
        }
    }

    fn draw_airfield(&self, x: i32, y: i32, geometry: TileGeometry) {
        let assets = self.assets;
        let tile = self.game.sim.render_tile_view(x, y);
        let era = || {
            let built = self.game.sim.structure_era(x, y);
            built.unwrap_or_else(|| self.game.human_era())
        };
        let role = match tile.base {
            // Both change with their owner's age (`0x4cbf80`, `0x4cc140`).
            Some(Base::Airfield) if era() == TechEra::Modern => "airbase",
            Some(Base::Airfield) => "airstrip",
            Some(Base::RadarTower) => "radar-tower",
            Some(Base::Outpost) => match era() {
                TechEra::Ancient => "ancient-outpost",
                TechEra::MiddleAges => "medieval-outpost",
                TechEra::Industrial | TechEra::Modern => "industrial-outpost",
            },
            _ => return,
        };
        assets
            .art_tileset
            .draw_optional_improvement(role, geometry.center, geometry.size());
    }

    fn draw_special2(&self, x: i32, y: i32, geometry: TileGeometry) {
        use super::super::tileset::TerrainBuilding;
        let game = self.game;
        let assets = self.assets;
        let tile = game.sim.render_tile_view(x, y);
        if !tile.visible
            && let Some(defense) = TerrainBuilding::defense(tile.base, game.human_era())
        {
            assets
                .art_tileset
                .draw_terrain_building(defense, geometry.center, geometry.size());
        }
    }

    fn draw_water_layer(&self, art: &TileArt, geometry: TileGeometry, has_city: bool) {
        let tile = art.tile;
        let center = geometry.center;
        if !has_city && tile.irrigation {
            let index = art.irrigation;
            self.assets.art_tileset.draw_irrigation(
                tile.base_terrain,
                center,
                geometry.size(),
                index,
            );
        }
        self.assets.art_tileset.draw_river(
            art.river,
            center,
            geometry.size(),
            crate::client::rivers::RiverSheet::Mountain,
        );
    }

    fn draw_road_layer(&self, x: i32, y: i32, geometry: TileGeometry, art: &TileArt) -> bool {
        let game = self.game;
        let tileset = &self.assets.art_tileset;
        let tile = art.tile;
        if !tile.road && !tile.railroad {
            return true;
        }
        let (road_index, railroad_index) = art.roads;
        if tile.railroad
            && road_index != 0
            && !tileset.draw_road(road_index, geometry.center, geometry.size())
        {
            return false;
        }
        if tile.railroad {
            let crossing = super::super::tileset::art_variant(
                game.world_seed(),
                game.sim.map_wrap().index(x, y),
                0x7261696c,
                super::super::tileset::FULL_CROSSINGS,
            );
            tileset.draw_railroad(railroad_index, crossing, geometry.center, geometry.size())
        } else {
            tileset.draw_road(road_index, geometry.center, geometry.size())
        }
    }

    pub(in crate::client) fn draw_view(
        &self,
        assets: &Assets,
        view: WorldMapView,
        mut over_land: impl FnMut(&[super::ProjectedTile]),
        mut before_cities: impl FnMut(),
    ) {
        let game = self.game;
        let viewport = view.viewport;
        draw_rectangle(
            viewport.x,
            viewport.y,
            viewport.w,
            viewport.h,
            map_view::MAP_UNKNOWN,
        );

        let tile_w = TILE_W * view.zoom;
        let tile_h = TILE_H * view.zoom;
        let started = super::profile_start();
        let wrap = game.sim.map_wrap();
        let mut scratch = game.presentation.world_scratch.borrow_mut();
        let super::WorldScratch {
            art,
            order,
            edges,
            visible,
            fog,
        } = &mut *scratch;
        // Preserve native painter order and share projected positions across passes.
        let candidates = visible_world_tiles(wrap, view, order);
        let bottom = wrap.height() + map_view::EDGE_WATER_ROWS;
        let edge_candidates = super::project_rows(
            wrap,
            view,
            game.edge_water_rows().chain([bottom]),
            tile_h,
            edges,
        );
        let order = order.as_slice();
        let dirty_chunks = art.prepare(game, order, assets.art_tileset.has_biome_hills());
        visible.clear();
        visible.extend(order.iter().map(|&(x, y, _)| (x, y)));
        let mut cities = std::collections::HashMap::new();
        let city_overrides = game.presentation.playback.city_overrides();
        let founding: std::collections::HashSet<_> =
            game.presentation.playback.founding().collect();
        let observed_cities = game.sim.viewport_cities(visible);
        for city in observed_cities
            .into_iter()
            .filter(|city| {
                !city_overrides.contains_key(&city.id) && !founding.contains(&(city.x, city.y))
            })
            .chain(
                city_overrides
                    .values()
                    .filter(|city| visible.contains(&(city.x, city.y))),
            )
        {
            cities.entry((city.x, city.y)).or_insert(city);
        }
        let overrides = game.presentation.playback.overrides();
        let observed_units = game.sim.viewport_units(visible);
        let units = observed_units
            .into_iter()
            .filter(|unit| !overrides.contains_key(&unit.id))
            .chain(
                overrides
                    .values()
                    .filter(|unit| visible.contains(&(unit.x, unit.y))),
            )
            .filter(|unit| {
                unit.visible
                    && (unit.transport.is_none()
                        || Some(unit.id) == game.play.selection.active_unit())
            });
        let mut stacks: std::collections::HashMap<(i32, i32), (&RenderedUnitView, usize)> =
            std::collections::HashMap::new();
        for unit in units {
            let priority = |u: &RenderedUnitView| {
                let city_tile = cities.contains_key(&(u.x, u.y));
                // A city's selected/playback unit wins; otherwise prefer its
                // fortified garrison over ordinary inactive units.
                (
                    u8::from(city_tile && Some(u.id) != game.play.selection.active_unit()),
                    u8::from(!game.presentation.playback.is_active(u.id)),
                    u8::from(!game.play.selection.units().contains(&u.id)),
                    u8::from(
                        city_tile
                            && !matches!(u.state, UnitState::Fortifying | UnitState::Fortified),
                    ),
                    unit_draw_priority(u, game.play.selection.active_unit()),
                )
            };
            if let Some(entry) = stacks.get_mut(&(unit.x, unit.y)) {
                entry.1 += 1;
                if priority(unit) < priority(entry.0) {
                    entry.0 = unit;
                }
            } else {
                stacks.insert((unit.x, unit.y), (unit, 1));
            }
        }
        game.draw_edge_water(assets, view, edges);
        // Draw every tile base first in a single batched pass per atlas page.
        // Tall terrain sprites are a separate layer so later diamond bases
        // cannot cut horizontal bands through forests, hills, and mountains.
        for &(x, y, center) in order {
            if let Some(corners) = art.get(x, y).ground {
                assets
                    .art_tileset
                    .queue_junctions(corners, center, vec2(tile_w, tile_h));
            }
        }
        assets.art_tileset.flush_base_batch();
        if view.interactive
            && let Some(unit_id) = game.play.selection.active_unit()
            && let Some((targets, color)) = match game.play.targeting {
                TargetingMode::Bombard { precision, .. } => Some((
                    if precision {
                        game.sim.precision_bombardable_targets_in_range(unit_id)
                    } else {
                        game.sim.bombardable_targets_in_range(unit_id)
                    },
                    Color::from_rgba(236, 68, 54, 205),
                )),
                TargetingMode::Rebase => Some((
                    game.sim.rebaseable_bases_in_range(unit_id),
                    Color::from_rgba(72, 184, 245, 220),
                )),
                TargetingMode::Recon => Some((
                    game.sim.recon_targets_in_range(unit_id),
                    Color::from_rgba(238, 206, 92, 140),
                )),
                _ => None,
            }
        {
            for (x, y) in targets {
                let center = view.project(game.sim.map_wrap(), x, y);
                if center.x < viewport.x - tile_w
                    || center.x > viewport.right() + tile_w
                    || center.y < viewport.y - tile_h
                    || center.y > viewport.bottom() + tile_h
                {
                    continue;
                }
                let half_w = tile_w * 0.5;
                let half_h = tile_h * 0.5;
                let corners = [
                    Vec2::new(center.x, center.y - half_h),
                    Vec2::new(center.x + half_w, center.y),
                    Vec2::new(center.x, center.y + half_h),
                    Vec2::new(center.x - half_w, center.y),
                ];
                for index in 0..corners.len() {
                    let from = corners[index];
                    let to = corners[(index + 1) % corners.len()];
                    draw_line(from.x, from.y, to.x, to.y, 2.0, color);
                }
            }
        }
        for layer in map_layers::MAP_LAYERS {
            if layer == map_layers::MapLayer::Blend {
                continue;
            }
            if layer == map_layers::MapLayer::City {
                over_land(order);
                before_cities();
            }
            for &(x, y, center) in order {
                let cached = art.get(x, y);
                if !cached.tile.seen && layer != map_layers::MapLayer::Grid {
                    continue;
                }
                let city = cities.get(&(x, y)).copied();
                if layer == map_layers::MapLayer::City {
                    if let Some(city) = city {
                        game.draw_observed_city(assets, city, center, view.zoom);
                    }
                } else {
                    self.draw_map_layer(
                        layer,
                        (x, y),
                        TileGeometry::new(center, tile_w, tile_h),
                        city.is_some(),
                        cached,
                    );
                }
            }
        }
        // Blend corners after terrain/cities and before units, labels and focus
        // sprites. Visual water inherits polar-row fog.
        let frozen = game.turn_busy()
            || !game.presentation.playback.is_idle()
            || game.presentation.playback.holding();
        let fog_batch =
            fog.get_or_insert_with(|| super::super::fog::FogBatch::new(assets, order.len()));
        for &(x, y, center) in order {
            let cell = if frozen {
                super::super::fog::intersection(wrap, (x, y), |nx, ny| {
                    game.world_fog_knowledge(nx, ny)
                })
            } else {
                art.get(x, y).fog
            };
            fog_batch.push_cell(center, tile_w, tile_h, cell);
        }
        // Complete corner fog for the decorative rows and their southern edge.
        for &(x, y, center) in edges.iter() {
            let odd = y.rem_euclid(2);
            let knowledge =
                |nx: i32, ny: i32| game.world_fog_knowledge(nx.rem_euclid(wrap.width()), ny);
            fog_batch.push_cell(
                center,
                tile_w,
                tile_h,
                super::super::fog::source_fog_cell(
                    knowledge(x, y - 2),
                    knowledge(x, y),
                    knowledge(x + odd, y - 1),
                    knowledge(x + odd - 1, y - 1),
                ),
            );
        }
        fog_batch.flush();
        // The team ring shows under each unit that has no selection marker or
        // playback of its own.
        let preferences = game.shell.preferences;
        // With Show Units over Cities off, a city hides the units in it
        // unless one of them is selected.
        let hidden_in_city = |x: i32, y: i32| {
            !preferences.is_on(crate::client::preferences_screen::Toggle::UnitsOverCities)
                && cities.contains_key(&(x, y))
        };
        if preferences.is_on(crate::client::preferences_screen::Toggle::TeamDisc) {
            for &(x, y, center) in order {
                if let Some((unit, _)) = stacks.get(&(x, y))
                    && !hidden_in_city(x, y)
                    && Some(unit.id) != game.play.selection.active_unit()
                    && !game.play.selection.units().contains(&unit.id)
                    && !game.presentation.playback.is_active(unit.id)
                {
                    game.draw_team_disc(assets, unit.owner, center, view.zoom);
                }
            }
        }
        for &(x, y, center) in order {
            if let Some(city) = cities.get(&(x, y)).copied()
                && game.sim.render_tile_view(x, y).seen
            {
                game.draw_city_label_at_zoom(assets, city, center, view.zoom);
            }
        }
        let mut selected_draw = None;
        for &(x, y, center) in order {
            if let Some(&(unit, count)) = stacks.get(&(x, y)) {
                // All visible city stacks use their representative unit, including
                // idle defenders. Focused units have a later foreground layer.
                if Some(unit.id) == game.play.selection.active_unit() {
                    if !game.presentation.playback.is_active(unit.id) {
                        selected_draw = Some((unit, center, count));
                    }
                } else if !game.presentation.playback.is_active(unit.id) && !hidden_in_city(x, y) {
                    let action = unit_animation_action(unit);
                    let (action, progress, duration) = unit_animation_progress(
                        action,
                        false,
                        self.game
                            .presentation
                            .unit_audio
                            .fortify_started_at
                            .get(&unit.id)
                            .copied(),
                    );
                    game.draw_unit_at_zoom(
                        assets, unit, center, count, action, progress, duration, view.zoom,
                    );
                }
            }
        }
        for &(x, y, center) in order {
            game.draw_visible_base_foreground(assets, x, y, center, tile_w, tile_h);
        }
        if let Some((unit, center, count)) = selected_draw {
            let action = unit_animation_action(unit);
            let (action, progress, duration) = unit_animation_progress(
                action,
                true,
                self.game
                    .presentation
                    .unit_audio
                    .fortify_started_at
                    .get(&unit.id)
                    .copied(),
            );
            game.draw_unit_at_zoom(
                assets, unit, center, count, action, progress, duration, view.zoom,
            );
        }
        game.draw_playback(assets, view);
        game.draw_map_captions(view);
        if view.interactive {
            game.draw_goto_preview(assets);
        }
        if let Some(started) = started {
            eprintln!(
                "frame_ms={:.2} map_cpu_us={} dirty_chunks={dirty_chunks} candidates={candidates} visible={} edge_candidates={edge_candidates} edges={} cities={} stacks={}",
                macroquad::prelude::get_frame_time() * 1000.0,
                started.elapsed().as_micros(),
                order.len(),
                edges.len(),
                cities.len(),
                stacks.len()
            );
        }
    }
}

impl Game {
    /// Renders with Civ III art and its diamond map projection.
    pub(in crate::client) fn draw_world_map(&self, assets: &Assets) {
        WorldPainter::new(self, assets).draw();
    }
}

#[cfg(test)]
mod tests {
    use super::{contamination_sprite_index, irrigation_sprite_index, route_sprite_index};

    #[test]
    fn fortify_order_plays_once_then_holds_across_turns() {
        use super::{unit_animation_action, unit_animation_progress};
        use crate::client::tileset::UnitArtAction::{Fortify, FortifyHold};
        use crate::sim::{ClientSimulation, Command, HUMAN, PresentationEventView, Simulation};

        let mut sim =
            ClientSimulation::from_simulation(Simulation::new(crate::test_support::seeded_map()));
        let id = sim
            .rendered_unit_views()
            .into_iter()
            .find(|unit| unit.owner == HUMAN && sim.unit_action_view(unit.id).unwrap().fortify)
            .unwrap()
            .id;
        let action = |sim: &ClientSimulation| {
            let unit = sim
                .rendered_unit_views()
                .into_iter()
                .find(|unit| unit.id == id)
                .unwrap();
            unit_animation_action(&unit)
        };
        let fortify_events = |sim: &mut ClientSimulation| {
            sim.take_presentation_event_views().into_iter().filter(|event| {
                matches!(event, PresentationEventView::Fortify { unit, .. } if unit.id == id)
            }).count()
        };

        assert!(sim.apply(Command::Fortify(id)));
        assert_eq!(fortify_events(&mut sim), 1);
        assert_eq!(action(&sim), Fortify);
        for _ in 0..2 {
            assert!(sim.apply(Command::EndTurn));
            assert_eq!(fortify_events(&mut sim), 0);
            assert_eq!(action(&sim), FortifyHold);
            for selected in [false, true] {
                assert_eq!(
                    unit_animation_progress(action(&sim), selected, Some(0.0)),
                    (FortifyHold, 0.0, None)
                );
            }
        }
    }

    #[test]
    fn irrigation_indices_follow_the_four_diagonal_source_flags() {
        assert_eq!(irrigation_sprite_index([false; 4]), 0);
        assert_eq!(irrigation_sprite_index([true, false, false, false]), 1);
        assert_eq!(irrigation_sprite_index([false, true, false, false]), 2);
        assert_eq!(irrigation_sprite_index([false, false, true, false]), 4);
        assert_eq!(irrigation_sprite_index([false, false, false, true]), 8);
        assert_eq!(irrigation_sprite_index([true; 4]), 15);
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn road_indices_follow_all_eight_native_directions() {
        let mut neighbors = [false; 8];
        for (direction, expected) in [0x80, 0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40]
            .into_iter()
            .enumerate()
        {
            neighbors[direction] = true;
            assert_eq!(route_sprite_index(neighbors), expected);
            neighbors[direction] = false;
        }
        assert_eq!(route_sprite_index([true; 8]), 0xff);
    }

    #[test]
    fn contamination_atlas_uses_diagonal_connectivity_after_isolated_variants() {
        assert_eq!(contamination_sprite_index([false; 4], 0), 0);
        assert_eq!(contamination_sprite_index([false; 4], 9), 9);
        assert_eq!(contamination_sprite_index([false; 4], 10), 0);
        assert_eq!(
            contamination_sprite_index([true, false, false, false], 0),
            10
        );
        assert_eq!(
            contamination_sprite_index([false, true, false, false], 0),
            11
        );
        assert_eq!(
            contamination_sprite_index([false, false, true, false], 0),
            13
        );
        assert_eq!(
            contamination_sprite_index([false, false, false, true], 0),
            17
        );
        assert_eq!(contamination_sprite_index([true; 4], 0), 24);
    }
}
