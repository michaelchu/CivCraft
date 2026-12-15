//! Local refinements after the normal start assignment. Never cross water,
//! move huts, add resources, or consume campaign randomness.
use super::{GeneratedTile, Generator, Terrain};
use std::cell::Cell;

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
        let w = self.g.wrap;
        let (x, y) = w.position(i);
        let mut site = Site {
            coastal: self
                .g
                .neighbors(i)
                .any(|j| self.tiles[j].terrain.is_water()),
            fresh: std::iter::once(i)
                .chain(self.g.neighbors(i))
                .any(|j| self.tiles[j].river || self.tiles[j].terrain == Terrain::Lake),
            ..Site::default()
        };
        for (_, _, a, b) in w.city_radius(x, y) {
            let tile = &self.tiles[w.index(a, b)];
            // Count only resources available before strategic discoveries.
            let resource = tile.resource.filter(|r| !r.is_strategic());
            let (f, s, c) = tile.terrain.yields_with_resource(resource, tile.river);
            site.food += f;
            site.shields += s;
            site.trade += c;
            site.resources += usize::from(resource.is_some());
            site.seafood |= tile.terrain.is_water() && resource.is_some();
        }
        self.cache[i].set(Some(site));
        site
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

    // Two starts across a strait can block each other's only legal move.
    // Check both destinations together, keeping each on its original island.
    fn repair_pairs(&self, starts: &mut [usize], starters: &[Terrain], temperature: &[i32]) {
        for a in 0..starts.len() {
            for b in a + 1..starts.len() {
                let (u, v) = (starts[a], starts[b]);
                if self.g.distance(u, v) >= 8 || self.spaced(u, u, &[v]) {
                    continue;
                }
                let prior: Vec<_> = starts.iter().map(|&i| self.room(i, i, starts)).collect();
                let options = |slot: usize| {
                    let origin = starts[slot];
                    self.land(origin, 12)
                        .into_iter()
                        .filter(|&(i, _)| {
                            i == origin
                                || (!self.tiles[i].hut
                                    && starters.contains(&self.tiles[i].terrain)
                                    && temperature[i] >= super::super::COLD
                                    && self.site(i).productive()
                                    && (!self.site(origin).fresh || self.site(i).fresh))
                        })
                        .take(40)
                        .collect::<Vec<_>>()
                };
                let left = options(a);
                let right = options(b);
                let mut next = starts.to_vec();
                let others: Vec<_> = starts
                    .iter()
                    .copied()
                    .filter(|&k| k != u && k != v)
                    .collect();
                let urgent = self.g.distance(u, v) < 6;
                let mut best = None;
                for &(i, di) in &left {
                    next[a] = i;
                    for &(j, dj) in &right {
                        next[b] = j;
                        if self.g.distance(i, j) < 6
                            || !self.spaced(i, i, &others)
                            || !self.spaced(j, j, &others)
                            || others.contains(&i)
                            || others.contains(&j)
                        {
                            continue;
                        }
                        // Prefer the full walking distance. When even the
                        // six-step minimum is violated, salvage that first.
                        let full = self.spaced(i, i, &[j]);
                        if !full && !urgent {
                            continue;
                        }
                        let first = self.room(i, i, &next);
                        let second = self.room(j, j, &next);
                        let minimum = if urgent { 2 } else { 3 };
                        if first < prior[a].clamp(1, minimum) || second < prior[b].clamp(1, minimum)
                        {
                            continue;
                        }
                        let preserves = |to, from, room| {
                            to == from
                                || self
                                    .site(to)
                                    .supports_relocation(self.site(from), room == 0)
                        };
                        let score = (
                            full,
                            u8::from(preserves(i, u, prior[a]))
                                + u8::from(preserves(j, v, prior[b])),
                            first.min(second).min(3),
                            first + second,
                            std::cmp::Reverse(di + dj),
                            i,
                            j,
                        );
                        if best.is_some_and(|old| old >= score) {
                            continue;
                        }
                        if next.iter().enumerate().all(|(n, &k)| {
                            n == a
                                || n == b
                                || (self.g.distance(i, k) > 16 && self.g.distance(j, k) > 16)
                                || self.room(k, k, &next) >= prior[n]
                        }) {
                            best = Some(score);
                        }
                    }
                }
                if let Some((.., i, j)) = best {
                    starts[a] = i;
                    starts[b] = j;
                }
            }
        }
    }

    // Check the provisional island assignment before optimizing individual
    // capitals. A peninsula may need a longer walk back to the mainland
    // than the local freshwater and coastal passes can search.
    fn alternative(
        &self,
        slot: usize,
        starts: &[usize],
        starters: &[Terrain],
        temperature: &[i32],
        initial: bool,
    ) -> Option<usize> {
        let origin = starts[slot];
        let old = self.site(origin);
        let room = self.room(origin, origin, starts);
        let cramped = room < 3;
        // Recheck short land routes even when both capitals have good yields.
        if (initial && room > 0)
            || (room >= 3 && old.productive() && self.spaced(origin, origin, starts))
        {
            return None;
        }
        // Only a start with no productive follow-up site may trade its
        // coastal access for inland space without gaining fresh water.
        let trapped = room == 0;
        let required = if trapped { 1 } else { room.max(3) };
        let mut candidates = Vec::new();
        // A low-yield peninsula can have one possible city nearby yet
        // need the same wider search as a fully trapped start. Preserve
        // the normal water, yield and rival checks for these moves.
        let wide = trapped || (cramped && !old.productive());
        for (i, steps) in self.land(origin, if wide { 48 } else { 20 }) {
            if i == origin
                || self.tiles[i].hut
                || !starters.contains(&self.tiles[i].terrain)
                || temperature[i] < super::super::COLD
            {
                continue;
            }
            let site = self.site(i);
            // A second coastal site can lack seafood. Allow
            // that trade only for productive land with equivalent water access.
            let preferred = site.supports_relocation(old, trapped);
            let fallback = cramped
                && site.productive()
                && (!old.fresh || site.fresh)
                && (!old.coastal || site.coastal)
                // Treat production above the capital scoring cap as surplus.
                // Otherwise a shield-rich peninsula can veto a nearby viable coast.
                && site.food + site.shields.min(14) >= old.food + old.shields.min(14) - 4;
            if !(preferred || fallback) || !self.spaced(i, origin, starts) {
                continue;
            }
            let count = self.room(i, origin, starts);
            if count < required || (old.coastal && !site.coastal && count < 4 && !trapped) {
                continue;
            }
            // Prefer three viable sites and balanced yields before counting
            // extra cities. Ignore strategic resources hidden in the opening.
            candidates.push((
                preferred,
                count.min(3),
                site.food >= old.food.min(28) && site.shields >= old.shields.min(10),
                site.resources > 0,
                count,
                site.fresh,
                site.food.min(32) + site.shields.min(14) + site.resources.min(3) as i32,
                std::cmp::Reverse(steps),
                i,
            ));
        }
        candidates.sort_unstable();
        if candidates.is_empty() {
            return None;
        }
        let mut next = starts.to_vec();
        let prior: Vec<_> = starts.iter().map(|&j| self.room(j, j, starts)).collect();
        // A rival with six options can spare one for a cramped capital.
        // Protect every existing option for rivals with five or fewer.
        let protected = if cramped { 5 } else { 6 };
        for (.., i) in candidates.into_iter().rev() {
            next[slot] = i;
            // Only a rival within two eight-step surveys can lose a site.
            if starts.iter().zip(&prior).all(|(&j, &n)| {
                j == origin
                    || self.g.distance(i, j) > 16
                    || self.room(j, j, &next) >= n.min(protected)
            }) {
                return Some(i);
            }
        }
        None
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
    let rebalance = |starts: &mut [(i32, i32)], locations: &mut [usize], initial| {
        for slot in 0..locations.len() {
            if let Some(i) = survey.alternative(slot, locations, starters, temperature, initial) {
                locations[slot] = i;
                starts[slot] = g.wrap.position(i);
            }
        }
    };
    rebalance(starts, &mut locations, true);
    super::improve_dry_starts(g, tiles, temperature, starters, starts);
    for (i, &(x, y)) in locations.iter_mut().zip(starts.iter()) {
        *i = g.wrap.index(x, y);
    }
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
                        || tiles[i].hut
                        || !starters.contains(&tiles[i].terrain)
                        || temperature[i] < super::super::COLD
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
                starts[slot] = g.wrap.position(i);
            }
        }
    }
    rebalance(starts, &mut locations, false);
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
mod tests {
    use super::*;
    use crate::{MapSize, world::TerrainBase};

