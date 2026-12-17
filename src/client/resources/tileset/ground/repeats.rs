//! Ground art is keyed by the southern tile of each junction. Repair only
//! adjacent shelf repeats and long runs, retaining other seeded choices.
use super::{
    Game, Ground, GroundArt, Junction, SheetCell, grass_codes, render_ground, touches_coast,
    variant_at, variant_count,
};
use crate::client::Terrain;
use crate::world::topology::MapWrap;
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::client) struct Pattern {
    stamp: Option<(u64, MapWrap, u64, bool)>,
    pub(super) ground: Vec<Ground>,
    open: Vec<bool>,
    pub(super) variants: Vec<u8>,
    groups: HashMap<[Ground; 4], Vec<u8>>,
}

impl Pattern {
    pub(super) fn prepare(&mut self, game: &Game, art: &GroundArt, biome_hills: bool) {
        let wrap = game.sim.map_wrap();
        let seed = game.world_seed();
        let stamp = (seed, wrap, game.sim.view_revision(), biome_hills);
        if self.stamp == Some(stamp) {
            return;
        }
        let mut changed = self.stamp.is_none_or(|(s, w, _, _)| s != seed || w != wrap);
        self.ground.resize(wrap.tile_count(), Ground::Ocean);
        for (i, tile) in self.ground.iter_mut().enumerate() {
            let (x, y) = wrap.position(i);
            let view = game.sim.render_tile_view(x, y);
            let mut next = render_ground(&view);
            // Match the ground exposed through the hill's feathered edge.
            // Legacy themes always use the original terrain underneath.
            if biome_hills
                && view.terrain == Terrain::Hills
                && let Some(soil) = super::super::overlay_choice(game, i).hill_soil
            {
                next = super::ground_of(view.terrain, soil);
            }
            changed |= *tile != next;
            *tile = next;
        }
        self.open.resize(wrap.tile_count(), false);
        for (i, open) in self.open.iter_mut().enumerate() {
            let (x, y) = wrap.position(i);
            let tile = game.sim.render_tile_view(x, y);
            let next = open_shore(tile.terrain, tile.river_edges);
            changed |= *open != next;
            *open = next;
        }
        self.stamp = Some(stamp);
        if changed {
            self.variants = select(art, &mut self.groups, wrap, seed, &self.ground, &self.open);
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

/// Share of eligible open tiles with wide beaches. It puts them on about 21%
/// of open grass beach edges. The maps of Civ III's Conquests scenarios have
/// them on 276 of 1,305 open grass shore tiles.
const WIDE_BEACH_PERCENT: usize = 28;

/// The four tiles of the junction stored at its southern tile.
fn corners(w: MapWrap, south: usize) -> Option<[usize; 4]> {
    Some([
        step(w, south, 0)?,
        step(w, south, 1)?,
        south,
        step(w, south, 7)?,
    ])
}

/// Only bare grass takes a wide beach. Trees, marsh and relief overhang its
/// water and hide the sand, and a river mouth loses its fan.
fn open_shore(terrain: Terrain, river_edges: u8) -> bool {
    river_edges == 0 && matches!(terrain, Terrain::Grassland | Terrain::GrasslandShield)
}

/// Open tiles whose beaches are all wide. Other biomes have no wide beach to
/// meet, so every shore junction of the tile must be grass and coast alone.
fn wide_beaches(w: MapWrap, seed: u64, tiles: &[Ground], open: &[bool]) -> Vec<bool> {
    (0..tiles.len())
        .map(|i| {
            if !open[i]
                || tiles[i] != Ground::Grass
                || super::super::art_variant(seed, i, 0x6265616368, 100) >= WIDE_BEACH_PERCENT
            {
                return false;
            }
            // The tile is the southern, western, eastern and northern corner.
            let junctions = [Some(i), step(w, i, 3), step(w, i, 5), step(w, i, 4)];
            junctions.into_iter().all(|south| {
                let Some(around) = south.and_then(|south| corners(w, south)) else {
                    return false;
                };
                let ground = around.map(|j| tiles[j]);
                !ground.into_iter().any(super::is_water)
                    || ground
                        .iter()
                        .all(|t| matches!(t, Ground::Grass | Ground::Coast))
            })
        })
        .collect()
}

fn select(
    art: &GroundArt,
    groups: &mut HashMap<[Ground; 4], Vec<u8>>,
    w: MapWrap,
    seed: u64,
    tiles: &[Ground],
    open: &[bool],
) -> Vec<u8> {
    let mut variants = vec![0; tiles.len()];
    let mut visible = vec![None; tiles.len()];
    let beaches = wide_beaches(w, seed, tiles, open);
    let mut wide = vec![0u8; tiles.len()];
    for i in (2 * w.width()) as usize..tiles.len() {
        let around = corners(w, i).unwrap();
        let ground = around.map(|j| tiles[j]);
        let (_, y) = w.position(i);
        if super::PolarCap::at(y - 1, w.height()).is_some()
            && ground.into_iter().all(super::is_water)
        {
            continue;
        }
        wide[i] = (0..4)
            .filter(|&c| beaches[around[c]] && touches_coast(ground, c))
            .fold(0, |mask, c| mask | 1 << c);
        if wide[i] != 0 {
            let rank = super::initial_rank(seed, i, grass_codes(ground));
            variants[i] = variant_at(ground, rank as u8) | wide[i];
            visible[i] = Some(Junction {
                ground,
                variant: variants[i],
            });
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
                // Only the inland corners of a wide beach can change.
                let shore: Vec<u8> = if wide[j] == 0 {
                    Vec::new()
                } else {
                    (0..grass_codes(cell.ground))
                        .map(|rank| variant_at(cell.ground, rank) | wide[j])
                        .collect()
                };
                let native = groups.get(&cell.ground);
                let choices = if wide[j] != 0 {
                    shore.as_slice()
                } else {
                    native.map_or(mirrors.as_slice(), Vec::as_slice)
                };
                if let Some(rank) = replacement(&visible, w, j, cell, choices, seed) {
                    variants[j] = if wide[j] != 0 {
                        choices[rank]
                    } else if native.is_some() {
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
    fn wide_beaches_fill_whole_shores_and_reach_every_skipped_cell() {
        use crate::mapgen::{MapSize, generate_for_map_size};
        use Ground::Coast;
        let sheet = || Image::gen_image_color(1152, 576, BLACK);
        let art = GroundArt {
            land: vec![sheet(); 6],
            sea: sheet(),
            ocean: sheet(),
            water: sheet(),
        };
        let mut cells = std::collections::BTreeSet::new();
        let (mut wide, mut total) = (0, 0);
        for seed in 1..=100 {
            let map = generate_for_map_size(seed, MapSize::Standard);
            let w = map.map_wrap;
            let ground: Vec<_> = map
                .tiles
                .iter()
                .map(|t| super::super::ground_of(t.terrain, t.base_terrain))
                .collect();
            let open: Vec<_> = map
                .tiles
                .iter()
                .map(|t| open_shore(t.terrain, t.river_edges))
                .collect();
            let variants = select(&art, &mut HashMap::new(), w, seed, &ground, &open);
            // Each shared edge is drawn by two junctions. Record its style
            // from both, as the pair of tiles at its ends.
            let mut edges = HashMap::new();
            let first = (2 * w.width()) as usize;
            for (i, &variant) in variants.iter().enumerate().skip(first) {
                let around = corners(w, i).unwrap();
                let tiles = around.map(|j| ground[j]);
                let mask = super::super::wide_corners(tiles, variant);
                if mask != 0 {
                    cells.insert(std::array::from_fn::<_, 4, _>(|c| match tiles[c] {
                        Coast => 2,
                        _ if touches_coast(tiles, c) => 1 - (mask >> c & 1),
                        _ => variant >> c & 1,
                    }));
                }
                for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                    for (a, b) in [(a, b), (b, a)] {
                        if (tiles[a], tiles[b]) == (Grass, Coast) {
                            let style = mask >> a & 1 != 0;
                            assert!(!style || open[around[a]]);
                            let first = edges.entry((around[a], around[b])).or_insert(style);
                            assert_eq!(*first, style, "seed {seed}, junction {i}");
                        }
                    }
                }
            }
            total += edges.keys().filter(|(grass, _)| open[*grass]).count();
            wide += edges.values().filter(|&&style| style).count();
        }
        assert_eq!(cells.len(), 46);
        let percent = 100 * wide / total;
        assert!((19..=23).contains(&percent), "{percent}%");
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
        let open = vec![true; wrap.tile_count()];
        let mut groups = HashMap::new();
        let first = select(&art, &mut groups, wrap, 17, &ground, &open);
        assert_eq!(first, select(&art, &mut groups, wrap, 17, &ground, &open));
        assert!(first.iter().all(|&v| v < 3));
        assert!(
            (64..first.len()).any(|i| first[i] != super::super::ground_variant(17, i, [Plains; 4]))
        );
    }
}
