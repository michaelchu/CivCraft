//! Tile extras shared across the simulation: bases, pillage targets and
//! contamination kinds.
//!
//! These are campaign-state vocabulary (tiles, work orders and saves name
//! them), so they sit in `state` below the military and environment rules
//! that act on them. Rule-tied methods stay with those rules, such as
//! `impl Base` in `unit/movement_rules.rs`. Serde derives and variant order
//! are part of the save format.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(from = "SavedBase", into = "SavedBase")]
pub enum Base {
    Fort,
    Fortress,
    /// Like the Radar Tower and the Outpost it belongs to whoever built it:
    /// see `Simulation::structures`.
    Airfield,
    /// Stands on a Fortress.
    Barricade,
    RadarTower,
    Outpost,
}

/// How a save names a base. Older games had an Airstrip that became an
/// Airbase; both load as an Airfield.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
enum SavedBase {
    Fort,
    Fortress,
    Airstrip,
    Airbase,
    Barricade,
    RadarTower,
    Outpost,
}

impl From<SavedBase> for Base {
    fn from(saved: SavedBase) -> Self {
        match saved {
            SavedBase::Fort => Self::Fort,
            SavedBase::Fortress => Self::Fortress,
            SavedBase::Airstrip | SavedBase::Airbase => Self::Airfield,
            SavedBase::Barricade => Self::Barricade,
            SavedBase::RadarTower => Self::RadarTower,
            SavedBase::Outpost => Self::Outpost,
        }
    }
}

impl From<Base> for SavedBase {
    fn from(base: Base) -> Self {
        match base {
            Base::Fort => Self::Fort,
            Base::Fortress => Self::Fortress,
            Base::Airfield => Self::Airstrip,
            Base::Barricade => Self::Barricade,
            Base::RadarTower => Self::RadarTower,
            Base::Outpost => Self::Outpost,
        }
    }
}

impl Base {
    /// Every base kind, in declaration order.
    pub const ALL: [Self; 6] = [
        Self::Fort,
        Self::Fortress,
        Self::Airfield,
        Self::Barricade,
        Self::RadarTower,
        Self::Outpost,
    ];
    pub(in crate::sim) const COUNT: usize = Self::ALL.len();

    pub fn name(self) -> &'static str {
        match self {
            Self::Fort => "Fort",
            Self::Fortress => "Fortress",
            Self::Airfield => "Airfield",
            Self::Barricade => "Barricade",
            Self::RadarTower => "Radar Tower",
            Self::Outpost => "Outpost",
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

    /// Whether this belongs to one civilization, recorded in
    /// `Simulation::structures`.
    pub(in crate::sim) fn is_owned_structure(self) -> bool {
        matches!(self, Self::Airfield | Self::RadarTower | Self::Outpost)
    }

    /// The tile model stores one base even though a Fortress stands on a Fort
    /// and a Barricade on a Fortress.
    /// Preserve that underlay when the higher extra is pillaged.
    pub(in crate::sim) fn underlying_after_removal(self) -> Option<Self> {
        match self {
            Self::Barricade => Some(Self::Fortress),
            Self::Fortress => Some(Self::Fort),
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
