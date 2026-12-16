//! Diplomatic vocabulary shared across the simulation: the pact between two
//! civilizations and the kinds of map a treaty can trade.
//!
//! The diplomacy rules in `politics/diplomacy` act on these, but finance,
//! military, movement and unit rules read them too, so they sit in `state`.
//! `Pact`'s serde derive and variant order are part of the save format;
//! `TreatyMap`'s saved bit encoding (`TreatyMap::flag`) stays in diplomacy
//! beside `Concessions`.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Pact {
    #[default]
    War,
    Peace,
}

impl Pact {
    pub fn name(self) -> &'static str {
        match self {
            Self::War => "War",
            Self::Peace => "Peace",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreatyMap {
    World,
    /// Only the tiles inside the giver's borders (Civ III's territory map).
    Territory,
}

impl TreatyMap {
    pub const ALL: [Self; 2] = [Self::World, Self::Territory];

    /// Whether `giver` can pass on what it knows of this tile in the map.
    pub fn includes(self, tile: &super::terrain::Tile, giver: usize) -> bool {
        match self {
            Self::World => true,
            Self::Territory => tile.owner == Some(giver),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::World => "World map",
            Self::Territory => "Territory map",
        }
    }
}

/// How a leader feels about another nation, from its side of the
/// relationship, in the buckets Civ III's diplomacy screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attitude {
    Furious,
    Annoyed,
    Cautious,
    Polite,
    Gracious,
}

impl Attitude {
    /// The bucket for their side of the relationship, in tenths of attitude points.
    pub fn from_love(love: i32) -> Self {
        match love {
            ..-500 => Self::Furious,
            -500..-100 => Self::Annoyed,
            -100..=100 => Self::Cautious,
            101..=500 => Self::Polite,
            _ => Self::Gracious,
        }
    }
}
