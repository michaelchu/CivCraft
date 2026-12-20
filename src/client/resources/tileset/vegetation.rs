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
    for _ in 0..wrap.tile_count() {
        let mut available = (1u16 << count) - 1;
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
