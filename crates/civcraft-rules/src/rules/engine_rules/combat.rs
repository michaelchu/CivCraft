//! Typed selected-ruleset combat settings.

/// Selected-ruleset policy for defending while carried by a transporter.
#[allow(
    dead_code,
    reason = "complete Freeciv option set; the campaign selects a subset"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportDefense {
    Blocked,
    Alight,
    Always,
}

/// Combat parameters and game settings that affect Freeciv's military rules.
/// Every field is read from the selected C2C3 derivative; `killstack` and
/// `killcitizen` were not written there upstream, so CivCraft records the
/// pinned engine defaults explicitly in its `[settings]` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombatRulesetSettings {
    pub tired_attack: bool,
    pub only_killing_makes_veteran: bool,
    pub only_real_fight_makes_veteran: bool,
    pub combat_odds_scaled_veterancy: bool,
    pub low_firepower_badwallattacker: i32,
    pub low_firepower_pearl_harbor: i32,
    pub low_firepower_combat_bonus: i32,
    pub low_firepower_nonnat_bombard: i32,
    pub nuke_pop_loss_pct: i32,
    pub nuke_defender_survival_chance_pct: i32,
    pub killstack: bool,
    pub killcitizen: bool,
    pub unreachable_protects: bool,
    pub occupychance: i32,
    pub savepalace: bool,
    pub homecaughtunits: bool,
}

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
