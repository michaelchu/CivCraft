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
    // Freeciv output order: food, shields, trade, gold, luxury, science.
    pub minimum: [i32; 6],
    pub weight: [i32; 6],
    pub celebration_weight: i32,
    pub require_celebration: bool,
    pub fastest_growth: bool,
}

impl GovernorSettings {
    pub(in crate::sim) const FOUNDING: Self = Self::preset(0, 0, [10, 5, 0, 4, 0, 4], 25);

    pub const PRESETS: [(&'static str, Self); 5] = [
        ("Very happy", Self::FOUNDING),
        ("Food", Self::preset(-20, 0, [25, 5, 0, 4, 0, 4], 0)),
        ("Production", Self::preset(0, -20, [10, 25, 0, 4, 0, 4], 0)),
        ("Gold", Self::preset(0, 0, [10, 5, 0, 25, 0, 4], 0)),
        ("Science", Self::preset(0, 0, [10, 5, 0, 4, 0, 25], 0)),
    ];

    const fn preset(food: i32, shields: i32, weight: [i32; 6], celebration_weight: i32) -> Self {
        Self {
            minimum: [food, shields, 0, -20, 0, 0],
            weight,
            celebration_weight,
            require_celebration: false,
            fastest_growth: false,
        }
    }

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

pub(in crate::sim) fn years_for_turn(turn: i32) -> i32 {
    match turn {
        ..=25 => 50,
        26..=50 => 40,
        51..=90 => 25,
        91..=140 => 20,
        141..=240 => 10,
        241..=340 => 5,
        341..=440 => 2,
        _ => 1,
    }
}
