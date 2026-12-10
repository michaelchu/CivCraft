//! Facts about unit types, read from the native unit rules.
//!
//! Static per-`UnitKind` lookups with no simulation state. They sit in
//! `state` so unit models can use them without reaching up into
//! `unit/action_rules`, which re-exports them for its rule callers (B5).

use crate::rules::unit_capabilities::{Capability, UnitClassFlag};
use crate::sim::UnitKind;

/// Derived view of native PRTO capabilities for the requirement evaluator.
pub(in crate::sim) fn native_unit_capabilities(
    unit: UnitKind,
) -> Option<&'static crate::sim::native_unit_rules::UnitCapabilities> {
    Some(crate::sim::native_unit_rules::get(unit))
}

pub(crate) fn unit_has_role(unit: UnitKind, role: &str) -> bool {
    crate::sim::native_unit_rules::has_role(unit, role)
}

/// Use the same Conquests shield cost for AI valuation and unit production.
pub(crate) fn unit_build_cost(unit: UnitKind) -> i32 {
    unit.stats().cost
}

/// Resolve the native unit rule's class while retaining the legacy helper name
/// used by callers during the migration.
pub(crate) fn unit_class_rule_name(unit: UnitKind) -> Option<&'static str> {
    native_unit_capabilities(unit).map(|native| native.unit_class.as_str())
}

/// Civ III PRTO supplies no per-target Freeciv combat-bonus table.
///
/// Reads Freeciv-style unit combat bonuses.
pub(crate) fn unit_combat_bonuses(
    _unit: UnitKind,
) -> Option<Vec<crate::rules::engine_rules::UnitCombatBonus>> {
    Some(Vec::new())
}

/// The retained flight planner uses a one-turn mission budget for aircraft.
/// This is engine state, not a second unit statistic or operational range.
///
/// Reads the Freeciv unit fuel value.
pub(crate) fn unit_type_fuel_capacity(unit: UnitKind) -> Option<u8> {
    Some(u8::from(unit.is_air_type()))
}

/// Reads Freeciv-style transport defense rules.
pub(crate) fn unit_transport_defense(
    _unit: UnitKind,
) -> Option<crate::rules::engine_rules::TransportDefense> {
    Some(crate::rules::engine_rules::TransportDefense::Alight)
}

/// Reads the Freeciv paratroopers range.
pub(crate) fn unit_paratroopers_range(unit: UnitKind) -> Option<i32> {
    let rule = unit.conquests_rule();
    rule.has_capability(Capability::Paradrop)
        .then_some(rule.operational_range)
}

/// The retained suicide-action engine consumes the native missile's bombard
/// strength. This does not claim that its combat algorithm matches Civ III bombardment.
///
/// Follows Freeciv's missile attack strength.
pub(crate) fn missile_attack_strength(unit: UnitKind) -> Option<i32> {
    (unit == UnitKind::CruiseMissile).then_some(unit.conquests_rule().bombard_strength)
}

/// Resolve a C2C3 per-unit flag through explicit identity bindings. Returns
/// `Some(false)` for a roster ID in the audited no-type-flag ledger and
/// `None` when the ID or selected unit record has no declared binding.
pub(crate) fn unit_type_flag(unit: UnitKind, flag: &str) -> Option<bool> {
    unit.conquests_id()?;
    Some(native_unit_capabilities(unit).is_some_and(|native| {
        native
            .flags
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(flag))
    }))
}

/// Resolve whether a selected C2C3 unit record can attack a defender's class.
/// Freeciv targets every reachable unit class by default and only requires an
/// explicit `targets` entry for classes marked `Unreachable`.
pub(crate) fn unit_can_target_class(attacker: UnitKind, defender: UnitKind) -> Option<bool> {
    let target_is_air = defender.is_air_type();
    Some(
        !target_is_air
            || attacker
                .conquests_rule()
                .has_capability(Capability::AttackAir),
    )
}

/// Resolve one selected C2C3 class flag through the Civ III unit-class
/// crosswalk. Callers receive `None` when the runtime identity has no explicit
/// class mapping or the selected ruleset omits the mapped record.
pub(crate) fn unit_has_class_flag(unit: UnitKind, flag: UnitClassFlag) -> Option<bool> {
    Some(native_unit_capabilities(unit)?.has_class_flag(flag))
}

