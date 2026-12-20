//! Horizontal map scrolling and visual ocean padding at bounded polar edges.
use super::{BLACK, Color, MapWrap, TILE_H};

pub(in crate::client) const MAP_UNKNOWN: Color = BLACK;

// Visual rows only: these never enter the simulation or save data.
pub(in crate::client) const EDGE_WATER_ROWS: i32 = 1;
// Stop camera scrolling half a row past the playable polar boundary.
const EDGE_SCROLL_ROWS: f32 = 0.0;

pub(in crate::client) fn shortest_wrapped_delta(delta: f32, period: f32) -> f32 {
    (delta + period * 0.5).rem_euclid(period) - period * 0.5
}

/// Camera coordinates measure row centers. Leave a pixel of ocean beyond
/// either edge to cover sampling at fractional zoom. Center short maps.
pub(in crate::client) fn normalize_camera_y(
    wrap: MapWrap,
    center_y: f32,
    view_height: f32,
    zoom: f32,
) -> f32 {
    let pixels_per_row = TILE_H * 0.5 * zoom;
    let midpoint = (wrap.height() - 1) as f32 * 0.5;
    let visible_half = (view_height * 0.5 + 1.0) / pixels_per_row;
    let travel = (midpoint + EDGE_SCROLL_ROWS - visible_half).max(0.0);
    center_y.clamp(midpoint - travel, midpoint + travel)
}

#[cfg(test)]
mod tests {
    use super::super::{MAX_ZOOM, START_ZOOM, ZOOMED_IN, ZOOMED_OUT};
    use super::*;

    #[test]
    fn camera_covers_the_view_or_centers_the_whole_world() {
        for map in [MapWrap::X, MapWrap::with_dimensions(32, 24).unwrap()] {
            let last = (map.height() - 1) as f32;
            for zoom in [ZOOMED_OUT, START_ZOOM, ZOOMED_IN, MAX_ZOOM, 2.0] {
                let row = TILE_H * zoom / 2.0;
                for view in [426.25, 726.0, 1701.0, 8000.5] {
                    let top = normalize_camera_y(map, -10000.0, view, zoom);
                    let bottom = normalize_camera_y(map, 10000.0, view, zoom);
                    assert!((top + bottom - last).abs() < 0.001);
                    let extent = (last + 2.0 * EDGE_SCROLL_ROWS) * row;
                    if view + 2.0 >= extent {
                        assert_eq!(top, last / 2.0);
                        assert_eq!(bottom, top);
                    } else {
                        let ocean = (top + EDGE_SCROLL_ROWS) * row - view / 2.0;
                        assert!((ocean - 1.0).abs() < 0.01);
                        assert!(top < bottom);
                        let interior = top + (bottom - top) * 0.25;
                        assert_eq!(normalize_camera_y(map, interior, view, zoom), interior);
                    }
                }
            }
        }
    }

    #[test]
    fn fixed_zoom_levels_keep_the_bounded_world_inside_camera_limits() {
        for view in [426.0, 550.0, 726.0, 1560.0, 1700.0, 2800.0] {
            for zoom in [ZOOMED_OUT, ZOOMED_IN] {
                let step = 24.0 * zoom;
                let north = normalize_camera_y(MapWrap::X, -10000.0, view, zoom);
                let south = normalize_camera_y(MapWrap::X, 10000.0, view, zoom);
                let north_center = view / 2.0 - north * step;
                let south_center =
                    view / 2.0 + (MapWrap::X.height() - 1) as f32 * step - south * step;
                assert!(north_center >= -step);
                assert!(north_center <= view + step);
                assert!(south_center >= -step);
                assert!(south_center <= view + step);
                assert!((normalize_camera_y(MapWrap::X, north, view, zoom) - north).abs() < 0.001);
                assert!((normalize_camera_y(MapWrap::X, south, view, zoom) - south).abs() < 0.001);
            }
        }
    }
}