    #[test]
    fn a_strait_changes_spacing_but_does_not_allow_an_island_hop() {
        let g = Generator {
            wrap: MapSize::Custom(24, 24).topology().unwrap(),
            civilization_count: 2,
        };
        let mut tiles = vec![
            GeneratedTile {
                terrain: Terrain::Grassland,
                base_terrain: TerrainBase::Grassland,
                altitude: 1,
                river: false,
                river_edges: 0,
                resource: None,
                hut: false
            };
            g.wrap.tile_count()
        ];
        let origin = g.index(3, 12);
        let rival = g.index(21, 12);
        let locations = [origin, rival];
        fn survey<'a>(g: &'a Generator, tiles: &'a [GeneratedTile]) -> Survey<'a> {
            Survey {
                g,
                tiles,
                cache: vec![Cell::new(None); g.wrap.tile_count()],
            }
        }
        assert!(!survey(&g, &tiles).spaced(origin, origin, &locations));
        for y in 0..g.wrap.height() {
            for x in [0, 12] {
                let t = &mut tiles[g.index(x, y)];
                t.terrain = Terrain::Coast;
                t.base_terrain = TerrainBase::Coast;
            }
        }
        let water = survey(&g, &tiles);
        assert!(water.spaced(origin, origin, &locations));
        assert!(!water.spaced(g.index(2, 12), origin, &locations));
        assert!(!water.land(origin, 32).iter().any(|&(i, _)| i == rival));
    }
}
