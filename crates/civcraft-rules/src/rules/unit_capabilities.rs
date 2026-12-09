//! Supported native unit capability and AI role vocabulary.

/// Declares the capability enum and its catalog names from one list, so the
/// TOML vocabulary and the code-side names cannot drift apart.
macro_rules! capabilities {
    ($($name:ident),* $(,)?) => {
        /// A native unit capability, as the unit catalog spells it.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Capability {
            $($name),*
        }

        impl Capability {
            pub const ALL: &'static [Capability] = &[$(Capability::$name),*];

            /// The catalog spelling.
            pub fn name(self) -> &'static str {
                match self {
                    $(Capability::$name => stringify!($name)),*
                }
            }
        }
    };
}

capabilities! {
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
    TacticalNuclear,
    Stealth,
    Icbm,
    LethalLandBombard,
    LethalSeaBombard,
    GameLoss,
    Fortify,
    Embark,
    Disembark,
    Airlift,
    Paradrop,
    FoundCity,
    BuildFortress,
    JoinCity,
    AttackAir,
    CarryIcbm,
    CarryAir,
    CarryFootOnly,
    Worker,
}

const _: () = assert!(Capability::ALL.len() <= u64::BITS as usize);

impl Capability {
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|capability| capability.name() == name)
    }

    /// This capability's bit in a [`CapabilitySet`].
    const fn bit(self) -> u64 {
        1 << self as u32
    }
}

/// A unit's capabilities as one bitset, so tests on them cost a mask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapabilitySet(u64);

impl CapabilitySet {
    pub fn contains(self, capability: Capability) -> bool {
        self.0 & capability.bit() != 0
    }

    pub fn iter(self) -> impl Iterator<Item = Capability> {
        Capability::ALL
            .iter()
            .copied()
            .filter(move |&capability| self.contains(capability))
    }
}

impl FromIterator<Capability> for CapabilitySet {
    fn from_iter<I: IntoIterator<Item = Capability>>(capabilities: I) -> Self {
        Self(capabilities.into_iter().fold(0, |set, c| set | c.bit()))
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
}
