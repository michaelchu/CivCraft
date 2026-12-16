//! Allocate starts, then refine them on the same islands without further RNG draws.
//! Use tile indices throughout refinement and export coordinates once at the end.
mod allocation;
mod relocation;
use super::{GeneratedTile, Generator, Terrain};
use crate::mapgen::COLD;
pub(super) use allocation::{allocate, ensure_sites};
use std::cell::Cell;

pub(super) fn start_row(g: &Generator, i: usize) -> bool {
    let y = g.wrap.position(i).1;
    y > 0 && y < g.wrap.height() - 1
}

fn opening_resource(tile: &GeneratedTile) -> Option<crate::world::Resource> {
    tile.resource.filter(|r| !r.is_strategic())
}

#[derive(Clone, Copy, Default)]
struct Site {
    food: i32,
    shields: i32,
    trade: i32,
    coastal: bool,
    seafood: bool,
    resources: usize,
    fresh: bool,
}

impl Site {
    // `fresh` is the simulation's Aqueduct rule.
    fn evaluate(g: &Generator, tiles: &[GeneratedTile], i: usize) -> Self {
        let w = g.wrap;
        let (x, y) = w.position(i);
        let mut site = Site {
            coastal: g.neighbors(i).any(|j| tiles[j].terrain.is_water()),
            fresh: crate::world::has_fresh_water(w, (x, y), |x, y| {
                Some((&tiles[w.index(x, y)]).into())
            }),
            ..Site::default()
        };
        for (_, _, a, b) in w.city_radius(x, y) {
            let tile = &tiles[w.index(a, b)];
            // Count only resources available before strategic discoveries.
            let resource = opening_resource(tile);
            let (f, s, c) = tile.terrain.yields_with_resource(resource, tile.river);
            site.food += f;
            site.shields += s;
            site.trade += c;
            site.resources += usize::from(resource.is_some());
            site.seafood |= tile.terrain.is_water() && resource.is_some();
        }
        site
    }

    // Opening-game heuristics for the full unimproved city radius.
    fn productive(self) -> bool {
        self.food >= 24 && self.shields >= 6
    }

    fn supports_relocation(self, old: Site, trapped: bool) -> bool {
        if !self.productive() || (old.fresh && !self.fresh) {
            return false;
        }
        // A trapped start can trade a coastal bonus for expansion room.
        let loses_access = (old.coastal && !self.coastal) || (old.seafood && !self.seafood);
        trapped
            || (self.food >= old.food.min(28)
                && self.shields >= old.shields.min(10)
                && (!loses_access || self.fresh))
    }

    fn protects_capital(self, old: Site, goal: Goal, room: usize) -> bool {
        if (old.fresh && !self.fresh)
            || self.food < old.food.min(28)
            || self.shields < old.shields.min(10)
        {
            return false;
        }
        // A trapped coast may move inland only for freshwater and four
        // expansion sites (the room check happens after this cheap filter).
        if old.coastal && !self.coastal {
            return goal == Goal::Expansion && self.fresh && room < 3;
        }
        if old.coastal && old.seafood && !self.seafood {
            return false;
        }
        match goal {
            Goal::Capital => {
                self.productive()
                    && (!old.productive() || self.fresh && !old.fresh)
                    && self.food + self.shields + 3 >= old.food + old.shields
            }
            _ => true,
        }
    }
}

struct Survey<'a> {
    g: &'a Generator,
    tiles: &'a [GeneratedTile],
    cache: Vec<Cell<Option<Site>>>,
}

impl<'a> Survey<'a> {
    fn new(g: &'a Generator, tiles: &'a [GeneratedTile]) -> Self {
        Self {
            g,
            tiles,
            cache: vec![Cell::new(None); tiles.len()],
        }
    }

    fn site(&self, i: usize) -> Site {
        if let Some(site) = self.cache[i].get() {
            return site;
        }
        let site = Site::evaluate(self.g, self.tiles, i);
        self.cache[i].set(Some(site));
        site
    }

    fn eligible(&self, i: usize, starters: &[Terrain], temperature: &[i32]) -> bool {
        start_row(self.g, i)
            && !self.tiles[i].hut
            && starters.contains(&self.tiles[i].terrain)
            && temperature[i] >= COLD
    }

