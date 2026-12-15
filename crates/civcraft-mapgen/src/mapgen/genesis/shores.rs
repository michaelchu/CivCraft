//! Refine the post-erosion shoreline before routing rivers.
mod islands;
use super::{Generator, Terrain, WorldSettings, erosion::Surface, geology};

fn edge_neighbors(g: &Generator, i: usize) -> impl Iterator<Item = usize> + '_ {
    g.neighbors(i).skip(1).step_by(2)
}

/// Move a bank only where both sides are connected around it. Reject
/// narrow isthmuses, straits and contacts through a single corner.
fn bank(g: &Generator, land: &[bool], i: usize) -> bool {
    if g.is_polar_cap_tile(i) {
        return false;
    }
    let mut ring = g.neighbors(i).map(|j| land[j]);
    let first = ring.next().unwrap();
    let mut last = first;
    let mut transitions = 0;
    for next in ring.chain([first]) {
        transitions += usize::from(next != last);
        last = next;
    }
    let edges = edge_neighbors(g, i).filter(|&j| land[j]).count();
    transitions == 2 && (1..4).contains(&edges)
}

fn step(g: &Generator, i: usize, dir: usize) -> Option<usize> {
    let (x, y) = g.wrap.position(i);
    g.wrap
        .eight_way_neighbor(x, y, dir)
        .map(|(a, b)| g.wrap.index(a, b))
}

// On the staggered grid, screen-horizontal and vertical lines alternate
// two edge directions. Trace both sides in parallel, one full tile at
// a time. The outer row is offset half a tile forward along the line.
fn axis_runs(g: &Generator, inside: &[bool], min: usize) -> Vec<(usize, Vec<[usize; 2]>)> {
    let mut runs = Vec::new();
    for i in 0..inside.len() {
        if !inside[i] {
            continue;
        }
        for (along, across) in [(2, 1), (2, 3), (4, 3), (4, 5)] {
            let pair = |j: usize| {
                let k = step(g, j, across)?;
                (inside[j] && !inside[k]).then_some([j, k])
            };
            if pair(i).is_none() || step(g, i, along + 4).and_then(pair).is_some() {
                continue;
            }
            let mut run = Vec::new();
            let mut next = Some(i);
            while let Some(row) = next.and_then(pair) {
                run.push(row);
                next = step(g, row[0], along);
            }
            if run.len() >= min {
                runs.push((across, run));
            }
        }
    }
    runs
}

// Trade sediment between two stretches of the same bank. Each deeper
// row sits between two changed tiles, tapering the bay and headland.
fn round_banks(g: &Generator, land: &mut [bool], z: &[f32]) {
    for (across, run) in axis_runs(g, land, 5) {
        let mut rest = run.as_slice();
        while rest.len() >= 5 {
            // Follow a nearby change of slope instead of spacing every
            // large headland at the same interval.
            let width = (rest.len() / 2 - 1).clamp(2, 5);
            let width = if width >= 4 && z[rest[width][0]] > z[rest[width - 1][0]] {
                width - 1
            } else {
                width
            };
            let (left, right) = rest[1..=width * 2].split_at(width);
            let cost = |a: &[[usize; 2]], b: &[[usize; 2]]| {
                a.iter().zip(b).map(|(p, q)| z[p[0]] - z[q[1]]).sum::<f32>()
            };
            let a = cost(left, right);
            let b = cost(right, left);
            // Short banks only bend where relief clearly favors one side.
            if rest.len() == 5 && (a - b).abs() < 0.10 {
                break;
            }
            let (bay, point) = if a <= b { (left, right) } else { (right, left) };
            let mut row: Vec<_> = bay.iter().zip(point).map(|(a, b)| (a[0], b[1])).collect();
            for _ in 0..width.div_ceil(2) {
                let mut complete = true;
                for &(cut, fill) in &row {
                    if !land[cut] || land[fill] || !bank(g, land, cut) {
                        complete = false;
                        continue;
                    }
                    land[cut] = false;
                    if !bank(g, land, fill) {
                        land[cut] = true;
                        complete = false;
                        continue;
                    }
                    land[fill] = true;
                }
                if !complete {
                    break;
                }
                row = row
                    .windows(2)
                    .filter_map(|p| {
                        Some((step(g, p[1].0, (across + 4) % 8)?, step(g, p[0].1, across)?))
                    })
                    .collect();
            }
            rest = &rest[width * 2 + 1..];
        }
    }
}

