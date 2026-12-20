//! Wrapped, warped Voronoi plates over a landform-dependent continental shelf.
//! Work in fractions of the cylinder so a world choice survives resizing.

use super::super::{Generator, Landform, MapRng, Terrain, WorldSettings, shape};

/// Shortest signed longitude difference on a unit cylinder.
fn dx(x: f32, origin: f32) -> f32 {
    let d = x - origin;
    d - d.round()
}

/// Smooth periodic value noise. Wrap lattice indices, not the interpolated
/// longitude, so every octave is continuous across the map seam.
#[inline]
pub(super) fn noise(seed: u32, x: f32, y: f32, period: i32) -> f32 {
    let sample = |i: i32, j: i32| {
        let mut h =
            seed ^ (i as u32).wrapping_mul(0x9e3779b9) ^ (j as u32).wrapping_mul(0x85ebca6b);
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
        (h >> 8) as f32 / 8_388_608. - 1.
    };
    let x = x * period as f32;
    let y = y * period as f32;
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let u = smooth(x - i as f32);
    let v = smooth(y - j as f32);
    let left = i.rem_euclid(period);
    let right = if left + 1 == period { 0 } else { left + 1 };
    let row = |k| sample(left, k) * (1. - u) + sample(right, k) * u;
    row(j) * (1. - v) + row(j + 1) * v
}

#[inline]
fn fbm(seed: u32, x: f32, y: f32, period: i32) -> f32 {
    noise(seed, x, y, period)
        + 0.5 * noise(seed ^ 0xbafe, x, y, period * 2)
        + 0.25 * noise(seed ^ 0x2b2d, x, y, period * 4)
        + 0.125 * noise(seed ^ 0x2106, x, y, period * 8)
}

#[derive(Clone, Copy)]
struct Plate {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    crust: f32,
}

struct Shelf {
    x: f32,
    y: f32,
    radius: f32,
    stretch: f32,
}

struct Geology {
    seed: u32,
    plates: Vec<Plate>,
    shelves: Vec<Shelf>,
    relief: f32,
    frequency: i32,
}

/// The two nearest sites define the local fault and its normal.
fn nearest(plates: &[Plate], x: f32, y: f32) -> [(f32, usize); 2] {
    let mut near = [(f32::INFINITY, 0); 2];
    for (i, p) in plates.iter().enumerate() {
        let d = dx(x, p.x).powi(2) + (y - p.y).powi(2);
        if d < near[0].0 {
            near[1] = near[0];
            near[0] = (d, i);
        } else if d < near[1].0 {
            near[1] = (d, i);
        }
    }
    near
}

impl Geology {
    fn new(seed: u32, settings: WorldSettings) -> Self {
        let mut rng = MapRng::new(u64::from(seed));
        let mut rand = || rng.below(65536) as f32 / 65536.;
        let mut plates: Vec<_> = (0..20)
            .map(|_| Plate {
                x: rand(),
                y: rand(),
                vx: 2. * rand() - 1.,
                vy: 2. * rand() - 1.,
                crust: rand(),
            })
            .collect();
        // Two Lloyd steps. Accumulate displacements from each site to avoid
        // averaging the two sides of a seam-crossing plate into the map center.
        for _ in 0..2 {
            let mut sums = vec![(0., 0., 0.); plates.len()];
            for j in 0..32 {
                for i in 0..32 {
                    let (x, y) = ((i as f32 + 0.5) / 32., (j as f32 + 0.5) / 32.);
                    let k = nearest(&plates, x, y)[0].1;
                    sums[k].0 += dx(x, plates[k].x);
                    sums[k].1 += y - plates[k].y;
                    sums[k].2 += 1.;
                }
            }
            for (p, (x, y, count)) in plates.iter_mut().zip(sums) {
                if count > 0. {
                    p.x = (p.x + x / count).rem_euclid(1.);
                    p.y += y / count;
                }
            }
        }
        // Long wavelength crustal highs control the requested landform.
        // Shorter wavelength plates and erosion shape the actual coastline.
        let frequency = match settings.landform {
            Landform::Pangaea => 4,
            Landform::Continents => 5,
            Landform::Archipelago => 10,
        };
        let offset = rand();
        let mut shelves = Vec::new();
        if settings.landform == Landform::Archipelago {
            // Stochastic farthest-point seeding avoids regular rows of islands.
            // Different crustal radii let some coalesce into chains.
            let count = 10 + (rand() * 8.) as usize;
            for _ in 0..count {
                let mut site = (0., 0., -1.);
                for _ in 0..6 {
                    let x = rand();
                    let y = 0.1 + 0.8 * rand();
                    let distance = shelves
                        .iter()
                        .map(|s: &Shelf| dx(x, s.x).powi(2) + (y - s.y).powi(2))
                        .fold(1., f32::min);
                    if distance > site.2 {
                        site = (x, y, distance);
                    }
                }
                shelves.push(Shelf {
                    x: site.0,
                    y: site.1,
                    radius: (0.68 + 0.58 * rand()) / (count as f32).sqrt(),
                    stretch: 0.74 + 0.72 * rand(),
                });
            }
        } else {
            let count = if settings.landform == Landform::Pangaea {
                1
            } else {
                2
            };
            for i in 0..count {
                let x = offset + (i as f32 + 0.27 * (rand() - 0.5)) / count as f32;
                let y = 0.5 + 0.35 * (rand() - 0.5);
                shelves.push(Shelf {
                    x,
                    y,
                    radius: (0.92 + 0.16 * rand()) / (count as f32).sqrt(),
                    stretch: (count as f32).sqrt() * (0.84 + 0.32 * rand()),
                });
            }
        }
        let relief = 1. + (4. - f32::from(settings.age.billions())) * 0.26;
        Self {
            seed,
            plates,
            shelves,
            relief,
            frequency,
        }
    }

