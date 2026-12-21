//! The Director's ongoing projects are part of its own saved seat.
//! These records have fixed bounds. Rebuild geography from sight each turn.
use super::{
    colonization::Colonies,
    exploration::Exploration,
    operations::{Operations, ferry::Transfers},
    patrol::Patrol,
};
use bincode::Options;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Maritime {
    pub(super) colonies: Colonies,
    pub(crate) exploration: Exploration,
    pub(crate) operations: Operations,
    pub(crate) patrol: Patrol,
    pub(super) ferry: Transfers,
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

    fn checked(self) -> Option<Self> {
        (self.colonies.valid()
            && self.exploration.valid()
            && self.patrol.valid()
            && self.operations.valid()
            && self.ferry.valid())
        .then_some(self)
    }

    pub(crate) fn restore(bytes: &[u8]) -> Option<Self> {
        Self::codec().deserialize::<Self>(bytes).ok()?.checked()
    }

    /// The first four fields have the same wire order as the whole v16
    /// maritime record. Do not infer a ferry from a siege or colony fleet.
    pub(crate) fn restore_v16(bytes: &[u8]) -> Option<Self> {
        let (colonies, exploration, operations, patrol) = Self::codec().deserialize(bytes).ok()?;
        Self {
            colonies,
            exploration,
            operations,
            patrol,
            ferry: Transfers::default(),
        }
        .checked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v16_restores_the_original_fleets_without_creating_a_transfer() {
        let state = Maritime::default();
        let bytes = Maritime::codec()
            .serialize(&(
                &state.colonies,
                &state.exploration,
                &state.operations,
                &state.patrol,
            ))
            .unwrap();
        assert_eq!(Maritime::restore_v16(&bytes), Some(state.clone()));
        assert!(Maritime::restore(&bytes).is_none());
        assert!(Maritime::restore_v16(&state.save()).is_none());
        assert!(Maritime::restore_v16(&bytes[..bytes.len() - 1]).is_none());
    }
}
