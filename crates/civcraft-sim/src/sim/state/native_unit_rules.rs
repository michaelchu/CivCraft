//! Derived capabilities of native Conquests units. No foreign unit identities
//! or parallel stat catalog participate in this view. Unit type flags are
//! strings, the vocabulary of the retained generic requirement evaluator;
//! class flags are a typed set whose names ruleset requirements resolve to.
use super::unit_catalog::{UnitAiStrategy, UnitClass, UnitFlag};
use crate::rules::unit_capabilities::{Capability, UnitClassFlag, UnitClassFlagSet};
use crate::sim::UnitKind;
use std::sync::OnceLock;

pub(in crate::sim) struct UnitCapabilities {
    pub(in crate::sim) id: &'static str,
    pub(in crate::sim) unit_class: String,
    pub(in crate::sim) flags: Vec<String>,
    pub(in crate::sim) class_flags: UnitClassFlagSet,
    // Precomputed O(1) flags matching `unit_lookups::unit_type_flag` for hot paths.
    pub(in crate::sim) ignores_terrain: bool,
    pub(in crate::sim) coast_strict: bool,
    pub(in crate::sim) has_no_zoc: bool,
    pub(in crate::sim) ignores_zoc: bool,
    pub(in crate::sim) unique: bool,
    pub(in crate::sim) flagless: bool,
    pub(in crate::sim) game_loss: bool,
    #[allow(
        dead_code,
        reason = "Freeciv firepower flags unused under Civ III combat"
    )]
    pub(in crate::sim) city_buster: bool,
    #[allow(
        dead_code,
        reason = "Freeciv firepower flags unused under Civ III combat"
    )]
    pub(in crate::sim) bad_wall_attacker: bool,
    #[allow(
        dead_code,
        reason = "Freeciv firepower flags unused under Civ III combat"
    )]
    pub(in crate::sim) bad_city_defender: bool,
    pub(in crate::sim) only_native_attack: bool,
    pub(in crate::sim) never_protects: bool,
    pub(in crate::sim) coast: bool,
    pub(in crate::sim) one_attack: bool,
}

impl UnitCapabilities {
    pub(in crate::sim) fn has_class_flag(&self, flag: UnitClassFlag) -> bool {
        self.class_flags.contains(flag)
    }
}

/// Freeciv `common/movement.c::can_attack_non_native_hard_reqs`: the class
/// has `AttackNonNative` and the type lacks `Only_Native_Attack`. The combat
/// executor (`physical_attack_result`) and every AI/PF attack prediction read
/// this one definition.
pub(in crate::sim) fn can_attack_non_native_hard_reqs(kind: UnitKind) -> bool {
    let capabilities = get(kind);
    capabilities.has_class_flag(UnitClassFlag::AttackNonNative) && !capabilities.only_native_attack
}

/// Freeciv `can_attack_non_native`: the hard requirements plus an attack
/// action. CivCraft's Attack action needs attack strength (the move executor
/// refuses `unit_attack_strength <= 0`), so a zero-attack Carrier cannot
/// shore-attack even though its class may.
pub(in crate::sim) fn can_attack_non_native(kind: UnitKind) -> bool {
    can_attack_non_native_hard_reqs(kind) && kind.attack_strength() > 0
}

pub(in crate::sim) fn get(kind: UnitKind) -> &'static UnitCapabilities {
    static RULES: OnceLock<Vec<UnitCapabilities>> = OnceLock::new();
    let table = RULES.get_or_init(|| UnitKind::all().map(derive).collect());
    &table[kind.index()]
}

