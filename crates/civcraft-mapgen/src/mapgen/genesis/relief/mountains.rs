//! Preserve ridgelines while opening lower crossings before resource placement.
//! These edits change surface terrain only. Elevation and drainage stay intact.

use super::{GeneratedTile, Generator, Terrain, TerrainBase};

pub(in crate::mapgen::genesis) fn peak(t: Terrain) -> bool {
    matches!(t, Terrain::Mountains | Terrain::Volcano)
}

// Measure the detour on city-eligible terrain, not unit passability.
// Stop once the extra distance is large enough to favor a crossing.
fn detour(g: &Generator, labels: &[usize], start: usize, end: usize, span: usize) -> usize {
    if labels[start] != labels[end] {
        return 7;
    }
    let mut seen = std::collections::HashSet::from([start]);
    let mut queue = vec![start];
    let mut cursor = 0;
    for distance in 1..=span + 6 {
        let boundary = queue.len();
        while cursor < boundary {
            for j in g.neighbors(queue[cursor]) {
                if j == end {
                    return distance.saturating_sub(span);
                }
                if labels[j] != 0 && seen.insert(j) {
                    queue.push(j);
                }
            }
            cursor += 1;
        }
    }
    7
}

// Long rows of one landform expose the same silhouette even when the
// renderer varies the art. Favor a low saddle or an opening on a flank.
// Only the surface changes. Never raise a valley or close a river pass.
pub(super) fn vary_ridges(g: &Generator, tiles: &mut [GeneratedTile], seed: u32) {
    use Terrain::{Hills, Mountains};
    let step = |i, d| {
        let (x, y) = g.wrap.position(i);
        g.wrap
            .eight_way_neighbor(x, y, d)
            .map(|(a, b)| g.wrap.index(a, b))
    };
    let mut cuts = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if !matches!(t.terrain, Mountains | Hills) || t.river {
            continue;
        }
        let along = |j, d| step(j, d).filter(|&j| tiles[j].terrain == t.terrain);
        // Require an interior position in a run of at least four.
        if !(0..4).any(|d| {
            let (Some(a), Some(b)) = (along(i, d), along(i, d + 4)) else {
                return false;
            };
            (along(a, d).is_some() || along(b, d + 4).is_some())
                && (t.altitude <= tiles[a].altitude || t.altitude <= tiles[b].altitude)
        }) {
            continue;
        }
        let score = t.altitude + (super::local_cover(g, i, seed ^ 0x43555453) * 40.) as i32;
        cuts.push((score, i));
    }
    cuts.sort_unstable();
    let mut touched = vec![false; tiles.len()];
    for (_, i) in cuts {
        if g.neighbors(i).any(|j| touched[j]) {
            continue;
        }
        let kind = tiles[i].terrain;
        if kind == Mountains {
            // Leave at least one other peak alongside each remaining summit.
            if g.neighbors(i).any(|j| {
                peak(tiles[j].terrain) && !g.neighbors(j).any(|k| k != i && peak(tiles[k].terrain))
            }) {
                continue;
            }
            tiles[i].terrain = Hills;
        } else {
            // A hill can be the last visible shoulder of a lone summit.
            if super::compact_scale(g) > 0.
                && g.neighbors(i).any(|j| {
                    peak(tiles[j].terrain)
                        && !g
                            .neighbors(j)
                            .any(|k| k != i && super::is_upland(tiles[k].terrain))
                })
            {
                continue;
            }
            let t = &mut tiles[i];
            let next = match t.base_terrain {
                TerrainBase::Desert => Terrain::Plains,
                _ => Terrain::Grassland,
            };
            super::set_lowland(t, next);
        }
        touched[i] = true;
    }
}

