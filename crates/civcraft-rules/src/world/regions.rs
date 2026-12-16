//! Landmasses and bodies of water.

use super::{fresh_water::LAKE_TILES, topology::MapWrap};

/// The landmass or body of water of every tile. Land joins in eight
/// directions. Water joins across an edge only, as in [`super::has_fresh_water`].
pub struct Regions {
    wrap: MapWrap,
    region: Vec<usize>,
    /// Tiles in each region, and whether it is water.
    regions: Vec<(usize, bool)>,
}

impl Regions {
    pub fn new(wrap: MapWrap, water: impl Fn(usize) -> bool) -> Self {
        const NONE: usize = usize::MAX;
        let mut region = vec![NONE; wrap.tile_count()];
        let mut regions = Vec::new();
        for first in 0..region.len() {
            if region[first] != NONE {
                continue;
            }
            let wet = water(first);
            let id = regions.len();
            region[first] = id;
            let mut found = vec![first];
            let mut next = 0;
            while next < found.len() {
                let (x, y) = wrap.position(found[next]);
                next += 1;
                // Odd directions cross an edge, even ones a corner.
                for direction in (usize::from(wet)..8).step_by(1 + usize::from(wet)) {
                    let Some((x, y)) = wrap.eight_way_neighbor(x, y, direction) else {
                        continue;
                    };
                    let at = wrap.index(x, y);
                    if region[at] == NONE && water(at) == wet {
                        region[at] = id;
                        found.push(at);
                    }
                }
            }
            regions.push((found.len(), wet));
        }
        Self {
            wrap,
            region,
            regions,
        }
    }

    pub fn id(&self, tile: usize) -> usize {
        self.region[tile]
    }

    /// Tiles in the landmass or water of `tile`.
    pub fn size(&self, tile: usize) -> usize {
        self.regions[self.region[tile]].0
    }

    pub fn is_water(&self, tile: usize) -> bool {
        self.regions[self.region[tile]].1
    }

    /// Water in a body too large for a lake.
    pub fn is_sea(&self, tile: usize) -> bool {
        self.is_water(tile) && self.size(tile) > LAKE_TILES
    }

    pub fn is_lake(&self, tile: usize) -> bool {
        self.is_water(tile) && self.size(tile) <= LAKE_TILES
    }

    /// Whether a sea touches `tile` (`0x5fe8a0`).
    pub fn by_sea(&self, tile: usize) -> bool {
        let (x, y) = self.wrap.position(tile);
        self.wrap
            .eight_way_neighbors(x, y)
            .any(|(x, y)| self.is_sea(self.wrap.index(x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_joins_at_corners_and_water_does_not() {
        let wrap = MapWrap::X;
        let here = (10, 20);
        let corner = wrap.eight_way_neighbor(here.0, here.1, 0).unwrap();
        let pair = [here, corner].map(|(x, y)| wrap.index(x, y));
        let land = Regions::new(wrap, |tile| !pair.contains(&tile));
        assert_eq!(land.id(pair[0]), land.id(pair[1]));
        assert_eq!(land.size(pair[0]), 2);
        assert!(land.by_sea(pair[0]));
        let lakes = Regions::new(wrap, |tile| pair.contains(&tile));
        assert_ne!(lakes.id(pair[0]), lakes.id(pair[1]));
        assert!(lakes.is_lake(pair[0]) && !lakes.is_sea(pair[0]));
        assert!(!lakes.by_sea(pair[1]));
    }
}
