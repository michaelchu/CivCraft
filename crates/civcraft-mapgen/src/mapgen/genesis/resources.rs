//! Strategic placement. Available sites and Genesis spacing can reduce the
//! number placed.
mod access;
mod placement;
use super::{GeneratedTile, Generator, MapRng};
use crate::mapgen::appearance::{RATIOS, appearance_target, terrain_weight};
use crate::world::Resource;
pub(super) use access::balance;

// The ordinary rolls are provisional. Keep their counts and seafood sites,
// but reserve scarce habitats before committing land bonuses and luxuries.
// In particular, prefer jungle coal and desert saltpeter over shared uplands.
pub(super) fn distribute(g: &Generator, tiles: &mut [GeneratedTile], rng: &mut MapRng) {
    use Resource::{Coal, Iron};
    for tile in tiles.iter_mut() {
        if tile.resource.is_some_and(Resource::is_strategic) {
            tile.resource = None;
        }
    }
    let mut candidates: [Vec<usize>; 8] = Default::default();
    let mut conflicts = vec![0; tiles.len()];
    for (i, tile) in tiles.iter().enumerate() {
        if tile.terrain.is_water() {
            continue;
        }
        for (bucket, (resource, _)) in candidates.iter_mut().zip(RATIOS) {
            if tile.terrain.resource_options().contains(&resource) {
                bucket.push(i);
            }
        }
        conflicts[i] = std::iter::once(i)
            .chain(g.neighbors(i))
            .filter(|&j| tiles[j].resource.is_some())
            .count();
    }
    // Once there is ample open upland, let coal use it too. Always
    // exhausting jungle first would concentrate coal in the tropics.
    let spare_uplands = tiles
        .iter()
        .enumerate()
        .filter(|&(i, t)| conflicts[i] == 0 && t.terrain.resource_options().contains(&Iron))
        .count()
        >= 4 * g.civilization_count;
    let mut order = std::array::from_fn::<_, 8, _>(|i| i);
    order.sort_by_key(|&i| candidates[i].len());
    for (sites, (r, _)) in candidates.iter_mut().zip(RATIOS) {
        // Rank each site independently. A changed candidate list must
        // not reorder the remaining sites or the next resource's sites.
        let salt = rng.next_u64();
        sites.sort_by_cached_key(|&j| {
            std::cmp::Reverse((
                conflicts[j],
                r != Iron
                    && !(r == Coal && spare_uplands)
                    && tiles[j].terrain.resource_options().contains(&Iron),
                MapRng::new(salt ^ j as u64).next_u64(),
            ))
        });
    }
    let targets = RATIOS.map(|(resource, ratio)| {
        let ratio = if ratio == 0 {
            50 + rng.below(26) as usize + rng.below(26) as usize
        } else {
            ratio
        };
        appearance_target(g.civilization_count, ratio, terrain_weight(resource))
    });
    for round in 0..targets.into_iter().max().unwrap_or_default() {
        for i in order {
            if round >= targets[i] {
                continue;
            }
            while let Some(j) = candidates[i].pop() {
                if reserve(g, tiles, j, RATIOS[i].0, |_| true) {
                    break;
                }
            }
        }
    }
    // On small worlds every suitable tile may be blocked by an earlier
    // bonus or luxury roll. Rescue a missing type without reducing spacing.
    for ((resource, _), target) in RATIOS.into_iter().zip(targets) {
        if target > 0 && !tiles.iter().any(|t| t.resource == Some(resource)) {
            relocate_blockers(g, tiles, resource);
        }
    }
}

