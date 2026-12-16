//! Where the nations start (`0x5fe9c0`).
mod score;

use super::{GeneratedTile, Generator};
use crate::random::Civ3Rng;
use crate::rules::game_rules::Civ3WorldSize;
use crate::world::{Regions, Resource};
use std::cmp::Ordering;

/// What a pass over the candidates asks for, beyond a place that is not
/// always refused.
struct Pass {
    coast: bool,
    luxury_share: bool,
    landmass: usize,
    score: bool,
    /// Starts on one landmass lie farther apart than this.
    apart: Option<i32>,
}

/// The eight passes, for nations `distance` apart.
fn passes(distance: i32) -> [Pass; 8] {
    let pass = |coast, luxury_share, landmass, score, apart| Pass {
        coast,
        luxury_share,
        landmass,
        score,
        apart,
    };
    let half = distance / 2;
    [
        pass(true, true, 75, true, Some(distance)),
        pass(true, false, 75, true, Some(distance)),
        pass(true, false, 37, true, Some(distance)),
        pass(true, false, 37, true, Some(half)),
        pass(false, false, 37, true, Some(half)),
        pass(false, false, 0, true, Some(half)),
        pass(false, false, 0, true, None),
        pass(false, false, 0, false, None),
    ]
}

/// What the choice of starts reads of a map.
struct Land<'a> {
    g: &'a Generator,
    regions: &'a Regions,
    score: Vec<i32>,
    village: Vec<bool>,
    /// For each luxury on the map, the landmass of its first tile.
    luxuries: Vec<usize>,
    /// How many starts must lie by the sea.
    sea_quota: usize,
    distance: i32,
}

#[derive(Debug, PartialEq)]
struct Start {
    tile: usize,
    pass: usize,
}

impl Land<'_> {
    /// Every tile in a random order, the best score first (`0x5feb15`).
    fn candidates(&self, rng: &mut Civ3Rng) -> Vec<usize> {
        for _ in 0..32 {
            rng.draw();
        }
        let mut tiles: Vec<_> = (0..self.score.len()).collect();
        for i in 0..tiles.len() {
            let left = tiles.len() - i;
            tiles.swap(i, i + rng.below(left));
        }
        self.sort(&mut tiles);
        tiles
    }

    /// Civ III's exchange sort (`0x5dcda0`). It does not keep the order of
    /// tiles with one score, so the result depends on its every step.
    fn sort(&self, tiles: &mut [usize]) {
        let mut values: Vec<_> = tiles.iter().map(|&tile| self.score[tile]).collect();
        values.sort_unstable();
        values.dedup();
        let mut unsorted = tiles.len();
        for value in values {
            let mut at = 0;
            while at < unsorted {
                if self.score[tiles[at]] == value {
                    unsorted -= 1;
                    tiles.swap(at, unsorted);
                } else {
                    at += 1;
                }
            }
        }
    }

    /// Up to `count` starts, in the order they are placed.
    fn place(&self, count: usize, rng: &mut Civ3Rng) -> Vec<Start> {
        let candidates = self.candidates(rng);
        let mut starts = Vec::new();
        for (number, pass) in passes(self.distance).iter().enumerate() {
            for &tile in &candidates {
                if starts.len() == count {
                    return starts;
                }
                if self.allows(tile, pass, &starts) {
                    starts.push(Start { tile, pass: number });
                }
            }
        }
        starts
    }

    fn allows(&self, tile: usize, pass: &Pass, starts: &[Start]) -> bool {
        let (wrap, regions) = (self.g.wrap, self.regions);
        let (x, y) = wrap.position(tile);
        if y == 0
            || y == wrap.height() - 1
            || regions.is_water(tile)
            || self.village[tile]
            || starts.iter().any(|start| start.tile == tile)
            || (pass.score && self.score[tile] <= 0)
            || regions.size(tile) < pass.landmass
            || (pass.coast && starts.len() < self.sea_quota && !regions.by_sea(tile))
        {
            return false;
        }
        let landmass = regions.id(tile);
        let neighbours = || starts.iter().filter(|s| regions.id(s.tile) == landmass);
        if pass.luxury_share && starts.len() < self.luxuries.len() {
            let share = self.luxuries.iter().filter(|&&id| id == landmass).count();
            if share <= neighbours().count() {
                return false;
            }
        }
        pass.apart.is_none_or(|apart| {
            neighbours().all(|start| {
                let (a, b) = wrap.position(start.tile);
                wrap.culture_rank_distance(x, y, a, b) / 2 > apart
            })
        })
    }
}

/// Deals the starts out to the seats (`0x5ff1b8`). The person, who has the
/// first seat, gets one from the middle of the order they were placed in.
fn deal(starts: &mut [usize], regions: &Regions, rng: &mut Civ3Rng) {
    let count = starts.len();
    for seat in 0..count {
        let other = match seat.cmp(&0) {
            Ordering::Equal => 2 * count / 3,
            _ => seat + rng.below(count - seat),
        };
        starts.swap(seat, other);
    }
    // Seats on one landmass follow each other.
    for seat in 0..count {
        let landmass = regions.id(starts[seat]);
        let here = |tile| regions.id(tile) == landmass;
        for next in seat + 1..count {
            if here(starts[next]) {
                continue;
            }
            if let Some(later) = (next + 1..count).find(|&later| here(starts[later])) {
                starts.swap(next, later);
            }
        }
    }
}

/// One start for each nation, the person's first. A nation without one is left
/// out of the game.
pub(super) fn choose(
    g: &Generator,
    tiles: &[GeneratedTile],
    map_seed: u32,
    sea_quota: usize,
) -> Vec<(i32, i32)> {
    let regions = Regions::new(g.wrap, |tile| tiles[tile].terrain.is_water());
    let mut luxuries: Vec<(Resource, usize)> = Vec::new();
    for (at, tile) in tiles.iter().enumerate() {
        if let Some(luxury) = tile.resource.filter(|r| r.is_luxury())
            && !luxuries.iter().any(|&(known, _)| known == luxury)
        {
            luxuries.push((luxury, regions.id(at)));
        }
    }
    let land = Land {
        g,
        score: (0..tiles.len())
            .map(|tile| score::start_score(g.wrap, tiles, &regions, tile))
            .collect(),
        village: tiles.iter().map(|tile| tile.hut).collect(),
        luxuries: luxuries.into_iter().map(|(_, landmass)| landmass).collect(),
        sea_quota,
        distance: Civ3WorldSize::closest_to_area(tiles.len()).start_distance,
        regions: &regions,
    };
    let mut rng = Civ3Rng::new(map_seed.wrapping_add(0x16062));
    let placed = land.place(g.civilization_count, &mut rng);
    let mut starts: Vec<_> = placed.iter().map(|start| start.tile).collect();
    deal(&mut starts, &regions, &mut rng);
    starts
        .into_iter()
        .map(|tile| g.wrap.position(tile))
        .collect()
}

#[cfg(test)]
mod tests;
