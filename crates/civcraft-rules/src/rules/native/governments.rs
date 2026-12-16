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

/// BIQ GOVT `hurrying` (`scripts/civ3_biq_extract.py` `HURRY_METHODS`):
/// 0 Impossible, 1 Forced Labor, 2 Paid Labor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HurryMethod {
    /// 0 "Impossible": production cannot be hurried (Anarchy).
    None,
    /// 1 "Forced Labor": citizens are sacrificed for shields.
    Population,
    /// 2 "Paid Labor": shields are bought with gold.
    Gold,
}

/// BIQ GOVT `corruption` (`scripts/civ3_biq_extract.py` `CORRUPTION_LEVELS`):
/// 0 Minimal, 1 Nuisance, 2 Problematic, 3 Rampant, 4 Catastrophic,
/// 5 Communal. `super::waste` holds the formula built on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorruptionClass {
    Minimal,
    Nuisance,
    Problematic,
    Rampant,
    Catastrophic,
    Communal,
}

impl NativeGovernment {
    /// The forms of address for a leader of this gender: each pair's female
    /// title where it has one, its male title otherwise.
    pub fn ruler_titles_for(
        &self,
        gender: super::LeaderGender,
    ) -> impl Iterator<Item = &'static str> + '_ {
        self.ruler_titles
            .iter()
            .zip(self.female_ruler_titles)
            .map(move |(&male, &female)| match gender {
                super::LeaderGender::Female if !female.is_empty() => female,
                _ => male,
            })
    }
}

pub struct NativeGovernment {
    pub government: String,
    pub name: String,
    pub technology: Option<crate::rules::Tech>,
    pub preferred_government: Option<String>,
    pub flags: Vec<String>,
    /// Units free whatever the cities: BIQ GOVT `freeUnits`. -1 frees every unit.
    pub free_units: i32,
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
    /// How production is hurried: BIQ GOVT `hurrying`.
    pub hurry_method: HurryMethod,
    /// Citizens one city may draft per turn: BIQ GOVT `draftLimit`.
    pub draft_limit: i32,
    /// Most units that each make one unhappy citizen content (martial law):
    /// BIQ GOVT `militaryPoliceLimit`.
    pub military_police_limit: i32,
    /// Corruption and waste level: BIQ GOVT `corruption`.
    pub corruption: CorruptionClass,
    /// How advisors address the ruler (`$RULER_TITLE` in `script.txt`): BIQ
    /// GOVT `maleRulerTitle1` onwards, as many as `rulerTitlePairsUsed`.
    pub ruler_titles: &'static [&'static str],
    /// The female forms, pair by pair (BIQ GOVT `femaleRulerTitle1` onwards).
    /// An empty one means the male title serves for both.
    pub female_ruler_titles: &'static [&'static str],
}

/// One government as written in source, with named fields instead of the
/// positional tuple the table used to take.
struct GovernmentSpec {
    government: &'static str,
    name: &'static str,
    technology: Option<crate::rules::Tech>,
    preferred_government: Option<&'static str>,
    flags: &'static [&'static str],
    free_units: i32,
    town_free_units: i32,
    city_free_units: i32,
    metropolis_free_units: i32,
    cost_per_excess_unit_gold: i32,
    war_weariness: i32,
    worker_speed_percent: i32,
    hurry_method: HurryMethod,
    draft_limit: i32,
    military_police_limit: i32,
    corruption: CorruptionClass,
    ruler_titles: &'static [&'static str],
    female_ruler_titles: &'static [&'static str],
}

