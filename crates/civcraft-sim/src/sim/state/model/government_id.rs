//! The government a civilization lives under, as an index into the native
//! Conquests government table.
//!
//! The id and its data-only lookups sit in `state` because finance, military,
//! unit and urban rules all read it; government selection and the advisor
//! stay in `politics/government`. The hand-written serde impls are part of
//! the save format: the rule name in human-readable formats, the index in
//! binary ones.

use crate::rules::Tech;
use crate::rules::engine_rules::{EffectKind, RulesetData};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Government(pub usize);

impl serde::Serialize for Government {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            serializer.serialize_str(self.name())
        } else {
            serializer.serialize_u64(self.0 as u64)
        }
    }
}

impl<'de> serde::Deserialize<'de> for Government {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if deserializer.is_human_readable() {
            let name = String::deserialize(deserializer)?;
            Self::from_rule_name(&name)
                .ok_or_else(|| serde::de::Error::custom(format!("unknown government {name:?}")))
        } else {
            usize::try_from(u64::deserialize(deserializer)?)
                .map(Self)
                .map_err(|_| serde::de::Error::custom("government index overflows usize"))
        }
    }
}

#[allow(dead_code)]
impl Government {
    pub const ANARCHY: Self = Self(0);
    pub const DESPOTISM: Self = Self(1);
    pub const MONARCHY: Self = Self(2);
    pub const COMMUNISM: Self = Self(3);
    pub const REPUBLIC: Self = Self(4);
    pub const DEMOCRACY: Self = Self(5);
    pub const FASCISM: Self = Self(6);
    pub const FEUDALISM: Self = Self(7);

    pub fn count() -> usize {
        crate::rules::native::governments().governments.len()
    }

    pub const fn index(self) -> usize {
        self.0
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (0..Self::count()).map(Self)
    }

    pub(crate) fn during_revolution() -> Self {
        Self::from_rule_name("anarchy").unwrap_or(Self::ANARCHY)
    }

    pub fn targets() -> &'static [Self] {
        static TARGETS: OnceLock<Vec<Government>> = OnceLock::new();
        TARGETS.get_or_init(|| {
            let anarchy = Self::during_revolution();
            Self::all()
                .filter(|government| *government != anarchy)
                .collect()
        })
    }

    pub(crate) fn from_rule_name(name: &str) -> Option<Self> {
        crate::rules::native::governments()
            .governments
            .iter()
            .position(|government| {
                government.government.eq_ignore_ascii_case(name)
                    || government.name.eq_ignore_ascii_case(name)
            })
            .map(Self)
    }

    pub(crate) fn rule_name(self) -> Option<&'static str> {
        self.native_record()
            .map(|government| government.government.as_str())
    }

    pub fn name(self) -> &'static str {
        self.native_record()
            .map(|government| government.name.as_str())
            .unwrap_or("Unknown Government")
    }

    pub fn requirement(self) -> Option<Tech> {
        self.native_record()?.technology
    }

    /// How advisors address a ruler of `gender` under this government:
    /// conquests.biq GOVT ruler titles, as many as `rulerTitlePairsUsed`.
    pub fn ruler_titles(self, gender: crate::rules::native::LeaderGender) -> Vec<&'static str> {
        self.native_record()
            .map_or_else(Vec::new, |record| record.ruler_titles_for(gender).collect())
    }

    /// Conquests war-weariness rating: 0 none, 1 low, 2 high.
    pub(crate) fn war_weariness(self) -> i32 {
        self.native_record()
            .map_or(0, |record| record.war_weariness)
    }

    /// Conquests worker speed modifier in percent (Anarchy 50%, standard 100%,
    /// Democracy 150%, Fascism 200%).
    pub(crate) fn worker_speed_percent(self) -> i32 {
        self.native_record()
            .map_or(100, |record| record.worker_speed_percent)
    }

    /// Most military units that each make one unhappy citizen content
    /// (martial law): BIQ GOVT `militaryPoliceLimit` from the native
    /// government table (0 where the government has no martial law).
    pub(crate) fn military_police_limit(self) -> i32 {
        self.native_record()
            .map_or(0, |record| record.military_police_limit.max(0))
    }

    pub(in crate::sim) fn native_record(
        self,
    ) -> Option<&'static crate::rules::native::NativeGovernment> {
        crate::rules::native::governments().governments.get(self.0)
    }

    pub fn max_rate(self) -> i32 {
        self.base_effect(EffectKind::MaxRates)
    }

    pub(in crate::sim) fn empire_size(self) -> i32 {
        self.base_effect(EffectKind::EmpireSizeBase)
    }

    #[cfg(test)]
    pub(in crate::sim) fn civil_war_chance(self) -> i32 {
        self.base_effect(EffectKind::CivilWarChance)
    }

    fn base_effect(self, kind: EffectKind) -> i32 {
        let name = self
            .rule_name()
            .expect("campaign government has a ruleset identity");
        i32::try_from(RulesetData::campaign_default().government_base_effect(name, kind))
            .expect("government base effect fits i32")
    }

    pub(crate) fn has_flag(self, flag: &str) -> bool {
        self.native_record().is_some_and(|record| {
            record
                .flags
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(flag))
        })
    }
}

#[cfg(test)]
mod constant_tests {
    #[test]
    fn government_index_constants_name_the_catalog_entry_at_their_index() {
        crate::test_support::assert_index_constants_match_catalog(
            include_str!("government_id.rs"),
            |index| {
                let government = &crate::rules::native::governments().governments[index];
                vec![government.government.clone(), government.name.clone()]
            },
            8,
        );
    }
}
