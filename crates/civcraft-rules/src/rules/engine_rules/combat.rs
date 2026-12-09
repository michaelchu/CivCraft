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
