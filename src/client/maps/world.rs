//! World-map rendering and projection from simulation tiles to screen geometry.

use super::diamond_geometry::{
    CELL_H as DIAMOND_CELL_H, CELL_W as DIAMOND_CELL_W, DiamondGeometry,
};
use super::{
    HUMAN, MapWrap, Rect, RenderedUnitView, TILE_H, TILE_W, Vec2, WORLD_ART_SCALE, city_bar, vec2,
};
#[cfg(test)]
use crate::sim::Simulation;
use crate::sim::UnitId;
mod cache;
mod painter;
mod passes;
pub(in crate::client) use painter::{WorldMapView, WorldPainter};
mod entities;
mod map;
mod occupants;

/// Rendering has horizontal seams and bounded polar rows.
fn render_neighbor(wrap: MapWrap, x: i32, y: i32, dx: i32, dy: i32) -> Option<(i32, i32)> {
    wrap.offset(x, y, dx, dy)
}

#[cfg(test)]
mod infrastructure_tests {
    use super::super::{Game, fog};
    use super::*;
    #[test]
    fn decorative_edge_water_inherits_fog_without_extending_playable_geometry() {
        for knowledge in [
            fog::Knowledge::Unknown,
            fog::Knowledge::Remembered,
            fog::Knowledge::Visible,
        ] {
            let map = crate::mapgen::generate_with_wrap(42, MapWrap::X);
            let mut sim = Simulation::new(map);
            if knowledge == fog::Knowledge::Remembered {
                civcraft_sim::review::ReviewFixture::new(&mut sim).remember_all_tiles();
            }
            if knowledge == fog::Knowledge::Visible {
                civcraft_sim::review::ReviewFixture::new(&mut sim).reveal_all_tiles();
            }
            let game = Game::from_simulation(sim);
            assert_eq!(game.edge_water_rows().collect::<Vec<_>>(), [-1, 48]);
            for padding in [-2, 49] {
                assert_eq!(game.world_fog_knowledge(2, padding), knowledge);
                assert!(game.sim.map_wrap().normalize(2, padding).is_none());
            }
        }
    }

    #[test]
    fn map_connections_stop_at_poles_and_still_wrap_horizontally() {
        assert_eq!(render_neighbor(MapWrap::X, 0, 0, 0, -1), None);
        assert_eq!(
            render_neighbor(MapWrap::X, 0, MapWrap::X.height() - 1, 1, 0),
            None
        );
        assert_eq!(
            render_neighbor(MapWrap::X, 0, 0, -1, 1),
            Some((MapWrap::X.width() - 1, 0))
        );
    }
}

/// Civ III staggered-diamond tile centers relative to the viewport center.
/// The existing rectangular tile storage is adapted to occupied staggered
/// coordinates here; simulation adjacency is migrated separately.
///
/// Uses Civ III's diamond map projection.
pub(in crate::client) fn projected_screen_position(
    wrap: MapWrap,
    viewport: Rect,
    camera: Vec2,
    zoom: f32,
    x: i32,
    y: i32,
) -> Vec2 {
    let geometry = DiamondGeometry::new(wrap.width() * 2, wrap.height(), true)
        .expect("valid Civ III world geometry");
    let (grid_x, grid_y) = geometry
        .storage_to_grid(x, y)
        .unwrap_or((2 * x + y.rem_euclid(2), y));
    let (tile_px, tile_py) = geometry.tile_center_virtual(grid_x, grid_y);
    let camera_px = (camera.x + 1.0) * DIAMOND_CELL_W;
    let camera_py = (camera.y + 1.0) * DIAMOND_CELL_H;
    let width_px = wrap.width() as f32 * 2.0 * DIAMOND_CELL_W;
    let dx = (tile_px - camera_px + width_px * 0.5).rem_euclid(width_px) - width_px * 0.5;
    let dy = tile_py - camera_py;
    vec2(
        viewport.x + viewport.w * 0.5 + dx * WORLD_ART_SCALE * zoom,
        viewport.y + viewport.h * 0.5 + dy * WORLD_ART_SCALE * zoom,
    )
}
pub(in crate::client) fn profile_start() -> Option<std::time::Instant> {
    static PROFILE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    PROFILE
        .get_or_init(|| std::env::var_os("CIVCRAFT_RENDER_STATS").is_some())
        .then(std::time::Instant::now)
}

type ProjectedTile = (i32, i32, Vec2);

#[derive(Default)]
pub(in crate::client) struct WorldScratch {
    occupants: occupants::Occupants,
    art: cache::ArtCache,
    passes: passes::Passes,
    order: Vec<ProjectedTile>,
    edges: Vec<ProjectedTile>,
    visible: std::collections::HashSet<(i32, i32)>,
    fog: Option<super::fog::FogBatch>,
}

