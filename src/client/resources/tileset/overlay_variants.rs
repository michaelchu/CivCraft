//! Choose compatible overlay variants in map order, independent of camera position.
use super::art_variant;
use crate::client::{Game, Terrain};
use crate::world::{TerrainBase, topology::MapWrap};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::client) struct OverlayChoice {
    pub(in crate::client) mask: u8,
    pub(in crate::client) vegetation: Option<Terrain>,
    pub(in crate::client) flip: bool,
    pub(in crate::client) snow: bool,
    pub(in crate::client) detail: u8,
    pub(super) channel: u8,
}

#[derive(Default)]
pub(in crate::client) struct OverlayCache {
    stamp: Option<(MapWrap, u64, u64)>,
    cells: Vec<OverlayChoice>,
}

pub(in crate::client) fn overlay_choice(game: &Game, index: usize) -> OverlayChoice {
    let mut cache = game.presentation.overlay_cache.borrow_mut();
    let wrap = game.sim.map_wrap();
    let seed = game.world_seed();
    let stamp = (wrap, seed, game.sim.view_revision());
    if cache.stamp != Some(stamp) {
        let tile = |i| {
            let (x, y) = wrap.position(i);
            game.sim.render_tile_view(x, y)
        };
        cache.cells = layout(wrap, seed, |i| {
            let t = tile(i);
            t.seen.then_some((t.terrain, t.base_terrain))
        });
        let mut details = vec![None; wrap.tile_count()];
        let mut channels = vec![None; wrap.tile_count()];
        for i in 0..wrap.tile_count() {
            let t = tile(i);
            if !t.seen {
                continue;
            }
            details[i] = super::overlays::detail_row(t.terrain, true);
            // An inland channel has two compatible sheets. Single arms,
            // mouths and floodplains still use the mandatory bank rules.
            let (x, y) = wrap.position(i);
            let [n, e, s] = [1, 2, 3].map(|d| {
                wrap.eight_way_neighbor(x, y, d)
                    .map(|(a, b)| tile(wrap.index(a, b)))
                    .filter(|t| t.seen)
                    .map_or(0, |t| t.river_edges)
            });
            channels[i] = crate::client::rivers::river_junction_index(n, e, s, t.river_edges)
                .filter(|mask| mask.count_ones() > 1);
        }
        let detail = spaced::<3, _>(wrap, seed, 64536, &details);
        let channel = spaced::<2, _>(wrap, seed, 0x845fed, &channels);
        for (i, cell) in cache.cells.iter_mut().enumerate() {
            cell.detail = detail[i];
            cell.channel = channel[i];
        }
        cache.stamp = Some(stamp);
    }
    cache.cells[index]
}

/// Whether a mountain wears snow. Civ III stores this per mountain, over
/// grassland. Its own `Scenarios/Earth (Huge).bic` and `Earth (Standard).bic`
/// set the flag (0x10) on no mountain within 70% of the way to a pole, then on
/// 14% and 57% of those in the next two tenths. Genesis ranges end nearer the
/// equator, so the same kind of rise starts halfway and is complete at 70%.
fn snowcapped(wrap: MapWrap, seed: u64, index: usize) -> bool {
    let (_, y) = wrap.position(index);
    let height = wrap.height();
    let distance = y.min(height - 1 - y);
    let chance = (250 - 1000 * distance / height).max(0) as usize;
    art_variant(seed, index, 0x736e6f77, 100) < chance
}

fn layout(
    wrap: MapWrap,
    seed: u64,
    at: impl Fn(usize) -> Option<(Terrain, TerrainBase)>,
) -> Vec<OverlayChoice> {
    use Terrain::{Forest, Hills, Jungle, Mountains, Volcano};
    let step = |i, d| {
        let (x, y) = wrap.position(i);
        wrap.eight_way_neighbor(x, y, d)
            .map(|(u, v)| wrap.index(u, v))
    };
    let mut keys = vec![None; wrap.tile_count()];
    let mut cells = vec![OverlayChoice::default(); wrap.tile_count()];
    for (i, cell) in cells.iter_mut().enumerate() {
        let Some((kind @ (Hills | Mountains | Volcano), base)) = at(i) else {
            continue;
        };
        let (mut forests, mut jungles) = (0, 0);
        for (bit, d) in [7, 1, 5, 3].into_iter().enumerate() {
            match step(i, d).and_then(&at).map(|p| p.0) {
                Some(Hills | Mountains | Volcano) => cell.mask |= 1 << bit,
                Some(Forest) => forests += 1,
                Some(Jungle) => jungles += 1,
                _ => {}
            }
        }
        // Only mountains take snow from their latitude. There is no snowy
        // hill sheet, and volcanoes are snowy on tundra and ice alone.
        let cold = matches!(base, TerrainBase::Tundra | TerrainBase::Ice);
        cell.snow = kind != Hills && cold || kind == Mountains && snowcapped(wrap, seed, i);
        cell.vegetation = if cell.snow || forests + jungles == 0 {
            None
        } else if forests > jungles || forests == jungles && art_variant(seed, i, 0x746965, 2) == 0
        {
            Some(Forest)
        } else {
            Some(Jungle)
        };
        keys[i] = Some((kind, cell.mask, cell.vegetation, cell.snow));
    }
    let flips = spaced::<2, _>(wrap, seed, 0x72696467, &keys);
    for (cell, flip) in cells.iter_mut().zip(flips) {
        cell.flip = flip != 0;
    }
    cells
}