/// [`unit_has_class_flag`] by ruleset spelling, matched case-insensitively. A
/// name outside the class flag vocabulary is a flag no unit carries.
pub(crate) fn unit_class_flag(unit: UnitKind, flag: &str) -> Option<bool> {
    let native = native_unit_capabilities(unit)?;
    Some(UnitClassFlag::from_name(flag).is_some_and(|flag| native.has_class_flag(flag)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_valuation_uses_conquests_production_costs() {
        for unit in UnitKind::all() {
            let source = crate::rules::native::units()
                .units
                .iter()
                .find(|record| Some(record.id.as_str()) == unit.conquests_id())
                .expect("Conquests unit record");
            assert_eq!(
                unit_build_cost(unit),
                source.cost_shields,
                "{}",
                unit.name()
            );
            assert_eq!(
                crate::sim::Production::Unit(unit).cost(),
                source.cost_shields
            );
        }
        // The removed C2C3 economics binding priced a Worker at 20 shields.
        assert_eq!(unit_build_cost(UnitKind::Worker), 10);
    }

    #[test]
    fn retained_nuclear_units_map_the_selected_nuclear_flag_explicitly() {
        assert_eq!(unit_type_flag(UnitKind::ICBM, "Nuclear"), Some(true));
        assert_eq!(
            unit_type_flag(UnitKind::TacticalNuke, "Nuclear"),
            Some(true)
        );
        assert_ne!(
            unit_type_flag(UnitKind::CruiseMissile, "Nuclear"),
            Some(true)
        );
    }

    #[test]
    fn native_capabilities_cover_every_source_identity() {
        for kind in UnitKind::all() {
            let native = native_unit_capabilities(kind).unwrap();
            assert_eq!(Some(native.id), kind.conquests_id());
        }
        assert_eq!(unit_type_flag(UnitKind::Guerilla, "IgZOC"), Some(false));
        assert_eq!(unit_type_flag(UnitKind::Leader, "GameLoss"), Some(false));
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn selected_military_roles_use_explicit_native_archetype_bindings() {
        assert!(unit_has_role(UnitKind::Warrior, "DefendOk"));
        assert!(unit_has_role(UnitKind::Spearman, "DefendGood"));
        assert!(unit_has_role(UnitKind::Musketman, "DefendGood"));
        assert!(unit_has_role(UnitKind::MechInfantry, "DefendGood"));
        assert!(unit_has_role(UnitKind::Horseman, "Hunter"));
        assert!(!unit_has_role(UnitKind::Curragh, "Ferryboat"));
        assert!(!unit_has_role(UnitKind::Dromon, "BarbarianBoat"));
        assert!(!unit_has_role(UnitKind::Army, "DefendGood"));
    }

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn combat_target_classes_follow_selected_ruleset_rules() {
        assert_eq!(
            unit_can_target_class(UnitKind::Warrior, UnitKind::Worker),
            Some(true)
        );
        assert_eq!(
            unit_can_target_class(UnitKind::Warrior, UnitKind::Fighter),
            Some(false)
        );
        assert_eq!(
            unit_can_target_class(UnitKind::Fighter, UnitKind::Fighter),
            Some(true)
        );
        assert_eq!(
            unit_can_target_class(UnitKind::Fighter, UnitKind::Warrior),
            Some(true)
        );
        assert_eq!(
            unit_class_flag(UnitKind::Fighter, "Unreachable"),
            Some(true)
        );
        assert_eq!(
            unit_class_flag(UnitKind::Warrior, "AttackNonNative"),
            Some(false)
        );
        assert_eq!(unit_class_flag(UnitKind::Fighter, "aerial"), Some(true));
        assert_eq!(unit_class_flag(UnitKind::Fighter, "Flying"), Some(false));
        assert_eq!(
            unit_has_class_flag(UnitKind::CruiseMissile, UnitClassFlag::Missile),
            Some(true)
        );
    }
}