// Where a paired bay was blocked, try a smaller local adjustment
// between the lowest bank and the shallowest water on the same run.
fn trim_banks(g: &Generator, land: &mut [bool], z: &[f32]) {
    for (_, run) in axis_runs(g, land, 6) {
        let middle = &run[1..run.len() - 1];
        let Some(&[cut, _]) = middle
            .iter()
            .filter(|&&[i, _]| land[i] && bank(g, land, i))
            .min_by(|a, b| z[a[0]].total_cmp(&z[b[0]]))
        else {
            continue;
        };
        land[cut] = false;
        if let Some(&[_, fill]) = middle
            .iter()
            .filter(|&&[_, j]| !land[j] && !g.neighbors(cut).any(|k| k == j) && bank(g, land, j))
            .max_by(|a, b| z[a[1]].total_cmp(&z[b[1]]))
        {
            land[fill] = true;
        } else {
            land[cut] = true;
        }
    }
}

// A coast can jog back and forth yet stay in a single row for many
// tiles. Look across that row for parallel strips of land and water.
fn coast_strip(g: &Generator, land: &[bool], start: usize, dir: usize) -> Option<[[usize; 3]; 7]> {
    let mut strip = [[0; 3]; 7];
    let mut i = start;
    for row in &mut strip {
        let a = step(g, i, (dir + 4) % 8)?;
        let b = step(g, i, dir)?;
        if !land[a] || land[b] {
            return None;
        }
        *row = [a, i, b];
        i = step(g, i, (dir + 2) % 8)?;
    }
    Some(strip)
}

// Deepen an existing indentation and extend a nearby point. Keep the
// two changes outside each other's neighbor ring to protect connectivity.
fn shape_bays(g: &Generator, land: &mut [bool], z: &[f32]) {
    let mut moved = vec![false; land.len()];
    for start in 0..land.len() {
        if !bank(g, land, start) {
            continue;
        }
        for dir in [1, 3, 5, 7] {
            let Some(strip) = coast_strip(g, land, start, dir) else {
                continue;
            };
            let mut best = None;
            for (a, &[cut, water, _]) in strip[1..6].iter().enumerate() {
                if land[water] || moved[cut] || !bank(g, land, cut) {
                    continue;
                }
                for (b, &[_, point, fill]) in strip[1..6].iter().enumerate() {
                    if !land[point] || moved[fill] || a.abs_diff(b) < 2 || !bank(g, land, fill) {
                        continue;
                    }
                    let cost = z[cut] - z[fill];
                    if best.is_none_or(|(old, _, _)| cost < old) {
                        best = Some((cost, cut, fill));
                    }
                }
            }
            if let Some((_, cut, fill)) = best {
                land.swap(cut, fill);
                moved[cut] = true;
                moved[fill] = true;
            }
        }
    }
}

/// A straight bank has parallel land and water runs. Prefer cutting a
/// small inlet in the middle, away from either end.
fn straight(g: &Generator, land: &[bool], i: usize) -> bool {
    straight_flanks(g, land, i).is_some()
}

// Return the two shallow-side endpoints of a five-edge window.
fn straight_flanks(g: &Generator, land: &[bool], i: usize) -> Option<[usize; 2]> {
    [1, 3, 5, 7].into_iter().find_map(|dir| {
        let w = step(g, i, dir)?;
        if land[w] {
            return None;
        }
        let flank = |along| {
            let (mut a, mut b) = (i, w);
            for _ in 0..2 {
                a = step(g, a, along)?;
                b = step(g, b, along)?;
                if !land[a] || land[b] {
                    return None;
                }
            }
            Some(b)
        };
        Some([flank((dir + 2) % 8)?, flank((dir + 6) % 8)?])
    })
}

