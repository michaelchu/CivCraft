//! Campaign settings shared across the simulation: how a game ended and the
//! citizen governor's weights.
//!
//! Politics, finance and urban rules all read these, so they sit in `state`.
//! The serde derives and variant/field order are part of the save format.

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum VictoryKind {
    Conquest,
    Domination,
    Culture,
    Diplomatic,
    Space,
    /// The turns ran out.
    Score,
    /// We gave up.
    Retired,
    /// We were wiped off the map.
    Elimination,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GovernorSettings {
    // Serialized surplus columns: food, shields, trade, gold, luxury, science.
    pub minimum: [i32; 6],
    pub weight: [i32; 6],
    pub celebration_weight: i32,
    pub require_celebration: bool,
    pub fastest_growth: bool,
}

impl GovernorSettings {
    /// A new town protects food and production. Treasury upkeep is empire-wide.
    /// Value spendable commerce once, after the player's rate split.
    pub const FOUNDING: Self = Self {
        minimum: [0, 0, 0, -20, 0, 0],
        weight: [4, 16, 0, 1, 1, 1],
        celebration_weight: 16,
        require_celebration: false,
        fastest_growth: false,
    };

    pub(in crate::sim) fn valid(self) -> bool {
        self.minimum.iter().all(|value| (-20..=20).contains(value))
            && self.weight.iter().all(|value| (0..=25).contains(value))
            && (0..=50).contains(&self.celebration_weight)
    }
}

impl Default for GovernorSettings {
    fn default() -> Self {
        Self {
            minimum: [0; 6],
            weight: [1; 6],
            celebration_weight: 1,
            require_celebration: false,
            fastest_growth: false,
        }
    }
}
