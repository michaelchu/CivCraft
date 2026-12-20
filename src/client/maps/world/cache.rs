//! Lazily validate only chunks visited by this view. The two-column,
//! three-row halo (hill soil also reads neighbors of ground corners) covers staggered neighbors, including the polar fringe.
use super::super::{Game, fog, tileset};
use super::{MapWrap, ProjectedTile, WorldMapView, map::Border};
use crate::sim::RenderTileView;
use std::collections::HashSet;

const SIDE: usize = 8;
type Input = (RenderTileView, Option<usize>);

#[derive(Debug, PartialEq)]
pub(super) struct TileArt {
    pub tile: RenderTileView,
    pub ground: Option<tileset::GroundCorners>,
    pub overlay: tileset::OverlayChoice,
    pub small: bool,
    pub river: Option<tileset::RiverArt>,
    pub irrigation: usize,
    pub roads: (usize, usize),
    pub border: Option<Border>,
    pub fog: (usize, usize),
}

#[derive(Default)]
struct Chunk {
    revision: Option<u64>,
    inputs: Vec<Input>,
    cells: Vec<Option<TileArt>>,
}

impl Chunk {
    fn validate(&mut self, game: &Game, x: i32, y: i32) -> bool {
        let revision = game.sim.map_revision();
        if self.revision == Some(revision) {
            return false;
        }
        let wrap = game.sim.map_wrap();
        let left = x / SIDE as i32 * SIDE as i32;
        let top = y / SIDE as i32 * SIDE as i32;
        let mut dirty = false;
        let mut i = 0;
        for ny in (top - 3).max(0)..(top + SIDE as i32 + 3).min(wrap.height()) {
            for column in left - 2..=left + SIDE as i32 + 1 {
                let nx = column.rem_euclid(wrap.width());
                let input = (
                    game.sim.render_tile_view(nx, ny),
                    game.sim.territory_geometry_owner_view(nx, ny),
                );
                if self.inputs.get(i) != Some(&input) {
                    dirty = true;
                    if i == self.inputs.len() {
                        self.inputs.push(input);
                    } else {
                        self.inputs[i] = input;
                    }
                }
                i += 1;
            }
        }
        self.revision = Some(revision);
        if dirty {
            self.cells.clear();
            self.cells.resize_with(SIDE * SIDE, || None);
        }
        dirty
    }
}

#[derive(Default)]
pub(super) struct ArtCache {
    stamp: Option<(MapWrap, u64, bool)>,
    stride: usize,
    chunks: Vec<Chunk>,
    warm_view: Option<(u64, super::Rect, super::Vec2, f32)>,
    warm_cursor: usize,
}

impl ArtCache {
    fn indices(&self, x: i32, y: i32) -> (usize, usize) {
        let (x, y) = (x as usize, y as usize);
        (
            y / SIDE * self.stride + x / SIDE,
            y % SIDE * SIDE + x % SIDE,
        )
    }

    pub fn prepare(&mut self, game: &Game, order: &[ProjectedTile], biome: bool) -> usize {
        let wrap = game.sim.map_wrap();
        let stamp = (wrap, game.world_seed(), biome);
        if self.stamp != Some(stamp) {
            self.stamp = Some(stamp);
            self.warm_view = None;
            self.stride = (wrap.width() as usize).div_ceil(SIDE);
            self.chunks.clear();
            self.chunks.resize_with(
                self.stride * (wrap.height() as usize).div_ceil(SIDE),
                Chunk::default,
            );
        }
        let mut dirty = 0;
        for &(x, y, _) in order {
            let (chunk, cell) = self.indices(x, y);
            let chunk = &mut self.chunks[chunk];
            dirty += usize::from(chunk.validate(game, x, y));
            chunk.cells[cell].get_or_insert_with(|| TileArt::new(game, x, y, biome));
        }
        dirty
    }

