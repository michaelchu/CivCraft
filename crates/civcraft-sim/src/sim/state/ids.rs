//! The next identifier handed out for each kind of campaign entity.

/// Counters for persistent identifiers. Ids are never reused, so these only grow.
#[derive(Clone, Default)]
pub(in crate::sim) struct Ids {
    pub(in crate::sim) unit: u32,
    pub(in crate::sim) city: u32,
    pub(in crate::sim) notification: u64,
}
