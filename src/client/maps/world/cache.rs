//! Lazily validate only chunks visited by this view. The one-column,
//! two-row halo covers staggered neighbors, including the polar fringe.
use super::super::{Game, fog, rivers, tileset};
use super::{MapWrap, ProjectedTile, map::Border};
use crate::sim::RenderTileView;

const SIDE: usize = 8;
type Input = (RenderTileView, Option<usize>);

#[derive(Debug, PartialEq)]
pub(super) struct TileArt {
    pub tile: RenderTileView,
    pub ground: Option<[tileset::Junction; 4]>,
    pub overlay: Option<(usize, usize, usize)>,
    pub river: Option<(rivers::RiverSheet, usize)>,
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
        let revision = game.sim.view_revision();
        if self.revision == Some(revision) {
            return false;
        }
        let wrap = game.sim.map_wrap();
        let left = x / SIDE as i32 * SIDE as i32;
        let top = y / SIDE as i32 * SIDE as i32;
        let mut dirty = false;
        let mut i = 0;
        for ny in (top - 2).max(0)..(top + SIDE as i32 + 2).min(wrap.height()) {
            for column in left - 1..=left + SIDE as i32 {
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
    wrap: Option<MapWrap>,
    stride: usize,
    chunks: Vec<Chunk>,
}

impl ArtCache {
    fn indices(&self, x: i32, y: i32) -> (usize, usize) {
        let (x, y) = (x as usize, y as usize);
        (
            y / SIDE * self.stride + x / SIDE,
            y % SIDE * SIDE + x % SIDE,
        )
    }

    pub fn prepare(&mut self, game: &Game, order: &[ProjectedTile]) -> usize {
        let wrap = game.sim.map_wrap();
        if self.wrap != Some(wrap) {
            self.wrap = Some(wrap);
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
            chunk.cells[cell].get_or_insert_with(|| TileArt::new(game, x, y));
        }
        dirty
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
    pub(super) fn new(game: &Game, x: i32, y: i32) -> Self {
        let wrap = game.sim.map_wrap();
        let tile = game.sim.render_tile_view(x, y);
        // A single unseen fringe supplies the ground and contours below fog.
        let fringe = tile.seen
            || wrap
                .eight_way_neighbors(x, y)
                .any(|(nx, ny)| game.sim.render_tile_view(nx, ny).seen);
        Self {
            tile,
            ground: fringe.then(|| tileset::ArtTileset::junctions(game, x, y)),
            border: if fringe { game.border(x, y) } else { None },
            fog: fog::intersection(wrap, (x, y), |nx, ny| game.world_fog_knowledge(nx, ny)),
            overlay: Self::overlay(game, x, y, tile),
            river: tileset::river_cell(game, x, y),
            irrigation: if tile.farmland || tile.irrigation {
                let wrap = game.sim.map_wrap();
                let diagonal_directions = [7, 1, 5, 3]; // NW, NE, SW, SE
                let diagonals = diagonal_directions.map(|direction| {
                    wrap.eight_way_neighbor(x, y, direction)
                        .is_some_and(|(nx, ny)| {
                            let neighbor = game.sim.render_tile_view(nx, ny);
                            neighbor.seen && (neighbor.irrigation || neighbor.farmland)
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

    fn overlay(game: &Game, x: i32, y: i32, tile: RenderTileView) -> Option<(usize, usize, usize)> {
        let mut hilly_neighbors = 0;
        let mut dominant_vegetation = None;
        // Only hills, mountains, and volcanoes read neighbor relief or
        // vegetation bias in `overlay_cell`; skip the 4-neighbor scan
        // on all other terrains (~90% of tiles).
        if matches!(
            tile.terrain,
            Terrain::Hills | Terrain::Mountains | Terrain::Volcano
        ) {
            let mut forests = 0;
            let mut jungles = 0;
            let wrap = game.sim.map_wrap();
            // The mountain/hill atlases store NW, NE, SW, SE adjacency
            // masks. Use Civ III's staggered-grid directions here: the
            // legacy render_neighbor offsets resolve to different tiles.
            for (bit, direction) in [7, 1, 5, 3].into_iter().enumerate() {
                let Some((nx, ny)) = wrap.eight_way_neighbor(x, y, direction) else {
                    continue;
                };
                let neighbor = game.sim.render_tile_view(nx, ny);
                if !neighbor.seen {
                    continue;
                }
                if matches!(
                    neighbor.terrain,
                    Terrain::Hills | Terrain::Mountains | Terrain::Volcano
                ) {
                    hilly_neighbors |= 1 << bit;
                } else if neighbor.terrain == Terrain::Forest {
                    forests += 1;
                } else if neighbor.terrain == Terrain::Jungle {
                    jungles += 1;
                }
            }
            dominant_vegetation = if forests > jungles {
                Some(Terrain::Forest)
            } else if jungles > forests {
                Some(Terrain::Jungle)
            } else if forests > 0 {
                Some(if x.rem_euclid(2) == 0 {
                    Terrain::Forest
                } else {
                    Terrain::Jungle
                })
            } else {
                None
            };
        }

        tileset::overlay_cell(
            tile.terrain,
            tileset::TerrainOverlayContext {
                base_terrain: tile.base_terrain,
                hilly_neighbors,
                dominant_vegetation,
            },
            x,
            y,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::vec2;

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
        let total = cache.prepare(&game, &order);
        assert_eq!(cache.prepare(&game, &order), 0);
        assert!(cache.get(20, 24).tile.road);
        assert!(!cache.get(20, 24).tile.visible);
        game.sim.review_fixture().reobserve_map();
        let changed = cache.prepare(&game, &order);
        assert!(changed > 0 && changed < total);
        assert!(!cache.get(20, 24).tile.road);
        assert!(cache.get(20, 24).tile.visible);
        for &(x, y, _) in &order {
            assert_eq!(cache.get(x, y), &TileArt::new(&game, x, y), "({x},{y})");
        }
        game.sim.review_fixture().reveal_all_tiles();
        cache.prepare(&game, &order);
        for &(x, y, _) in &order {
            assert_eq!(cache.get(x, y).fog, (8, 8));
        }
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
                    for (nx, ny) in wrap.eight_way_neighbors(x, y).chain(borders) {
                        assert!((left - 1..=left + 8).any(|col| col.rem_euclid(width) == nx));
                        assert!((top - 2..top + 10).contains(&ny));
                    }
                }
            }
        }
    }
}