// Filling the shelf for ponds and inlets can straighten a different bank.
// Move sediment locally from a low bank to its shallower flank. These
// two sites are outside each other's neighbor ring on the same coastline.
fn bend_banks(g: &Generator, land: &mut [bool], z: &[f32]) {
    let mut candidates: Vec<_> = (0..land.len())
        .filter(|&i| land[i] && bank(g, land, i) && straight(g, land, i))
        .collect();
    candidates.sort_by(|&a, &b| z[a].total_cmp(&z[b]));
    for i in candidates {
        let Some(flanks) = straight_flanks(g, land, i) else {
            continue;
        };
        if !bank(g, land, i) {
            continue;
        }
        if let Some(j) = flanks
            .into_iter()
            .filter(|&j| bank(g, land, j))
            .max_by(|&a, &b| z[a].total_cmp(&z[b]))
        {
            land.swap(i, j);
        }
    }
}

// Use Freeciv's wrapped midpoint subdivision as local relief, not a
// second continental layout. Center it on the surrounding region so
// broad highs in the fractal cannot lift an entire sea.
fn coastal_relief(g: &Generator, seed: u32, z: &[f32]) -> Vec<f32> {
    let mut rng = super::MapRng::new(u64::from(seed) ^ 0x5348454c46);
    let divisions = (g.wrap.width().min(g.wrap.height()) / 10).max(2);
    // Bounded-edge taper is off, so the land percentage argument
    // has no effect. Genesis already set the ocean budget and poles.
    let field = g.fractal_height_field(&mut rng, divisions, 50, false);
    let sample = |i| {
        let (x, y) = g.wrap.position(i);
        // Sample alternate rows half a column east on the staggered grid.
        let a = field[i] as f32;
        if y % 2 == 0 {
            a
        } else {
            (a + field[g.wrap.index((x + 1) % g.wrap.width(), y)] as f32) * 0.5
        }
    };
    z.iter()
        .enumerate()
        .map(|(i, &h)| {
            if g.is_polar_cap_tile(i) || h.abs() >= 0.4 {
                return h;
            }
            let mut sum = 0.;
            let mut count = 0;
            for d in 0..8 {
                if let Some(k) = step(g, i, d)
                    .and_then(|j| step(g, j, d))
                    .and_then(|j| step(g, j, d))
                {
                    sum += sample(k);
                    count += 1;
                }
            }
            let detail = sample(i) - sum / count.max(1) as f32;
            // Damp the signal along narrow spits, straits and lone islands.
            let backing = g.neighbors(i).filter(|&j| (z[j] > 0.) == (h > 0.)).count();
            let strength = match backing {
                0..=3 => 0.,
                4 => 0.3,
                _ => 1.,
            };
            h + strength * detail * 0.00020 * (1. - h.abs() / 0.4)
        })
        .collect()
}

