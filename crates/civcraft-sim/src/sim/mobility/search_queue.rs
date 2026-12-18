//! Ordered frontier for guard routes.
use std::collections::BTreeSet;

#[derive(Default)]
pub(in crate::sim) struct ExplorerQueue {
    entries: BTreeSet<(i64, usize, usize)>,
    serial: usize,
}

impl ExplorerQueue {
    pub(in crate::sim) fn insert(&mut self, cost: i64, tile: usize) {
        self.entries.insert((cost, self.serial, tile));
        self.serial += 1;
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
            queue.insert(10, tile);
        }
        assert_eq!(
            (0..4).map(|_| queue.pop().unwrap().1).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
    }
}
