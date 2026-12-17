//! Ordered frontier for guards and fuel-limited routes. Separate arrivals at
//! one refuelling tile can represent different flight states.
use std::collections::BTreeSet;

#[derive(Default)]
pub(in crate::sim) struct ExplorerQueue {
    entries: BTreeSet<(i64, usize, usize)>,
    serial: usize,
}

impl ExplorerQueue {
    pub(in crate::sim) fn put(&mut self, cost: i64, tile: usize) {
        if let Some(old) = self.entries.iter().find(|entry| entry.2 == tile).copied() {
            if old.0 <= cost {
                return;
            }
            self.entries.remove(&old);
        }
        self.insert(cost, tile);
    }

    pub(in crate::sim) fn insert(&mut self, cost: i64, tile: usize) {
        self.entries.insert((cost, self.serial, tile));
        self.serial += 1;
    }

    pub(in crate::sim) fn peek(&self) -> Option<(i64, usize)> {
        self.entries.first().map(|&(cost, _, tile)| (cost, tile))
    }

    pub(in crate::sim) fn pop(&mut self) -> Option<(i64, usize)> {
        self.entries.pop_first().map(|(cost, _, tile)| (cost, tile))
    }

    pub(in crate::sim) fn frontier_len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::ExplorerQueue;

    #[test]
    fn equal_costs_leave_in_arrival_order() {
        let mut queue = ExplorerQueue::default();
        for tile in 0..4 {
            queue.put(10, tile);
        }
        assert_eq!(
            (0..4).map(|_| queue.pop().unwrap().1).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
    }
}
