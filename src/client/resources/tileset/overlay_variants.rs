//! Choose compatible overlay variants in map order, independent of camera position.
use super::art_variant;
use crate::client::{Game, Terrain};
use crate::world::{TerrainBase, topology::MapWrap};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::client) struct OverlayChoice {
    pub(in crate::client) mask: u8,
    pub(in crate::client) water_edges: u8,
    pub(in crate::client) hill_soil: Option<TerrainBase>,
    pub(in crate::client) vegetation: Option<Terrain>,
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

/// Whether two hilly or two irrigated tiles join across their shared edge.
/// Civ III Conquests breaks some links at fixed places, so that ranges and
/// fields do not merge into solid blocks. This is its test on the middle of
/// the edge, in staggered map coordinates. Both tiles get the same answer.
/// `rising` is a northeast or southwest neighbor.
pub(in crate::client) fn edge_linked(
    wrap: MapWrap,
    tile: usize,
    neighbor: usize,
    rising: bool,
) -> bool {
    let staggered = |i| {
        let (x, y) = wrap.position(i);
        (2 * x + y % 2, y)
    };
    let ((ax, ay), (bx, by)) = (staggered(tile), staggered(neighbor));
    let (x, y) = ((ax + bx) / 2, (ay + by) / 2);
    if rising {
        (3 * x - y) % 7 != 0 && (x + 2 * y) % 5 != 0 && (7 * x + y) % 11 != 0
    } else {
        (3 * x - y) % 5 != 0 && (x - 2 * y) % 5 != 0
    }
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
    let mut cells = vec![OverlayChoice::default(); wrap.tile_count()];
    for (i, cell) in cells.iter_mut().enumerate() {
        let Some((kind @ (Hills | Mountains | Volcano), base)) = at(i) else {
            continue;
        };
        let (mut forests, mut jungles, mut open) = (0, 0, false);
        let mut plains = 0;
        let mut grass = 0;
        let mut land = 0;
        for (bit, d) in [7, 1, 5, 3].into_iter().enumerate() {
            let Some(j) = step(i, d) else {
                continue;
            };
            match at(j).map(|p| p.0) {
                Some(Hills | Mountains | Volcano) => {
                    if edge_linked(wrap, i, j, matches!(d, 1 | 5)) {
                        cell.mask |= 1 << bit;
                    }
                }
                Some(Forest) => forests += 1,
                Some(Jungle) => jungles += 1,
                other => {
                    open = true;
                    if other.is_some_and(|terrain| terrain.is_water()) {
                        cell.water_edges |= 1 << bit;
                    } else if let Some(terrain) = other {
                        land += 1;
                        plains += usize::from(terrain == Terrain::Plains);
                        grass += usize::from(matches!(
                            terrain,
                            Terrain::Grassland | Terrain::GrasslandShield
                        ));
                    }
                }
            }
        }
        // Only mountains take snow from their latitude. There is no snowy
        // hill sheet, and volcanoes are snowy on tundra and ice alone.
        let cold = matches!(base, TerrainBase::Tundra | TerrainBase::Ice);
        cell.snow = kind != Hills && cold || kind == Mountains && snowcapped(wrap, seed, i);
        // Civ III draws woods on a slope only when nothing but woods and
        // other high ground surrounds it. Unseen land counts as open.
        cell.vegetation = if cell.snow || open || forests + jungles == 0 {
            None
        } else if forests > jungles || forests == jungles && art_variant(seed, i, 0x746965, 2) == 0
        {
            Some(Forest)
        } else {
            Some(Jungle)
        };
        // Only known open land edges vote. Keep the original soil on ties.
        if kind == Hills && cell.vegetation.is_none() {
            cell.hill_soil = Some(if plains * 2 > land {
                TerrainBase::Plains
            } else if grass * 2 > land {
                TerrainBase::Grassland
            } else {
                base
            });
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_hills_follow_known_land_edges_then_underlying_soil() {
        use Terrain::{Coast, Grassland, Hills, Plains};
        let w = MapWrap::with_dimensions(24, 24).unwrap();
        let i = w.index(0, 12);
        let choose = |base, neighbors: [Option<Terrain>; 4]| {
            let edges = [7, 1, 5, 3].map(|d| w.eight_way_neighbor(0, 12, d).unwrap());
            layout(w, 17, |j| {
                if j == i {
                    return Some((Hills, base));
                }
                let bit = edges.iter().position(|&pos| pos == w.position(j))?;
                Some((neighbors[bit]?, TerrainBase::Grassland))
            })[i]
                .hill_soil
                == Some(TerrainBase::Plains)
        };
        let grass = TerrainBase::Grassland;
        let dry = TerrainBase::Plains;
        assert!(choose(grass, [Some(Plains); 4]));
        assert!(!choose(dry, [Some(Grassland); 4]));
        assert!(choose(
            grass,
            [Some(Plains), None, Some(Coast), Some(Hills)]
        ));
        let mixed = [Some(Plains), Some(Grassland), None, None];
        assert!(!choose(grass, mixed));
        assert!(choose(dry, mixed));
    }

    #[test]
    fn visible_relief_wraps_and_ignores_unseen_land() {
        let w = MapWrap::with_dimensions(24, 24).unwrap();
        let i = w.index(0, 12);
        let grid = layout(w, 17, |j| {
            let terrain = match w.position(j) {
                (0, 12) => Terrain::Hills,
                (23, 11) => Terrain::Mountains,
                (0, 13) => Terrain::Coast,
                _ => return None,
            };
            Some((terrain, TerrainBase::Grassland))
        });
        assert_eq!(grid[i].mask, 1);
        assert_eq!(grid[i].water_edges, 8);
        assert_eq!(grid[i].vegetation, None);
        assert_eq!(grid[w.index(23, 11)].mask, 8);
        assert_eq!(grid[w.index(0, 11)].mask, 0);
    }

    #[test]
    fn woods_cover_a_slope_only_without_open_neighbors() {
        use Terrain::{Forest, Grassland, Hills, Jungle, Mountains};
        let w = MapWrap::with_dimensions(24, 24).unwrap();
        let slope = |around: [Option<Terrain>; 4]| {
            let i = w.index(5, 10);
            let tiles = [7, 1, 5, 3].map(|d| {
                let (x, y) = w.eight_way_neighbor(5, 10, d).unwrap();
                w.index(x, y)
            });
            layout(w, 17, |j| {
                let terrain = if j == i {
                    Some(Hills)
                } else {
                    tiles.iter().position(|&t| t == j).and_then(|n| around[n])
                };
                terrain.map(|t| (t, TerrainBase::Grassland))
            })[i]
                .vegetation
        };
        let (f, j, m) = (Some(Forest), Some(Jungle), Some(Mountains));
        assert_eq!(slope([f; 4]), Some(Forest));
        assert_eq!(slope([m, f, m, m]), Some(Forest));
        assert_eq!(slope([f, j, j, m]), Some(Jungle));
        assert!(slope([f, j, m, m]).is_some());
        assert_eq!(slope([m; 4]), None);
        assert_eq!(slope([f, f, f, Some(Grassland)]), None);
        assert_eq!(slope([f, f, f, None]), None);
    }

    #[test]
    fn ranges_break_at_the_same_edge_from_both_sides() {
        let w = MapWrap::with_dimensions(50, 100).unwrap();
        let cells = layout(w, 17, |_| Some((Terrain::Hills, TerrainBase::Grassland)));
        let mut kept = [0; 2];
        let mut links = [0; 2];
        for i in 0..w.tile_count() {
            let (x, y) = w.position(i);
            for (bit, d) in [7, 1, 5, 3].into_iter().enumerate() {
                let Some((nx, ny)) = w.eight_way_neighbor(x, y, d) else {
                    continue;
                };
                let joined = cells[i].mask >> bit & 1;
                assert_eq!(joined, cells[w.index(nx, ny)].mask >> (3 - bit) & 1);
                let rising = usize::from(matches!(d, 1 | 5));
                links[rising] += 1;
                kept[rising] += i32::from(joined);
            }
        }
        // One falling link in five breaks, and about three rising in eight.
        assert!((78..=82).contains(&(100 * kept[0] / links[0])));
        assert!((60..=64).contains(&(100 * kept[1] / links[1])));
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
