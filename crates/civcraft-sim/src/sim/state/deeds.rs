//! What a nation remembers about another (DIP-06): Civ III's numbers r0 to
//! r18 (`Leader+0x1b0`). `politics/diplomacy/record.rs` keeps them.

use serde::{Deserialize, Serialize};
use std::ops::{Index, IndexMut};

/// The numbers, in Civ III's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum Deed {
    DeclaredWar,
    /// Deals broken that still owed something, inside their 20 turns.
    BrokeDeal,
    /// Made a separate peace while bound to us.
    DesertedUs,
    /// Declared war with units already inside our borders.
    StruckFromInside,
    SpyCaught,
    Attacked,
    /// Demanded something of us.
    Demanded,
    GaveIn,
    RefusedDemand,
    /// Gold value of its gifts.
    Gifts,
    Traded,
    NukedUs,
    NukedOthers,
    Damage,
    DamageThisTurn,
    /// Did not take our city that wanted to join it.
    DeclinedCity,
    RazedCity,
    KilledCitizens,
    OrderedOut,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::sim) struct Record(pub(in crate::sim) [i32; 19]);

impl Index<Deed> for Record {
    type Output = i32;
    fn index(&self, deed: Deed) -> &i32 {
        &self.0[deed as usize]
    }
}

impl IndexMut<Deed> for Record {
    fn index_mut(&mut self, deed: Deed) -> &mut i32 {
        &mut self.0[deed as usize]
    }
}
