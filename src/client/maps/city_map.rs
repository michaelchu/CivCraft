//! City worker allocation uses the main map's terrain renderer and projection.
use super::{
    Assets, CityManagerView, Color, Game, Rect, TILE_W, UiAction, Vec2, WHITE, city_screen,
    draw_diamond, draw_diamond_lines, draw_line, get_internal_gl, screen_dpi_scale, vec2, world,
};

pub(in crate::client) struct CityMapLayout {
    pub bounds: Rect,
    pub tile_w: f32,
    pub tile_h: f32,
}
impl CityMapLayout {
    pub fn center(&self, dx: i32, dy: i32) -> Vec2 {
        vec2(
            self.bounds.x + self.bounds.w * 0.5 + dx as f32 * self.tile_w * 0.5,
            self.bounds.y + self.bounds.h * 0.5 + 8.0 + dy as f32 * self.tile_h * 0.5,
        )
    }
    pub fn tile_rect(&self, dx: i32, dy: i32) -> Rect {
        let p = self.center(dx, dy);
        Rect::new(
            p.x - self.tile_w * 0.5,
            p.y - self.tile_h * 0.5,
            self.tile_w,
            self.tile_h,
        )
    }
}

pub(in crate::client) fn tile_hit(rect: Rect, point: Vec2) -> bool {
    let center = vec2(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
    (point.x - center.x).abs() / (rect.w * 0.5) + (point.y - center.y).abs() / (rect.h * 0.5) <= 1.0
}

// Integer half-tile vertices give adjacent diamonds identical edge keys, even
// when the view is scaled. An edge shared by two workable tiles is interior,
// so only edges contributed once form the workable-area outline.
type TileEdge = ((i32, i32), (i32, i32));
fn workable_area_outline(tiles: impl IntoIterator<Item = (i32, i32)>) -> Vec<TileEdge> {
    let mut edges = std::collections::BTreeMap::<TileEdge, u8>::new();
    for (dx, dy) in tiles {
        let vertices = [(dx, dy - 1), (dx + 1, dy), (dx, dy + 1), (dx - 1, dy)];
        for index in 0..4 {
            let (a, b) = (vertices[index], vertices[(index + 1) % 4]);
            let key = if a < b { (a, b) } else { (b, a) };
            *edges.entry(key).or_default() += 1;
        }
    }
    edges
        .into_iter()
        .filter_map(|(edge, count)| (count == 1).then_some(edge))
        .collect()
}

/// Civ III's dark double border on a tile another city is working: a dark
/// edge with a lighter line just inside it.
fn draw_worked_elsewhere_border(layout: &CityMapLayout, center: Vec2) {
    draw_diamond_lines(
        center,
        layout.tile_w,
        layout.tile_h,
        2.0,
        Color::from_rgba(28, 22, 14, 230),
    );
    draw_diamond_lines(
        center,
        layout.tile_w - 8.0,
        layout.tile_h - 4.0,
        1.0,
        Color::from_rgba(196, 170, 112, 220),
    );
}

/// A row of food, shields and trade on a worked tile.
fn draw_yields(art: &city_screen::CityScreenArt, center: Vec2, yields: (i32, i32, i32)) {
    art.draw_map_yields(center, yields);
}

impl Game {
    pub(in crate::client) fn draw_city_tiles_map(
        &self,
        assets: &Assets,
        city: &CityManagerView,
        panel: Rect,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let bounds = panel;
        let layout = CityMapLayout::native(bounds);
        let scale = screen_dpi_scale();
        unsafe {
            get_internal_gl().quad_gl.scissor(Some((
                (bounds.x * scale) as i32,
                (bounds.y * scale) as i32,
                (bounds.w * scale) as i32,
                (bounds.h * scale) as i32,
            )));
        }
        let view = world::WorldMapView {
            viewport: Rect::new(bounds.x, bounds.y + 8.0, bounds.w, bounds.h),
            camera: vec2((2 * city.x + city.y.rem_euclid(2)) as f32, city.y as f32),
            zoom: layout.tile_w / TILE_W,
            interactive: false,
        };
        let tiles = view.tiles(self.sim.map_wrap());
        let worked_elsewhere: std::collections::HashSet<(i32, i32)> = city
            .map_tiles
            .iter()
            .filter(|tile| tile.worked_elsewhere)
            .map(|tile| (tile.x, tile.y))
            .collect();
        world::WorldPainter::new(self, assets).draw_view(
            assets,
            view,
            || {
                // Cover the entire terrain underlay, including the fog fringe.
                // Fog masks this optional city-ownership emphasis afterward.
                // Tiles another city is working are shaded the same way.
                for &(x, y, center) in &tiles {
                    if self.sim.territory_geometry_owner_view(x, y) != Some(city.owner)
                        || worked_elsewhere.contains(&(x, y))
                    {
                        draw_diamond(
                            center,
                            layout.tile_w,
                            layout.tile_h,
                            Color::from_rgba(5, 15, 24, 75),
                        );
                    }
                }
            },
            || self.draw_city_work_overlays(assets, city, &layout, actions),
        );
        unsafe {
            get_internal_gl().quad_gl.scissor(None);
        }
    }

    fn draw_city_work_overlays(
        &self,
        assets: &Assets,
        city: &CityManagerView,
        layout: &CityMapLayout,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let mut workable_tiles = Vec::new();
        for tile in &city.map_tiles {
            if !tile.seen {
                continue;
            }
            let is_city = tile.is_city;
            let worked = tile.worked;
            let rect = layout.tile_rect(tile.dx, tile.dy);
            let center = layout.center(tile.dx, tile.dy);
            if tile.workable {
                workable_tiles.push((tile.dx, tile.dy));
            }
            if tile.worked_elsewhere {
                draw_worked_elsewhere_border(layout, center);
            }
            if is_city {
                continue;
            }
            if worked {
                draw_yields(&assets.city_screen, center, tile.yields);
            }
            if tile.can_assign {
                actions.push((rect, UiAction::WorkCityTile(city.id, tile.x, tile.y)));
            }
        }
        // Civ III draws one white line around the whole workable area.
        for ((ax, ay), (bx, by)) in workable_area_outline(workable_tiles) {
            let (a, b) = (layout.center(ax, ay), layout.center(bx, by));
            draw_line(a.x, a.y, b.x, b.y, 1.0, WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::MapWrap;
    use super::*;
    #[test]
    fn workable_outline_drops_edges_shared_by_adjacent_tiles() {
        let outline = workable_area_outline([(0, 0), (1, 1)]);
        assert_eq!(outline.len(), 6);
        assert!(!outline.contains(&((0, 1), (1, 0))));
        assert_eq!(outline, workable_area_outline([(1, 1), (0, 0)]));
        // Tiles in the same staggered row meet only at a tip.
        assert_eq!(workable_area_outline([(0, 0), (2, 0)]).len(), 8);
    }
    #[test]
    fn worked_tiles_match_world_positions_and_clicks_across_seams_and_poles() {
        let wrap = MapWrap::with_dimensions(80, 80).unwrap();
        let bounds = Rect::new(0.0, 92.0, 1024.0, 416.0);
        let layout = CityMapLayout::native(bounds);
        let zoom = layout.tile_w / TILE_W;
        for (cx, cy) in [(0, 0), (0, 21), (79, 20), (79, 79)] {
            let camera = vec2((2 * cx + cy % 2) as f32, cy as f32);
            let view = world::WorldMapView {
                viewport: Rect::new(bounds.x, bounds.y + 8.0, bounds.w, bounds.h),
                camera,
                zoom,
                interactive: false,
            };
            let tiles: Vec<_> = wrap.city_radius(cx, cy).collect();
            let actions: Vec<_> = tiles
                .iter()
                .map(|&(dx, dy, x, y)| (layout.tile_rect(dx, dy), UiAction::WorkCityTile(1, x, y)))
                .collect();
            for (dx, dy, x, y) in tiles {
                let expected = view.project(wrap, x, y);
                assert!(layout.center(dx, dy).distance(expected) < 0.001);
                assert!(matches!(Game::ui_action_at(expected, &actions),
                    Some(UiAction::WorkCityTile(1, tx, ty)) if (tx, ty) == (x, y)));
            }
        }
    }
    #[test]
    fn diamond_hit_testing_rejects_bounding_box_corners() {
        let rect = Rect::new(10.0, 20.0, 96.0, 48.0);
        assert!(tile_hit(rect, vec2(58.0, 44.0)));
        assert!(!tile_hit(rect, vec2(11.0, 21.0)));
        assert!(!tile_hit(rect, vec2(105.0, 67.0)));
    }
}