/// Table order is the catalog order and is observable (UI lists, AI ties).
const GOVERNMENTS: &[GovernmentSpec] = &[
    GovernmentSpec {
        government: "anarchy",
        name: "Anarchy",
        technology: None,
        preferred_government: None,
        flags: &[],
        free_units: -1,
        town_free_units: 0,
        city_free_units: 0,
        metropolis_free_units: 0,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 50,
        hurry_method: HurryMethod::None,
        draft_limit: 0,
        military_police_limit: 0,
        ruler_titles: &["Revolutionary", "Leader"],
        female_ruler_titles: &["", ""],
        corruption: CorruptionClass::Catastrophic,
    },
    GovernmentSpec {
        government: "despotism",
        name: "Despotism",
        technology: None,
        preferred_government: Some("monarchy"),
        flags: &["ShieldToGold"],
        free_units: 0,
        town_free_units: 4,
        city_free_units: 4,
        metropolis_free_units: 4,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 100,
        hurry_method: HurryMethod::Population,
        draft_limit: 2,
        military_police_limit: 2,
        ruler_titles: &["Sir", "Supreme Lord", "Master", "Great One"],
        female_ruler_titles: &["Madame", "Supreme Lady", "Mistress", ""],
        corruption: CorruptionClass::Rampant,
    },
    GovernmentSpec {
        government: "monarchy",
        name: "Monarchy",
        technology: Some(crate::rules::Tech::MONARCHY),
        preferred_government: None,
        flags: &["ShieldToGold"],
        free_units: 0,
        town_free_units: 2,
        city_free_units: 4,
        metropolis_free_units: 8,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 100,
        hurry_method: HurryMethod::Gold,
        draft_limit: 2,
        military_police_limit: 3,
        ruler_titles: &["Sire", "Your Grace", "Excellency", "Lord"],
        female_ruler_titles: &["Madame", "", "", "Lady"],
        corruption: CorruptionClass::Problematic,
    },
    GovernmentSpec {
        government: "communism",
        name: "Communism",
        technology: Some(crate::rules::Tech::COMMUNISM),
        preferred_government: None,
        flags: &[],
        free_units: 0,
        town_free_units: 6,
        city_free_units: 6,
        metropolis_free_units: 6,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 100,
        hurry_method: HurryMethod::Population,
        draft_limit: 2,
        military_police_limit: 4,
        ruler_titles: &["Comrade"],
        female_ruler_titles: &[""],
        corruption: CorruptionClass::Communal,
    },
    GovernmentSpec {
        government: "republic",
        name: "Republic",
        technology: Some(crate::rules::Tech::THE_REPUBLIC),
        preferred_government: None,
        flags: &["CommerceBonus"],
        free_units: 0,
        town_free_units: 1,
        city_free_units: 3,
        metropolis_free_units: 4,
        cost_per_excess_unit_gold: 2,
        war_weariness: 1,
        worker_speed_percent: 100,
        hurry_method: HurryMethod::Gold,
        draft_limit: 1,
        military_police_limit: 0,
        ruler_titles: &["Sir", "Prime Minister"],
        female_ruler_titles: &["Madame", ""],
        corruption: CorruptionClass::Nuisance,
    },
    GovernmentSpec {
        government: "democracy",
        name: "Democracy",
        technology: Some(crate::rules::Tech::DEMOCRACY),
        preferred_government: None,
        flags: &["ShieldToGold", "CommerceBonus"],
        free_units: 0,
        town_free_units: 0,
        city_free_units: 0,
        metropolis_free_units: 0,
        cost_per_excess_unit_gold: 1,
        war_weariness: 2,
        worker_speed_percent: 150,
        hurry_method: HurryMethod::Gold,
        draft_limit: 1,
        military_police_limit: 0,
        ruler_titles: &["Sir", "President", "Commander"],
        female_ruler_titles: &["Madame", "", ""],
        corruption: CorruptionClass::Minimal,
    },
    GovernmentSpec {
        government: "fascism",
        name: "Fascism",
        technology: Some(crate::rules::Tech::FASCISM),
        preferred_government: None,
        flags: &[],
        free_units: 0,
        town_free_units: 4,
        city_free_units: 7,
        metropolis_free_units: 10,
        cost_per_excess_unit_gold: 1,
        war_weariness: 0,
        worker_speed_percent: 200,
        hurry_method: HurryMethod::Population,
        draft_limit: 2,
        military_police_limit: 4,
        ruler_titles: &["Great Leader", "Emperor"],
        female_ruler_titles: &["", "Empress"],
        corruption: CorruptionClass::Nuisance,
    },
    GovernmentSpec {
        government: "feudalism",
        name: "Feudalism",
        technology: Some(crate::rules::Tech::FEUDALISM),
        preferred_government: None,
        flags: &[],
        free_units: 0,
        town_free_units: 5,
        city_free_units: 2,
        metropolis_free_units: 1,
        cost_per_excess_unit_gold: 3,
        war_weariness: 1,
        worker_speed_percent: 100,
        hurry_method: HurryMethod::Population,
        draft_limit: 2,
        military_police_limit: 3,
        ruler_titles: &["Baron", "Your Lordship", "King"],
        female_ruler_titles: &["Baroness", "Your Ladyship", "Queen"],
        corruption: CorruptionClass::Problematic,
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
            free_units: spec.free_units,
            town_free_units: spec.town_free_units,
            city_free_units: spec.city_free_units,
            metropolis_free_units: spec.metropolis_free_units,
            cost_per_excess_unit_gold: spec.cost_per_excess_unit_gold,
            war_weariness: spec.war_weariness,
            worker_speed_percent: spec.worker_speed_percent,
            hurry_method: spec.hurry_method,
            draft_limit: spec.draft_limit,
            military_police_limit: spec.military_police_limit,
            corruption: spec.corruption,
            ruler_titles: spec.ruler_titles,
            female_ruler_titles: spec.female_ruler_titles,
        }
    }
}

pub fn governments() -> &'static GovernmentCatalog {
    static CATALOG: OnceLock<GovernmentCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| GovernmentCatalog {
        governments: GOVERNMENTS.iter().map(NativeGovernment::from).collect(),
    })
}

/// A government's BIQ GOVT `militaryPoliceLimit` by display name, readable in
/// `const` context so the effect table's `MartialLawMax` rows take their value
/// from [`GOVERNMENTS`]. Unknown names have no military police.
pub(crate) const fn military_police_limit_of(name: &str) -> i64 {
    let mut index = 0;
    while index < GOVERNMENTS.len() {
        let spec = &GOVERNMENTS[index];
        if const_str_eq(spec.name, name) {
            return spec.military_police_limit as i64;
        }
        index += 1;
    }
    0
}