pub(super) fn refine(
    g: &Generator,
    seed: u32,
    settings: WorldSettings,
    land: &[bool],
    surface: &mut Surface,
) {
    let z = &mut surface.elevation;
    let mut proposed = land.to_vec();
    let mut bowls = Vec::new();
    let mut shelf = Vec::new();
    let mut inlets = Vec::new();
    let mut ponds = Vec::new();
    for i in 0..land.len() {
        if g.is_polar_cap_tile(i) {
            continue;
        }
        if land[i] {
            if surface.depth[i] > 0.055 && g.neighbors(i).all(|j| land[j]) {
                bowls.push(i);
            } else if bank(g, land, i) && straight(g, land, i) {
                inlets.push(i);
            }
        } else if g.neighbors(i).all(|j| land[j]) {
            ponds.push(i);
        } else if bank(g, land, i) {
            shelf.push(i);
        }
    }
    bowls.sort_by(|&a, &b| surface.depth[b].total_cmp(&surface.depth[a]));
    inlets.sort_by(|&a, &b| z[a].total_cmp(&z[b]));
    shelf.sort_by(|&a, &b| z[b].total_cmp(&z[a]));
    ponds.sort_by(|&a, &b| z[b].total_cmp(&z[a]));
    // Use edge-connected pairs in enclosed depressions. Favor another
    // low bank below the spill level instead of flooding a neighboring ridge.
    let mut budget = land.len() / 500;
    let mut coast = shelf.into_iter();
    for i in bowls {
        if budget < 2 {
            break;
        }
        if !proposed[i] {
            continue;
        }
        let Some(j) = edge_neighbors(g, i)
            .filter(|&j| {
                proposed[j] && z[j] < z[i] + surface.depth[i] && g.neighbors(j).all(|k| land[k])
            })
            .min_by(|&a, &b| z[a].total_cmp(&z[b]))
        else {
            continue;
        };
        let Some(a) = coast.find(|&k| bank(g, &proposed, k)) else {
            break;
        };
        proposed[a] = true;
        let Some(b) = coast.find(|&k| bank(g, &proposed, k)) else {
            proposed[a] = false;
            break;
        };
        proposed[b] = true;
        proposed[i] = false;
        proposed[j] = false;
        budget -= 2;
    }
    let mut fill = ponds.into_iter().chain(coast);
    for i in inlets {
        if !bank(g, &proposed, i) || !straight(g, &proposed, i) {
            continue;
        }
        proposed[i] = false;
        let Some(j) = fill.find(|&k| g.neighbors(k).all(|n| proposed[n]) || bank(g, &proposed, k))
        else {
            proposed[i] = true;
            break;
        };
        proposed[j] = true;
    }
    let relief = coastal_relief(g, seed, z);
    let shape = |tiles: &mut [bool]| {
        round_banks(g, tiles, &relief);
        bend_banks(g, tiles, &relief);
        shape_bays(g, tiles, &relief);
        trim_banks(g, tiles, &relief);
        bend_banks(g, tiles, &relief);
    };
    islands::redistribute(g, &mut proposed, &relief);
    shape(&mut proposed);
    if geology::shape_error(g, settings, &proposed) != 0 {
        // A distant shelf fill can violate the landform quota. Retry only
        // the local swaps, which keep sediment on the same landmass.
        proposed.copy_from_slice(land);
        shape(&mut proposed);
        if geology::shape_error(g, settings, &proposed) != 0 {
            return;
        }
    }
    // Use the same field for depth selection. A shoal must stay
    // submerged unless a checked land/water swap raised it.
    for i in 0..land.len() {
        if proposed[i] != land[i] {
            z[i] = if proposed[i] { 0.015 } else { -0.015 };
        } else if !land[i] {
            z[i] = relief[i].min(-0.001);
        }
    }
}

// Extend the Sea buffer before promoting a tile to Coast. Reject the
// whole bend if the buffer would seal a deep channel or join two seas.
fn sea_buffer(g: &Generator, terrain: &mut [Terrain], ocean: &mut [bool], i: usize) -> bool {
    let mut changed = Vec::new();
    for j in g.neighbors(i) {
        if ocean[j] {
            if !bank(g, ocean, j) {
                for k in changed {
                    ocean[k] = true;
                }
                return false;
            }
            ocean[j] = false;
            changed.push(j);
        }
    }
    for j in changed {
        terrain[j] = Terrain::Sea;
    }
    true
}

// Sample real land in the staggered grid. The second contour must
// follow the same headlands as the first, even after Coast expands.
fn near_land(g: &Generator, terrain: &[Terrain], i: usize, limit: i32) -> bool {
    let (x, y) = g.wrap.position(i);
    let px = 2 * x + y.rem_euclid(2);

    for dy in -5_i32..=5 {
        for dx in (-4 - dy.rem_euclid(2)..=5).step_by(2) {
            let d = dx * dx + dy * dy;
            if d <= limit
                && let Some((a, b)) = g.wrap.normalize((px + dx).div_euclid(2), y + dy)
                && !terrain[g.wrap.index(a, b)].is_water()
            {
                return true;
            }
        }
    }
    false
}

