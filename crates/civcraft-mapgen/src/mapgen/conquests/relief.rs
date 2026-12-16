//! Hills, mountains and volcanoes (`0x5fd560`).
use super::Land;
use super::fractal::{Edges, Fractal};
use crate::mapgen::WorldAge;
use crate::world::Terrain;

/// Bands of one fractal, as percentiles.
struct Bands {
    /// A low band that is hilly too.
    low: [usize; 2],
    hills: usize,
    mountains: usize,
    /// Nothing rises above this.
    top: usize,
    /// How many mountains in a hundred are no volcano.
    solid: usize,
}

fn bands(age: WorldAge) -> Bands {
    let (low, hills, mountains, top, solid) = match age {
        WorldAge::Billion3 => ([18, 28], 55, 65, 77, 94),
        WorldAge::Billion4 => ([20, 25], 63, 70, 77, 96),
        WorldAge::Billion5 => ([21, 24], 66, 70, 74, 98),
    };
    Bands {
        low,
        hills,
        mountains,
        top,
        solid,
    }
}

impl Land<'_> {
    pub(super) fn add_relief(&mut self) {
        let ground = Fractal::new(2, Edges::Round, self.seed.wrapping_add(0x009a_2112));
        let bands = bands(self.settings.age);
        let low = bands.low.map(|percent| ground.percentile(percent));
        let [hills, mountains, top] =
            [bands.hills, bands.mountains, bands.top].map(|percent| ground.percentile(percent));
        let mut rng = self.rng(0xd431).skip(self.tiles.len());
        for tile in 0..self.tiles.len() {
            if self.is_water(tile) {
                continue;
            }
            let height = ground.sample(self.place(tile), self.size());
            if height > top {
                continue;
            }
            if height >= mountains {
                let solid = rng.below(100) < bands.solid;
                let terrain = if solid {
                    Terrain::Mountains
                } else {
                    Terrain::Volcano
                };
                self.set(tile, terrain);
            } else if height >= hills || (low[0]..=low[1]).contains(&height) {
                self.set(tile, Terrain::Hills);
            }
        }
    }
}
