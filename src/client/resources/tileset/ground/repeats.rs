//! Ground art is keyed by the southern tile of each junction. Repair only
//! adjacent shelf repeats and long runs, retaining other seeded choices.
use super::{
    Game, Ground, GroundArt, Junction, SheetCell, render_ground, variant_at, variant_count,
};
use crate::world::topology::MapWrap;
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::client) struct Pattern {
    stamp: Option<(u64, MapWrap, u64)>,
    pub(super) ground: Vec<Ground>,
    pub(super) variants: Vec<u8>,
    groups: HashMap<[Ground; 4], Vec<u8>>,
}

impl Pattern {
    pub(super) fn prepare(&mut self, game: &Game, art: &GroundArt) {
        let wrap = game.sim.map_wrap();
        let seed = game.world_seed();
        let stamp = (seed, wrap, game.sim.view_revision());
        if self.stamp == Some(stamp) {
            return;
        }
        let mut changed = self.stamp.is_none_or(|(s, w, _)| s != seed || w != wrap);
        self.ground.resize(wrap.tile_count(), Ground::Ocean);
        for (i, tile) in self.ground.iter_mut().enumerate() {
            let (x, y) = wrap.position(i);
            let next = render_ground(&game.sim.render_tile_view(x, y));
            changed |= *tile != next;
            *tile = next;
        }
        self.stamp = Some(stamp);
        if changed {
            self.variants = select(art, &mut self.groups, wrap, seed, &self.ground);
        }
    }
}

// Compare the painted interiors only within a compatible corner layout.
// One representative per cluster, including duplicated deep water cells.
fn signature(cell: SheetCell<'_>) -> [[u8; 4]; 64] {
    std::array::from_fn(|i| cell.pixel(36 + 8 * (i % 8), 18 + 4 * (i / 8)))
}

fn similar(a: &[[u8; 4]; 64], b: &[[u8; 4]; 64]) -> bool {
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .map(|(x, y)| u32::from(x.abs_diff(*y)))
        .sum::<u32>()
        <= 2 * 64 * 3
}

// Compare the resulting shapes under both reflections as well as directly.
// Each XOR reverses one axis of the 8x8 sample grid.
fn similar_ridge(a: &[[u8; 4]; 64], b: &[[u8; 4]; 64]) -> bool {
    [0, 7, 56, 63].into_iter().any(|mask| {
        (0..64)
            .map(|i| {
                (0..3)
                    .map(|c| u32::from(a[i][c].abs_diff(b[i ^ mask][c])))
                    .sum::<u32>()
            })
            .sum::<u32>()
            <= 6 * 64 * 3
    })
}

fn groups_for(art: &GroundArt, ground: [Ground; 4]) -> Vec<u8> {
    use Ground::*;
    let ridge = super::water_ridge(ground);
    let mut samples = Vec::new();
    (0..variant_count(ground))
        .map(|rank| {
            let variant = variant_at(ground, rank);
            let key = Junction { ground, variant };
            let pixels = if ridge {
                let sample = art.ridge_interior(key);
                // Symmetric samples inside the full-weight part of the diamond.
                std::array::from_fn(|i| sample(46 + 5 * (i % 8), 21 + 3 * (i / 8)))
            } else {
                let cell = art.interior(key).unwrap_or_else(|| {
                    let n = usize::from(variant);
                    match ground[0] {
                        Sea => SheetCell::new(&art.sea, n / 9, n % 9),
                        Ocean => SheetCell::new(&art.ocean, n / 9, n % 9),
                        Coast if ground == [Coast; 4] => SheetCell::new(&art.water, 0, 0),
                        _ => {
                            let index = art.land_index(key, ground);
                            art.land_cell(index, ground, n, false)
                        }
                    }
                });
                signature(cell)
            };
            if let Some((v, _)) = samples.iter().find(|(_, s)| {
                if ridge {
                    similar_ridge(s, &pixels)
                } else {
                    similar(s, &pixels)
                }
            }) {
                *v
            } else {
                samples.push((variant, pixels));
                variant
            }
        })
        .collect()
}

fn step(w: MapWrap, i: usize, d: usize) -> Option<usize> {
    let (x, y) = w.position(i);
    w.eight_way_neighbor(x, y, d).map(|(a, b)| w.index(a, b))
}