pub(in crate::mapgen::genesis) fn refine(g: &Generator, tiles: &mut [GeneratedTile]) {
    // A pass should serve substantial terrain at both ends.
    let mut labels = vec![0; tiles.len()];
    for (id, region) in g
        .connected_regions(|i| tiles[i].terrain.allows_city())
        .into_iter()
        .enumerate()
    {
        if region.len() >= 10 {
            for i in region {
                labels[i] = id + 1;
            }
        }
    }
    for mut range in g.connected_regions(|i| peak(tiles[i].terrain)) {
        if range.len() < 12
            || !range
                .iter()
                .any(|&i| g.neighbors(i).filter(|&j| peak(tiles[j].terrain)).count() >= 6)
        {
            continue;
        }
        range.sort_unstable_by_key(|&i| (tiles[i].altitude, i));
        let summit = tiles[range[range.len() * 3 / 4]].altitude;
        open_pass(g, tiles, &range, &labels, summit);
        break_blocks(g, tiles, &range, summit);
    }
    river_valleys(g, tiles);
    coastal_access(g, tiles);
}

// At most one low saddle per thick range. Protect volcanoes and the upper
// quartile of the local relief, even when a higher crossing would be shorter.
fn open_pass(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    range: &[usize],
    labels: &[usize],
    summit: i32,
) {
    let step = |i, d| {
        let (x, y) = g.wrap.position(i);
        g.wrap
            .eight_way_neighbor(x, y, d)
            .map(|(a, b)| g.wrap.index(a, b))
    };
    let mut best = None;
    for &i in range {
        for d in 0..4 {
            let Some(start) = step(i, d + 4) else {
                continue;
            };
            if labels[start] == 0 {
                continue;
            }
            let mut path = [i; 3];
            let mut length = 0;
            let mut j = i;
            while length < 3 && tiles[j].terrain == Terrain::Mountains && tiles[j].altitude < summit
            {
                path[length] = j;
                length += 1;
                let Some(next) = step(j, d) else { break };
                j = next;
            }
            if length < 2 || labels[j] == 0 {
                continue;
            }
            let extra = detour(g, labels, start, j, length + 1);
            if extra < 4 {
                continue;
            }
            let high = path.iter().map(|&k| tiles[k].altitude).max().unwrap();
            let score = (labels[start] != labels[j], extra, 3 - length, -high);
            if best.is_none_or(|(old, _, _)| score > old) {
                best = Some((score, path, length));
            }
        }
    }
    if let Some((_, path, length)) = best {
        for &i in &path[..length] {
            tiles[i].terrain = Terrain::Hills;
        }
    }
}

// A narrow chain and a solid massif can have the same number of peaks.
// Work from the thickest interiors out, extending nearby foothills into
// the two lowest shoulders. Recheck density after each opening.
fn break_blocks(g: &Generator, tiles: &mut [GeneratedTile], range: &[usize], summit: i32) {
    let mut centers: Vec<_> = range
        .iter()
        .copied()
        .filter_map(|i| {
            let neighbors = g.neighbors(i).filter(|&j| peak(tiles[j].terrain)).count();
            (neighbors >= 6).then_some((neighbors, i))
        })
        .collect();
    centers.sort_unstable_by_key(|&(n, i)| (8 - n, tiles[i].altitude, i));
    let mut budget = range.len() / 6;
    for (_, i) in centers {
        if budget == 0 {
            break;
        }
        if !peak(tiles[i].terrain)
            || g.neighbors(i).filter(|&j| peak(tiles[j].terrain)).count() < 6
            || g.within(i, 2).filter(|&j| peak(tiles[j].terrain)).count() < 13
        {
            continue;
        }
        let mut previous = None;
        for _ in 0..2.min(budget) {
            let Some(low) = g
                .within(i, 1)
                .filter(|&j| tiles[j].terrain == Terrain::Mountains && tiles[j].altitude < summit)
                .filter(|&j| previous.is_none_or(|k| g.distance(j, k) == 1))
                .min_by_key(|&j| {
                    (
                        !g.neighbors(j).any(|k| tiles[k].terrain.allows_city()),
                        tiles[j].altitude,
                        j,
                    )
                })
            else {
                break;
            };
            tiles[low].terrain = Terrain::Hills;
            previous = Some(low);
            budget -= 1;
        }
    }
}

