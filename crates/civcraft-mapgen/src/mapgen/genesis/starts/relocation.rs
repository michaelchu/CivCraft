//! Wider searches for trapped capitals and pairs that block one another.
use super::{Survey, Terrain};
impl Survey<'_> {
    // Two starts across a strait can block each other's only legal move.
    // Check both destinations together, keeping each on its original island.
    pub(super) fn repair_pairs(
        &self,
        starts: &mut [usize],
        starters: &[Terrain],
        temperature: &[i32],
    ) {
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
                                || (self.eligible(i, starters, temperature)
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
    pub(super) fn alternative(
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
            if i == origin || !self.eligible(i, starters, temperature) {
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
