//! Offshore shelf variation without changing the coastline.
use super::{Generator, Terrain, axis_runs, bank, edge_neighbors, step, straight};
// Extend the Sea buffer before promoting a tile to Coast. Reject the
// whole bend if the buffer would seal a deep channel or join two seas.
pub(super) fn sea_buffer(
    g: &Generator,
    terrain: &mut [Terrain],
    ocean: &mut [bool],
    i: usize,
) -> bool {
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
pub(super) fn near_land(g: &Generator, terrain: &[Terrain], i: usize, limit: i32) -> bool {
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

pub(in crate::mapgen::genesis) fn vary_shelves(
    g: &Generator,
    terrain: &mut [Terrain],
    elevation: &[f32],
) {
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
