//! Typed selected-ruleset combat settings.

/// C2C3 combat-bonus operations supported by Freeciv's combat calculations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatBonusKind {
    DefenseMultiplier,
    DefenseMultiplierPct,
    DefenseDivider,
    DefenseDividerPct,
    LowFirepower,
}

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

/// A unit's bonus against a target unit-type flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitCombatBonus {
    pub flag: String,
    pub kind: CombatBonusKind,
    pub value: i32,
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
    pub damage_reduces_bombard_rate: bool,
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
    pub razechance: i32,
    pub savepalace: bool,
    pub homecaughtunits: bool,
}

/// Civ III Conquests bombardment defence (AGENTS.md recorded exception
/// "Bombardment defence"). Every value is a conquests.biq field; how they
/// compose is the recorded community model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BombardDefense {
    /// RULE `buildingDefensiveBonus`: base defence of a building, and of a
    /// terrain improvement outside a city.
    pub building: i32,
    /// RULE `citizenDefensiveBonus`: base defence of a citizen.
    pub citizen: i32,
    /// RULE `townDefenceBonus`, `cityDefenceBonus`, `metropolisDefenceBonus`
    /// (percent), by city size step.
    pub town_pct: i32,
    pub city_pct: i32,
    pub metropolis_pct: i32,
    /// RULE `riverDefensiveBonus` (percent), part of the tile's terrain
    /// defence.
    pub river_pct: i32,
    /// BLDG Walls `bombardDefence` (Civilopedia BLDG_Walls: "a land
    /// bombardment defense of eight"). Walls are a separate target in towns.
    pub walls: i32,
    /// BLDG Coastal Fortress `navalBombardDefence` (Civilopedia
    /// BLDG_Coastal_Fortress: "a naval bombardment defense of eight").
    pub coastal_fortress_naval: i32,
}

impl BombardDefense {
    pub const CAMPAIGN: Self = Self {
        building: 16,
        citizen: 16,
        town_pct: 0,
        city_pct: 50,
        metropolis_pct: 100,
        river_pct: 25,
        walls: 8,
        coastal_fortress_naval: 8,
    };

    /// `base` × (1 + terrain defence + city-size defence), all percentages,
    /// in integer arithmetic.
    pub fn scaled(base: i32, terrain_pct: i32, size_pct: i32) -> i32 {
        base * (100 + terrain_pct + size_pct) / 100
    }
}
