//! Stable visual variation on the staggered, horizontally wrapped map.
//! Only the seed and dimensions matter. Revealing or clearing a tile must
//! never change the art on its neighbors.
use crate::world::topology::MapWrap;
use std::cell::RefCell;

#[derive(Default)]
pub(super) struct Vegetation {
    pattern: RefCell<Pattern>,
    pub(super) extra_plains: bool,
    pub(super) pines: [bool; 2],
}

#[derive(Default)]
struct Pattern {
    seed: u64,
    wrap: MapWrap,
    // One byte per tile for each sheet size, built only when needed.
    groups: [Vec<u8>; 3],
}

impl Vegetation {
    pub(super) fn variant(&self, seed: u64, wrap: MapWrap, index: usize, count: usize) -> usize {
        let mut pattern = self.pattern.borrow_mut();
        if pattern.seed != seed || pattern.wrap != wrap {
            *pattern = Pattern {
                seed,
                wrap,
                ..Pattern::default()
            };
        }
        let cells = &mut pattern.groups[match count {
            8 => 0,
            10 => 1,
            12 => 2,
            _ => unreachable!("unexpected vegetation group size"),
        }];
        if cells.is_empty() {
            fill(cells, seed, wrap, count);
        }
        cells[index] as usize
    }
}

fn fill(cells: &mut Vec<u8>, seed: u64, wrap: MapWrap, count: usize) {
    cells.reserve(wrap.tile_count());
    let mut state = seed ^ (count as u64);
    for i in 0..wrap.tile_count() {
        let (x, y) = wrap.position(i);
        let mut available = (1u16 << count) - 1;
        let mut distant = 0;
        // In row order only the three northern neighbors and the two
        // horizontal ones can be assigned, including the east wrap seam.
        for dir in [7, 0, 1, 6, 2] {
            let Some((a, b)) = wrap.eight_way_neighbor(x, y, dir) else {
                continue;
            };
            if let Some(&v) = cells.get(wrap.index(a, b)) {
                available &= !(1 << v);
            }
            if let Some((u, v)) = wrap.eight_way_neighbor(a, b, dir)
                && let Some(&previous) = cells.get(wrap.index(u, v))
            {
                distant |= 1 << previous;
            }
        }
        // Discourage alternating ABAB bands without forcing a fixed cycle.
        if (available & !distant).count_ones() >= 2 {
            available &= !distant;
        }
        // SplitMix64 is local to this sheet. Pick a set bit by rank.
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^= z >> 31;
        let rank = z % u64::from(available.count_ones());
        for _ in 0..rank {
            available &= available - 1;
        }
        cells.push(available.trailing_zeros() as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_equal_neighbors_including_wrapped_edges() {
        let cache = Vegetation::default();
        for (width, height) in [
            (16, 16),
            (60, 60),
            (80, 80),
            (100, 100),
            (130, 130),
            (160, 160),
            (512, 160),
        ] {
            let wrap = MapWrap::with_dimensions(width, height).unwrap();
            for count in [8, 10, 12] {
                let pick = |i| cache.variant(81, wrap, i, count);
                let mut variants = 0u16;
                for i in 0..wrap.tile_count() {
                    let v = pick(i);
                    variants |= 1 << v;
                    let (x, y) = wrap.position(i);
                    for (a, b) in wrap.eight_way_neighbors(x, y) {
                        assert_ne!(v, pick(wrap.index(a, b)));
                    }
                }
                assert_eq!(variants, (1 << count) - 1);
            }
        }
    }

    #[test]
    fn variation_is_independent_of_draw_order_and_uses_the_entire_seed() {
        let cache = Vegetation::default();
        let wrap = MapWrap::with_dimensions(80, 80).unwrap();
        let sample = |seed| {
            (0..80)
                .map(|i| cache.variant(seed, wrap, i, 8))
                .collect::<Vec<_>>()
        };
        let row = sample(7);
        assert_ne!(row, sample(7 + (1u64 << 32)));
        cache.variant(7, MapWrap::X, 0, 12);
        for i in (0..row.len()).rev() {
            assert_eq!(cache.variant(7, wrap, i, 8), row[i]);
        }
        // An alternating pair is also a visible repetition, even when
        // immediate neighbors are different.
        let alternating = row
            .windows(4)
            .filter(|w| w[0] == w[2] && w[1] == w[3])
            .count();
        assert!(alternating < 4);
    }
}
