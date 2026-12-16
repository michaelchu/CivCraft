//! Tile extras shared across the simulation: bases, pillage targets and
//! contamination kinds.
//!
//! These are campaign-state vocabulary (tiles, work orders and saves name
//! them), so they sit in `state` below the military and environment rules
//! that act on them. Rule-tied methods stay with those rules, such as
//! `impl Base` in `unit/movement_rules.rs`. Serde derives and variant order
//! are part of the save format.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Base {
    Fort,
    Fortress,
    Airstrip,
    Airbase,
    /// Stands on a Fortress.
    Barricade,
    /// Its owner is in `Simulation::radar_towers`.
    RadarTower,
}

impl Base {
    /// Every base kind, in declaration order.
    pub const ALL: [Self; 6] = [
        Self::Fort,
        Self::Fortress,
        Self::Airstrip,
        Self::Airbase,
        Self::Barricade,
        Self::RadarTower,
    ];
    pub(in crate::sim) const COUNT: usize = Self::ALL.len();

    pub fn name(self) -> &'static str {
        match self {
            Self::Fort => "Fort",
            Self::Fortress => "Fortress",
            Self::Airstrip => "Airstrip",
            Self::Airbase => "Airbase",
            Self::Barricade => "Barricade",
            Self::RadarTower => "Radar Tower",
        }
    }

    /// Whether the tile has a Fortress: a Barricade stands on one.
    pub fn has_fortress(self) -> bool {
        matches!(self, Self::Fortress | Self::Barricade)
    }

    /// Whether this is a Fort, or a Fortress or Barricade built on one.
    pub fn is_fortification(self) -> bool {
        self == Self::Fort || self.has_fortress()
    }

    /// The tile model stores one base even though C2C3's Fortress and Airbase
    /// extras sit on top of Fort and Airstrip, and a Barricade on a Fortress.
    /// Preserve that underlay when the higher extra is pillaged.
    pub(in crate::sim) fn underlying_after_removal(self) -> Option<Self> {
        match self {
            Self::Barricade => Some(Self::Fortress),
            Self::Fortress => Some(Self::Fort),
            Self::Airbase => Some(Self::Airstrip),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PillageTarget {
    Road,
    Railroad,
    Irrigation,
    Farmland,
    Mine,
    OilWell,
    OilPlatform,
    Base(Base),
}

impl PillageTarget {
    pub const ALL: [Self; 7] = [
        Self::Road,
        Self::Railroad,
        Self::Irrigation,
        Self::Farmland,
        Self::Mine,
        Self::OilWell,
        Self::OilPlatform,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Road => "Road",
            Self::Railroad => "Railroad",
            Self::Irrigation => "Irrigation",
            Self::Farmland => "Farmland",
            Self::Mine => "Mine",
            Self::OilWell => "Oil Well",
            Self::OilPlatform => "Oil Platform",
            Self::Base(base) => base.name(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Contamination {
    Pollution,
    Fallout,
    Craters,
}

impl Contamination {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pollution => "pollution",
            Self::Fallout => "fallout",
            Self::Craters => "craters",
        }
    }
}
