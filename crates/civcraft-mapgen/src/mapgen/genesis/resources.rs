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
    // Keep the random bonus/luxury rolls (including seafood) intact. Share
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
}
