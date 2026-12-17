//! Civ III's fractal (`0x5f13a0`): midpoint displacement on one grid, whatever
//! the size of the map.
use crate::random::Civ3Rng;

const COLUMNS: usize = 128;
const ROWS: usize = 64;

/// What the grid looks like at its edges.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Edges {
    Open,
    /// The last column repeats the first.
    Round,
    /// Round, with the first and last rows at 0.
    Poles,
}

pub(super) struct Fractal {
    heights: Vec<u8>,
    edges: Edges,
}

fn at(x: usize, y: usize) -> usize {
    x * (ROWS + 1) + y
}

impl Fractal {
    /// A larger `grain` starts from a finer grid.
    pub(super) fn new(grain: u32, edges: Edges, seed: u32) -> Self {
        let mut fractal = Self {
            heights: vec![0; (COLUMNS + 1) * (ROWS + 1)],
            edges,
        };
        let mut rng = Civ3Rng::new(seed).skip(1);
        let first = 6 - grain;
        for pass in (0..=first).rev() {
            fractal.join();
            let step = 1 << pass;
            let spread = 1 << (7 - first + pass);
            let last = COLUMNS - if edges == Edges::Open { 0 } else { step };
            for x in (0..=last).step_by(step) {
                for y in (0..=ROWS).step_by(step) {
                    if pass == first {
                        fractal.heights[at(x, y)] = rng.below(256) as u8;
                    } else if let Some(mean) = fractal.mean(x, y, step) {
                        let height = mean + rng.below(2 * spread) as i32 - spread as i32;
                        fractal.heights[at(x, y)] = height.clamp(0, 255) as u8;
                    }
                }
            }
        }
        fractal.join();
        fractal
    }

    /// The mean round a point that this pass adds.
    fn mean(&self, x: usize, y: usize, step: usize) -> Option<i32> {
        let height = |x, y| i32::from(self.heights[at(x, y)]);
        match (x / step % 2 == 1, y / step % 2 == 1) {
            (true, true) => Some(
                (height(x + step, y + step)
                    + height(x - step, y + step)
                    + height(x + step, y - step)
                    + height(x - step, y - step))
                    >> 2,
            ),
            (true, false) => Some((height(x + step, y) + height(x - step, y)) >> 1),
            (false, true) => Some((height(x, y + step) + height(x, y - step)) >> 1),
            (false, false) => None,
        }
    }

    fn join(&mut self) {
        if self.edges == Edges::Poles {
            for x in 0..=COLUMNS {
                self.heights[at(x, 0)] = 0;
                self.heights[at(x, ROWS)] = 0;
            }
        }
        if self.edges != Edges::Open {
            self.heights.copy_within(..=ROWS, at(COLUMNS, 0));
        }
    }

    /// Sinks an ocean where the map's sides meet, along a line that `parent`
    /// bends, and a second one down the `middle` (`0x5f17e0`).
    pub(super) fn rift(mut self, parent: &Self, middle: bool) -> Self {
        let bend = |x, y, part| (i32::from(parent.heights[at(x, y)]) - 128) / part;
        let around = |x: i32| x.rem_euclid(COLUMNS as i32) as usize;
        for y in 0..=ROWS {
            let side = bend(96, y, 8);
            let center = bend(32, y, 4) + COLUMNS as i32 / 2;
            for away in 0..16 {
                for x in [side + away, side - away] {
                    let height = &mut self.heights[at(around(x), y)];
                    *height = (i32::from(*height) * away / 16) as u8;
                }
                if middle {
                    for x in [center + away, center - away] {
                        let height = &mut self.heights[at(around(x), y)];
                        *height = ((i32::from(*height) * away + 16 - away) / 16) as u8;
                    }
                }
            }
        }
        self.heights.copy_within(..=ROWS, at(COLUMNS, 0));
        self
    }

    pub(super) fn averaged(mut self, other: &Self) -> Self {
        for (a, &b) in self.heights.iter_mut().zip(&other.heights) {
            *a = a.midpoint(b);
        }
        self
    }

    /// The height at a place on a map of this size (`0x5f19a0`).
    pub(super) fn sample(&self, (x, y): (i32, i32), (width, height): (i32, i32)) -> i32 {
        let x = f64::from(x) * (COLUMNS as f64 / f64::from(width));
        let y = f64::from(y) * (ROWS as f64 / f64::from(height));
        let (column, row) = (x as usize, y as usize);
        let (u, v) = (x - column as f64, y - row as f64);
        let height = |x, y| f64::from(self.heights[at(x, y)]);
        // The order of the sum decides the last bit, so keep it.
        let sum = height(column, row) * (1. - u) * (1. - v)
            + height(column + 1, row) * (1. - v) * u
            + height(column, row + 1) * (1. - u) * v
            + height(column + 1, row + 1) * v * u;
        sum as i32
    }

    /// The height that `percent` of the grid lies below (`0x5f1a90`).
    pub(super) fn percentile(&self, percent: usize) -> i32 {
        let mut below = [0; 257];
        for x in 0..COLUMNS {
            for y in 0..ROWS {
                below[usize::from(self.heights[at(x, y)]) + 1] += 1;
            }
        }
        for height in 1..below.len() {
            below[height] += below[height - 1];
        }
        let (mut low, mut high) = (0, 255);
        let mut height = percent * 255 / 100;
        while height != low {
            if below[height] * 100 / (COLUMNS * ROWS) > percent {
                high = height;
            } else {
                low = height;
            }
            height = usize::midpoint(low, high);
        }
        height as i32
    }
}