fn derive(kind: UnitKind) -> UnitCapabilities {
    let rule = kind.conquests_rule();
    let metadata = kind.metadata();
    let class = metadata.class;
    let mut flags = Vec::new();
    for flag in [
        UnitFlag::Workers,
        UnitFlag::NonMil,
        UnitFlag::NoVeteran,
        UnitFlag::NoBuild,
        UnitFlag::Cities,
        UnitFlag::Marines,
        UnitFlag::Submarine,
        UnitFlag::Nuclear,
        UnitFlag::OneAttack,
        UnitFlag::Bombarder,
        UnitFlag::Fortress,
        UnitFlag::Capturer,
        UnitFlag::Capturable,
        UnitFlag::GameLoss,
        UnitFlag::AirAttacker,
        UnitFlag::IgTer,
        UnitFlag::HasNoZOC,
        UnitFlag::AddToCity,
    ] {
        if kind.has_flag(flag) {
            flags.push(format!("{flag:?}"));
        }
    }
    // Unique-unit civilization availability does not mean “one instance only”.
    for (name, enabled) in [
        (
            "Flagless",
            rule.has_capability(Capability::HiddenNationality),
        ),
        (
            "Coast",
            rule.has_capability(Capability::SinksInSea)
                || rule.has_capability(Capability::SinksInOcean),
        ),
        ("Paratroopers", rule.has_capability(Capability::Paradrop)),
        ("Cant_Fortify", kind.has_flag(UnitFlag::CantFortify)),
        // Freeciv civ2civ3 `units.ruleset` [unit_submarine] flags
        // "Only_Native_Attack": the Submarine cannot attack a non-native
        // (land) tile. Conquests PRTO has no such field, so the Freeciv rule
        // stands (AGENTS.md authority order 3). The Nuclear Submarine has no
        // civ2civ3 counterpart and keeps ordinary Sea-class shore attacks.
        ("Only_Native_Attack", kind == UnitKind::Submarine),
    ] {
        if enabled {
            flags.push(name.to_owned());
        }
    }
    let ground = class.is_ground();
    let aerial = kind.is_air_type();
    let class_flags = [
        (UnitClassFlag::Ground, ground),
        (UnitClassFlag::TerrainSpeed, ground),
        (UnitClassFlag::TerrainDefense, ground),
        (UnitClassFlag::ZOC, ground),
        (UnitClassFlag::CanFortify, rule.can_fortify()),
        (UnitClassFlag::CanPillage, ground && rule.attack > 0),
        (UnitClassFlag::CanOccupyCity, rule.can_occupy_city()),
        (UnitClassFlag::BuildAnywhere, ground),
        (UnitClassFlag::Barracks, class.has_barracks()),
        (
            UnitClassFlag::Airliftable,
            rule.has_capability(Capability::Airlift),
        ),
        (UnitClassFlag::Aerial, aerial),
        (UnitClassFlag::Missile, class == UnitClass::Missile),
        (UnitClassFlag::Unreachable, class.is_unreachable()),
        (UnitClassFlag::NonNatBombardTgt, ground),
        (UnitClassFlag::AttackNonNative, rule.unit_type == 1),
        (UnitClassFlag::AttFromNonNative, rule.unit_type == 1),
        (
            UnitClassFlag::DoesntOccupyTile,
            aerial || (rule.attack == 0 && kind != UnitKind::Army),
        ),
    ]
    .into_iter()
    .filter_map(|(flag, enabled)| enabled.then_some(flag))
    .collect();
    let has = |flag_name: &str| {
        flags
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(flag_name))
    };
    let ignores_terrain = has("IgTer");
    let coast_strict = has("CoastStrict");
    let has_no_zoc = has("HasNoZOC");
    let ignores_zoc = has("IgZOC");
    let unique = has("Unique");
    let flagless = has("Flagless");
    let game_loss = has("GameLoss");
    let city_buster = has("CityBuster");
    let bad_wall_attacker = has("BadWallAttacker");
    let bad_city_defender = has("BadCityDefender");
    let only_native_attack = has("Only_Native_Attack");
    let never_protects = has("NeverProtects");
    let coast = has("Coast");
    let one_attack = has("OneAttack");
    UnitCapabilities {
        id: rule.id,
        unit_class: class.rule_name().to_owned(),
        flags,
        class_flags,
        ignores_terrain,
        coast_strict,
        has_no_zoc,
        ignores_zoc,
        unique,
        flagless,
        game_loss,
        city_buster,
        bad_wall_attacker,
        bad_city_defender,
        only_native_attack,
        never_protects,
        coast,
        one_attack,
    }
}

