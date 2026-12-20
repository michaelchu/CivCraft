//! Landmasses and bodies of water in Civ III's order (`0x5fb490`).
use super::GeneratedTile;
use crate::world::{Regions, topology::MapWrap};
use std::cmp::{Ordering, Reverse};

/// Landmasses come first, then the larger ones.
pub(super) struct Masses {
    regions: Regions,
    /// The place in that order of each region.
    place: Vec<usize>,
    /// Tiles in each, and whether it is land.
    sizes: Vec<(usize, bool)>,
}

impl Masses {
    pub(super) fn new(wrap: MapWrap, tiles: &[GeneratedTile]) -> Self {
        let regions = Regions::new(wrap, |tile| tiles[tile].terrain.is_water());
        // Regions are numbered by their first tile.
        let mut order = Vec::new();
        for tile in 0..tiles.len() {
            if regions.id(tile) == order.len() {
                let key = (regions.is_water(tile), Reverse(regions.size(tile)));
                order.push((key, order.len()));
            }
        }
        sort(&mut order, |a, b| a.0.cmp(&b.0));
        let mut place = vec![0; order.len()];
        for (at, &(_, region)) in order.iter().enumerate() {
            place[region] = at;
        }
        let sizes = order
            .iter()
            .map(|&((water, Reverse(size)), _)| (size, !water))
            .collect();
        Self {
            regions,
            place,
            sizes,
        }
    }

    pub(super) fn of(&self, tile: usize) -> usize {
        self.place[self.regions.id(tile)]
    }

    pub(super) fn count(&self) -> usize {
        self.sizes.len()
    }

    pub(super) fn size(&self, mass: usize) -> usize {
        self.sizes[mass].0
    }

    /// The size of a landmass, if there are that many.
    pub(super) fn land(&self, mass: usize) -> Option<usize> {
        let &(size, land) = self.sizes.get(mass)?;
        land.then_some(size)
    }

    pub(super) fn is_lake(&self, tile: usize) -> bool {
        self.regions.is_lake(tile)
    }
}

/// The C library's sort (`0x66a17f`). Equal items change places, and the
/// order of landmasses of one size reaches the rivers.
fn sort<T>(items: &mut [T], compare: impl Fn(&T, &T) -> Ordering + Copy) {
    if items.len() <= 8 {
        for last in (1..items.len()).rev() {
            let mut greatest = 0;
            for at in 1..=last {
                if compare(&items[at], &items[greatest]).is_gt() {
                    greatest = at;
                }
            }
            items.swap(greatest, last);
        }
        return;
    }
    items.swap(0, items.len() / 2);
    let (mut low, mut high) = (0, items.len());
    loop {
        low += 1;
        while low < items.len() && compare(&items[low], &items[0]).is_le() {
            low += 1;
        }
        high -= 1;
        while high > 0 && compare(&items[high], &items[0]).is_ge() {
            high -= 1;
        }
        if high < low {
            break;
        }
        items.swap(low, high);
    }
    items.swap(0, high);
    sort(&mut items[..high], compare);
    sort(&mut items[low..], compare);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sort_orders_and_moves_equal_items() {
        for count in [0, 1, 8, 9, 40] {
            let mut items: Vec<_> = (0..count).map(|at| (at * 7 % 5, at)).collect();
            sort(&mut items, |a, b| a.0.cmp(&b.0));
            assert!(items.is_sorted_by_key(|item| item.0), "{count}");
        }
        let mut items = [(0, 'a'), (0, 'b'), (0, 'c')];
        sort(&mut items, |a, b| a.0.cmp(&b.0));
        assert_eq!(items.map(|item| item.1), ['b', 'c', 'a']);
    }
}