pub(super) fn vary_shelves(g: &Generator, terrain: &mut [Terrain], elevation: &[f32]) {
    use Terrain::{Coast, Ocean, Sea};

    let mut ocean: Vec<_> = terrain.iter().map(|&t| t == Ocean).collect();
    // In doubled coordinates allow a diagonal (2,2) or staggered
    // (3,1) bend, plus the mandatory Sea buffer out to (5,1).
    for (inner, outer, limit) in [(Coast, Sea, 10), (Sea, Ocean, 26)] {
        let mut deep: Vec<_> = terrain.iter().map(|&t| t == Ocean || t == outer).collect();
        let mut bends: Vec<_> = (0..terrain.len())
            .filter(|&i| terrain[i] == outer && bank(g, &deep, i) && straight(g, &deep, i))
            .collect();
        bends.sort_by(|&a, &b| elevation[b].total_cmp(&elevation[a]));
        for i in bends {
            if terrain[i] != outer || !straight(g, &deep, i) {
                continue;
            }
            // If the midpoint faces a bay, shift the bend along the
            // same bank to a nearby headland instead of bulging offshore.
            let along = |j: usize| {
                terrain[j] == outer
                    && edge_neighbors(g, j).any(|k| terrain[k] == inner)
                    && near_land(g, terrain, j, limit)
            };
            let i = if near_land(g, terrain, i, limit) {
                i
            } else if let Some(j) = edge_neighbors(g, i)
                .filter(|&j| along(j) && bank(g, &deep, j))
                .max_by(|&a, &b| elevation[a].total_cmp(&elevation[b]))
            {
                j
            } else {
                continue;
            };
            // Coast hugs the land. Only the outer Sea contour should fan out.
            let shoulders = edge_neighbors(g, i)
                .filter(|&j| inner == Sea && along(j) && elevation[j] >= elevation[i] - 0.012)
                .collect::<Vec<_>>();
            for j in std::iter::once(i).chain(shoulders) {
                if !extend_shelf(g, terrain, &mut ocean, &mut deep, j, inner) && j == i {
                    break;
                }
            }
        }

        // A bend can uncover a parallel run along the neighboring bank.
        for i in 0..terrain.len() {
            if terrain[i] == outer && straight(g, &deep, i) && near_land(g, terrain, i, limit) {
                extend_shelf(g, terrain, &mut ocean, &mut deep, i, inner);
            }
        }

        // A straight shelf can echo the bank one or two steps inshore.
        // Favor shallow ground along those parallel runs. On a staggered
        // row the next band is (3,1) from land, then (5,1) for deep sea.
        let shallow: Vec<_> = deep.iter().map(|&d| !d).collect();
        for (across, run) in axis_runs(g, &shallow, 4) {
            let inward = (across + 4) % 8;
            let parallel = |i| {
                step(g, i, inward)
                    .and_then(|k| step(g, k, inward))
                    .is_some_and(|k| terrain[k] != inner && !deep[k])
            };
            let echoes = run.iter().filter(|[i, _]| parallel(*i)).count();
            if run.len() < 5 && echoes < 3 {
                continue;
            }
            for span in run.chunks(7).filter(|s| s.len() >= 4) {
                let middle = &span[1..span.len() - 1];
                let Some(&[_, j]) = middle
                    .iter()
                    .filter(|&&[i, j]| {
                        terrain[i] == inner
                            && (span.len() > 4
                                || elevation[j] > if inner == Coast { -0.04 } else { -0.08 })
                            && terrain[j] == outer
                            && bank(g, &deep, j)
                            && near_land(g, terrain, j, limit)
                    })
                    .max_by(|a, b| elevation[a[1]].total_cmp(&elevation[b[1]]))
                else {
                    continue;
                };
                extend_shelf(g, terrain, &mut ocean, &mut deep, j, inner);
            }
        }
    }
}

