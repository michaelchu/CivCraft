//! The Director's ongoing projects are part of its own saved seat.
//! These records have fixed bounds. Rebuild geography from sight each turn.
use super::{
    colonization::Colonies, exploration::Exploration, operations::Operations, patrol::Patrol,
};
use bincode::Options;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Maritime {
    pub(super) colonies: Colonies,
    pub(crate) exploration: Exploration,
    pub(crate) operations: Operations,
    pub(crate) patrol: Patrol,
}

impl Maritime {
    pub(crate) const MAX_BYTES: usize = 832;

    fn codec() -> impl Options {
        bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(Self::MAX_BYTES as u64)
    }

    pub(crate) fn save(&self) -> Vec<u8> {
        Self::codec()
            .serialize(self)
            .expect("bounded maritime record")
    }

    pub(crate) fn restore(bytes: &[u8]) -> Option<Self> {
        let notes: Self = Self::codec().deserialize(bytes).ok()?;
        (notes.colonies.valid()
            && notes.exploration.valid()
            && notes.patrol.valid()
            && notes.operations.valid())
        .then_some(notes)
    }
}
