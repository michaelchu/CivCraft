//! Unit metadata types and the Conquests-backed unit metadata accessor.
use crate::sim::{Government, Tech, UnitKind};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::sim) enum UnitClass {
    Land,
    SmallLand,
    BigLand,
    Sea,
    Trireme,
    Air,
    Helicopter,
    Missile,
}

impl UnitClass {
    /// Every class paired with its ruleset name.
    pub(in crate::sim) const RULE_NAMES: [(UnitClass, &'static str); 8] = [
        (UnitClass::Land, "Land"),
        (UnitClass::SmallLand, "Small Land"),
        (UnitClass::BigLand, "Big Land"),
        (UnitClass::Sea, "Sea"),
        (UnitClass::Trireme, "Trireme"),
        (UnitClass::Air, "Air"),
        (UnitClass::Helicopter, "Helicopter"),
        (UnitClass::Missile, "Missile"),
    ];

    /// Finds a class by its ruleset name, ignoring case.
    pub(in crate::sim) fn from_rule_name(name: &str) -> Option<Self> {
        Self::RULE_NAMES
            .into_iter()
            .find_map(|(class, rule)| rule.eq_ignore_ascii_case(name).then_some(class))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // Preserve source unit flags even when their gameplay is not implemented yet.
pub(in crate::sim) enum UnitFlag {
    AddToCity,
    AirAttacker,
    BadCityDefender,
    Bombarder,
    CantFortify,
    Capturable,
    Capturer,
    Cities,
    CityBuster,
    EvacuateFirst,
    FieldUnit,
    Fortress,
    GameLoss,
    HasNoZOC,
    IgTer,
    IgZOC,
    Marines,
    NoBuild,
    NoHome,
    NoVeteran,
    NonMil,
    Nuclear,
    OneAttack,
    OnlyNativeAttack,
    Paratroopers,
    Provoking,
    ShieldToGold,
    Submarine,
    Unbribable,
    Unique,
    Workers,
}
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // Keep the full source AI strategy vocabulary, even where simulation behavior is pending.
pub(in crate::sim) enum UnitAiStrategy {
    Offense,
    Defense,
    Artillery,
    Explore,
    Army,
    CruiseMissile,
    AirBombard,
    AirDefense,
    NavalPower,
    AirTransport,
    NavalTransport,
    NavalCarrier,
    Terraform,
    Settle,
    Leader,
    TacticalNuke,
    Icbm,
    NavalMissileTransport,
    Flag,
    King,
}
#[derive(Clone, Copy)]
pub(in crate::sim) struct UnitMetadata {
    pub(in crate::sim) class: UnitClass,
    pub(in crate::sim) flags: u64,
    pub(in crate::sim) ai_strategies: u32,
    pub(in crate::sim) tech: Option<Tech>,
    pub(in crate::sim) government: Option<Government>,
    pub(in crate::sim) capacity: usize,
    pub(in crate::sim) veteran_levels: usize,
    pub(in crate::sim) attacks_air: bool,
    #[allow(dead_code)]
    pub(in crate::sim) stealth: bool,
}
impl UnitClass {
    pub(in crate::sim) fn has_barracks(self) -> bool {
        matches!(self, Self::Land | Self::SmallLand | Self::BigLand)
    }
    pub(in crate::sim) fn is_ground(self) -> bool {
        matches!(self, Self::Land | Self::SmallLand | Self::BigLand)
    }
    /// Production location: such units can be built in any city, inland too.
    /// Distinct from the movement table's `build_anywhere` (native-terrain
    /// nativity for a unit standing in a city).
    pub(in crate::sim) fn buildable_in_any_city(self) -> bool {
        matches!(
            self,
            Self::Land | Self::SmallLand | Self::BigLand | Self::Missile
        )
    }
    pub(in crate::sim) fn is_unreachable(self) -> bool {
        matches!(self, Self::Missile | Self::Helicopter | Self::Air)
    }
}
struct RuntimeUnit {
    rule: &'static super::unit_rules::UnitRule,
    metadata: UnitMetadata,
}

impl UnitKind {
    fn runtime_unit(self) -> &'static RuntimeUnit {
        static UNITS: OnceLock<Vec<RuntimeUnit>> = OnceLock::new();
        &UNITS.get_or_init(|| {
            UnitKind::all()
                .map(|kind| {
                    let rule = super::unit_rules::get(
                        kind.conquests_id()
                            .expect("campaign unit must have a Conquests identity"),
                    )
                    .expect("campaign unit must have an editable Conquests rule");
                    RuntimeUnit {
                        rule,
                        metadata: rule.metadata(),
                    }
                })
                .collect()
        })[self.index()]
    }

    /// Whether this unit uses a national support slot.
    pub fn requires_support(self) -> bool {
        self.conquests_rule().require_support != 0
    }

    pub(in crate::sim) fn conquests_rule(self) -> &'static super::unit_rules::UnitRule {
        self.runtime_unit().rule
    }

    pub(in crate::sim) fn metadata(self) -> UnitMetadata {
        self.runtime_unit().metadata
    }
}
