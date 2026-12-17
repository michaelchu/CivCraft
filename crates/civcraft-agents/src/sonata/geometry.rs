//! Positions on the staggered Civ III grid, as the seat sees them.
//!
//! Campaign maps wrap east to west ([`SeatView::map_size`]). [`Grid`] knows
//! the width, so its distances and positions wrap at the seam; the free
//! functions here do not, and [`distance`] reads two tiles either side of
//! the seam as far apart. Use [`Grid::distance`] in new code.

use civcraft_sim::agent_api::SeatView;

/// The map's columns, for distances and positions that wrap at the seam.
#[cfg_attr(test, derive(Default))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grid {
    /// Columns, when they wrap; `None` for a map that does not.
    width: Option<i32>,
    height: i32,
}

impl Grid {
    pub(crate) fn new(view: &SeatView<'_>) -> Self {
        let size = view.map_size();
        Self {
            width: (size.wraps_horizontally && size.width > 0).then_some(size.width),
            height: size.height,
        }
    }

    #[cfg(test)]
    pub(crate) fn wrapping(width: i32, height: i32) -> Self {
        Self {
            width: Some(width),
            height,
        }
    }

    /// The position with its column wrapped onto the map; `None` for a row
    /// off the map.
    pub(crate) fn normalize(self, (x, y): (i32, i32)) -> Option<(i32, i32)> {
        if y < 0 || (self.height > 0 && y >= self.height) {
            return None;
        }
        Some((self.width.map_or(x, |width| x.rem_euclid(width)), y))
    }

    /// Steps between two positions, the shorter way round a wrapping map.
    pub(crate) fn distance(self, a: (i32, i32), b: (i32, i32)) -> i32 {
        match self.width {
            Some(width) => {
                let near = a.0 + (b.0 - a.0).rem_euclid(width);
                [-1, 0, 1]
                    .into_iter()
                    .map(|k| distance(a, (near + k * width, b.1)))
                    .min()
                    .unwrap_or(0)
            }
            None => distance(a, b),
        }
    }

    /// The positions on the map exactly `radius` steps from `centre`,
    /// normalized, in a fixed order.
    pub(crate) fn ring(self, centre: (i32, i32), radius: i32) -> Vec<(i32, i32)> {
        let mut tiles: Vec<(i32, i32)> = ring(centre, radius)
            .filter_map(|position| self.normalize(position))
            .collect();
        // On a narrow map a ring can meet itself across the seam.
        let mut seen = std::collections::BTreeSet::new();
        tiles.retain(|tile| seen.insert(*tile));
        tiles
    }
}

/// The position `dx` and `dy` steps along the map's two diagonals from (x, y).
/// Rows are staggered, so a column depends on the row's parity. The column
/// may lie past the seam and the row off the map: the view takes both.
pub(crate) fn offset((x, y): (i32, i32), dx: i32, dy: i32) -> (i32, i32) {
    let row = y + dx + dy;
    let doubled = 2 * x + y.rem_euclid(2) + dx - dy;
    ((doubled - row.rem_euclid(2)).div_euclid(2), row)
}

/// The positions exactly `radius` steps from `centre`, in a fixed order.
pub(crate) fn ring(centre: (i32, i32), radius: i32) -> impl Iterator<Item = (i32, i32)> {
    (-radius..=radius).flat_map(move |dy| {
        (-radius..=radius)
            .filter(move |dx| dx.abs().max(dy.abs()) == radius)
            .map(move |dx| offset(centre, dx, dy))
    })
}

/// The 21 tiles a city at `centre` may work (Civ III's fat cross), the
/// centre first.
pub(crate) fn fat_cross(centre: (i32, i32)) -> Vec<(i32, i32)> {
    let mut tiles = vec![centre];
    for dy in -2..=2_i32 {
        for dx in -2..=2_i32 {
            if (dx, dy) != (0, 0) && !(dx.abs() == 2 && dy.abs() == 2) {
                tiles.push(offset(centre, dx, dy));
            }
        }
    }
    tiles
}