/// AI classifications are CivCraft policy over native strategy bits, not
/// substitute units or a second source of gameplay statistics.
pub(in crate::sim) fn has_role(kind: UnitKind, role: &str) -> bool {
    let rule = kind.conquests_rule();
    match role.to_ascii_lowercase().as_str() {
        "defendgood" | "defendgoodstartunit" => {
            kind.has_ai_strategy(UnitAiStrategy::Defense)
                || (rule.unit_type == 0
                    && rule.defense > 1
                    && !rule.has_capability(Capability::Army))
        }
        "defendok" | "defendokstartunit" => {
            rule.unit_type == 0 && rule.defense > 0 && !rule.has_capability(Capability::Army)
        }
        "hunter" => {
            (kind.has_ai_strategy(UnitAiStrategy::Offense) && rule.moves > 1)
                || kind.has_ai_strategy(UnitAiStrategy::NavalPower)
                || kind.has_ai_strategy(UnitAiStrategy::CruiseMissile)
                || kind.has_ai_strategy(UnitAiStrategy::Icbm)
        }
        "ferryboat" | "ferrystartunit" => {
            kind.has_ai_strategy(UnitAiStrategy::NavalTransport) && rule.capacity > 0
        }
        "explorer" | "explorerstartunit" => kind.has_ai_strategy(UnitAiStrategy::Explore),
        "citiesstartunit" => kind.has_ai_strategy(UnitAiStrategy::Settle),
        "settlers" | "workerstartunit" => kind.has_ai_strategy(UnitAiStrategy::Terraform),
        "attackfaststartunit" | "attackstrongstartunit" => {
            kind.has_ai_strategy(UnitAiStrategy::Offense)
        }
        // These choices belong to the native settlement AI configuration.
        "barbarian" | "barbarianbuild" | "barbariansea" | "hut" => {
            kind.conquests_id() == Some(barbarian_units().basic_unit.as_str())
        }
        "barbariantech" | "barbarianbuildtech" | "barbarianseatech" | "huttech" => {
            kind.conquests_id() == Some(barbarian_units().advanced_unit.as_str())
        }
        "barbarianboat" | "barbarianboattech" => {
            kind.conquests_id() == Some(barbarian_units().sea_unit.as_str())
        }
        "partisan" => {
            kind.conquests_id()
                == Some(
                    crate::rules::native::settlements()
                        .citizens
                        .partisan_unit
                        .as_str(),
                )
        }
        _ => false,
    }
}
fn barbarian_units() -> &'static crate::rules::native::NativeBarbarianUnits {
    &crate::rules::native::settlements().barbarians
}

/// Cargo restrictions and capacity are PRTO data, independent of engine classes.
pub(in crate::sim) fn can_carry(carrier: UnitKind, passenger: UnitKind) -> bool {
    let source = carrier.conquests_rule();
    let cargo = passenger.conquests_rule();
    if source.capacity == 0 || carrier == passenger {
        return false;
    }
    if carrier == UnitKind::Army {
        return cargo.unit_type == 0
            && cargo.attack > 0
            && cargo.defense > 0
            && cargo.capacity == 0
            && !passenger.is_nuclear_weapon();
    }
    if source.has_capability(Capability::CarryTacticalMissile) {
        return cargo.has_capability(Capability::TacticalMissile);
    }
    if source.has_capability(Capability::CarryAir) {
        // Nothing that carries others is carried itself (`0x5d4a05`).
        return cargo.unit_type == 2 && cargo.capacity == 0;
    }
    if source.has_capability(Capability::CarryFootOnly) && !cargo.has_capability(Capability::Foot) {
        return false;
    }
    cargo.unit_type == 0
}