fn extend_shelf(
    g: &Generator,
    terrain: &mut [Terrain],
    ocean: &mut [bool],
    deep: &mut [bool],
    j: usize,
    inner: Terrain,
) -> bool {
    if g.is_polar_cap_tile(j)
        || !bank(g, deep, j)
        || inner == Terrain::Coast
            && (g.neighbors(j).any(|k| g.is_polar_cap_tile(k)) || !sea_buffer(g, terrain, ocean, j))
    {
        return false;
    }
    deep[j] = false;
    terrain[j] = inner;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Landform, MapSize};

    fn grid() -> Generator {
        Generator {
            wrap: MapSize::Custom(60, 60).topology().unwrap(),
            civilization_count: 4,
        }
    }

    #[test]
    fn offshore_growth_preserves_land_and_open_water_across_wrap() {
        let g = grid();
        let mut land: Vec<_> = (0..g.wrap.tile_count())
            .map(|i| (14..43).contains(&g.wrap.position(i).0) && !g.is_polar_cap_tile(i))
            .collect();
        let peak = g.index(0, 30);
        land[peak] = true;
        let count = land.iter().filter(|&&b| b).count();
        let mut relief = vec![0.; land.len()];
        let west = g.index(g.wrap.width() - 1, 31);
        relief[west] = 0.1;
        islands::redistribute(&g, &mut land, &relief);
        assert!(land[peak] && land[west]);
        assert_eq!(count, land.iter().filter(|&&b| b).count());
        assert_eq!(g.connected_regions(|i| !land[i]).len(), 1);
        let regions = g.connected_regions(|i| land[i]);
        assert!(
            regions
                .iter()
                .any(|r| r.contains(&peak) && (4..=11).contains(&r.len()))
        );
        assert!(regions.iter().flatten().all(|&i| !g.is_polar_cap_tile(i)));
    }

    #[test]
    fn offshore_growth_leaves_inland_lake_islands_alone() {
        let g = grid();
        let center = g.index(30, 30);
        let mut land = vec![false; g.wrap.tile_count()];
        for i in g.within(center, 10) {
            land[i] = true;
        }
        for i in g.within(center, 5) {
            land[i] = false;
        }
        land[center] = true;
        let original = land.clone();
        islands::redistribute(&g, &mut land, &vec![0.; original.len()]);
        assert_eq!(land, original);
    }

    #[test]
    fn fractal_detail_is_seeded_and_spares_narrow_and_deep_terrain() {
        let g = grid();
        let mut z = vec![-0.08; g.wrap.tile_count()];
        let island = g.index(0, 20);
        let deep = g.index(5, 20);
        z[island] = 0.01;
        z[deep] = -0.5;
        let a = coastal_relief(&g, 13, &z);
        let b = coastal_relief(&g, 81, &z);
        assert_eq!(a, coastal_relief(&g, 13, &z));
        for i in [island, deep, g.index(1, 0)] {
            assert_eq!(a[i], z[i]);
            assert_eq!(b[i], z[i]);
        }
        assert!(a.iter().zip(b).any(|(&x, y)| (x - y).abs() > 0.01));
    }

    #[test]
    fn trimming_a_remaining_bank_follows_relief_across_the_seam() {
        let g = grid();
        let mut land = vec![false; g.wrap.tile_count()];
        for x in -5_i32..=5 {
            for y in 10..=20 {
                land[g.index(x.rem_euclid(g.wrap.width()), y)] = true;
            }
        }
        let cut = g.index(g.wrap.width() - 2, 20);
        let fill = g.index(2, 21);
        let mut z = vec![0.; land.len()];
        z[cut] = -0.1;
        z[fill] = 0.1;
        let area = land.iter().filter(|&&l| l).count();
        trim_banks(&g, &mut land, &z);
        assert!(!land[cut] && land[fill]);
        assert_eq!(area, land.iter().filter(|&&l| l).count());
    }

    #[test]
    fn staggered_banks_bend_in_both_axes_without_changing_land_area() {
        let g = grid();
        for (along, across) in [(2, 1), (2, 3), (4, 3), (4, 5)] {
            let mut land = vec![false; g.wrap.tile_count()];
            let mut i = g.index(g.wrap.width() - 5, 20);
            let mut rim = Vec::new();
            for _ in 0..12 {
                rim.push(i);
                let mut j = i;
                for _ in 0..6 {
                    land[j] = true;
                    j = step(&g, j, (across + 4) % 8).unwrap();
                }
                i = step(&g, i, along).unwrap();
            }
            assert!(
                axis_runs(&g, &land, 12)
                    .iter()
                    .any(|(d, r)| *d == across && r[0][0] == rim[0])
            );
            let before = land.clone();
            let z = vec![0.; land.len()];
            round_banks(&g, &mut land, &z);
            assert!(rim.iter().any(|&j| !land[j]));
            assert_eq!(
                land.iter().filter(|&&t| t).count(),
                before.iter().filter(|&&t| t).count()
            );
        }
    }

    #[test]
    fn parallel_staggered_shelves_bend_near_land_and_keep_the_buffer() {
        use Terrain::{Coast, Grassland, Ocean, Sea};
        let g = grid();
        let mut terrain = vec![Ocean; g.wrap.tile_count()];
        for x in 10..30 {
            for y in 16..=24 {
                terrain[g.index(x, y)] = match y {
                    16..=20 => Grassland,
                    21 | 22 => Coast,
                    _ => Sea,
                };
            }
        }
        let before = terrain.clone();
        let z = vec![0.; terrain.len()];
        vary_shelves(&g, &mut terrain, &z);
        assert!((12..28).any(|x| terrain[g.index(x, 23)] == Coast));
        assert!((12..28).any(|x| terrain[g.index(x, 25)] == Sea));
        for (i, &t) in terrain.iter().enumerate() {
            if t != before[i] {
                assert!(t.is_water() && before[i].is_water());
                assert!(near_land(&g, &terrain, i, if t == Coast { 10 } else { 26 }));
                if t == Coast {
                    assert!(g.neighbors(i).all(|j| terrain[j] != Ocean));
                }
            }
        }
    }

    #[test]
    fn shelf_bends_across_wrap_keep_a_sea_buffer_and_leave_land_intact() {
        use Terrain::{Coast, Grassland, Ocean, Sea};
        let g = grid();
        let n = g.wrap.tile_count();
        let mut terrain = vec![Ocean; n];
        // Parallel bands crossing column zero, with the shallowest
        // part of the sea floor at the center of the run.
        let tile = |along: i32, offshore: i32| {
            let x = (along + offshore).div_euclid(2).rem_euclid(g.wrap.width());
            g.index(x, 30 - along + offshore)
        };
        for along in -6..=6 {
            terrain[tile(along, -2)] = Grassland;
            terrain[tile(along, -1)] = Coast;
            terrain[tile(along, 0)] = Sea;
        }
        let mut z = vec![-0.5; n];
        z[tile(0, 0)] = -0.05;
        z[tile(-1, 0)] = -0.06;
        let before = terrain.clone();
        vary_shelves(&g, &mut terrain, &z);
        assert_eq!(terrain[tile(0, 0)], Coast);
        assert_eq!(terrain[tile(-1, 0)], Sea);
        assert_eq!(terrain[tile(0, 1)], Sea);
        for (i, &t) in terrain.iter().enumerate() {
            assert_eq!(t.is_water(), before[i].is_water());
            if g.is_polar_cap_tile(i) {
                assert_eq!(t, Ocean);
            }
            if t == Coast && before[i] == Sea {
                assert!(g.neighbors(i).all(|j| terrain[j] != Ocean));
            }
        }
    }

    #[test]
    fn wide_shelves_do_not_push_the_ridge_away_from_land() {
        use Terrain::{Coast, Grassland, Ocean, Sea};
        let g = grid();
        let mut terrain = vec![Ocean; g.wrap.tile_count()];
        // An existing two-tile shelf and two-tile sea, crossing the seam.
        // Neither straight boundary should move farther from the same land.
        for (i, t) in terrain.iter_mut().enumerate() {
            let (x, y) = g.wrap.position(i);
            let offshore = (x + (y + 1) / 2 - 15).rem_euclid(g.wrap.width());
            *t = match offshore.min(g.wrap.width() - offshore) {
                0 => Grassland,
                1 | 2 => Coast,
                3 | 4 => Sea,
                _ => Ocean,
            };
        }
        let before = terrain.clone();
        let z = vec![-0.1; terrain.len()];
        vary_shelves(&g, &mut terrain, &z);
        assert_eq!(terrain, before);
    }

    #[test]
    fn a_rejected_buffer_leaves_the_deep_channel_intact() {
        let g = grid();
        let mut terrain = vec![Terrain::Sea; g.wrap.tile_count()];
        let center = g.index(0, 30);
        let mut ocean = vec![false; terrain.len()];
        for i in [g.index(0, 28), g.index(0, 26), g.index(0, 32)] {
            terrain[i] = Terrain::Ocean;
            ocean[i] = true;
        }
        let old = (terrain.clone(), ocean.clone());
        assert!(!sea_buffer(&g, &mut terrain, &mut ocean, center));
        assert_eq!((terrain, ocean), old);
    }

    #[test]
    fn a_single_tile_bridge_or_strait_is_not_a_movable_bank() {
        let g = grid();
        let i = g.index(0, 20);
        let mut land = vec![false; g.wrap.tile_count()];
        // Opposite neighbors across the horizontal wrap.
        for d in [7, 3] {
            let (x, y) = g.wrap.eight_way_neighbor(0, 20, d).unwrap();
            land[g.index(x, y)] = true;
        }
        assert!(!bank(&g, &land, i));
        land[i] = true;
        assert!(!bank(&g, &land, i));
        assert!(!bank(&g, &land, g.index(0, 1)));
    }

    #[test]
    fn a_jogging_bank_across_wrap_gets_a_bay_and_a_point() {
        let g = grid();
        let mut land = vec![false; g.wrap.tile_count()];
        let tile = |along: i32, inland: i32| {
            let x = (along - inland).div_euclid(2).rem_euclid(g.wrap.width());
            g.index(x, 30 - along - inland)
        };
        for j in -3..=3 {
            for k in 1..=3 {
                land[tile(j, k)] = true;
            }
            land[tile(j, 0)] = j >= 0;
        }
        let cut = tile(-1, 1);
        let fill = tile(1, -1);
        let mut z: Vec<_> = land.iter().map(|&l| if l { 0.4 } else { -0.4 }).collect();
        z[cut] = 0.01;
        z[fill] = -0.01;
        let mut expected = land.clone();
        expected.swap(cut, fill);
        shape_bays(&g, &mut land, &z);
        assert_eq!(land, expected);
    }

    #[test]
    fn bend_moves_a_low_bank_to_the_shallow_flank_across_wrap() {
        let g = grid();
        let n = g.wrap.tile_count();
        let mut land = vec![false; n];
        // A five-edge bank running NE through column zero.
        let tile = |along: i32, inland: i32| {
            let x = (along - inland).div_euclid(2).rem_euclid(g.wrap.width());
            g.index(x, 30 - along - inland)
        };
        for along in -2_i32..=2 {
            for inland in 0..=2 - along.abs() {
                land[tile(along, inland)] = true;
            }
        }
        let center = tile(0, 0);
        let shallow = tile(-2, -1);
        let mut z = vec![-0.5; n];
        z[shallow] = -0.01;
        assert!(straight(&g, &land, center));
        let mut expected = land.clone();
        expected.swap(center, shallow);
        bend_banks(&g, &mut land, &z);
        assert_eq!(land, expected);
    }

    #[test]
    fn lakes_follow_the_low_adjacent_bank_and_preserve_water_budget() {
        let g = grid();
        let n = g.wrap.tile_count();
        let land: Vec<_> = (0..n)
            .map(|i| (10..50).contains(&g.wrap.position(i).1))
            .collect();
        let mut surface = Surface {
            depth: vec![0.; n],
            elevation: land.iter().map(|&l| if l { 0.5 } else { -0.1 }).collect(),
        };
        let i = g.index(0, 28);
        let j = edge_neighbors(&g, i).next().unwrap();
        surface.depth[i] = 0.1;
        surface.elevation[i] = 0.04;
        surface.elevation[j] = 0.06;
        refine(
            &g,
            42,
            WorldSettings {
                landform: Landform::Pangaea,
                ..Default::default()
            },
            &land,
            &mut surface,
        );
        assert!(surface.elevation[i] < 0. && surface.elevation[j] < 0.);
        assert_eq!(
            surface.elevation.iter().filter(|&&z| z > 0.).count(),
            land.iter().filter(|&&l| l).count()
        );
    }
}
