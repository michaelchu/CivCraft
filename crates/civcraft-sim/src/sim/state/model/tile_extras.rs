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
            // The Fort went with the other improvements Conquests lacks
            // (2026-12-17); an old save's stands as a Fortress.
            SavedBase::Fort | SavedBase::Fortress => Self::Fortress,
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
    pub const ALL: [Self; 5] = [
        Self::Fortress,
        Self::Airfield,
        Self::Barricade,
        Self::RadarTower,
        Self::Outpost,
    ];
    pub(in crate::sim) const COUNT: usize = Self::ALL.len();

    pub fn name(self) -> &'static str {
        match self {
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

    /// Whether this belongs to one civilization, recorded in
    /// `Simulation::structures`.
    pub(in crate::sim) fn is_owned_structure(self) -> bool {
        matches!(self, Self::Airfield | Self::RadarTower | Self::Outpost)
    }

    /// The tile model stores one base even though a Barricade stands on a
    /// Fortress.
    /// Preserve that underlay when the higher extra is pillaged.
    pub(in crate::sim) fn underlying_after_removal(self) -> Option<Self> {
        match self {
            Self::Barricade => Some(Self::Fortress),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(from = "SavedPillageTarget", into = "SavedPillageTarget")]
pub enum PillageTarget {
    Road,
    Railroad,
    Irrigation,
    Mine,
    Base(Base),
}

/// How a save names a pillage target. Farmland and the oil works are gone and
/// load as the improvement they stood on.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
enum SavedPillageTarget {
    Road,
    Railroad,
    Irrigation,
    Farmland,
    Mine,
    OilWell,
    OilPlatform,
    Base(Base),
}

impl From<SavedPillageTarget> for PillageTarget {
    fn from(saved: SavedPillageTarget) -> Self {
        use SavedPillageTarget as Saved;
        match saved {
            Saved::Road => Self::Road,
            Saved::Railroad => Self::Railroad,
            Saved::Irrigation | Saved::Farmland => Self::Irrigation,
            Saved::Mine | Saved::OilWell | Saved::OilPlatform => Self::Mine,
            Saved::Base(base) => Self::Base(base),
        }
    }
}

impl From<PillageTarget> for SavedPillageTarget {
    fn from(target: PillageTarget) -> Self {
        match target {
            PillageTarget::Road => Self::Road,
            PillageTarget::Railroad => Self::Railroad,
            PillageTarget::Irrigation => Self::Irrigation,
            PillageTarget::Mine => Self::Mine,
            PillageTarget::Base(base) => Self::Base(base),
        }
    }
}

impl PillageTarget {
    pub const ALL: [Self; 4] = [Self::Road, Self::Railroad, Self::Irrigation, Self::Mine];

    pub fn name(self) -> &'static str {
        match self {
            Self::Road => "Road",
            Self::Railroad => "Railroad",
            Self::Irrigation => "Irrigation",
            Self::Mine => "Mine",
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
