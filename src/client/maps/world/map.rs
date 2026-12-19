//! Tile visibility and map-layer drawing for the rendered world.

use super::super::{Assets, Game, Terrain, TileGeometry, fog, map_view};
use super::{TILE_H, TILE_W, Vec2, render_neighbor, vec2};

fn should_draw_territory_edge(owner: usize, neighbor: Option<Option<usize>>) -> bool {
    matches!(neighbor, Some(other) if other != Some(owner))
}

impl Game {
    fn draw_territory_border(
        &self,
        assets: &Assets,
        x: i32,
        y: i32,
        owner: usize,
        center: Vec2,
        zoom: f32,
    ) {
        let wrap = self.sim.map_wrap();
        let here = self.sim.render_tile_view(x, y).terrain;
        let palette_index = self.sim.player_team_palette_view(owner);
        // Source rows are NW, NE, SW, SE; tile edges are traversed clockwise
        // from the top-right edge, matching Civ III's staggered neighbors.
        for (dx, dy, row) in [(0, -1, 1), (1, 0, 3), (0, 1, 2), (-1, 0, 0)] {
            let neighbor = render_neighbor(self.sim.map_wrap(), x, y, dx, dy);
            let neighbor_owner = neighbor.map(|(nx, ny)| {
                self.presentation
                    .playback
                    .border_owner(wrap.index(nx, ny))
                    .unwrap_or_else(|| self.sim.territory_geometry_owner_view(nx, ny))
            });
            // Continue real contours beneath the fog fringe; the fog atlas
            // clips them at the same boundary as terrain.
            if !should_draw_territory_edge(owner, neighbor_owner) {
                continue;
            }
            let hilly = neighbor.is_some_and(|(nx, ny)| {
                // Rows 1 and 2 are the rising edges, NE and SW.
                let linked = super::super::tileset::edge_linked(
                    wrap,
                    wrap.index(x, y),
                    wrap.index(nx, ny),
                    matches!(row, 1 | 2),
                );
                raised_border(here, self.sim.render_tile_view(nx, ny).terrain, linked)
            });
            assets.art_tileset.draw_territory_border(
                center,
                row,
                hilly,
                palette_index,
                owner,
                zoom,
            );
        }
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

    pub(super) fn draw_edge_water(&self, assets: &Assets, view: super::painter::WorldMapView) {
        let viewport = view.viewport;
        let tile_w = TILE_W * view.zoom;
        let tile_h = TILE_H * view.zoom;
        let width = self.sim.map_wrap().width();
        for y in self.edge_water_rows() {
            for x in 0..width {
                let center = view.project(self.sim.map_wrap(), x, y);
                if center.x < viewport.x - tile_w
                    || center.x > viewport.right() + tile_w
                    || center.y < viewport.y - tile_h
                    || center.y > viewport.bottom() + tile_h
                {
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
        if tile.visible
            && let Some(defense) =
                super::super::tileset::TerrainBuilding::defense(tile.base, self.human_era())
        {
            assets
                .art_tileset
                .draw_terrain_building(defense, center, vec2(w, h));
        }
    }

    pub(super) fn draw_grid_layer(&self, assets: &Assets, x: i32, y: i32, geometry: TileGeometry) {
        let index = self.sim.map_wrap().index(x, y);
        let owner = self
            .presentation
            .playback
            .border_owner(index)
            .unwrap_or_else(|| {
                if self.sim.render_tile_view(x, y).seen {
                    self.sim.territory_border_owner_view(x, y)
                } else {
                    self.sim.territory_geometry_owner_view(x, y)
                }
            });
        if let Some(owner) = owner {
            self.draw_territory_border(
                assets,
                x,
                y,
                owner,
                geometry.center,
                geometry.width / TILE_W,
            );
        }
    }
}

/// Whether a border climbs between two tiles. As in Civ III Conquests, both
/// must be high ground and their sprites must join. Where a range breaks, the
/// border runs flat.
fn raised_border(here: Terrain, there: Terrain, linked: bool) -> bool {
    let high = |terrain| {
        matches!(
            terrain,
            Terrain::Hills | Terrain::Mountains | Terrain::Volcano
        )
    };
    linked && high(here) && high(there)
}

#[cfg(test)]
mod tests {
    use super::{Terrain, raised_border, should_draw_territory_edge};

    #[test]
    fn borders_climb_only_between_joined_high_ground() {
        use Terrain::{Grassland, Hills, Mountains, Volcano};
        for here in [Hills, Mountains, Volcano] {
            for there in [Hills, Mountains, Volcano] {
                assert!(raised_border(here, there, true));
                assert!(!raised_border(here, there, false));
            }
            assert!(!raised_border(here, Grassland, true));
            assert!(!raised_border(Grassland, here, true));
        }
    }

    #[test]
    fn territory_edges_follow_ownership_beneath_the_fog_mask() {
        assert!(should_draw_territory_edge(1, Some(Some(2))));
        assert!(!should_draw_territory_edge(1, Some(Some(1))));
        assert!(should_draw_territory_edge(1, Some(None)));
        assert!(!should_draw_territory_edge(1, None));
    }
}
