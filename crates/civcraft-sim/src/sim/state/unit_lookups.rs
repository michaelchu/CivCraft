//! Facts about unit types, read from the native unit rules.
//!
//! Static per-`UnitKind` lookups with no simulation state. They sit in
//! `state` so unit models can use them without reaching up into
//! `unit/action_rules`, which re-exports them for its rule callers (B5).

use crate::rules::unit_capabilities::Capability;
#[cfg(test)]
use crate::rules::unit_capabilities::UnitClassFlag;
use crate::sim::UnitKind;

#[cfg(test)]
pub(in crate::sim) fn native_unit_capabilities(
    unit: UnitKind,
) -> Option<&'static crate::sim::native_unit_rules::UnitCapabilities> {
    Some(crate::sim::native_unit_rules::get(unit))
}

#[cfg(test)]
pub(crate) fn unit_has_role(unit: UnitKind, role: &str) -> bool {
    crate::sim::native_unit_rules::has_role(unit, role)
}

/// Paradrop range comes from the campaign unit catalog.
pub(crate) fn unit_paratroopers_range(unit: UnitKind) -> Option<i32> {
    let rule = unit.conquests_rule();
    rule.has_capability(Capability::Paradrop)
        .then_some(rule.operational_range)
}

/// The retained suicide-action engine consumes the native missile's bombard
/// strength. This does not claim that its combat algorithm matches Civ III bombardment.
pub(crate) fn missile_attack_strength(unit: UnitKind) -> Option<i32> {
    (unit == UnitKind::CruiseMissile).then_some(unit.conquests_rule().bombard_strength)
}

/// Match a flag on a unit in the campaign roster.
#[cfg(test)]
pub(crate) fn unit_type_flag(unit: UnitKind, flag: &str) -> Option<bool> {
    unit.conquests_id()?;
    Some(native_unit_capabilities(unit).is_some_and(|native| {
        native
            .flags
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(flag))
    }))
}

/// Evaluate a class flag from the campaign capability table.
#[cfg(test)]
pub(crate) fn unit_has_class_flag(unit: UnitKind, flag: UnitClassFlag) -> Option<bool> {
    Some(native_unit_capabilities(unit)?.has_class_flag(flag))
}

/// [`unit_has_class_flag`] by ruleset spelling, matched case-insensitively. A
/// name outside the class flag vocabulary is a flag no unit carries.
#[cfg(test)]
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
            assert_eq!(unit.stats().cost, source.cost_shields, "{}", unit.name());
            assert_eq!(
                crate::sim::Production::Unit(unit).cost(),
                source.cost_shields
            );
        }
        assert_eq!(UnitKind::Worker.stats().cost, 10);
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
        assert_eq!(unit_type_flag(UnitKind::Leader, "GameLoss"), Some(false));
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn selected_military_roles_use_explicit_native_archetype_bindings() {
        assert!(unit_has_role(UnitKind::Warrior, "DefendOk"));
        assert!(unit_has_role(UnitKind::Spearman, "DefendGood"));
        assert!(unit_has_role(UnitKind::Musketman, "DefendGood"));
        assert!(unit_has_role(UnitKind::MechInfantry, "DefendGood"));
        assert!(
            UnitKind::Horseman
                .has_ai_strategy(crate::sim::unit_catalog_data::UnitAiStrategy::Offense)
        );
        assert!(!unit_has_role(UnitKind::Curragh, "Ferryboat"));
        assert!(!unit_has_role(UnitKind::Dromon, "BarbarianBoat"));
        assert!(!unit_has_role(UnitKind::Army, "DefendGood"));
    }

    #[test]
    fn combat_target_class_flags_follow_the_campaign_catalog() {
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