fn select(
    art: &GroundArt,
    groups: &mut HashMap<[Ground; 4], Vec<u8>>,
    w: MapWrap,
    seed: u64,
    tiles: &[Ground],
) -> Vec<u8> {
    let mut variants = vec![0; tiles.len()];
    let mut visible = vec![None; tiles.len()];
    for i in (2 * w.width()) as usize..tiles.len() {
        let at = |d| tiles[step(w, i, d).unwrap()];
        let ground = [at(0), at(1), tiles[i], at(7)];
        let (_, y) = w.position(i);
        if super::PolarCap::at(y - 1, w.height()).is_some()
            && ground.into_iter().all(super::is_water)
        {
            continue;
        }
        let count = variant_count(ground);
        let rank = super::initial_rank(seed, i, count);
        variants[i] = variant_at(ground, rank as u8);
        let variant = if count == 1 {
            0
        } else {
            groups
                .entry(ground)
                .or_insert_with(|| groups_for(art, ground))[rank]
        };
        visible[i] = Some(Junction { ground, variant });
    }
    // Check adjacent depth ridges as well as longer runs. A replacement is allowed
    // only if it creates no new repeated window along any of the four axes.
    for i in 0..tiles.len() {
        if visible[i].is_none() {
            continue;
        }
        for d in 0..4 {
            let mut indices = [i; 6];
            let mut len = 1;
            while len < 6 {
                let Some(next) = step(w, indices[len - 1], d) else {
                    break;
                };
                if visible[next].is_none() {
                    break;
                }
                indices[len] = next;
                len += 1;
            }
            let line = indices.map(|j| visible[j]);
            let size = if len >= 2 && repeated(&line[..2]) {
                2
            } else if len >= 4 && repeated(&line[..4]) {
                4
            } else if len == 6 && repeated(&line) {
                6
            } else {
                continue;
            };
            let start = super::super::art_variant(seed, i, 0x65646765 + d as u64, size);
            for offset in 0..size {
                let j = indices[(start + offset) % size];
                let cell = visible[j].unwrap();
                // A single native cell still has four orientations.
                // Reflect only after detecting a run, never at polar caps.
                let mirrors = [
                    0,
                    super::REFLECTED | super::REFLECT_X,
                    super::REFLECTED | super::REFLECT_Y,
                    super::REFLECTED | super::REFLECT_X | super::REFLECT_Y,
                ];
                let native = groups.get(&cell.ground);
                let choices = native.map_or(mirrors.as_slice(), Vec::as_slice);
                if let Some(rank) = replacement(&visible, w, j, cell, choices, seed) {
                    variants[j] = if native.is_some() {
                        variant_at(cell.ground, rank as u8)
                    } else {
                        mirrors[rank]
                    };
                    visible[j] = Some(Junction {
                        variant: choices[rank],
                        ..cell
                    });
                    break;
                }
            }
        }
    }
    variants
}

// Each line is centered on the candidate with room for a six-cell
// sequence on either side. None breaks a line at the poles.
fn replacement(
    visible: &[Option<Junction>],
    w: MapWrap,
    i: usize,
    cell: Junction,
    choices: &[u8],
    seed: u64,
) -> Option<usize> {
    let mut lines = [[None; 11]; 4];
    for (axis, line) in lines.iter_mut().enumerate() {
        for d in [axis, axis + 4] {
            let mut j = i;
            for n in 1..=5 {
                let Some(next) = step(w, j, d) else { break };
                j = next;
                line[if d == axis { 5 + n } else { 5 - n }] = visible[j];
            }
        }
    }
    let start = super::super::art_variant(seed, i, 0x74696c65, choices.len());
    (0..choices.len())
        .map(|n| (start + n) % choices.len())
        .filter(|&r| choices[r] != cell.variant)
        .filter_map(|rank| {
            let candidate = Some(Junction {
                variant: choices[rank],
                ..cell
            });
            let mut penalty = 0;
            for line in &mut lines {
                line[5] = candidate;
                if line[4..7].windows(2).any(repeated)
                    || line[2..9].windows(4).any(repeated)
                    || line.windows(6).any(repeated)
                {
                    return None;
                }
                for n in [1, 2] {
                    for other in [line[5 - n], line[5 + n]] {
                        if other == candidate {
                            penalty += 3 - n;
                        }
                    }
                }
            }
            Some((rank, penalty))
        })
        .min_by_key(|&(_, p)| p)
        .map(|(r, _)| r)
}

