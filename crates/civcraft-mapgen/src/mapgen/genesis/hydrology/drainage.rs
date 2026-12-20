//! Priority-Flood drainage shared by the fine erosion grid and playable junctions.

pub(in crate::mapgen::genesis) struct Drainage {
    /// Elevations above the outlet level, after filling depressions to their spill.
    pub level: Vec<i32>,
    /// A single downstream neighbor, or the outlet itself for water.
    receiver: Vec<u32>,
    /// Land in downstream-first order. Equal-height flats drain by flood order.
    order: Vec<u32>,
}

impl Drainage {
    /// `neighbors` is ordered and symmetric. Bounded edges can return the cell
    /// itself. Nonpositive cells are sinks and never enter the priority queue.
    pub fn flood<const N: usize>(
        mut level: Vec<i32>,
        neighbors: impl Fn(usize) -> [usize; N],
    ) -> Self {
        // A 512 x 512 map at 8x has 2^24 fine cells. Widen the compact
        // indices only when using them to access a slice.
        assert!(level.len() <= u32::MAX as usize);
        let mut receiver = vec![u32::MAX; level.len()];
        // Both callers quantize relief to a small range of integer heights.
        // Higher cells start at flat distance zero in their own bucket.
        // Other arrivals join the next wave at the current spill level.
        // Sort each wave by index to keep the same ties as Priority-Flood.
        let highest = level.iter().copied().max().unwrap_or(0).max(0) as usize;
        let mut buckets = vec![Vec::new(); highest + 1];
        let mut land = 0;
        for (i, &h) in level.iter().enumerate() {
            if h <= 0 {
                receiver[i] = i as u32;
                continue;
            }
            land += 1;
            if let Some(outlet) = neighbors(i).into_iter().find(|&j| level[j] <= 0) {
                receiver[i] = outlet as u32;
                buckets[h as usize].push(i as u32);
            }
        }
        // Append the next wave directly to the output while visiting the
        // current one. Each land cell enters this list exactly once.
        let mut order = Vec::with_capacity(land);
        for h in 1..=highest {
            let mut start = order.len();
            order.extend(std::mem::take(&mut buckets[h]));
            while start < order.len() {
                let end = order.len();
                order[start..end].sort_unstable();
                for pos in start..end {
                    let i = order[pos] as usize;
                    for j in neighbors(i) {
                        if receiver[j] != u32::MAX {
                            continue;
                        }
                        receiver[j] = i as u32;
                        if level[j] > h as i32 {
                            buckets[level[j] as usize].push(j as u32);
                        } else {
                            level[j] = h as i32;
                            order.push(j as u32);
                        }
                    }
                }
                start = end;
            }
        }
        debug_assert!(
            order.len() == land && !receiver.contains(&u32::MAX),
            "drainage requires an outlet"
        );
        Self {
            level,
            receiver,
            order,
        }
    }

    /// The first vertex reached on a lake is its lowest spill (flood order
    /// breaks ties). Drain the entire surface through it before processing
    /// higher terrain. Moving the lake vertices together in the order keeps
    /// all incoming paths upstream and preserves their accumulated runoff.
    pub fn pool_lakes(&mut self, across_water: impl Fn(usize) -> [Option<usize>; 4]) {
        let mut pooled = vec![false; self.level.len()];
        let mut order = Vec::with_capacity(self.order.len());
        for &raw in &self.order {
            if pooled[raw as usize] {
                continue;
            }
            let mut cursor = order.len();
            order.push(raw);
            pooled[raw as usize] = true;
            while cursor < order.len() {
                let i = order[cursor] as usize;
                cursor += 1;
                for j in across_water(i).into_iter().flatten() {
                    if !pooled[j] {
                        debug_assert_eq!(self.level[i], self.level[j]);
                        self.receiver[j] = i as u32;
                        pooled[j] = true;
                        order.push(j as u32);
                    }
                }
            }
        }
        self.order = order;
    }

