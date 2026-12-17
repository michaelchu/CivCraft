//! What scenarios and the headless runner import from the simulation.
//!
//! The scenario catalog and the headless runner reach the simulation only
//! through this module: the campaign itself, the observation and trace
//! streams they report from, and — with the `scenarios` feature — the
//! [`drive::Drive`] trait and the fixtures scenarios stage campaigns with.
//! The feature gates for that surface live here rather than at the crate root.

pub use super::{
    BARBARIANS, City, CityGovernor, CityId, Command, Concessions, Government, GovernorSettings,
    HUMAN, MoveResult, Pact, Production, Simulation, TradeShare, TreatyOffer, Unit, UnitId,
    UnitKind, UnitOrder, UnitState, VictoryKind, lifecycle, military_observation, observation,
    research_observation, trace,
};
pub use super::{
    turn::InterturnMode,
    turnless::{TurnlessDelivery, TurnlessMessage, TurnlessSpeed, TurnlessStatus},
};
pub use crate::sim::economy::{EconomicRates, TradeAllocation};
pub use crate::sim::{DealId, PlayerSlot};

#[cfg(any(test, feature = "scenarios"))]
pub use super::advisors::AiBuildChoice;
#[cfg(any(test, feature = "scenarios"))]
pub use super::diplomacy::VassalKind;

/// Scenario-only mutation of a campaign; see [`Drive`](drive::Drive).
#[cfg(any(test, feature = "scenarios"))]
pub mod drive {
    pub use crate::sim::drive::*;
}

/// Campaign builders shared by scenarios and tests.
#[cfg(any(test, feature = "scenarios"))]
pub mod fixtures {
    pub use crate::sim::fixtures::*;
}