const fn const_str_eq(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// Government-independent hurry and draft numbers. Every field is a
/// `conquests.biq` RULE value (`tests/fixtures/civ3_rule_records.json`) except
/// `draft_minimum_size`, which is the Conquests Civilopedia `GCON_Draft`
/// (Civilopedia.txt lines 657-658: "You may only draft citizens from a city
/// with a population of 7 or higher").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaborRules {
    /// Gold per missing shield when rushing with gold: RULE `shieldCostInGold`.
    pub shield_cost_in_gold: i32,
    /// Shields one citizen is worth when hurrying by forced labor: RULE
    /// `citizenValueInShields`.
    pub citizen_value_in_shields: i32,
    /// Turns a citizen sacrificed by forced labor stays unhappy: RULE
    /// `turnPenaltyForWhip`.
    pub turn_penalty_for_whip: i32,
    /// Turns a drafted citizen stays unhappy: RULE `draftTurnPenalty`.
    pub draft_turn_penalty: i32,
    /// Percent chance a turn that a mob destroys a building during lasting
    /// disorder: RULE `chanceOfRioting`.
    pub chance_of_rioting: i32,
    /// Smallest city that can draft: Civilopedia `GCON_Draft`.
    pub draft_minimum_size: i32,
}

/// The campaign's hurry and draft numbers (see [`LaborRules`] for sources).
pub const LABOR_RULES: LaborRules = LaborRules {
    shield_cost_in_gold: 4,
    citizen_value_in_shields: 20,
    turn_penalty_for_whip: 20,
    draft_turn_penalty: 20,
    chance_of_rioting: 20,
    draft_minimum_size: 7,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(json: &str) -> Vec<serde_json::Value> {
        serde_json::from_str(json).unwrap()
    }

    /// Hurry method, draft limit, military police limit and corruption class
    /// follow the conquests.biq GOVT records
    /// (tests/fixtures/civ3_government_records.json).
    #[test]
    fn government_labor_and_corruption_follow_the_civ3_biq_records() {
        let records = fixture(include_str!(
            "../../../../../tests/fixtures/civ3_government_records.json"
        ));
        assert_eq!(records.len(), governments().governments.len());
        for record in &records {
            let name = record["name"].as_str().unwrap();
            let int = |field: &str| record[field].as_i64().unwrap() as i32;
            let government = governments().get(name).unwrap();
            let hurry = match record["hurrying"].as_str().unwrap() {
                "Impossible" => HurryMethod::None,
                "Forced Labor" => HurryMethod::Population,
                "Paid Labor" => HurryMethod::Gold,
                other => panic!("{name}: unknown hurrying {other:?}"),
            };
            assert_eq!(government.hurry_method, hurry, "{name} hurrying");
            assert_eq!(government.draft_limit, int("draft_limit"), "{name}");
            assert_eq!(
                government.military_police_limit,
                int("military_police_limit"),
                "{name}"
            );
            assert_eq!(
                military_police_limit_of(&government.name),
                i64::from(government.military_police_limit),
                "{name}"
            );
            let corruption = match record["corruption"].as_str().unwrap() {
                "Minimal" => CorruptionClass::Minimal,
                "Nuisance" => CorruptionClass::Nuisance,
                "Problematic" => CorruptionClass::Problematic,
                "Rampant" => CorruptionClass::Rampant,
                "Catastrophic" => CorruptionClass::Catastrophic,
                "Communal" => CorruptionClass::Communal,
                other => panic!("{name}: unknown corruption {other:?}"),
            };
            assert_eq!(government.corruption, corruption, "{name} corruption");
        }
        assert_eq!(military_police_limit_of("Tribal"), 0);
    }

    /// The hurry and draft constants follow the conquests.biq RULE record.
    #[test]
    fn labor_rules_follow_the_civ3_biq_rule_record() {
        let records = fixture(include_str!(
            "../../../../../tests/fixtures/civ3_rule_records.json"
        ));
        let rule = &records[0];
        let int = |field: &str| rule[field].as_i64().unwrap() as i32;
        assert_eq!(LABOR_RULES.shield_cost_in_gold, int("shield_cost_in_gold"));
        assert_eq!(
            LABOR_RULES.citizen_value_in_shields,
            int("citizen_value_in_shields")
        );
        assert_eq!(
            LABOR_RULES.turn_penalty_for_whip,
            int("turn_penalty_for_whip")
        );
        assert_eq!(LABOR_RULES.draft_turn_penalty, int("draft_turn_penalty"));
        assert_eq!(LABOR_RULES.chance_of_rioting, int("chance_of_rioting"));
        // Civilopedia.txt lines 657-658 (GCON_Draft).
        assert_eq!(LABOR_RULES.draft_minimum_size, 7);
    }
}