    /// Break long alternating bends on the playable grid. Only switch to
    /// an already drained land vertex in the same spill band, preserving
    /// downstream-first accumulation and leaving fine-grid erosion alone.
    pub fn vary_bends(&mut self, neighbors: impl Fn(usize) -> [usize; 4], wet: &[bool]) {
        let mut ready = vec![false; wet.len()];
        for &raw in &self.order {
            let i = raw as usize;
            ready[i] = true;
            let j = self.receiver(i);
            if wet[i] || wet[j] {
                continue;
            }
            let k = self.receiver(j);
            let l = self.receiver(k);
            let m = self.receiver(l);
            let around = neighbors(i);
            let Some(d) = around.iter().position(|&v| v == j) else {
                continue;
            };
            let Some(e) = neighbors(j).iter().position(|&v| v == k) else {
                continue;
            };
            if d == e || neighbors(k)[d] != l || neighbors(l)[e] != m {
                continue;
            }
            // Go around the other side of the same diamond. Rejoin the
            // original channel after two steps without stealing a basin.
            let alt = around[e];
            if ready[alt]
                && !wet[alt]
                && self.receiver(alt) == k
                && self.level[alt] <= self.level[i]
            {
                self.receiver[i] = alt as u32;
            }
        }
    }

    /// Priority-Flood can send an entire hillside down separate, parallel
    /// tracks. Let neighboring streams share a trunk where they run together
    /// for three edges. Only join an earlier vertex in flood order, so even
    /// a flat saddle cannot introduce a cycle. Recompute runoff afterwards.
    pub fn converge(
        &mut self,
        neighbors: impl Fn(usize) -> [usize; 4],
        wet: &[bool],
        flow: &[f32],
    ) {
        let mut ready = vec![false; wet.len()];
        for &raw in &self.order {
            let i = raw as usize;
            ready[i] = true;
            if wet[i] || flow[i] < 2.0 {
                continue;
            }
            let around = neighbors(i);
            let d = around.iter().position(|&v| v == self.receiver(i)).unwrap();
            let straight = |mut v: usize, length| {
                (0..length).all(|_| {
                    let next = self.receiver(v);
                    let along = !wet[next] && neighbors(v)[d] == next;
                    v = next;
                    along
                })
            };
            if !straight(i, 3) {
                continue;
            }
            // Across a wide slope, alternating pairs can leave another set
            // of parallel trunks. Longer runs can also join a bending stream.
            let long = straight(i, 5);
            if let Some(j) = [around[(d + 1) % 4], around[(d + 3) % 4]]
                .into_iter()
                .filter(|&j| {
                    j != i && ready[j] && !wet[j] && flow[j] >= 2.0 && (long || straight(j, 3))
                })
                .max_by(|&a, &b| flow[a].total_cmp(&flow[b]))
            {
                self.receiver[i] = j as u32;
            }
        }
    }

    pub fn receiver(&self, i: usize) -> usize {
        self.receiver[i] as usize
    }

    pub fn order(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        self.order.iter().map(|&i| i as usize)
    }

