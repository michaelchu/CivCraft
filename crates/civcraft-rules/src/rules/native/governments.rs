//! Campaign government table.

use super::OnceLock;

pub struct GovernmentCatalog {
    pub governments: Vec<NativeGovernment>,
}

impl GovernmentCatalog {
    pub fn get(&self, name: &str) -> Option<&NativeGovernment> {
        self.governments
            .iter()
            .find(|government| government.government.eq_ignore_ascii_case(name))
    }
}

pub struct NativeGovernment {
    pub government: String,
    pub name: String,
    pub technology: Option<crate::rules::Tech>,
    pub preferred_government: Option<String>,
    pub flags: Vec<String>,
    pub town_free_units: i32,
    pub city_free_units: i32,
    pub metropolis_free_units: i32,
    pub cost_per_excess_unit_gold: i32,
    /// Conquests government "War Weariness" rating (BIQ GOVT field): 0 none,
    /// 1 low (Republic, Feudalism), 2 high (Democracy).
    pub war_weariness: i32,
    /// Conquests worker speed modifier in percent (50 Anarchy, 100 standard,
    /// 150 Democracy, 200 Fascism).
    pub worker_speed_percent: i32,
}

/// One government as written in source, with named fields instead of the
/// positional tuple the table used to take.
struct GovernmentSpec {
    government: &'static str,
    name: &'static str,
    technology: Option<crate::rules::Tech>,
    preferred_government: Option<&'static str>,
    flags: &'static [&'static str],
    town_free_units: i32,
    city_free_units: i32,
    metropolis_free_units: i32,
    cost_per_excess_unit_gold: i32,
    war_weariness: i32,
    worker_speed_percent: i32,
}

/// Table order is the catalog order and is observable (UI lists, AI ties).
const GOVERNMENTS: &[GovernmentSpec] = &[
    GovernmentSpec {
        government: "anarchy",
        name: "Anarchy",
        technology: None,
        preferred_government: None,
        flags: &[],
        town_free_units: 0,
        city_free_units: 0,
        metropolis_free_units: 0,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 50,
    },
    GovernmentSpec {
        government: "despotism",
        name: "Despotism",
        technology: None,
        preferred_government: Some("monarchy"),
        flags: &["ShieldToGold"],
        town_free_units: 4,
        city_free_units: 4,
        metropolis_free_units: 4,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 100,
    },
    GovernmentSpec {
        government: "monarchy",
        name: "Monarchy",
        technology: Some(crate::rules::Tech::MONARCHY),
        preferred_government: None,
        flags: &["ShieldToGold"],
        town_free_units: 2,
        city_free_units: 4,
        metropolis_free_units: 8,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 100,
    },
    GovernmentSpec {
        government: "communism",
        name: "Communism",
        technology: Some(crate::rules::Tech::COMMUNISM),
        preferred_government: None,
        flags: &[],
        town_free_units: 6,
        city_free_units: 6,
        metropolis_free_units: 6,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 100,
    },
    GovernmentSpec {
        government: "republic",
        name: "Republic",
        technology: Some(crate::rules::Tech::THE_REPUBLIC),
        preferred_government: None,
        flags: &[],
        town_free_units: 1,
        city_free_units: 3,
        metropolis_free_units: 4,
        cost_per_excess_unit_gold: 2,
        war_weariness: 1,
        worker_speed_percent: 100,
    },
    GovernmentSpec {
        government: "democracy",
        name: "Democracy",
        technology: Some(crate::rules::Tech::DEMOCRACY),
        preferred_government: None,
        flags: &["ShieldToGold"],
        town_free_units: 0,
        city_free_units: 0,
        metropolis_free_units: 0,
        cost_per_excess_unit_gold: 1,
        war_weariness: 2,
        worker_speed_percent: 150,
    },
    GovernmentSpec {
        government: "fascism",
        name: "Fascism",
        technology: Some(crate::rules::Tech::FASCISM),
        preferred_government: None,
        flags: &[],
        town_free_units: 4,
        city_free_units: 7,
        metropolis_free_units: 10,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 200,
    },
    GovernmentSpec {
        government: "feudalism",
        name: "Feudalism",
        technology: Some(crate::rules::Tech::FEUDALISM),
        preferred_government: None,
        flags: &[],
        town_free_units: 5,
        city_free_units: 2,
        metropolis_free_units: 1,
        cost_per_excess_unit_gold: 3,
        war_weariness: 1,
        worker_speed_percent: 100,
    },
];

impl From<&GovernmentSpec> for NativeGovernment {
    fn from(spec: &GovernmentSpec) -> Self {
        Self {
            government: spec.government.to_owned(),
            name: spec.name.to_owned(),
            technology: spec.technology,
            preferred_government: spec.preferred_government.map(str::to_owned),
            flags: spec.flags.iter().map(|flag| (*flag).to_owned()).collect(),
            town_free_units: spec.town_free_units,
            city_free_units: spec.city_free_units,
            metropolis_free_units: spec.metropolis_free_units,
            cost_per_excess_unit_gold: spec.cost_per_excess_unit_gold,
            war_weariness: spec.war_weariness,
            worker_speed_percent: spec.worker_speed_percent,
        }
    }
}

pub fn governments() -> &'static GovernmentCatalog {
    static CATALOG: OnceLock<GovernmentCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| GovernmentCatalog {
        governments: GOVERNMENTS.iter().map(NativeGovernment::from).collect(),
    })
}