    fn sample(&self, x: f32, y: f32) -> Rock {
        let seed = self.seed;
        let warp = 0.38 / self.frequency as f32;
        let u = x + warp * fbm(seed ^ 7, x, y, 4);
        let v = y + warp * fbm(seed ^ 13, x, y, 4);
        // Bend the continental margin at a shorter wavelength than the
        // main shelves. Keep the plate boundaries and inland ridges fixed.
        // Archipelago already has smaller shelves, so use less displacement.
        let reach = 0.16 / self.frequency as f32;
        let sx = u + reach * noise(seed ^ 0x6279, x, y, 12);
        let sy = v + reach * noise(seed ^ 0x6370, x, y, 12);
        let mut nearest_shelf = f32::INFINITY;
        let mut second = f32::INFINITY;
        for s in &self.shelves {
            let d = ((dx(sx, s.x) * s.stretch).powi(2) + ((sy - s.y) / s.stretch).powi(2)).sqrt()
                / s.radius;
            if d < nearest_shelf {
                second = nearest_shelf;
                nearest_shelf = d;
            } else {
                second = second.min(d);
            }
        }
        // Subside between continental shelves, especially where two meet.
        let strait = (0.115 - (second - nearest_shelf)).max(0.);
        let [(a, i), (b, j)] = nearest(&self.plates, u, v);
        let p = self.plates[i];
        let q = self.plates[j];
        let (nx, ny) = (dx(q.x, p.x), q.y - p.y);
        let speed =
            ((p.vx - q.vx) * nx + (p.vy - q.vy) * ny) / (nx * nx + ny * ny).sqrt().max(0.001);
        // Vary the width along a fault without moving the plate boundary.
        let falloff = 15. + 4. * noise(seed ^ 0x52d1, u, v, 7);
        let fault = (1. - (b.sqrt() - a.sqrt()) * falloff).max(0.);
        let convergence = speed.clamp(-0.65, 1.5);
        let ridges = 1. - noise(seed ^ 930, u, v, 21).abs();
        let uplift = fault * convergence * (0.35 + ridges * ridges);
        let roll = fbm(seed ^ 353, u, v, self.frequency);
        let detail = noise(seed ^ 707, u, v, 36).abs();
        let polar = (1. - y.min(1. - y) * 6.5).max(0.);
        let height = 0.45 - nearest_shelf - strait * 1.6
            + (p.crust - 0.5) * 0.082
            + roll * 0.155
            + self.relief * (0.108 * uplift + 0.045 * detail)
            - polar * polar * 0.48;
        Rock {
            height,
            uplift: uplift.max(0.),
            ridges: (1. - fbm(seed ^ 838, u, v, 8).abs()).max(0.).powi(3),
            volcanic: uplift.max(0.) * (p.crust - q.crust).abs(),
            variation: fbm(seed ^ 1057, x, y, 9),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Rock {
    pub height: f32,
    pub uplift: f32,
    pub ridges: f32,
    pub volcanic: f32,
    pub variation: f32,
}

pub(super) struct Layout {
    pub rock: Vec<Rock>,
    pub land: Vec<bool>,
    pub sea_level: f32,
    pub seed: u32,
}

pub(super) fn shape_error(g: &Generator, settings: WorldSettings, land: &[bool]) -> usize {
    let terrain: Vec<_> = land
        .iter()
        .map(|&l| {
            if l {
                Terrain::Grassland
            } else {
                Terrain::Ocean
            }
        })
        .collect();
    let mut sizes: Vec<_> = g.components(&terrain, false).iter().map(Vec::len).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    shape::shortfall(settings.landform, &sizes)
}

/// Rank only eligible tiles, but compute the requested share from the entire
/// map. This includes both polar oceans and any inland water in the budget.
pub(super) fn layout(g: &Generator, settings: WorldSettings, seed: u32, enforce: bool) -> Layout {
    let w = g.wrap.width() as f32;
    let h = g.wrap.height() as f32;
    let n = g.wrap.tile_count();
    let target = (n * settings.land_percent() as usize + 50) / 100;
    let mut best = None;
    for attempt in 0..8_u32 {
        let seed = seed.wrapping_add(attempt.wrapping_mul(0x9e3779b9));
        let geo = Geology::new(seed, settings);
        let rock: Vec<_> = (0..n)
            .map(|i| {
                let (x, y) = g.wrap.position(i);
                geo.sample((x as f32 + 0.5 * (y & 1) as f32) / w, (y as f32 + 0.5) / h)
            })
            .collect();
        let mut indices: Vec<_> = (0..n).filter(|&i| !g.is_polar_cap_tile(i)).collect();
        indices.select_nth_unstable_by(target, |&a, &b| {
            rock[b].height.total_cmp(&rock[a].height).then(a.cmp(&b))
        });
        let mut land = vec![false; n];
        for &i in &indices[..target] {
            land[i] = true;
        }
        let sea_level = rock[indices[target]].height;
        let layout = Layout {
            rock,
            land,
            sea_level,
            seed,
        };
        let miss = if enforce {
            shape_error(g, settings, &layout.land)
        } else {
            0
        };
        if miss == 0 {
            return layout;
        }
        if best.as_ref().is_none_or(|(least, _)| miss < *least) {
            best = Some((miss, layout));
        }
    }
    let mut layout = best.unwrap().1;
    // At the smallest custom sizes a single diagonal can bridge two islands
    // even after all retries. Grow the highest sites within separated sectors
    // to guarantee the chosen shape and preserve the exact land budget.
    layout.land = grow_masses(g, settings.landform, &layout, target);
    layout
}

fn grow_masses(g: &Generator, kind: Landform, layout: &Layout, target: usize) -> Vec<bool> {
    use std::collections::BinaryHeap;
    let count = match kind {
        Landform::Pangaea => 1,
        Landform::Continents => 2,
        Landform::Archipelago => 4,
    };
    let width = g.wrap.width() as usize;
    let height = g.wrap.height() as usize;
    // Native neighbors jump at most one column or two rows. Use horizontal
    // bands only when the long axis leaves enough room for two-row straits.
    let tall = height >= 2 * width;
    let length = if tall { height - 4 } else { width };
    let gap = if count == 1 {
        0
    } else if tall {
        2
    } else {
        1
    };
    let mut land = vec![false; g.wrap.tile_count()];
    let mut seen = land.clone();
    for region in 0..count {
        let start = region * length / count;
        let end = (region + 1) * length / count - gap;
        let in_region = |i: usize| {
            let (x, y) = g.wrap.position(i);
            if g.is_polar_cap_tile(i) {
                return false;
            }
            let pos = if tall {
                y as usize - 2
            } else {
                (x as usize + layout.seed as usize % width) % width
            };
            (start..end).contains(&pos)
        };
        let score = |i: usize| ((layout.rock[i].height * 1_000_000.) as i32, i);
        let peak = (0..land.len())
            .filter(|&i| in_region(i))
            .max_by_key(|&i| score(i))
            .unwrap();
        let mut frontier = BinaryHeap::from([score(peak)]);
        seen[peak] = true;
        for _ in region * target / count..(region + 1) * target / count {
            let (_, i) = frontier
                .pop()
                .expect("each sector fits its share at up to 40% land");
            land[i] = true;
            for j in g.neighbors(i) {
                if !seen[j] && in_region(j) {
                    frontier.push(score(j));
                    seen[j] = true;
                }
            }
        }
    }
    land
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MapSize;

    #[test]
    fn geometry_is_periodic() {
        let g = Geology::new(94, WorldSettings::default());
        for x in [0., 0.25, 0.9375] {
            let a = g.sample(x, 0.501);
            let b = g.sample(x - 1., 0.501);
            assert!((a.height - b.height).abs() < 0.00001);
        }
    }

    #[test]
    fn shares_are_whole_map_and_land_avoids_the_caps() {
        let g = Generator {
            wrap: MapSize::Tiny.topology().unwrap(),
            civilization_count: 4,
        };
        for landform in [
            Landform::Pangaea,
            Landform::Continents,
            Landform::Archipelago,
        ] {
            let settings = WorldSettings {
                landform,
                ..Default::default()
            };
            let field = layout(&g, settings, 42, true);
            assert_eq!(shape_error(&g, settings, &field.land), 0);
            assert_eq!(field.land.iter().filter(|&&l| l).count(), 540);
            assert!(
                field
                    .land
                    .iter()
                    .enumerate()
                    .all(|(i, &l)| !l || !g.is_polar_cap_tile(i))
            );
        }
    }
}