// Split at the seam in storage order so overlapping sprites keep their original
// painter order. Round outwards and keep the exact screen-space check below.
fn candidate_columns(width: i32, y: i32, camera_x: f32, span: f32) -> impl Iterator<Item = i32> {
    let middle = (camera_x - y.rem_euclid(2) as f32) * 0.5;
    let first = (middle - span).floor() as i32;
    let last = (middle + span).ceil() as i32;
    let start = first.rem_euclid(width);
    let end = last.rem_euclid(width) + 1;
    let ranges = if last - first + 1 >= width {
        [0..width, 0..0]
    } else if start < end {
        [start..end, 0..0]
    } else {
        [0..end, start..width]
    };
    ranges.into_iter().flatten()
}

fn visible_world_tiles(wrap: MapWrap, view: WorldMapView, tiles: &mut Vec<ProjectedTile>) -> usize {
    let WorldMapView {
        viewport,
        camera,
        zoom,
        ..
    } = view;
    let origin = viewport.y + viewport.h * 0.5;
    let step = TILE_H * 0.5 * zoom;
    let first = (camera.y + (viewport.y - 80.0 - origin) / step)
        .floor()
        .max(0.0) as i32;
    let last = (camera.y + (viewport.bottom() + 80.0 - origin) / step)
        .ceil()
        .min((wrap.height() - 1) as f32) as i32;
    project_rows(wrap, view, first..=last, 80.0, tiles)
}

fn project_rows(
    wrap: MapWrap,
    view: WorldMapView,
    rows: impl Iterator<Item = i32>,
    padding: f32,
    tiles: &mut Vec<ProjectedTile>,
) -> usize {
    let WorldMapView {
        viewport,
        camera,
        zoom,
        ..
    } = view;
    tiles.clear();
    let mut candidates = 0;
    let span = viewport.w * 0.5 / (TILE_W * zoom) + 1.0;
    let geometry = DiamondGeometry::new(wrap.width() * 2, wrap.height(), true)
        .expect("valid Civ III world geometry");
    let camera_px = (camera.x + 1.0) * DIAMOND_CELL_W;
    let camera_py = (camera.y + 1.0) * DIAMOND_CELL_H;
    let width_px = wrap.width() as f32 * 2.0 * DIAMOND_CELL_W;
    let vp_cx = viewport.x + viewport.w * 0.5;
    let vp_cy = viewport.y + viewport.h * 0.5;
    let min_x = viewport.x - TILE_W * zoom;
    let max_x = viewport.right() + TILE_W * zoom;
    for y in rows {
        let (_, tile_py) = geometry.tile_center_virtual(0, y);
        let screen_y = vp_cy + (tile_py - camera_py) * WORLD_ART_SCALE * zoom;
        if screen_y < viewport.y - padding || screen_y > viewport.bottom() + padding {
            continue;
        }
        let row_parity = y.rem_euclid(2);
        for x in candidate_columns(wrap.width(), y, camera.x, span) {
            candidates += 1;
            let (tile_px, _) = geometry.tile_center_virtual(2 * x + row_parity, y);
            let dx = (tile_px - camera_px + width_px * 0.5).rem_euclid(width_px) - width_px * 0.5;
            let center = vec2(vp_cx + dx * WORLD_ART_SCALE * zoom, screen_y);
            if center.x < min_x || center.x > max_x {
                continue;
            }
            tiles.push((x, y, center));
        }
    }
    candidates
}
#[cfg(test)]
mod visibility_tests {
    use super::super::{MAP_H, MAP_W, MAX_ZOOM, START_ZOOM, ZOOMED_OUT};
    use super::*;
    #[test]
    fn projection_work_depends_on_viewport_and_reuses_storage() {
        let view = WorldMapView {
            viewport: Rect::new(0.0, 0.0, 1280.0, 720.0),
            camera: vec2(1.5, 48.0),
            zoom: 1.0,
            interactive: true,
        };
        let mut tiles = Vec::new();
        let narrow =
            visible_world_tiles(MapWrap::with_dimensions(80, 96).unwrap(), view, &mut tiles);
        let capacity = tiles.capacity();
        let wide =
            visible_world_tiles(MapWrap::with_dimensions(512, 96).unwrap(), view, &mut tiles);
        assert_eq!(narrow, wide);
        assert!(wide > 0 && wide <= 19 * 37);
        assert_eq!(tiles.capacity(), capacity);
        eprintln!("512 columns: {wide} candidates, {} retained", tiles.len());
    }

