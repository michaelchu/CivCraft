//! Campaign bombardment defenses.

/// The strengths bombardment is measured against besides those of units. Every
/// value is a conquests.biq field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BombardDefense {
    /// RULE `buildingDefensiveBonus`: base defense of a building, and of a
    /// tile improvement outside a city.
    pub building: i32,
    /// RULE `citizenDefensiveBonus`: base defense of a citizen.
    pub citizen: i32,
    /// BLDG Walls `bombardDefence` (Civilopedia BLDG_Walls: "a land
    /// bombardment defense of eight").
    pub walls: i32,
    /// BLDG Coastal Fortress `navalBombardDefence` (Civilopedia
    /// BLDG_Coastal_Fortress: "a naval bombardment defense of eight").
    pub coastal_fortress_naval: i32,
    /// BLDG Coastal Fortress `navalPower`: the strength of its shot at a
    /// passing ship.
    pub coastal_fortress_shot: i32,
}

impl BombardDefense {
    pub const CAMPAIGN: Self = Self {
        building: 16,
        citizen: 16,
        walls: 8,
        coastal_fortress_naval: 8,
        coastal_fortress_shot: 8,
    };
}