    /// Accumulate local runoff upstream first. A reach advances its Strahler
    /// order when at least two tributaries of equal highest order meet.
    pub fn accumulate(&self, mut runoff: Vec<f32>) -> (Vec<f32>, Vec<u8>) {
        let mut rank = vec![0_u8; runoff.len()];
        let mut highest = vec![0_u8; runoff.len()];
        for i in self.order().rev() {
            let j = self.receiver(i);
            runoff[j] += runoff[i];
            rank[i] = rank[i].max(1);
            if rank[i] > highest[j] {
                highest[j] = rank[i];
                rank[j] = rank[i];
            } else if rank[i] == highest[j] {
                rank[j] = rank[i] + 1;
            }
        }
        (runoff, rank)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_streams_share_a_trunk_and_conserve_runoff() {
        // Two columns drain toward vertex zero. Only the top pair has
        // three land edges ahead, with the left column earlier in flood order.
        let mut d = Drainage {
            level: vec![0, 1, 1, 2, 2, 3, 3, 4, 4],
            receiver: vec![0, 0, 0, 1, 2, 3, 4, 5, 6],
            order: (1..=8).collect(),
        };
        let neighbors = |i: usize| {
            [
                i.saturating_sub(2),
                if i.is_multiple_of(2) { i - 1 } else { i + 1 },
                i,
                i,
            ]
        };
        let wet = [true, false, false, false, false, false, false, false, false];
        let rain = vec![0., 0., 0., 0., 0., 0., 0., 3., 2.];
        let (flow, _) = d.accumulate(rain.clone());
        d.converge(neighbors, &wet, &flow);
        assert_eq!(d.receiver(8), 7);
        let (flow, _) = d.accumulate(rain);
        assert_eq!((flow[0], flow[1], flow[2]), (5., 5., 0.));
    }

    #[test]
    fn lake_with_equal_spills_collects_both_inflows_at_the_first_exit() {
        let mut d = Drainage {
            level: vec![0, 0, 2, 2, 2, 2, 3, 3],
            receiver: vec![0, 1, 0, 1, 2, 3, 4, 5],
            order: (2..8).collect(),
        };
        d.pool_lakes(|i| {
            [
                match i {
                    4 => Some(5),
                    5 => Some(4),
                    _ => None,
                },
                None,
                None,
                None,
            ]
        });
        assert_eq!(d.receiver(5), 4);
        let (flow, _) = d.accumulate(vec![0., 0., 0., 0., 0., 0., 1., 2.]);
        assert_eq!((flow[0], flow[1]), (3., 0.));
    }

    #[test]
    fn alternating_channel_rejoins_same_valley_without_climbing() {
        // 5 -> 4 -> 2 -> 1 -> 0 alternates directions. The other
        // side of the diamond, 3, also drains to 2.
        let neighbors = |i: usize| {
            [
                [0; 4],
                [1, 0, 1, 1],
                [1, 2, 2, 2],
                [2, 3, 3, 3],
                [4, 2, 4, 4],
                [4, 3, 5, 5],
            ][i]
        };
        for (height, expected) in [(3, 3), (6, 4)] {
            let mut d = Drainage {
                level: vec![0, 1, 2, height, 3, 5],
                receiver: vec![0, 0, 1, 2, 2, 4],
                order: vec![1, 2, 3, 4, 5],
            };
            d.vary_bends(neighbors, &[true, false, false, false, false, false]);
            assert_eq!(d.receiver(5), expected);
            assert_eq!(d.accumulate(vec![1.; 6]).0[0], 6.);
        }
    }

    #[test]
    fn bowl_fills_to_spill_and_flat_drains_without_cycles() {
        let height = [0, 4, 2, 1, 1, 6, 0];
        let d = Drainage::flood(height.to_vec(), |i| [i.saturating_sub(1), (i + 1).min(6)]);
        assert_eq!(d.level, [0, 4, 4, 4, 4, 6, 0]);
        assert_eq!(d.receiver, [0, 0, 1, 2, 3, 6, 6]);
        let (flow, _) = d.accumulate(vec![0., 1., 1., 1., 1., 1., 0.]);
        assert_eq!(flow[0] + flow[6], 5.);
    }

    #[test]
    fn equal_spills_break_ties_by_flat_distance_then_cell_index() {
        // The two outlets expose cells 6 then 2. The next wave discovers
        // cells 5 then 3. Cell 3 must win the shared depression at 4.
        let neighbors = [
            [0, 1],
            [0, 2],
            [1, 5],
            [4, 6],
            [5, 3],
            [2, 4],
            [3, 7],
            [6, 8],
            [7, 8],
        ];
        let d = Drainage::flood(vec![0, 2, 3, 1, 1, 1, 3, 1, 0], |i| neighbors[i]);
        assert_eq!(d.order().collect::<Vec<_>>(), [7, 1, 2, 6, 3, 5, 4]);
        assert_eq!(d.receiver(4), 3);
        assert_eq!(d.level, [0, 2, 3, 3, 3, 3, 3, 1, 0]);
    }

    #[test]
    fn three_tributaries_of_the_same_rank_advance_only_once() {
        let branches = [
            [1, 0, 0, 0],
            [0, 2, 3, 4],
            [1, 2, 2, 2],
            [1, 3, 3, 3],
            [1, 4, 4, 4],
        ];
        let d = Drainage::flood(vec![0, 2, 4, 3, 5], |i| branches[i]);
        let (flow, rank) = d.accumulate(vec![0., 1., 2., 3., 4.]);
        assert_eq!(flow, [10., 10., 2., 3., 4.]);
        assert_eq!(rank[1], 2);
    }
}
