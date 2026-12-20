//! Land, sea and ocean (`0x5fc7e0`), and the shelves round the land.
use super::fractal::{Edges, Fractal};
use super::{Generator, Land, Masses, WorldSettings, set};
use crate::mapgen::{GeneratedTile, Landform, OceanCoverage};
use crate::random::Civ3Rng;
use crate::world::{Terrain, TerrainBase};

/// Rounds before a map of the wrong shape is kept.
const ROUNDS: u32 = 10;

/// How high the ground lies, for one attempt.
fn heights(landform: Landform, seed: u32) -> Fractal {
    if landform == Landform::Archipelago {
        return Fractal::new(3, Edges::Poles, !seed);
    }
    let parent = Fractal::new(2, Edges::Open, seed.wrapping_add(0x3039));
    let middle = landform == Landform::Continents;
    let broad = Fractal::new(2, Edges::Poles, !seed).rift(&parent, middle);
    if !middle {
        return broad;
    }
    broad.averaged(&Fractal::new(3, Edges::Poles, seed).rift(&parent, middle))
}

/// Whether a map has the shape that was asked for.
pub(super) fn fits(landform: Landform, masses: &Masses) -> bool {
    let size = |mass| masses.land(mass);
    let Some(first) = size(0) else {
        return false;
    };
    match landform {
        Landform::Archipelago => size(2).is_some_and(|third| first < 2 * third),
        Landform::Continents => {
            size(1).is_some_and(|second| first < 3 * second / 2)
                && size(2).is_none_or(|third| first > 4 * third)
        }
        Landform::Pangaea => size(1).is_none_or(|second| first > 8 * second),
    }
}

impl<'a> Land<'a> {
    pub(super) fn raise(g: &'a Generator, seed: u32, settings: WorldSettings) -> Self {
        let open = GeneratedTile {
            terrain: Terrain::Ocean,
            base_terrain: TerrainBase::Ocean,
            altitude: 0,
            hut: false,
            river: false,
            river_edges: 0,
            resource: None,
        };
        let tiles = vec![open; g.wrap.tile_count()];
        let mut land = Land {
            masses: Masses::new(g.wrap, &tiles),
            g,
            seed,
            settings,
            tiles,
        };
        let mut rng = land.rng(0xcc98).skip(2);
        let mut attempt = 0;
        for _ in 0..ROUNDS {
            land.flood(&mut attempt, &mut rng);
            if fits(settings.landform, &land.masses) {
                break;
            }
        }
        if settings.landform == Landform::Continents {
            land.part();
        }
        land.add_shelves();
        land
    }

    /// One round: the first fractal with a wide enough range, cut at the sea.
    /// The tiles of the last round show through where this one sets none.
    fn flood(&mut self, attempt: &mut u32, rng: &mut Civ3Rng) {
        let (above_sea, above_ocean) = match self.settings.ocean_coverage {
            OceanCoverage::Percent80 => (82, 67),
            OceanCoverage::Percent70 => (72, 57),
            OceanCoverage::Percent60 => (62, 47),
        };
        let (ground, shore) = loop {
            let seed = self.seed.wrapping_add(113 * *attempt);
            let ground = heights(self.settings.landform, seed);
            let shore = ground.percentile(above_sea);
            let refused = match *attempt {
                0..10 => (70..=130).contains(&shore),
                10..15 => (80..=120).contains(&shore),
                _ => false,
            };
            *attempt += 1;
            if !refused {
                break (ground, shore);
            }
        };
        let (peak, deep) = (ground.percentile(96), ground.percentile(above_ocean));
        let height: Vec<_> = (0..self.tiles.len())
            .map(|tile| ground.sample(self.place(tile), self.size()))
            .collect();
        for (tile, &here) in height.iter().enumerate() {
            let terrain = if here > peak && rng.below(50) == 0 {
                Terrain::Sea
            } else if here > shore {
                // A lone tile stays what it was.
                if !self.g.neighbors(tile).any(|near| height[near] > shore) {
                    continue;
                }
                Terrain::Grassland
            } else if here > deep {
                Terrain::Sea
            } else {
                Terrain::Ocean
            };
            set(&mut self.tiles[tile], terrain);
        }
        self.masses = Masses::new(self.g.wrap, &self.tiles);
    }

    /// Cuts the second landmass back from the first (`0x5fcd90`).
    fn part(&mut self) {
        let steps = 2 + self.margin();
        for tile in 0..self.tiles.len() {
            let close = |near| self.masses.of(near) == 0;
            if self.masses.of(tile) == 1 && self.g.within(tile, steps).any(close) {
                self.set(tile, Terrain::Sea);
            }
        }
        self.masses = Masses::new(self.g.wrap, &self.tiles);
    }

    /// Coast round the land, and no ocean against it (`0x5fe5d0`).
    fn add_shelves(&mut self) {
        for tile in 0..self.tiles.len() {
            if self.is_water(tile) && self.g.neighbors(tile).any(|near| !self.is_water(near)) {
                self.set(tile, Terrain::Coast);
            }
        }
        for tile in 0..self.tiles.len() {
            let coast = |near: usize| self.tiles[near].terrain == Terrain::Coast;
            if self.tiles[tile].terrain == Terrain::Ocean && self.g.neighbors(tile).any(coast) {
                self.set(tile, Terrain::Sea);
            }
        }
    }
}