// A small variant pool cannot forbid all adjacent matches. Prefer a
// short pair over forcing an alternating stripe. Unrelated shapes never
// compete, even if they happen to share the same variant number.
fn spaced<const N: usize, K: Eq>(
    wrap: MapWrap,
    seed: u64,
    layer: u64,
    keys: &[Option<K>],
) -> Vec<u8> {
    let mut picks = vec![0u8; keys.len()];
    for i in 0..keys.len() {
        if keys[i].is_none() {
            continue;
        }
        let mut cost = [0u16; N];
        let (x, y) = wrap.position(i);
        for d in 0..8 {
            let mut pos = (x, y);
            let mut prev = [0; 3];
            let mut n = 0;
            for slot in &mut prev {
                let Some(next) = wrap.eight_way_neighbor(pos.0, pos.1, d) else {
                    break;
                };
                let j = wrap.index(next.0, next.1);
                if j >= i || keys[j].is_none() {
                    break;
                }
                *slot = j;
                pos = next;
                n += 1;
            }
            let [a, b, c] = prev;
            if n == 0 {
                continue;
            }
            if keys[a] == keys[i] {
                cost[picks[a] as usize] += 2;
                if n >= 2 && keys[b] == keys[i] && picks[a] == picks[b] {
                    cost[picks[a] as usize] += 16;
                }
            }
            if n == 3 && keys[b] == keys[i] && keys[a] == keys[c] && picks[a] == picks[c] {
                cost[picks[b] as usize] += 6;
            }
        }
        let start = art_variant(seed, i, layer, N);
        picks[i] = (0..N)
            .map(|k| (start + k) % N)
            .min_by_key(|&k| cost[k])
            .unwrap() as u8;
    }
    picks
}

pub(super) fn reflected(mask: u8) -> u8 {
    ((mask & 0b0101) << 1) | ((mask & 0b1010) >> 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirroring_preserves_every_ridge_connection() {
        for mask in 0..16 {
            assert_eq!(reflected(reflected(mask)), mask);
            for bit in 0..4 {
                assert_eq!(mask >> bit & 1, reflected(mask) >> (bit ^ 1) & 1);
            }
        }
    }

    #[test]
    fn visible_relief_wraps_and_ignores_unseen_land() {
        let w = MapWrap::with_dimensions(24, 24).unwrap();
        let i = w.index(0, 10);
        let grid = layout(w, 17, |j| {
            let terrain = match w.position(j) {
                (0, 10) => Terrain::Hills,
                (23, 9) => Terrain::Mountains,
                (0, 11) => Terrain::Forest,
                _ => return None,
            };
            Some((terrain, TerrainBase::Grassland))
        });
        assert_eq!(grid[i].mask, 1);
        assert_eq!(grid[i].vegetation, Some(Terrain::Forest));
        assert_eq!(grid[w.index(23, 9)].mask, 8);
        assert_eq!(grid[w.index(0, 9)].mask, 0);
    }

    #[test]
    fn mountain_snow_rises_toward_both_poles() {
        let w = MapWrap::with_dimensions(100, 100).unwrap();
        let share = |terrain, base, rows: std::ops::Range<i32>| {
            let cells = layout(w, 42, |_| Some((terrain, base)));
            let tiles: Vec<_> = (0..w.tile_count())
                .filter(|&i| rows.contains(&w.position(i).1))
                .collect();
            100 * tiles.iter().filter(|&&i| cells[i].snow).count() / tiles.len()
        };
        let grass = TerrainBase::Grassland;
        assert_eq!(share(Terrain::Mountains, grass, 25..75), 0);
        for rows in [18..22, 78..82] {
            assert!((35..65).contains(&share(Terrain::Mountains, grass, rows)));
        }
        for rows in [0..15, 85..100] {
            assert_eq!(share(Terrain::Mountains, grass, rows), 100);
        }
        for peak in [Terrain::Mountains, Terrain::Volcano] {
            assert_eq!(share(peak, TerrainBase::Tundra, 40..60), 100);
        }
        assert_eq!(share(Terrain::Volcano, grass, 0..100), 0);
        assert_eq!(share(Terrain::Hills, grass, 0..100), 0);
    }

    #[test]
    fn a_uniform_ridge_breaks_up_without_strict_alternation() {
        let w = MapWrap::with_dimensions(24, 24).unwrap();
        let mut keys = vec![None; w.tile_count()];
        for x in 0..24 {
            keys[w.index(x, 10)] = Some(15);
        }
        let choices = spaced::<2, _>(w, 42, 123, &keys);
        assert_eq!(choices, spaced::<2, _>(w, 42, 123, &keys));
        let row: Vec<_> = (0..29).map(|x| choices[w.index(x % 24, 10)]).collect();
        for window in row.windows(6) {
            assert_ne!(window[..4], window[2..]);
            assert!(!window.iter().all(|&v| v == window[0]));
        }
        let detail = spaced::<3, _>(w, 42, 64536, &keys);
        assert!((0..3).all(|n| (0..24).any(|x| detail[w.index(x, 10)] == n)));
    }
}
