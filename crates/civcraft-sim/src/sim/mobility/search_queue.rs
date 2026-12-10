//! Priority queues for the tile searches: path finding (normal and fuel) and
//! the AI explorer, guard and leader searches.

// utility/specpq.h: equal priorities stay in heap order, rather than FIFO.
// This also replaces a queued node in place when its cost improves.
#[derive(Default)]
pub(in crate::sim) struct ExplorerQueue(Vec<(i64, usize)>);

impl ExplorerQueue {
    pub(in crate::sim) fn put(&mut self, cost: i64, tile: usize) {
        if self.0.is_empty() {
            self.0.push((0, 0));
        }
        let mut index = (1..self.0.len())
            .rev()
            .find(|&i| self.0[i].1 == tile)
            .unwrap_or_else(|| {
                self.0.push((i64::MAX, tile));
                self.0.len() - 1
            });
        if cost >= self.0[index].0 {
            return;
        }
        while index > 1 && self.0[index / 2].0 > cost {
            self.0[index] = self.0[index / 2];
            index /= 2;
        }
        self.0[index] = (cost, tile);
    }

    pub(in crate::sim) fn insert(&mut self, cost: i64, tile: usize) {
        if self.0.is_empty() {
            self.0.push((0, 0));
        }
        let mut index = self.0.len();
        self.0.push((cost, tile));
        while index > 1 && self.0[index / 2].0 > cost {
            self.0[index] = self.0[index / 2];
            index /= 2;
        }
        self.0[index] = (cost, tile);
    }

    pub(in crate::sim) fn peek(&self) -> Option<(i64, usize)> {
        self.0.get(1).copied()
    }

    pub(in crate::sim) fn pop(&mut self) -> Option<(i64, usize)> {
        if self.0.len() <= 1 {
            return None;
        }
        let first = self.0[1];
        let last = self.0.pop().unwrap();
        if self.0.len() > 1 {
            let mut index = 1;
            while index * 2 < self.0.len() {
                let mut child = index * 2;
                if child + 1 < self.0.len() && self.0[child + 1].0 < self.0[child].0 {
                    child += 1;
                }
                if self.0[child].0 >= last.0 {
                    break;
                }
                self.0[index] = self.0[child];
                index = child;
            }
            self.0[index] = last;
        }
        Some(first)
    }
}

/// Indexed heap for searches where each tile has exactly one queued entry.
/// Shared by the explorer, guard, leader and normal path-finding searches.
///
/// Freeciv's PF_NORMAL queue uses map_index_pq_replace for decrease-key;
/// ExplorerQueue::put must retain its linear lookup for fuel searches, whose
/// waited queue can contain multiple entries for one tile.
#[derive(Clone, Default)]
pub(in crate::sim) struct IndexedExplorerQueue {
    heap: Vec<(i64, usize)>,
    positions: Vec<usize>,
}

impl IndexedExplorerQueue {
    pub(in crate::sim) fn new(tile_count: usize) -> Self {
        Self {
            heap: vec![(0, 0)],
            positions: vec![0; tile_count],
        }
    }

    pub(in crate::sim) fn clear(&mut self) {
        for &(_, tile) in self.heap.iter().skip(1) {
            self.positions[tile] = 0;
        }
        self.heap.truncate(1);
    }

    pub(in crate::sim) fn len_capacity(&self) -> usize {
        self.positions.len()
    }

    pub(in crate::sim) fn insert(&mut self, cost: i64, tile: usize) {
        debug_assert_eq!(self.positions[tile], 0);
        self.put(cost, tile);
    }

    pub(in crate::sim) fn put(&mut self, cost: i64, tile: usize) {
        let mut index = self.positions[tile];
        if index == 0 {
            self.heap.push((i64::MAX, tile));
            index = self.heap.len() - 1;
        } else if cost >= self.heap[index].0 {
            return;
        }
        while index > 1 && self.heap[index / 2].0 > cost {
            let parent = index / 2;
            self.heap[index] = self.heap[parent];
            self.positions[self.heap[index].1] = index;
            index = parent;
        }
        self.heap[index] = (cost, tile);
        self.positions[tile] = index;
    }

    pub(in crate::sim) fn pop(&mut self) -> Option<(i64, usize)> {
        if self.heap.len() <= 1 {
            return None;
        }
        let first = self.heap[1];
        let last = self.heap.pop().expect("nonempty explorer queue");
        self.positions[first.1] = 0;
        if self.heap.len() > 1 {
            let mut index = 1;
            while index * 2 < self.heap.len() {
                let mut child = index * 2;
                if child + 1 < self.heap.len() && self.heap[child + 1].0 < self.heap[child].0 {
                    child += 1;
                }
                if self.heap[child].0 >= last.0 {
                    break;
                }
                self.heap[index] = self.heap[child];
                self.positions[self.heap[index].1] = index;
                index = child;
            }
            self.heap[index] = last;
            self.positions[last.1] = index;
        }
        Some(first)
    }

    pub(in crate::sim) fn frontier_len(&self) -> usize {
        self.heap.len().saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::ExplorerQueue;

    #[test]
    fn native_heap_ties_are_preserved() {
        let mut queue = ExplorerQueue::default();
        for tile in 0..4 {
            queue.put(10, tile);
        }
        assert_eq!(
            (0..4).map(|_| queue.pop().unwrap().1).collect::<Vec<_>>(),
            vec![0, 3, 2, 1]
        );
    }
}