    /// No work during camera motion or after one sweep of a stationary view.
    /// Each step probes up to eight tiles and considers only one outside neighbor.
    fn warm_candidate(
        &mut self,
        game: &Game,
        order: &[ProjectedTile],
        visible: &HashSet<(i32, i32)>,
        view: WorldMapView,
    ) -> Option<(i32, i32)> {
        let stamp = (
            game.sim.map_revision(),
            view.viewport,
            view.camera,
            view.zoom,
        );
        if self.warm_view != Some(stamp) {
            self.warm_view = Some(stamp);
            self.warm_cursor = 0;
            return None;
        }
        let wrap = game.sim.map_wrap();
        for _ in 0..8 {
            let &(x, y, _) = order.get(self.warm_cursor)?;
            self.warm_cursor += 1;
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let Some((a, b)) = wrap.normalize(x + dx, y + dy) else {
                    continue;
                };
                if !visible.contains(&(a, b)) {
                    // render_tile_view may return live data for unknown tiles.
                    // Require knowledge of the entire junction and hill soil halo.
                    let mut rows = (b - 3).max(0)..=(b + 3).min(wrap.height() - 1);
                    return rows
                        .all(|ny| {
                            (a - 2..=a + 2)
                                .all(|nx| game.sim.fog_state(nx.rem_euclid(wrap.width()), ny).0)
                        })
                        .then_some((a, b));
                }
            }
        }
        None
    }

    pub fn prewarm(
        &mut self,
        game: &Game,
        tileset: &tileset::ArtTileset,
        order: &[ProjectedTile],
        visible: &HashSet<(i32, i32)>,
        view: WorldMapView,
    ) {
        if let Some((x, y)) = self.warm_candidate(game, order, visible, view) {
            tileset.prewarm_ground(game, x, y);
        }
    }

    pub fn get(&self, x: i32, y: i32) -> &TileArt {
        let (chunk, cell) = self.indices(x, y);
        self.chunks[chunk].cells[cell]
            .as_ref()
            .expect("prepared visible tile")
    }
}

use super::super::Terrain;
use super::painter::{irrigation_sprite_index, route_sprite_index};

impl TileArt {
    pub(super) fn new(game: &Game, x: i32, y: i32, biome: bool) -> Self {
        let wrap = game.sim.map_wrap();
        let tile = game.sim.render_tile_view(x, y);
        // A single unseen fringe supplies the ground and contours below fog.
        let fringe = tile.seen
            || wrap
                .eight_way_neighbors(x, y)
                .any(|(nx, ny)| game.sim.render_tile_view(nx, ny).seen);
        let small = matches!(
            tile.terrain,
            Terrain::Forest | Terrain::Jungle | Terrain::Marsh
        ) && [7, 1, 5, 3].into_iter().any(|dir| {
            let Some((nx, ny)) = wrap.eight_way_neighbor(x, y, dir) else {
                return false;
            };
            let t = game.sim.render_tile_view(nx, ny);
            t.seen
                && (matches!(t.terrain, Terrain::Coast | Terrain::Lake)
                    || matches!(dir, 7 | 1)
                        && matches!(
                            t.terrain,
                            Terrain::Hills | Terrain::Mountains | Terrain::Volcano
                        ))
        });
        let overlay = tileset::overlay_choice(game, wrap.index(x, y));
        Self {
            tile,
            small,
            ground: fringe.then(|| tileset::ArtTileset::junctions(game, x, y, biome)),
            border: if fringe {
                game.border(x, y, false)
            } else {
                None
            },
            fog: fog::intersection(wrap, (x, y), |nx, ny| game.live_fog_knowledge(nx, ny)),
            overlay,
            river: tileset::river_art(game, x, y, overlay.channel),
            irrigation: if tile.irrigation {
                let diagonal_directions = [7, 1, 5, 3]; // NW, NE, SW, SE
                let diagonals = diagonal_directions.map(|direction| {
                    wrap.eight_way_neighbor(x, y, direction)
                        .is_some_and(|(nx, ny)| {
                            let neighbor = game.sim.render_tile_view(nx, ny);
                            neighbor.seen
                                && neighbor.irrigation
                                && super::super::tileset::edge_linked(
                                    wrap,
                                    wrap.index(x, y),
                                    wrap.index(nx, ny),
                                    matches!(direction, 1 | 5),
                                )
                        })
                });
                irrigation_sprite_index(diagonals)
            } else {
                0
            },
            roads: Self::roads(game, x, y, tile),
        }
    }

