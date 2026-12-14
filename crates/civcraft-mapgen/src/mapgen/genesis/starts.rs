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
    fresh: bool,
}

impl Site {
    // Opening-game heuristics for the full unimproved city radius.
    fn productive(self) -> bool {
        self.food >= 24 && self.shields >= 6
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

impl Survey<'_> {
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Goal {
    Coast,
    Capital,
    Expansion,
}

pub(super) fn refine(
    g: &Generator,
    tiles: &[GeneratedTile],
    temperature: &[i32],
    starters: &[Terrain],
    starts: &mut [(i32, i32)],
) {
    let survey = Survey {
        g,
        tiles,
        cache: vec![Cell::new(None); tiles.len()],
    };
    let mut locations: Vec<_> = starts.iter().map(|&(x, y)| g.wrap.index(x, y)).collect();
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
