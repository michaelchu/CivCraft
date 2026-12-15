//! Conquests conquests.biq GOOD appearance ratios. The editor's Appearance
//! Ratio help gives 16 deposits for ratio 160 with eight players. Interpolate
//! linearly and round fractional targets to the nearest whole deposit.
//! Zero-ratio resources keep their ordinary random placement.
use super::{GeneratedTile, Generator, MapRng};
use crate::world::Resource;

const RATIOS: [(Resource, usize); 8] = [
    (Resource::Horses, 160),
    (Resource::Iron, 160),
    (Resource::Saltpeter, 120),
    (Resource::Coal, 120),
    (Resource::Oil, 120),
    (Resource::Rubber, 120),
    (Resource::Aluminum, 120),
    (Resource::Uranium, 100),
];

pub(super) fn distribute(g: &Generator, tiles: &mut [GeneratedTile], rng: &mut MapRng) {
    // Preserve random bonus/luxury counts and ordinary seafood placement. Share
    // overlapping habitats in rounds so iron cannot crowd out all coal.
    for tile in tiles.iter_mut() {
        if tile.resource.is_some_and(Resource::is_strategic) {
            tile.resource = None;
        }
    }
    let mut candidates: [Vec<usize>; 8] = Default::default();
    for (i, tile) in tiles.iter().enumerate() {
        if tile.terrain.is_water()
            || tile.resource.is_some()
            || g.neighbors(i).any(|j| tiles[j].resource.is_some())
        {
            continue;
        }
        for (bucket, (resource, _)) in candidates.iter_mut().zip(RATIOS) {
            if tile.terrain.resource_options().contains(&resource) {
                bucket.push(i);
            }
        }
    }
    let mut order = std::array::from_fn::<_, 8, _>(|i| i);
    order.sort_by_key(|&i| candidates[i].len());
    let targets = RATIOS.map(|(_, ratio)| (g.civilization_count * ratio + 40) / 80);
    for round in 0..targets.into_iter().max().unwrap_or_default() {
        for i in order {
            if round >= targets[i] {
                continue;
            }
            let options = &mut candidates[i];
            while !options.is_empty() {
                let j = options.swap_remove(rng.below(options.len() as i32) as usize);
                if tiles[j].resource.is_none()
                    && !g.neighbors(j).any(|k| tiles[k].resource.is_some())
                {
                    tiles[j].resource = Some(RATIOS[i].0);
                    break;
                }
            }
        }
    }

    // On small worlds every suitable tile may be blocked by an earlier
    // bonus or luxury roll. Rescue a missing type without reducing spacing.
    for (resource, _) in RATIOS {
        if !tiles.iter().any(|t| t.resource == Some(resource)) {
            free_site(g, tiles, resource);
            if !tiles.iter().any(|t| t.resource == Some(resource)) {
                relocate_blockers(g, tiles, resource);
            }
        }
    }
}

fn free_site(g: &Generator, tiles: &mut [GeneratedTile], resource: Resource) {
    for i in 0..tiles.len() {
        if !tiles[i].terrain.resource_options().contains(&resource) {
            continue;
        }
        let mut occupied = std::iter::once(i)
            .chain(g.neighbors(i))
            .filter_map(|j| tiles[j].resource.map(|r| (j, r)));
        let Some((j, existing)) = occupied.next() else {
            continue;
        };
        if occupied.next().is_some() || existing.is_strategic() || tiles[j].terrain.is_water() {
            continue;
        }
        // Move one blocker locally within its original habitat. Check both
        // the existing deposits and the proposed strategic site.
        let dest = g
            .within(j, 4)
            .filter(|&k| {
                tiles[k].terrain == tiles[j].terrain
                    && tiles[k].resource.is_none()
                    && g.distance(i, k) > 1
                    && g.neighbors(k)
                        .all(|n| n == j || tiles[n].resource.is_none())
            })
            .min_by_key(|&k| g.distance(j, k));
        if let Some(k) = dest {
            tiles[k].resource = tiles[j].resource.take();
            tiles[i].resource = Some(resource);
            return;
        }
    }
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