#[cfg(test)]
mod single_definition_tests {
    use super::*;
    use crate::sim::movement_rules::MovementRules;

    /// City capture, fortifying and class flags each have one definition,
    /// so the movement table, action-enabler flags and unit helpers agree.
    #[test]
    fn unit_properties_agree_across_every_consumer() {
        for kind in UnitKind::all() {
            let flag = |name| crate::sim::unit_lookups::unit_class_flag(kind, name).unwrap();
            let movement = &MovementRules::campaign_unit_movement_data(kind).1;
            assert_eq!(kind.can_occupy_city(), flag("CanOccupyCity"), "{kind:?}");
            assert_eq!(kind.can_occupy_city(), movement.can_occupy_city, "{kind:?}");
            assert_eq!(kind.can_fortify(), flag("CanFortify"), "{kind:?}");
            assert_eq!(kind.can_fortify(), !kind.has_flag(UnitFlag::CantFortify));
            let type_flag = |name| crate::sim::unit_lookups::unit_type_flag(kind, name).unwrap();
            assert_eq!(
                kind.has_flag(UnitFlag::HasNoZOC),
                type_flag("HasNoZOC"),
                "{kind:?}"
            );
            assert_eq!(
                kind.has_flag(UnitFlag::NonMil),
                type_flag("NonMil"),
                "{kind:?}"
            );
            assert_eq!(
                kind.has_flag(UnitFlag::IgTer),
                type_flag("IgTer"),
                "{kind:?}"
            );
            assert_eq!(
                kind.has_flag(UnitFlag::AddToCity),
                type_flag("AddToCity"),
                "{kind:?}"
            );
            assert_eq!(
                kind.unit_class().has_barracks(),
                flag("Barracks"),
                "{kind:?}"
            );
        }
        for (kind, expected) in [
            (UnitKind::Catapult, false),
            (UnitKind::Artillery, false),
            (UnitKind::Helicopter, false),
            (UnitKind::Warrior, true),
            (UnitKind::Marine, true),
            (UnitKind::Army, true),
        ] {
            assert_eq!(kind.can_occupy_city(), expected, "{kind:?}");
        }
        assert!(!UnitKind::Destroyer.can_fortify());
        assert!(!UnitKind::Fighter.can_fortify());
        assert!(UnitKind::Spearman.can_fortify());
    }

    /// "Civ III air-type unit" has one definition (`UnitKind::is_air_type`):
    /// fuel, targetability, the Aerial class flag and the advisor's anti-air
    /// check all read it, so none of them can drift from the others.
    #[test]
    fn air_type_drives_fuel_targeting_and_the_aerial_flag() {
        use crate::sim::unit_lookups::{
            unit_can_target_class, unit_class_flag, unit_type_fuel_capacity,
        };
        let ground_attacker = UnitKind::Spearman;
        assert!(
            !ground_attacker
                .conquests_rule()
                .has_capability(Capability::AttackAir)
        );
        let mut air_types = 0;
        for kind in UnitKind::all() {
            let air = kind.is_air_type();
            air_types += usize::from(air);
            assert_eq!(
                kind.is_air_type(),
                kind.is_air_domain() || kind.is_missile()
            );
            assert_eq!(
                unit_type_fuel_capacity(kind),
                Some(u8::from(air)),
                "{kind:?}"
            );
            assert_eq!(
                unit_can_target_class(ground_attacker, kind),
                Some(!air),
                "{kind:?}"
            );
            assert_eq!(unit_class_flag(kind, "Aerial").unwrap(), air, "{kind:?}");
        }
        assert!(air_types > 0);
        // Missiles are land-domain in the BIQ but still air-type units.
        assert!(UnitKind::CruiseMissile.is_air_type());
        assert!(!UnitKind::CruiseMissile.is_air_domain());
        assert!(UnitKind::Helicopter.is_air_domain());
    }
}
