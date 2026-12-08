//! The next identifier handed out for each kind of campaign entity.

/// Counters for persistent identifiers. Ids are never reused, so these only grow.
#[derive(Clone, Default)]
pub(super) struct Ids {
    pub(super) unit: u32,
    pub(super) city: u32,
    pub(super) notification: u64,
}
