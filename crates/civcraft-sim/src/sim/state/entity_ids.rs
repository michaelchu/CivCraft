//! Typed persistent identifiers for units and cities (AD-5).
//!
//! Unit and city ids were raw `u32`, so one could be passed where the other
//! was expected without a compile error. These newtypes now run through the
//! whole campaign: `Command`, the client read facade, the model (`Unit.id`,
//! `Unit.transport`, `Unit.home_city`, `City.id`, `Tile.border_city`), the
//! `Ids` allocator, the entity index, AI memory, observation records and the
//! save schema. Deal ids use the same transparent representation.
//!
//! Both types are `#[serde(transparent)]`, order and hash exactly like their
//! raw value, and deliberately have no `From`/`Into`/`PartialEq<u32>` impls:
//! every crossing to or from a raw id is an explicit `::new` or `.get()`, so
//! a search for those calls measures how much raw boundary is left.

use std::fmt;

/// The persistent identifier of a unit. Never reused within a campaign.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct UnitId(u32);

impl UnitId {
    /// The id advisors give hypothetical (never spawned) units. The allocator
    /// starts at 1, so no live unit ever holds it.
    pub const VIRTUAL: Self = Self(0);
    /// The other id some advisors give hypothetical units. The counter would
    /// have to wrap to issue it.
    pub const VIRTUAL_MAX: Self = Self(u32::MAX);

    /// Wraps a raw unit id, for ids read from outside the model (tests,
    /// scenario fixtures, external tools).
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// The raw number, for arithmetic and for formats that need one.
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for UnitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// The persistent identifier of a city. Never reused within a campaign.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct CityId(u32);

impl CityId {
    /// The id site evaluation gives a hypothetical (never founded) city. The
    /// counter would have to wrap to issue it.
    pub const VIRTUAL_MAX: Self = Self(u32::MAX);

    /// Wraps a raw city id, for ids read from outside the model (tests,
    /// scenario fixtures, external tools).
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// The raw number, for arithmetic and for formats that need one.
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for CityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// Identity of an ongoing agreement. Zero is reserved for proposals.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(transparent)]
pub struct DealId(u32);

impl DealId {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for DealId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A player roster index, including non-civilization slots. Authority to
/// act and visibility are separate checks. Revalidate across campaigns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerSlot(usize);

impl crate::sim::Simulation {
    /// Only the live campaign can establish that an index is in its roster.
    pub(in crate::sim) fn player_slot(&self, index: usize) -> Option<PlayerSlot> {
        self.players.get(index).map(|_| PlayerSlot(index))
    }
}

impl PlayerSlot {
    pub const fn index(self) -> usize {
        self.0
    }
}

#[cfg(test)]
mod tests {
    //! These lock the encoding saves and caches rely on: the ids sit in saved
    //! structs and hashed maps, so any drift from `u32` would change save
    //! bytes or iteration order.

    use super::{CityId, DealId, UnitId};
    use crate::sim::fast_hash::FastHasher;
    use std::collections::BTreeMap;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    #[test]
    fn deal_id_matches_raw_save_and_report_values() {
        for raw in [0, 1, u32::MAX] {
            let bytes = bincode::serialize(&raw).unwrap();
            let id: DealId = bincode::deserialize(&bytes).unwrap();
            assert_eq!(id.get(), raw);
            assert_eq!(bincode::serialize(&id).unwrap(), bytes);
            assert_eq!(
                serde_json::to_value(id).unwrap(),
                serde_json::to_value(raw).unwrap()
            );
        }
    }

    #[test]
    fn bincode_encoding_matches_u32() {
        let same = |typed: Vec<u8>, raw: Vec<u8>| assert_eq!(typed, raw);
        same(
            bincode::serialize(&UnitId::new(7)).unwrap(),
            bincode::serialize(&7u32).unwrap(),
        );
        same(
            bincode::serialize(&Some(CityId::new(9))).unwrap(),
            bincode::serialize(&Some(9u32)).unwrap(),
        );
        same(
            bincode::serialize(&None::<CityId>).unwrap(),
            bincode::serialize(&None::<u32>).unwrap(),
        );
        let typed: BTreeMap<UnitId, i32> = [(UnitId::new(3), -1), (UnitId::new(1), 4)].into();
        let raw: BTreeMap<u32, i32> = [(3, -1), (1, 4)].into();
        same(
            bincode::serialize(&typed).unwrap(),
            bincode::serialize(&raw).unwrap(),
        );
        let back: UnitId = bincode::deserialize(&bincode::serialize(&42u32).unwrap()).unwrap();
        assert_eq!(back, UnitId::new(42));
    }

    #[test]
    fn json_encoding_matches_u32() {
        assert_eq!(
            serde_json::to_string(&UnitId::new(7)).unwrap(),
            serde_json::to_string(&7u32).unwrap()
        );
        assert_eq!(
            serde_json::to_string(&Some(CityId::new(9))).unwrap(),
            serde_json::to_string(&Some(9u32)).unwrap()
        );
        let typed: BTreeMap<CityId, i32> = [(CityId::new(12), 5), (CityId::new(2), 6)].into();
        let raw: BTreeMap<u32, i32> = [(12, 5), (2, 6)].into();
        let typed_json = serde_json::to_string(&typed).unwrap();
        assert_eq!(typed_json, serde_json::to_string(&raw).unwrap());
        let back: BTreeMap<CityId, i32> = serde_json::from_str(&typed_json).unwrap();
        assert_eq!(back, typed);
    }

    #[test]
    fn ordering_matches_u32() {
        let raw = [9u32, 0, 4_000_000_000, 3, 3, 17];
        let mut typed: Vec<UnitId> = raw.iter().copied().map(UnitId::new).collect();
        let mut sorted = raw.to_vec();
        typed.sort();
        sorted.sort();
        assert_eq!(
            typed.into_iter().map(UnitId::get).collect::<Vec<_>>(),
            sorted
        );
        let mut cities: Vec<CityId> = raw.iter().copied().map(CityId::new).collect();
        cities.sort();
        assert_eq!(
            cities.into_iter().map(CityId::get).collect::<Vec<_>>(),
            sorted
        );
    }

    fn hash_with<H: Hasher + Default>(value: impl Hash) -> u64 {
        let mut hasher = H::default();
        value.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn hashing_matches_u32() {
        for raw in [0u32, 1, 77, u32::MAX] {
            assert_eq!(
                hash_with::<FastHasher>(UnitId::new(raw)),
                hash_with::<FastHasher>(raw)
            );
            assert_eq!(
                hash_with::<FastHasher>(CityId::new(raw)),
                hash_with::<FastHasher>(raw)
            );
            assert_eq!(
                hash_with::<DefaultHasher>(UnitId::new(raw)),
                hash_with::<DefaultHasher>(raw)
            );
            assert_eq!(
                hash_with::<DefaultHasher>(CityId::new(raw)),
                hash_with::<DefaultHasher>(raw)
            );
        }
    }

    #[test]
    fn display_prints_the_raw_number() {
        assert_eq!(UnitId::new(31).to_string(), "31");
        assert_eq!(CityId::new(5).to_string(), "5");
    }
}
