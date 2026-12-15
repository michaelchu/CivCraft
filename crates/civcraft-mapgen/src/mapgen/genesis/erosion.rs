//! Subtile thermal weathering and stream-power incision. The fine grid is
//! rectangular, with horizontal sample spacing twice the vertical spacing.
//! Channel geometry is solved separately on the native staggered junctions.

use super::super::{MapWrap, WorldAge};
use super::geology::noise;
use super::hydrology::Drainage;

pub(super) struct Surface {
    pub elevation: Vec<f32>,
    /// Height of the spill above each depression, in fractions of relief.
    pub depth: Vec<f32>,
}

struct Grid {
    width: usize,
    height: usize,
    scale: usize,
}

impl Grid {
    fn neighbors(&self, i: usize) -> [usize; 8] {
        // E, NE, N, NW, W, SW, S, SE. Only water touches the bounded rows.
        let w = self.width;
        let x = i % w;
        let left = if x == 0 { i + w - 1 } else { i - 1 };
        let right = if x + 1 == w { i + 1 - w } else { i + 1 };
        let up = if i >= w { w } else { 0 };
        let down = if i < (self.height - 1) * w { w } else { 0 };
        [
            right,
            right - up,
            i - up,
            left - up,
            left,
            left + down,
            i + down,
            right + down,
        ]
    }

    fn center(&self, x: usize, y: usize) -> usize {
        (y * self.scale + self.scale / 2) * self.width + x * self.scale + (y % 2) * self.scale / 2
    }

    /// Interpolate between staggered rows, adding rock detail below the
    /// scale of a tile. Never interpolate land into the polar ocean.
    fn refine(&self, seed: u32, base: &[f32], rain: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let s = self.scale;
        let w = self.width / s;
        let n = self.width * self.height;
        let mut height = vec![0.; n];
        let mut water = vec![0.; n];
        // Adjacent bands share a horizontally interpolated row. Keep the
        // two rows bracketing y so each coarse row is expanded only once.
        let expand = |row: usize, out: &mut [(f32, f32)]| {
            let offset = (row % 2) * s / 2;
            for x in 0..w {
                let a = row * w + x;
                let b = row * w + (x + 1) % w;
                for k in 0..s {
                    let u = k as f32 / s as f32;
                    out[(x * s + k + offset) % self.width] = (
                        base[a] * (1. - u) + base[b] * u,
                        rain[a] * (1. - u) + rain[b] * u,
                    );
                }
            }
        };
        let mut upper = vec![(0., 0.); self.width];
        let mut lower = upper.clone();
        let margin = 2 * s;
        let mut row = (margin - s / 2) / s;
        expand(row, &mut upper);
        expand(row + 1, &mut lower);
        for y in margin..self.height - margin {
            if (y - s / 2) / s != row {
                row += 1;
                std::mem::swap(&mut upper, &mut lower);
                expand(row + 1, &mut lower);
            }
            let v = ((y - s / 2) % s) as f32 / s as f32;
            for x in 0..self.width {
                let (z0, r0) = upper[x];
                let (z1, r1) = lower[x];
                let z = z0 * (1. - v) + z1 * v;
                let i = y * self.width + x;
                if z > 0. {
                    let rock = noise(
                        seed ^ 153,
                        x as f32 / self.width as f32,
                        y as f32 / self.width as f32,
                        w as i32 * 2,
                    );
                    height[i] = (z + rock * 0.036).max(0.001);
                    water[i] = (r0 * (1. - v) + r1 * v) / (s * s) as f32;
                }
            }
        }
        (height, water)
    }

    fn weather(&self, height: &mut [f32], age: WorldAge) {
        let mut change = vec![0.; height.len()];
        let talus = 0.21 / self.scale as f32;
        for _ in 0..age.billions() - 2 {
            for (i, &z) in height.iter().enumerate() {
                if z <= 0. {
                    continue;
                }
                let n = self.neighbors(i);
                for (j, limit) in [(n[0], 2. * talus), (n[6], talus)] {
                    if height[j] <= 0. {
                        continue;
                    }
                    let drop = z - height[j];
                    let transfer = (drop.abs() - limit).max(0.) * drop.signum() * 0.18;
                    change[i] -= transfer;
                    change[j] += transfer;
                }
            }
            for (z, dz) in height.iter_mut().zip(&change) {
                *z += dz;
            }
            change.fill(0.);
        }
    }

    fn erode(&self, heights: &mut [f32], mut flow: Vec<f32>, age: WorldAge) -> Vec<f32> {
        let quantize = |z: f32| (z * 10000.).round() as i32;
        let raw = heights.iter().copied().map(quantize).collect();
        let drainage = Drainage::flood(raw, |i| self.neighbors(i));

        // Only tile centers are candidates for lakes. Record their depths
        // before incision changes the original heights.
        let width = self.width / self.scale;
        let depth = (0..width * (self.height / self.scale))
            .map(|i| {
                let center = self.center(i % width, i / width);
                (drainage.level[center] - quantize(heights[center])) as f32 / 10000.
            })
            .collect();
        let mut sediment = vec![0.; heights.len()];
        let k = 0.032 * (f32::from(age.billions()) - 1.);
        for i in drainage.order().rev() {
            let parent = drainage.receiver(i);
            // A lower neighbor would have reached this cell before any
            // equal-level parent. Flats therefore have no downhill facet.
            let (a, b, share, slope) = if drainage.level[i] == drainage.level[parent] {
                (parent, parent, 0., 0.)
            } else {
                split(&drainage.level, i, self.neighbors(i), parent)
            };
            let gradient = slope * self.scale as f32 / 10000.;
            // Stream power K A^0.5 S. Excess sediment settles on flatter
            // reaches. Keep the coastline fixed while redistributing soil.
            let capacity = k * flow[i].sqrt() * gradient;
            let cut = (capacity - sediment[i]).clamp(-0.04, heights[i] * 0.35);
            heights[i] -= cut;
            let load = sediment[i] + cut;
            flow[a] += flow[i] * (1. - share);
            sediment[a] += load * (1. - share);
            if a != b {
                flow[b] += flow[i] * share;
                sediment[b] += load * share;
            }
        }
        depth
    }
}