    /// Look up to four land steps from a dry start, keeping island quotas,
    /// each civilization's nearest-neighbor spacing and both local yields.
    /// This pass runs after bonus grassland and consumes no random draws.
    fn improve_dry_starts(&self, temperature: &[i32], starters: &[Terrain], sites: &mut [usize]) {
        let g = self.g;
        let spacing: Vec<_> = sites
            .iter()
            .map(|&i| {
                sites
                    .iter()
                    .filter(|&&j| j != i)
                    .map(|&j| g.distance(i, j))
                    .min()
                    .unwrap_or(0)
            })
            .collect();
        for k in 0..sites.len() {
            let origin = sites[k];
            let old = self.site(origin);
            if old.fresh {
                continue;
            }
            let best = self
                .land(origin, 4)
                .into_iter()
                .map(|(i, _)| i)
                .filter(|&i| {
                    self.eligible(i, starters, temperature)
                        && self.site(i).fresh
                        && (!old.coastal || self.site(i).coastal)
                        && sites.iter().enumerate().all(|(n, &other)| {
                            n == k || g.distance(i, other) >= spacing[k].max(spacing[n])
                        })
                })
                .filter_map(|i| {
                    let s = self.site(i);
                    (s.food >= old.food && s.shields >= old.shields).then_some((
                        self.tiles[i].river,
                        s.food + s.shields,
                        -g.distance(i, origin),
                        i,
                    ))
                })
                .max();
            if let Some((_, _, _, i)) = best {
                sites[k] = i;
            }
        }
    }

    fn land(&self, origin: usize, steps: usize) -> Vec<(usize, usize)> {
        let mut seen = std::collections::HashSet::from([origin]);
        let mut queue = vec![(origin, 0)];
        let mut cursor = 0;
        while cursor < queue.len() {
            let (i, d) = queue[cursor];
            if d == steps {
                break;
            }
            for j in self.g.neighbors(i) {
                if !self.tiles[j].terrain.is_water() && seen.insert(j) {
                    queue.push((j, d + 1));
                }
            }
            cursor += 1;
        }
        queue
    }

    // Estimate room for the first few cities. Greedily space promising
    // sites three steps apart, excluding land closer to another capital.
    fn room(&self, i: usize, origin: usize, starts: &[usize]) -> usize {
        let mut options = Vec::new();
        for (j, d) in self.land(i, 8) {
            let distance = self.g.distance(i, j);
            if distance < 3
                || !self.tiles[j].terrain.allows_city()
                || starts
                    .iter()
                    .any(|&k| k != origin && self.g.distance(k, j) <= distance)
            {
                continue;
            }
            let s = self.site(j);
            if s.productive() {
                options.push((-(s.food + s.shields), d, j));
            }
        }
        options.sort_unstable();
        let mut chosen = Vec::new();
        for (_, _, j) in options {
            if chosen.iter().all(|&k| self.g.distance(j, k) >= 3) {
                chosen.push(j);
                if chosen.len() == 6 {
                    break;
                }
            }
        }
        chosen.len()
    }

