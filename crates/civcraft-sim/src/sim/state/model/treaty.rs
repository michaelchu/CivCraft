//! Treaty offers: what each side gives, and the vassalage terms a treaty can
//! carry.
//!
//! The diplomacy rules in `politics/diplomacy` build, value and execute these,
//! but a computer seat's `Brain` (in `state/brains.rs`) is asked to consent to
//! one, so the types sit in `state`. Their methods stay with the rules in
//! `politics/diplomacy`. The serde derives and field order are part of the
//! save format.

use crate::rules::Tech;
use crate::sim::{CityId, Pact, Resource, UnitId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Concessions {
    pub gold: i32,
    pub technology: Option<Tech>,
    #[serde(default)]
    pub(in crate::sim) additional_technologies: Vec<Tech>,
    // Map flags remain packed; city clauses are a list because Freeciv permits
    // several distinct cities in one treaty.
    pub(in crate::sim) access: u64,
    pub(in crate::sim) cities: Vec<CityId>,
    /// Per-turn items: these start a deal instead of changing hands once.
    pub gold_per_turn: i32,
    pub(in crate::sim) resources: Vec<Resource>,
    /// Right of Passage: the giver lets the receiver's units stay on its
    /// land, use its roads and heal there while they are at peace.
    #[serde(default)]
    pub(in crate::sim) passage: bool,
    /// Mutual Protection: the giver defends the receiver. Treaties require it
    /// on both sides or neither.
    #[serde(default)]
    pub(in crate::sim) protection: bool,
    /// Trade Embargo: the giver stops trading with these civilizations.
    #[serde(default)]
    pub(in crate::sim) embargo: Vec<usize>,
    /// Military Alliance: the giver goes to war with these civilizations.
    /// Treaties require the same ones on both sides.
    #[serde(default)]
    pub(in crate::sim) alliances: Vec<usize>,
    /// Civilizations the giver introduces to the receiver.
    #[serde(default)]
    pub(in crate::sim) contacts: Vec<usize>,
    /// Worker units the giver hands over.
    #[serde(default)]
    pub(in crate::sim) workers: Vec<UnitId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreatyOffer {
    #[serde(default)]
    pub vassalage: Option<VassalTerms>,
    pub pact: Option<Pact>,
    // Terms are ordered by player ID.
    pub terms: [Concessions; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VassalKind {
    Voluntary,
    Capitulation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VassalTerms {
    pub master: usize,
    pub kind: VassalKind,
}