/// D-infinity routing on triangular facets (Tarboton). Test the eight rays
/// and each facet whose downhill gradient falls inside the facet. Only
/// strictly lower cells receive a split. Flats follow the flood predecessor.
fn split(level: &[i32], i: usize, n: [usize; 8], parent: usize) -> (usize, usize, f32, f32) {
    let mut best = (parent, parent, 0., 0.);
    let drop = |j: usize| (level[i] - level[j]) as f32;
    for (k, &a) in n.iter().enumerate().step_by(2) {
        let (dx, dy) = if k % 4 == 0 { (2., 1.) } else { (1., 2.) };
        let along = drop(a) / dx;
        if along > best.3 {
            best = (a, a, 0., along);
        }
        for b in [n[(k + 1) % 8], n[(k + 7) % 8]] {
            let diagonal = drop(b) / 5_f32.sqrt();
            if diagonal > best.3 {
                best = (b, b, 0., diagonal);
            }
            let across = (level[a] - level[b]) as f32 / dy;
            if along > 0. && across > 0. && across * dx < along * dy {
                let slope = (along * along + across * across).sqrt();
                if slope > best.3 {
                    let share = across.atan2(along) / dy.atan2(dx);
                    best = (a, b, share, slope);
                }
            }
        }
    }
    best
}

pub(super) fn simulate(
    wrap: MapWrap,
    seed: u32,
    age: WorldAge,
    scale: usize,
    elevation: Vec<f32>,
    rainfall: &[f32],
) -> Surface {
    let grid = Grid {
        width: wrap.width() as usize * scale,
        height: wrap.height() as usize * scale,
        scale,
    };
    let (mut height, flow) = grid.refine(seed, &elevation, rainfall);
    grid.weather(&mut height, age);
    let depth = grid.erode(&mut height, flow, age);
    let mut surface = Surface { depth, elevation };
    for (i, z) in surface.elevation.iter_mut().enumerate() {
        if *z <= 0. {
            continue;
        }
        let (x, y) = wrap.position(i);
        let center = grid.center(x as usize, y as usize);
        // Sample the central depression and its immediate surroundings.
        let ring = grid.neighbors(center);
        let mean = ring.iter().map(|&j| height[j]).sum::<f32>() / 8.;
        *z = (0.5 * (height[center] + mean)).clamp(0.001, 1.);
    }
    surface
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planar_slope_shares_flow_but_flats_use_the_flood_tree() {
        let n = [1, 2, 3, 4, 5, 6, 7, 8];
        let (a, b, f, s) = split(&[10, 4, 3, 9, 15, 16, 17, 11, 5], 0, n, 6);
        assert_eq!((a, b), (1, 2));
        assert!((0.0..1.0).contains(&f) && f > 0.);
        assert!((s - 10_f32.sqrt()).abs() < 0.0001);
        assert_eq!(split(&[2; 9], 0, n, 6), (6, 6, 0., 0.));
    }

    #[test]
    fn refinement_wraps_staggered_rows_and_keeps_polar_bands_dry() {
        for scale in [4, 8] {
            let grid = Grid {
                width: 4 * scale,
                height: 8 * scale,
                scale,
            };
            let rain: Vec<_> = (0..32).map(|i| i as f32).collect();
            let (height, water) = grid.refine(42, &[1.; 32], &rain);
            let margin = 2 * scale * grid.width;
            for field in [&height, &water] {
                assert!(field[..margin].iter().all(|&v| v == 0.));
                assert!(field[field.len() - margin..].iter().all(|&v| v == 0.));
            }
            let at_seam = |y| water[y * grid.width] * (scale * scale) as f32;
            // At x=0 each odd row averages its last and first tile.
            assert_eq!(at_seam(2 * scale), 6.75);
            assert_eq!(at_seam(2 * scale + scale / 2), 8.);
            assert_eq!(at_seam(3 * scale), 10.75);
            assert_eq!(at_seam(3 * scale + scale / 2), 13.5);
        }
    }

    #[test]
    fn thermal_transport_conserves_mass_and_stays_out_of_water() {
        let grid = Grid {
            width: 12,
            height: 10,
            scale: 4,
        };
        let mut z = vec![0.; 120];
        z[48..72].fill(0.1);
        z[59] = 1.;
        grid.weather(&mut z, WorldAge::Billion5);
        assert!(z[59] < 1. && z[48] > 0.1);
        assert!((z.iter().sum::<f32>() - 3.3).abs() < 0.00001);
        assert!(z[..48].iter().all(|&z| z == 0.));
    }
}
