//! Supported native unit capability, unit class flag and AI role vocabulary.

/// Declares a flag enum, its catalog names and its bitset from one list, so
/// the data vocabulary and the code-side names cannot drift apart.
macro_rules! flag_vocabulary {
    (
        $(#[$enum_doc:meta])* $flag:ident,
        $(#[$set_doc:meta])* $set:ident { $($name:ident),* $(,)? }
    ) => {
        $(#[$enum_doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $flag {
            $($name),*
        }

        impl $flag {
            pub const ALL: &'static [$flag] = &[$($flag::$name),*];

            /// The catalog spelling.
            pub fn name(self) -> &'static str {
                match self {
                    $($flag::$name => stringify!($name)),*
                }
            }

            /// This flag's bit in its set.
            const fn bit(self) -> u64 {
                1 << self as u32
            }
        }

        const _: () = assert!($flag::ALL.len() <= u64::BITS as usize);

        $(#[$set_doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $set(u64);

        impl $set {
            pub fn contains(self, flag: $flag) -> bool {
                self.0 & flag.bit() != 0
            }

            pub fn iter(self) -> impl Iterator<Item = $flag> {
                $flag::ALL
                    .iter()
                    .copied()
                    .filter(move |&flag| self.contains(flag))
            }
        }

        impl FromIterator<$flag> for $set {
            fn from_iter<I: IntoIterator<Item = $flag>>(flags: I) -> Self {
                Self(flags.into_iter().fold(0, |set, flag| set | flag.bit()))
            }
        }
    };
}

flag_vocabulary! {
    /// A native unit capability, as the unit catalog spells it.
    Capability,
    /// A unit's capabilities as one bitset, so tests on them cost a mask.
    CapabilitySet {
    Wheeled,
    Foot,
    CruiseMissile,
    IgnoreTerrain,
    Radar,
    Amphibious,
    Submarine,
    SinksInSea,
    SinksInOcean,
    Nuclear,
    HiddenNationality,
    Army,
    // BIQ PRTO `infiniteBombardRange` (the ICBM).
    InfiniteRange,
    Stealth,
    // BIQ PRTO `tacticalMissile` (the Tactical Nuke).
    TacticalMissile,
    LethalLandBombard,
    LethalSeaBombard,
    GameLoss,
    // BIQ PRTO `blitz`: may attack more than once in a turn.
    Blitz,
    Fortify,
    Embark,
    Disembark,
    Airlift,
    Paradrop,
    FoundCity,
    BuildFortress,
    JoinCity,
    AttackAir,
    // BIQ PRTO `transportsOnlyTacticalMissiles` (the Nuclear Submarine).
    CarryTacticalMissile,
    CarryAir,
    CarryFootOnly,
    Worker,
}
}

impl Capability {
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|capability| capability.name() == name)
    }
}

flag_vocabulary! {
    /// A unit class flag, as ruleset `UnitClassFlag` requirements name it.
    /// Requirements stay data; loading rejects a name outside this list.
    #[allow(clippy::upper_case_acronyms)]
    UnitClassFlag,
    /// The class flags one unit carries.
    UnitClassFlagSet {
        TerrainSpeed,
        TerrainDefense,
        DamageSlows,
        CanOccupyCity,
        BuildAnywhere,
        Unreachable,
        CollectRansom,
        ZOC,
        DoesntOccupyTile,
        AttackNonNative,
        KillCitizen,
        HutFrighten,
        NonNatBombardTgt,
        // Flags the campaign defines itself (Freeciv's custom class flags).
        Airliftable,
        AttFromNonNative,
        Missile,
        CanPillage,
        CanFortify,
        Barracks,
        Ground,
        Aerial,
    }
}

impl UnitClassFlag {
    /// Requirement names match case-insensitively, as Freeciv's do.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|flag| flag.name().eq_ignore_ascii_case(name))
    }
}

pub const AI_ROLES: &[&str] = &[
    "Offense",
    "Defense",
    "Artillery",
    "Explore",
    "Army",
    "CruiseMissile",
    "AirBombard",
    "AirDefense",
    "NavalPower",
    "AirTransport",
    "NavalTransport",
    "NavalCarrier",
    "Terraform",
    "Settle",
    "Leader",
    "TacticalNuke",
    "Icbm",
    "NavalMissileTransport",
    "Flag",
    "King",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_names_round_trip_and_sets_hold_each_bit() {
        for &capability in Capability::ALL {
            assert_eq!(Capability::from_name(capability.name()), Some(capability));
        }
        assert_eq!(Capability::from_name("Flying"), None);
        let set: CapabilitySet = [Capability::Foot, Capability::Worker].into_iter().collect();
        assert!(set.contains(Capability::Foot) && set.contains(Capability::Worker));
        assert!(!set.contains(Capability::Wheeled));
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            [Capability::Foot, Capability::Worker]
        );
    }

    #[test]
    fn class_flag_names_round_trip_case_insensitively() {
        for &flag in UnitClassFlag::ALL {
            assert_eq!(UnitClassFlag::from_name(flag.name()), Some(flag));
            let lower = flag.name().to_ascii_lowercase();
            assert_eq!(UnitClassFlag::from_name(&lower), Some(flag));
        }
        assert_eq!(UnitClassFlag::from_name("Flying"), None);
        let set: UnitClassFlagSet = [UnitClassFlag::Ground, UnitClassFlag::Aerial]
            .into_iter()
            .collect();
        assert!(set.contains(UnitClassFlag::Ground) && set.contains(UnitClassFlag::Aerial));
        assert!(!set.contains(UnitClassFlag::Missile));
    }
}
