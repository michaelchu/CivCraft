//! Tile visibility and map-layer drawing for the rendered world.

use super::super::{Assets, Base, Game, Terrain, TileGeometry, fog, map_view};
use super::{TILE_H, TILE_W, Vec2, render_neighbor, vec2};

fn should_draw_territory_edge(owner: usize, neighbor: Option<Option<usize>>) -> bool {
    neighbor != Some(Some(owner))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Border {
    owner: usize,
    edges: [Option<bool>; 4],
}

impl Game {
    pub(super) fn border(&self, x: i32, y: i32) -> Option<Border> {
        let owner = if self.sim.render_tile_view(x, y).seen {
            self.sim.territory_border_owner_view(x, y)
        } else {
            self.sim.territory_geometry_owner_view(x, y)
        }?;
        let hill_terrain = |terrain| matches!(terrain, Terrain::Hills | Terrain::Mountains);
        let current_hilly = hill_terrain(self.sim.render_tile_view(x, y).terrain);
        let mut edges = [None; 4];
        // Source rows are NW, NE, SW, SE; tile edges are traversed clockwise
        // from the top-right edge, matching Civ III's staggered neighbors.
        for (dx, dy, row) in [(0, -1, 1), (1, 0, 3), (0, 1, 2), (-1, 0, 0)] {
            let neighbor = render_neighbor(self.sim.map_wrap(), x, y, dx, dy);
            let neighbor_owner =
                neighbor.map(|(nx, ny)| self.sim.territory_geometry_owner_view(nx, ny));
            // Continue real contours beneath the fog fringe; the fog atlas
            // clips them at the same boundary as terrain.
            if !should_draw_territory_edge(owner, neighbor_owner) {
                continue;
            }
            let hilly = current_hilly
                && neighbor.is_some_and(|(nx, ny)| {
                    hill_terrain(self.sim.render_tile_view(nx, ny).terrain)
                });
            edges[row] = Some(hilly);
        }
        Some(Border { owner, edges })
    }

    pub(super) fn edge_water_rows(&self) -> impl Iterator<Item = i32> + use<> {
        let height = self.sim.map_wrap().height();
        let count = map_view::EDGE_WATER_ROWS;
        (-count..0).chain(height..height + count)
    }

    pub(super) fn world_fog_knowledge(&self, x: i32, y: i32) -> fog::Knowledge {
        // Decorative water inherits knowledge from the closest real polar row.
        // City work maps keep their ordinary off-map fog behavior.
        let y = y.clamp(0, self.sim.map_wrap().height() - 1);
        self.fog_knowledge(x, y)
    }

    pub(super) fn draw_edge_water(
        &self,
        assets: &Assets,
        view: super::painter::WorldMapView,
        edges: &[super::ProjectedTile],
    ) {
        let tile_w = TILE_W * view.zoom;
        let tile_h = TILE_H * view.zoom;
        for &(x, y, center) in edges {
            if y == self.sim.map_wrap().height() + map_view::EDGE_WATER_ROWS {
                continue;
            }
            if !self
                .sim
                .render_tile_view(x, y.clamp(0, self.sim.map_wrap().height() - 1))
                .seen
            {
                continue;
            }
            assets
                .art_tileset
                .queue_base(self, x, y, center, vec2(tile_w, tile_h));
        }
    }

    pub(super) fn draw_visible_base_foreground(
        &self,
        assets: &Assets,
        x: i32,
        y: i32,
        center: Vec2,
        w: f32,
        h: f32,
    ) {
        let tile = self.sim.render_tile_view(x, y);
        if tile.visible && matches!(tile.base, Some(Base::Fort | Base::Fortress)) {
            assets.art_tileset.draw_terrain_building(
                super::super::tileset::TerrainBuilding::Fortress,
                center,
                vec2(w, h),
            );
        }
    }

    pub(super) fn draw_grid_layer(
        &self,
        assets: &Assets,
        border: Option<Border>,
        geometry: TileGeometry,
    ) {
        let Some(Border { owner, edges }) = border else {
            return;
        };
        for row in [1, 3, 2, 0] {
            if let Some(hilly) = edges[row] {
                assets.art_tileset.draw_territory_border(
                    geometry.center,
                    row,
                    hilly,
                    self.sim.player_team_palette_view(owner),
                    owner,
                    geometry.width / TILE_W,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::should_draw_territory_edge;

    #[test]
    fn territory_edges_follow_ownership_beneath_the_fog_mask() {
        assert!(should_draw_territory_edge(1, Some(Some(2))));
        assert!(!should_draw_territory_edge(1, Some(Some(1))));
        assert!(should_draw_territory_edge(1, Some(None)));
        assert!(should_draw_territory_edge(1, None));
    }
}