    // Require eight steps on foot. A strait or long detour permits a
    // six-step map distance, still leaving the two city radii disjoint.
    fn spaced(&self, i: usize, origin: usize, starts: &[usize]) -> bool {
        let mut nearby = false;
        for &j in starts {
            if j == origin {
                continue;
            }
            let distance = self.g.distance(i, j);
            if distance < 6 {
                return false;
            }
            nearby |= distance < 8;
        }
        !nearby
            || self
                .land(i, 7)
                .iter()
                .all(|&(j, _)| j == origin || !starts.contains(&j))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Goal {
    Coast,
    Capital,
    Expansion,
}

pub(super) fn refine(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    temperature: &[i32],
    starters: &[Terrain],
    starts: &mut [(i32, i32)],
) {
    let survey = Survey::new(g, tiles);
    let mut locations: Vec<_> = starts.iter().map(|&(x, y)| g.wrap.index(x, y)).collect();
    // Resolve isolated starts before local adjustments.
    // Recheck afterwards since a rival may move into the expansion area.
    let rebalance = |locations: &mut [usize], initial| {
        for slot in 0..locations.len() {
            if let Some(i) = survey.alternative(slot, locations, starters, temperature, initial) {
                locations[slot] = i;
            }
        }
    };
    rebalance(&mut locations, true);
    survey.improve_dry_starts(temperature, starters, &mut locations);
    for goal in [Goal::Coast, Goal::Capital, Goal::Expansion] {
        for slot in 0..locations.len() {
            let origin = locations[slot];
            let old = survey.site(origin);
            if (goal == Goal::Coast && !old.coastal)
                || (goal == Goal::Capital && old.fresh && old.productive())
            {
                continue;
            }
            let room = survey.room(origin, origin, &locations);
            if (goal == Goal::Coast && room >= 6) || (goal == Goal::Expansion && room >= 4) {
                continue;
            }
            let best = survey
                .land(origin, if goal == Goal::Expansion { 6 } else { 4 })
                .into_iter()
                .filter_map(|(i, steps)| {
                    if i == origin
                        || !survey.eligible(i, starters, temperature)
                        || locations.iter().any(|&k| {
                            k != origin && g.distance(i, k) < g.distance(origin, k).min(10)
                        })
                    {
                        return None;
                    }
                    let s = survey.site(i);
                    if !s.protects_capital(old, goal, room) {
                        return None;
                    }
                    let n = survey.room(i, origin, &locations);
                    let better = match goal {
                        Goal::Expansion => {
                            n > room
                                && (!old.coastal || s.coastal || n >= 4)
                                && s.productive()
                                && s.food + s.shields >= old.food + old.shields - 4
                        }
                        Goal::Coast => n > room,
                        Goal::Capital => n >= room.min(5),
                    };
                    better.then_some((
                        n,
                        s.fresh,
                        s.food + s.shields + s.trade / 2,
                        std::cmp::Reverse(steps),
                        i,
                    ))
                })
                .max();
            if let Some((_, _, _, _, i)) = best {
                locations[slot] = i;
            }
        }
    }
    rebalance(&mut locations, false);
    survey.repair_pairs(&mut locations, starters, temperature);
    for (start, &i) in starts.iter_mut().zip(&locations) {
        *start = g.wrap.position(i);
    }
    let mut room: Vec<_> = locations
        .iter()
        .map(|&i| survey.room(i, i, &locations))
        .collect();
    for slot in 0..locations.len() {
        if room[slot] == 0 {
            open_meadow(g, tiles, &locations, slot, &mut room);
        }
    }
}

// A small island may have no productive second site anywhere. Try one
// clearing on grassland outside capital radii. Re-score the actual map
// after the edit and roll it back if any other seat loses expansion room.
fn open_meadow(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    starts: &[usize],
    slot: usize,
    room: &mut [usize],
) {
    let origin = starts[slot];
    for (j, _) in Survey::new(g, tiles).land(origin, 10) {
        let t = &tiles[j];
        if t.terrain != Terrain::Forest
            || t.base_terrain != super::TerrainBase::Grassland
            || t.resource.is_some()
            || t.hut
            || t.river
            || starts.iter().any(|&i| g.distance(i, j) <= 2)
        {
            continue;
        }
        tiles[j].terrain = Terrain::Grassland;
        let survey = Survey::new(g, tiles);
        let n = survey.room(origin, origin, starts);
        if n > 0
            && starts
                .iter()
                .zip(room.iter())
                .all(|(&i, &old)| survey.room(i, i, starts) >= old)
        {
            room[slot] = n;
            return;
        }
        tiles[j].terrain = Terrain::Forest;
    }
}

#[cfg(test)]
pub(super) fn expansion_room(
    map: &super::GeneratedMap,
    capital: (i32, i32),
    site: (i32, i32),
) -> usize {
    let wrap = map.map_wrap;
    let g = Generator {
        wrap,
        civilization_count: map.civilization_count,
    };
    let survey = Survey {
        g: &g,
        tiles: &map.tiles,
        cache: vec![Cell::new(None); map.tiles.len()],
    };
    let starts: Vec<_> = map.starts.iter().map(|&(x, y)| wrap.index(x, y)).collect();
    survey.room(
        wrap.index(site.0, site.1),
        wrap.index(capital.0, capital.1),
        &starts,
    )
}

#[cfg(test)]
mod tests;
