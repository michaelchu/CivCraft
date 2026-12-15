//! Transfer low mainland banks to shallow offshore shelves.
use super::{Generator, bank, edge_neighbors};

fn grow(
    g: &Generator,
    land: &mut [bool],
    open: &[bool],
    relief: &[f32],
    island: &mut Vec<usize>,
    target: usize,
) -> usize {
    let start = island.len();
    while island.len() < target {
        // Keep every channel open, including across the wrap seam. A
        // corner contact alone would join two distinct islands in play.
        let score =
            |i| relief[i] + 0.055 * edge_neighbors(g, i).filter(|&j| land[j]).count() as f32;
        let mut candidates: Vec<_> = island
            .iter()
            .flat_map(|&j| edge_neighbors(g, j))
            .filter(|&i| {
                open[i]
                    && !land[i]
                    && bank(g, land, i)
                    && g.neighbors(i).all(|j| !land[j] || island.contains(&j))
            })
            .collect();
        candidates.sort_by(|&a, &b| score(b).total_cmp(&score(a)));
        // Avoid growing a straight five-tile flank on a new island.
        let Some(i) = candidates.into_iter().find(|&i| {
            land[i] = true;
            let straight = std::iter::once(i)
                .chain(island.iter().copied())
                .any(|j| super::straight(g, land, j));
            land[i] = false;
            !straight
        }) else {
            break;
        };
        land[i] = true;
        island.push(i);
    }
    if island.len() < 4 {
        for i in island.drain(start..) {
            land[i] = false;
        }
    }
    island.len() - start
}

pub(super) fn redistribute(g: &Generator, land: &mut [bool], relief: &[f32]) {
    let regions = g.connected_regions(|i| land[i]);
    let mut islands: Vec<_> = regions
        .iter()
        .filter(|r| r.len() <= 20 && r.iter().all(|&i| !g.is_polar_cap_tile(i)))
        .cloned()
        .collect();
    if islands.is_empty() {
        return;
    }
    let mut open = vec![false; land.len()];
    for i in g
        .connected_regions(|i| !land[i])
        .into_iter()
        .max_by_key(Vec::len)
        .unwrap_or_default()
    {
        open[i] = true;
    }
    let mut donors: Vec<_> = regions
        .iter()
        .filter(|r| r.len() >= 50)
        .flatten()
        .copied()
        .filter(|&i| !g.is_polar_cap_tile(i) && edge_neighbors(g, i).any(|j| open[j]))
        .collect();
    donors.sort_by(|&a, &b| relief[a].total_cmp(&relief[b]));
    islands.retain(|r| r.iter().any(|&i| edge_neighbors(g, i).any(|j| open[j])));
    // Prefer shallow peaks over whichever coast happens to be farthest north.
    islands.sort_by(|a, b| {
        a.len()
            .cmp(&b.len())
            .then_with(|| relief[b[0]].total_cmp(&relief[a[0]]))
    });
    // Limit the transfer to 0.8% of land, even in dense archipelagos.
    let budget = regions.iter().map(Vec::len).sum::<usize>() / 125;
    let mut trial = land.to_vec();
    let mut spent = 0;
    for island in &mut islands {
        if island.len() >= 4 || spent >= budget {
            break;
        }
        let target = (5 + island[0] % 7).min(island.len() + budget - spent);
        spent += grow(g, &mut trial, &open, relief, island, target);
    }
    // A second peak on the same shelf can emerge beyond the channel.
    for island in islands.iter().filter(|r| r.len() >= 4) {
        if budget - spent < 4 {
            break;
        }
        let Some(i) = g
            .within(island[0], 6)
            .filter(|&i| {
                open[i] && !trial[i] && !g.is_polar_cap_tile(i) && g.within(i, 2).all(|j| !trial[j])
            })
            .max_by(|&a, &b| relief[a].total_cmp(&relief[b]))
        else {
            continue;
        };
        trial[i] = true;
        let target = (4 + i % 5).min(budget - spent);
        let added = grow(g, &mut trial, &open, relief, &mut vec![i], target);
        if added == 0 {
            trial[i] = false;
        } else {
            spent += added + 1;
        }
    }
    if spent == 0 {
        return;
    }
    // Commit only a balanced transfer before the landform check.
    for i in donors {
        if bank(g, &trial, i) {
            trial[i] = false;
            spent -= 1;
            if spent == 0 {
                land.copy_from_slice(&trial);
                return;
            }
        }
    }
}