/// Steps between two positions, moving in any of the eight directions,
/// without wrapping (see the module note).
pub(crate) fn distance(a: (i32, i32), b: (i32, i32)) -> i32 {
    let doubled = |(x, y): (i32, i32)| 2 * x + y.rem_euclid(2);
    let du = doubled(b) - doubled(a);
    let dv = b.1 - a.1;
    let dx = (du + dv) / 2;
    let dy = (dv - du) / 2;
    dx.abs().max(dy.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_inverts_offset() {
        for centre in [(5, 6), (5, 7), (0, 0), (10, 3)] {
            for dx in -4..=4 {
                for dy in -4..=4 {
                    let there = offset(centre, dx, dy);
                    assert_eq!(distance(centre, there), dx.abs().max(dy.abs()));
                    assert_eq!(distance(there, centre), dx.abs().max(dy.abs()));
                }
            }
        }
    }

    #[test]
    fn a_ring_holds_the_tiles_at_its_radius() {
        for radius in 1..=3 {
            let tiles: Vec<_> = ring((4, 5), radius).collect();
            assert_eq!(tiles.len(), (8 * radius) as usize);
            assert!(tiles.iter().all(|&tile| distance((4, 5), tile) == radius));
        }
    }

    #[test]
    fn grid_distances_wrap_at_the_seam() {
        let grid = Grid::wrapping(40, 30);
        for a in [(0, 5), (1, 6), (39, 7), (20, 10)] {
            for dx in -4..=4 {
                for dy in -4..=4 {
                    let there = offset(a, dx, dy);
                    let Some(wrapped) = grid.normalize(there) else {
                        continue;
                    };
                    assert_eq!(grid.distance(a, wrapped), dx.abs().max(dy.abs()));
                    assert_eq!(grid.distance(wrapped, a), dx.abs().max(dy.abs()));
                }
            }
        }
        assert_eq!(grid.normalize((-1, 3)), Some((39, 3)));
        assert_eq!(grid.normalize((2, -1)), None);
        assert_eq!(grid.normalize((2, 30)), None);
        assert_eq!(grid.ring((0, 5), 2).len(), 16);
    }

    #[test]
    fn the_fat_cross_has_21_distinct_tiles() {
        let mut tiles = fat_cross((7, 8));
        assert_eq!(tiles[0], (7, 8));
        assert_eq!(tiles.len(), 21);
        tiles.sort_unstable();
        tiles.dedup();
        assert_eq!(tiles.len(), 21);
    }

    #[test]
    fn ring_and_fat_cross_preserve_exact_enumeration_order_for_even_and_odd_rows() {
        // Radius 0 returns only the centre.
        assert_eq!(ring((5, 6), 0).collect::<Vec<_>>(), vec![(5, 6)]);
        assert_eq!(Grid::wrapping(20, 20).ring((5, 6), 0), vec![(5, 6)]);

        // Radius 1 exact order on even and odd rows.
        assert_eq!(
            ring((5, 6), 1).collect::<Vec<_>>(),
            vec![
                (5, 4),
                (5, 5),
                (6, 6),
                (4, 5),
                (5, 7),
                (4, 6),
                (4, 7),
                (5, 8),
            ]
        );
        assert_eq!(
            ring((5, 7), 1).collect::<Vec<_>>(),
            vec![
                (5, 5),
                (6, 6),
                (6, 7),
                (5, 6),
                (6, 8),
                (4, 7),
                (5, 8),
                (5, 9),
            ]
        );

        // Exact fat_cross ordering (centre first, then dy in -2..=2, dx in -2..=2 excluding corners).
        assert_eq!(
            fat_cross((5, 6)),
            vec![
                (5, 6),
                (5, 3),
                (6, 4),
                (6, 5),
                (4, 3),
                (5, 4),
                (5, 5),
                (6, 6),
                (6, 7),
                (4, 4),
                (4, 5),
                (5, 7),
                (6, 8),
                (3, 5),
                (4, 6),
                (4, 7),
                (5, 8),
                (5, 9),
                (3, 7),
                (4, 8),
                (4, 9),
            ]
        );
        assert_eq!(
            fat_cross((5, 7)),
            vec![
                (5, 7),
                (6, 4),
                (6, 5),
                (7, 6),
                (5, 4),
                (5, 5),
                (6, 6),
                (6, 7),
                (7, 8),
                (4, 5),
                (5, 6),
                (6, 8),
                (6, 9),
                (4, 6),
                (4, 7),
                (5, 8),
                (5, 9),
                (6, 10),
                (4, 8),
                (4, 9),
                (5, 10),
            ]
        );
    }

    #[test]
    fn narrow_maps_deduplicate_and_clip_polar_edges() {
        let narrow = Grid::wrapping(3, 6);
        let r2 = narrow.ring((0, 2), 2);
        let mut unique = r2.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(
            r2.len(),
            unique.len(),
            "narrow ring must not duplicate tiles"
        );
        assert!(
            r2.iter()
                .all(|&(x, y)| (0..3).contains(&x) && (0..6).contains(&y))
        );
        // Exact order on a narrow wrapping map (width 3, height 6) at polar edge y=0.
        assert_eq!(
            narrow.ring((0, 0), 1),
            vec![(1, 0), (0, 1), (2, 0), (2, 1), (0, 2)]
        );
        // Unwrapped grid preserves negative/large columns and clips only negative rows when height == 0.
        let unwrapped = Grid::default();
        assert_eq!(unwrapped.normalize((-3, 4)), Some((-3, 4)));
        assert_eq!(unwrapped.normalize((0, -1)), None);
        assert_eq!(unwrapped.distance((0, 5), (39, 5)), 39);
        assert_eq!(Grid::wrapping(40, 20).distance((0, 5), (39, 5)), 1);
    }

    #[test]
    fn extreme_offsets_and_wrapped_distances_stay_consistent() {
        let grid = Grid::wrapping(20, 30);
        assert_eq!(grid.normalize((-21, 5)), Some((19, 5)));
        assert_eq!(grid.normalize((41, 5)), Some((1, 5)));
        assert_eq!(grid.distance((0, 5), (40, 5)), 0);
        assert_eq!(grid.distance((-1, 5), (1, 5)), 2);
        assert_eq!(offset((0, 0), 100, -100), (100, 0));
        assert_eq!(distance((0, 0), offset((0, 0), 100, -100)), 100);
    }
}