// Displace at most one provisional land roll. Never discard it, touch
// seafood, or take a site already reserved for another strategic type.
pub(super) fn reserve(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    i: usize,
    resource: Resource,
    movable: impl Fn(usize) -> bool,
) -> bool {
    debug_assert!(tiles[i].terrain.resource_options().contains(&resource));
    let mut occupied = std::iter::once(i)
        .chain(g.neighbors(i))
        .filter_map(|j| tiles[j].resource.map(|r| (j, r)));
    if let Some((j, existing)) = occupied.next() {
        if !movable(j)
            || existing.is_strategic()
            || tiles[j].terrain.is_water()
            || occupied.next().is_some()
        {
            return false;
        }
        let dest = g
            .within(j, 5)
            .filter(|&k| {
                movable(k)
                    && !tiles[k].hut
                    && !tiles[k].terrain.is_water()
                    && tiles[k].terrain.resource_options().contains(&existing)
                    && tiles[k].resource.is_none()
                    && g.distance(i, k) > 1
                    && g.neighbors(k)
                        .all(|n| n == j || tiles[n].resource.is_none())
            })
            .min_by_key(|&k| (tiles[k].terrain != tiles[j].terrain, g.distance(j, k)));
        let Some(k) = dest else {
            return false;
        };
        tiles[k].resource = tiles[j].resource.take();
    }
    tiles[i].resource = Some(resource);
    true
}

// On an old, mostly ocean world the last few hills may each border several
// deposits. Plan all moves before applying any, preserving counts and spacing.
fn relocate_blockers(g: &Generator, tiles: &mut [GeneratedTile], resource: Resource) {
    let mut sites = Vec::new();
    for (i, tile) in tiles.iter().enumerate() {
        if tile.terrain.resource_options().contains(&resource) {
            let blockers: Vec<_> = std::iter::once(i)
                .chain(g.neighbors(i))
                .filter_map(|j| tiles[j].resource.map(|r| (j, r)))
                .collect();
            sites.push((i, blockers));
        }
    }
    sites.sort_by_key(|(_, blockers)| blockers.len());
    for radius in [8, 16] {
        for (i, blockers) in &sites {
            let mut options = Vec::new();
            for &(j, r) in blockers {
                let mut choices: Vec<_> = g
                    .within(j, radius)
                    .filter(|&k| {
                        tiles[k].terrain.is_water() == tiles[j].terrain.is_water()
                            && tiles[k].terrain.resource_options().contains(&r)
                            && tiles[k].resource.is_none()
                            && g.distance(*i, k) > 1
                            && g.neighbors(k).all(|n| {
                                tiles[n].resource.is_none() || blockers.iter().any(|&(b, _)| n == b)
                            })
                    })
                    .collect();
                choices.sort_unstable_by_key(|&k| {
                    (tiles[j].terrain != tiles[k].terrain, g.distance(j, k), k)
                });
                options.push((j, choices));
            }
            options.sort_by_key(|(_, choices)| choices.len());
            let mut moves = Vec::new();
            let mut budget = 256;
            if plan_moves(g, &options, &mut moves, &mut budget) {
                for (j, k) in moves {
                    tiles[k].resource = tiles[j].resource.take();
                }
                tiles[*i].resource = Some(resource);
                return;
            }
        }
    }
}

// Try the most constrained deposit first. A nearer destination can
// otherwise occupy the only legal space for a later blocker.
fn plan_moves(
    g: &Generator,
    options: &[(usize, Vec<usize>)],
    moves: &mut Vec<(usize, usize)>,
    budget: &mut usize,
) -> bool {
    let Some(((source, choices), rest)) = options.split_first() else {
        return true;
    };
    for &k in choices {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        if moves.iter().any(|&(_, j)| g.distance(j, k) <= 1) {
            continue;
        }
        moves.push((*source, k));
        if plan_moves(g, rest, moves, budget) {
            return true;
        }
        moves.pop();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backtracking_releases_a_blocked_destination_across_the_seam() {
        let g = Generator {
            wrap: crate::MapSize::Tiny.topology().unwrap(),
            civilization_count: 4,
        };
        let seam = g.index(0, 20);
        let alternative = g.index(5, 20);
        let west = g.index(g.wrap.width() - 1, 20);
        let options = [(1, vec![seam, alternative]), (2, vec![west, seam])];
        let mut moves = Vec::new();
        let mut budget = 2;
        assert!(!plan_moves(&g, &options, &mut moves, &mut budget));
        assert!(moves.is_empty());
        budget = 16;
        assert!(plan_moves(&g, &options, &mut moves, &mut budget));
        assert_eq!(moves, [(1, alternative), (2, west)]);
    }
}