// Read both sides of the valley before changing either bank. A river on
// lower ground between uplands can expose its underlying soil. Keep a
// hill step between a higher peak and the river floor.
fn river_valleys(g: &Generator, tiles: &mut [GeneratedTile]) {
    let mut changes = Vec::new();
    for (i, tile) in tiles.iter().enumerate() {
        if !matches!(tile.terrain, Terrain::Hills | Terrain::Mountains) {
            continue;
        }
        let above = |j: usize| tiles[j].altitude > tile.altitude;
        let upland = |j: usize| super::is_upland(tiles[j].terrain);
        if tile.river && g.neighbors(i).filter(|&j| above(j) && upland(j)).count() >= 2 {
            let terrain = if tile.terrain == Terrain::Mountains {
                Terrain::Hills
            } else {
                match tile.base_terrain {
                    TerrainBase::Grassland => Terrain::Grassland,
                    TerrainBase::Plains => Terrain::Plains,
                    TerrainBase::Desert => Terrain::FloodPlains,
                    _ => continue,
                }
            };
            changes.push((i, terrain));
        } else if tile.terrain == Terrain::Mountains
            && !tile.river
            && g.neighbors(i)
                .filter(|&j| above(j) && peak(tiles[j].terrain))
                .count()
                >= 2
            && g.neighbors(i).filter(|&j| peak(tiles[j].terrain)).count() >= 4
            && g.neighbors(i)
                .any(|j| tiles[j].river && !upland(j) && tiles[j].altitude < tile.altitude)
        {
            changes.push((i, Terrain::Hills));
        }
    }
    for (i, terrain) in changes {
        tiles[i].terrain = terrain;
    }
}

// On narrow coasts open the lowest landing first. Keep high headlands
// and leave small rocky outcrops alone.
fn coastal_access(g: &Generator, tiles: &mut [GeneratedTile]) {
    for island in g.connected_regions(|i| !tiles[i].terrain.is_water()) {
        if island.len() < 5 {
            continue;
        }
        open_landings(g, tiles, &island);
        if island.len() <= 50 {
            island_sites(tiles, &island);
        }
    }
}

fn open_landings(g: &Generator, tiles: &mut [GeneratedTile], island: &[usize]) {
    let mut shores = Vec::new();
    for &i in island {
        if tiles[i].terrain == Terrain::Mountains
            && g.neighbors(i).any(|j| tiles[j].terrain.is_water())
        {
            shores.push((tiles[i].altitude, i));
        }
    }
    shores.sort_unstable();
    for (altitude, i) in shores {
        if !g
            .neighbors(i)
            .any(|j| peak(tiles[j].terrain) && tiles[j].altitude > altitude)
        {
            continue;
        }
        let mut land = 0;
        let mut peaks = 0;
        for j in g.within(i, 2) {
            land += usize::from(!tiles[j].terrain.is_water());
            peaks += usize::from(peak(tiles[j].terrain));
        }
        if (5..=18).contains(&land) && peaks * 2 >= land {
            tiles[i].terrain = Terrain::Hills;
        }
    }
}

fn island_sites(tiles: &mut [GeneratedTile], island: &[usize]) {
    let peaks = island.iter().filter(|&&i| peak(tiles[i].terrain)).count();
    // On a mountain-heavy island expose one low shoulder without
    // touching its summit. On swamp islands let the highest ground
    // drain, reclaiming at most two marsh tiles.
    if peaks * 3 >= island.len()
        && let Some(&low) = island
            .iter()
            .filter(|&&i| tiles[i].terrain == Terrain::Mountains)
            .min_by_key(|&&i| tiles[i].altitude)
        && island
            .iter()
            .any(|&j| peak(tiles[j].terrain) && tiles[j].altitude > tiles[low].altitude)
    {
        tiles[low].terrain = Terrain::Hills;
    }
    let usable = island
        .iter()
        .filter(|&&i| tiles[i].terrain.allows_city())
        .count();
    let need = island.len().div_ceil(2).saturating_sub(usable);
    for _ in 0..need.min(2) {
        let Some(&dry) = island
            .iter()
            .filter(|&&i| tiles[i].terrain == Terrain::Marsh)
            .max_by_key(|&&i| tiles[i].altitude)
        else {
            break;
        };
        tiles[dry].terrain = Terrain::Grassland;
    }
}

#[cfg(test)]
mod tests;