fn repeated(line: &[Option<Junction>]) -> bool {
    match line {
        // A mixed wCSO cell has only one painted drop-off for its
        // corner layout. Even two copies side by side expose the repeat.
        [Some(a), Some(b)] => {
            a == b
                && a.ground.into_iter().all(super::is_water)
                && a.ground.iter().any(|&t| t != a.ground[0])
        }
        [a, b, c, d] => a.is_some() && a == b && b == c && c == d,
        [a, b, c, d, e, f] => {
            a.is_some()
                && b.is_some()
                && c.is_some()
                && ((a == c && c == e && b == d && d == f) || (a == d && b == e && c == f))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{BLACK, BLUE, Image, WHITE};
    use Ground::{Grass, Plains};

    fn cell(variant: u8) -> Junction {
        Junction {
            ground: [Plains; 4],
            variant,
        }
    }

    #[test]
    fn reflected_samples_do_not_count_as_new_ridge_shapes() {
        let pixels = std::array::from_fn(|i| [(i * 4) as u8; 4]);
        for mask in [0, 7, 56, 63] {
            let other = std::array::from_fn(|i| pixels[i ^ mask]);
            assert!(similar_ridge(&pixels, &other));
        }
        assert!(!similar_ridge(&pixels, &[[0; 4]; 64]));
    }

    #[test]
    fn adjacent_ridges_vary_without_changing_flat_water_or_beaches() {
        use Ground::{Coast, Ocean, Sea};
        for (a, b) in [(Coast, Sea), (Sea, Ocean)] {
            let ridge = Some(Junction {
                ground: [a, a, b, b],
                variant: 0,
            });
            let reflected = Some(Junction {
                ground: [a, a, b, b],
                variant: super::super::REFLECTED | super::super::REFLECT_X,
            });
            assert!(repeated(&[ridge, ridge]));
            assert!(!repeated(&[ridge, reflected]));
        }
        for ground in [
            [Coast; 4],
            [Sea; 4],
            [Ocean; 4],
            [Grass, Grass, Coast, Coast],
        ] {
            assert!(!repeated(&[Some(Junction { ground, variant: 0 }); 2]));
        }
    }

    #[test]
    fn runs_require_matching_geometry_and_reject_short_or_broken_patterns() {
        let [a, b, c] = [0, 1, 2].map(|v| Some(cell(v)));
        assert!(repeated(&[a, a, a, a]));
        assert!(repeated(&[a, b, a, b, a, b]));
        assert!(repeated(&[a, b, c, a, b, c]));
        assert!(!repeated(&[a, b, a, b]));
        assert!(!repeated(&[a, b, None, a, b, None]));
        assert!(!repeated(&[
            a,
            a,
            a,
            Some(Junction {
                ground: [Grass; 4],
                variant: 0
            })
        ]));
    }

    #[test]
    fn replacement_rejects_duplicates_and_conflicts_across_wrap() {
        let wrap = MapWrap::with_dimensions(16, 16).unwrap();
        let mut cells = vec![None; wrap.tile_count()];
        for x in 13..16 {
            cells[wrap.index(x, 8)] = Some(cell(1));
        }
        let i = wrap.index(0, 8);
        cells[i] = Some(cell(0));
        assert_eq!(replacement(&cells, wrap, i, cell(0), &[0, 0, 1], 42), None);
        assert_eq!(
            replacement(&cells, wrap, i, cell(0), &[0, 0, 1, 2], 42),
            Some(3)
        );
    }

    #[test]
    fn similar_art_is_grouped_only_within_its_layout() {
        let sheet = |color| Image::gen_image_color(1152, 576, color);
        let art = GroundArt {
            land: vec![sheet(BLACK), sheet(WHITE), sheet(BLACK), sheet(BLUE)],
            sea: sheet(BLUE),
            ocean: sheet(BLUE),
            water: sheet(BLUE),
        };
        assert_eq!(groups_for(&art, [Plains; 4]), [0, 0, 2]);
        assert!(similar(&[[50, 50, 50, 255]; 64], &[[51, 51, 51, 255]; 64]));
        let wrap = MapWrap::with_dimensions(32, 32).unwrap();
        let ground = vec![Plains; wrap.tile_count()];
        let mut groups = HashMap::new();
        let first = select(&art, &mut groups, wrap, 17, &ground);
        assert_eq!(first, select(&art, &mut groups, wrap, 17, &ground));
        assert!(first.iter().all(|&v| v < 3));
        assert!(
            (64..first.len()).any(|i| first[i] != super::super::ground_variant(17, i, [Plains; 4]))
        );
    }
}
