//! Positions on the staggered Civ III grid, as the seat sees them.
//!
//! The view does not report the map's width, so distances here do not wrap
//! at the seam: two tiles either side of it read as far apart. Only the
//! skeleton's heuristics use them; the view's known-tiles query (map size and
//! wrap) will fix this.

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
    fn the_fat_cross_has_21_distinct_tiles() {
        let mut tiles = fat_cross((7, 8));
        assert_eq!(tiles[0], (7, 8));
        assert_eq!(tiles.len(), 21);
        tiles.sort_unstable();
        tiles.dedup();
        assert_eq!(tiles.len(), 21);
    }
}