    fn roads(game: &Game, x: i32, y: i32, tile: RenderTileView) -> (usize, usize) {
        if !tile.road && !tile.railroad {
            return (0, 0);
        }
        let neighbors: [Option<RenderTileView>; 8] = std::array::from_fn(|direction| {
            game.sim
                .map_wrap()
                .eight_way_neighbor(x, y, direction)
                .map(|(nx, ny)| game.sim.render_tile_view(nx, ny))
        });
        let road_connections = std::array::from_fn(|direction| {
            neighbors[direction]
                .is_some_and(|neighbor| neighbor.seen && (neighbor.road || neighbor.railroad))
        });
        let railroad_connections = std::array::from_fn(|direction| {
            neighbors[direction].is_some_and(|neighbor| neighbor.seen && neighbor.railroad)
        });
        if tile.railroad {
            let road_only_connections = std::array::from_fn(|direction| {
                neighbors[direction]
                    .is_some_and(|neighbor| neighbor.seen && neighbor.road && !neighbor.railroad)
            });
            (
                route_sprite_index(road_only_connections),
                route_sprite_index(railroad_connections),
            )
        } else {
            (route_sprite_index(road_connections), 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::vec2;

    #[test]
    fn ground_warmup_skips_unknown_cells_and_stops_after_one_sweep() {
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.sim.review_fixture().fog();
        let mut cache = ArtCache::default();
        let order = [(0, 0, vec2(0., 0.))];
        let visible = HashSet::from([(0, 0)]);
        let mut view = WorldMapView {
            camera: vec2(0., 0.),
            viewport: super::super::Rect::new(0., 0., 100., 100.),
            zoom: 1.,
            interactive: true,
        };
        assert_eq!(cache.warm_candidate(&game, &order, &visible, view), None);
        assert_eq!(cache.warm_candidate(&game, &order, &visible, view), None);
        assert_eq!(cache.warm_cursor, 1);
        game.sim.review_fixture().reveal_all_tiles();
        let across_seam = Some((game.sim.map_wrap().width() - 1, 0));
        for zoom in [1., 0.5] {
            view.zoom = zoom;
            assert_eq!(cache.warm_candidate(&game, &order, &visible, view), None);
            assert_eq!(
                cache.warm_candidate(&game, &order, &visible, view),
                across_seam
            );
            assert_eq!(cache.warm_candidate(&game, &order, &visible, view), None);
            assert_eq!(cache.warm_cursor, 1);
        }
    }

    #[test]
    fn remembered_terrain_revalidates_only_changed_chunks() {
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::mapgen::generate_with_wrap(42, MapWrap::X),
        ));
        game.sim.review_fixture().observed_map();
        let mut cache = ArtCache::default();
        let wrap = game.sim.map_wrap();
        let order: Vec<_> = (0..wrap.height())
            .flat_map(|y| (0..wrap.width()).map(move |x| (x, y, vec2(0., 0.))))
            .collect();
        let total = cache.prepare(&game, &order, true);
        assert_eq!(cache.prepare(&game, &order, true), 0);
        assert!(cache.get(20, 24).tile.road);
        assert!(!cache.get(20, 24).tile.visible);
        game.sim.review_fixture().reobserve_map();
        let changed = cache.prepare(&game, &order, true);
        assert!(changed > 0 && changed < total);
        assert!(!cache.get(20, 24).tile.road);
        assert!(cache.get(20, 24).tile.visible);
        for &(x, y, _) in &order {
            assert_eq!(
                cache.get(x, y),
                &TileArt::new(&game, x, y, true),
                "({x},{y})"
            );
        }
        game.sim.review_fixture().reveal_all_tiles();
        cache.prepare(&game, &order, true);
        for &(x, y, _) in &order {
            assert_eq!(cache.get(x, y).fog, (8, 8));
        }
    }

    #[test]
    fn playback_borders_do_not_replace_live_chunk_data() {
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.sim.review_fixture().touching_borders();
        let wrap = game.sim.map_wrap();
        let order = [(20, 24, vec2(0., 0.))];
        let mut cache = ArtCache::default();
        game.presentation
            .playback
            .set_border_snapshot(vec![None; wrap.tile_count()]);
        cache.prepare(&game, &order, true);
        assert!(game.border(20, 24, true).is_none());
        let live = cache.get(20, 24).border;
        assert!(live.is_some());
        game.presentation.playback.finish();
        assert_eq!(cache.prepare(&game, &order, true), 0);
        assert_eq!(live, game.border(20, 24, true));
        assert_eq!(cache.prepare(&game, &order, false), 1);
    }

    #[test]
    fn halo_covers_every_sample_at_seams_and_partial_chunks() {
        for width in [16, 18, 40, 82] {
            let wrap = MapWrap::with_dimensions(width, 34).unwrap();
            for y in 0..wrap.height() {
                for x in 0..width {
                    let left = x / 8 * 8;
                    let top = y / 8 * 8;
                    let borders = [(0, -1), (1, 0), (0, 1), (-1, 0)]
                        .into_iter()
                        .filter_map(|(dx, dy)| super::super::render_neighbor(wrap, x, y, dx, dy));
                    let soil = wrap.eight_way_neighbors(x, y).flat_map(|(a, b)| {
                        [7, 1, 5, 3]
                            .into_iter()
                            .filter_map(move |dir| wrap.eight_way_neighbor(a, b, dir))
                    });
                    for (nx, ny) in wrap.eight_way_neighbors(x, y).chain(borders).chain(soil) {
                        assert!((left - 2..=left + 9).any(|col| col.rem_euclid(width) == nx));
                        assert!((top - 3..top + 11).contains(&ny));
                    }
                }
            }
        }
    }
}
