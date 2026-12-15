//! Refine the post-erosion shoreline before routing rivers.
mod detail;
mod islands;
mod shelves;
use super::{Generator, Terrain, WorldSettings, erosion::Surface, geology};
use crate::mapgen::grid::{edge_neighbors, step};
pub(super) use shelves::vary_shelves;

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
            // Keep overlapping vertical runs in seeded order. Only the
            // horizontal scan needs a unique start across the wrap seam.
            if pair(i).is_none() || (along == 2 && step(g, i, 6).and_then(pair).is_some()) {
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
    let field = g.shelf_detail_field(&mut rng, divisions);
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

#[cfg(test)]
mod tests;