    #[test]
    fn decorative_rows_match_full_scan_and_skip_distant_poles() {
        let wrap = MapWrap::X;
        let h = wrap.height();
        let rows = [-2, -1, h, h + 1, h + 2];
        let mut tiles = Vec::new();
        for cy in [0.0, h as f32 * 0.5, h as f32] {
            for zoom in [0.65, 1.0, 1.25] {
                let viewport = Rect::new(80.0, 10.0, 602.0, 320.0);
                let view = WorldMapView {
                    viewport,
                    camera: vec2(-0.25, cy),
                    zoom,
                    interactive: false,
                };
                let pad = TILE_H * zoom;
                let candidates = project_rows(wrap, view, rows.into_iter(), pad, &mut tiles);
                let expected: Vec<_> = rows
                    .into_iter()
                    .flat_map(|y| (0..wrap.width()).map(move |x| (x, y, view.project(wrap, x, y))))
                    .filter(|(_, _, p)| {
                        p.x >= viewport.x - TILE_W * zoom
                            && p.x <= viewport.right() + TILE_W * zoom
                            && p.y >= viewport.y - pad
                            && p.y <= viewport.bottom() + pad
                    })
                    .collect();
                assert_eq!(tiles, expected);
                if cy == h as f32 * 0.5 {
                    assert_eq!(candidates, 0);
                }
            }
        }
    }

    #[test]
    fn row_culling_preserves_original_tiles_and_painter_order_at_wrap_and_poles() {
        for viewport in [
            Rect::new(15.0, 22.0, 12000.0, 400.0),
            Rect::new(0.0, 46.0, 484.0, 426.0),
            Rect::new(0.0, 46.0, 1284.0, 726.0),
            Rect::new(0.0, 46.0, 2800.0, 1700.0),
        ] {
            for camera in [
                vec2(0.0, 0.0),
                vec2(2.0 * MAP_W as f32 - 0.2, (MAP_H - 1) as f32),
                vec2(-3.25, 9.5),
                vec2(23.4, 18.8),
            ] {
                for zoom in [0.65, ZOOMED_OUT, START_ZOOM, MAX_ZOOM] {
                    let mut reference: Vec<_> = (0..MapWrap::X.height())
                        .flat_map(|y| (0..MapWrap::X.width()).map(move |x| (x, y)))
                        .map(|(x, y)| {
                            (
                                x,
                                y,
                                projected_screen_position(MapWrap::X, viewport, camera, zoom, x, y),
                            )
                        })
                        .collect();
                    reference.sort_by(|a, b| a.2.y.total_cmp(&b.2.y));
                    reference.retain(|(_, _, p)| {
                        !(p.x < viewport.x - TILE_W * zoom
                            || p.x > viewport.right() + TILE_W * zoom
                            || p.y < viewport.y - 80.0
                            || p.y > viewport.bottom() + 80.0)
                    });
                    let mut tiles = Vec::new();
                    let view = WorldMapView {
                        viewport,
                        camera,
                        zoom,
                        interactive: true,
                    };
                    visible_world_tiles(MapWrap::X, view, &mut tiles);
                    assert_eq!(tiles, reference);
                }
            }
        }
    }
}

// Show the selected unit first. Otherwise prefer our units, with
// transports ahead of other units and cargo last.
fn unit_draw_priority(unit: &RenderedUnitView, selected: Option<UnitId>) -> u8 {
    if Some(unit.id) == selected {
        0
    } else if unit.transport.is_some() {
        5
    } else if unit.owner == HUMAN && unit.is_transporter {
        1
    } else if unit.owner == HUMAN {
        2
    } else if unit.is_transporter {
        3
    } else {
        4
    }
}

#[cfg(test)]
mod representative_tests {
    use super::super::UnitKind;
    use super::*;
    #[test]
    fn reference_stack_order_prefers_focus_then_owned_transports_then_owned_units() {
        let sim = Simulation::new(crate::test_support::seeded_map());
        let mut own_unit = sim.rendered_unit_views().into_iter().next().unwrap();
        own_unit.owner = HUMAN;
        own_unit.kind = UnitKind::Warrior;
        own_unit.is_transporter = false;
        let mut own_ship = own_unit.clone();
        own_ship.id = UnitId::new(own_ship.id.get() + 1);
        own_ship.kind = UnitKind::Transport;
        own_ship.is_transporter = true;
        let mut other_unit = own_unit.clone();
        other_unit.owner = 1;
        other_unit.id = UnitId::new(other_unit.id.get() + 2);
        let mut other_ship = other_unit.clone();
        other_ship.id = UnitId::new(other_ship.id.get() + 1);
        other_ship.kind = UnitKind::Transport;
        other_ship.is_transporter = true;
        let mut cargo = own_unit.clone();
        cargo.id = UnitId::new(cargo.id.get() + 4);
        cargo.transport = Some(own_ship.id);
        let units = [&cargo, &other_unit, &other_ship, &own_unit, &own_ship];
        let mut sorted = units.to_vec();
        sorted.sort_by_key(|u| unit_draw_priority(u, None));
        assert_eq!(
            sorted.iter().map(|u| u.id).collect::<Vec<_>>(),
            vec![
                own_ship.id,
                own_unit.id,
                other_ship.id,
                other_unit.id,
                cargo.id
            ]
        );
        assert_eq!(
            units
                .iter()
                .min_by_key(|u| unit_draw_priority(u, Some(cargo.id)))
                .unwrap()
                .id,
            cargo.id
        );
    }
}
