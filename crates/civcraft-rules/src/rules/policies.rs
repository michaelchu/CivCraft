//! Typed, validated policy catalogs loaded from `data/rulesets/civcraft/content/`.
//!
//! Moving these definitions under `rules` keeps simulation modules free of
//! direct TOML loading and allows a single `ContentRuleset` load/validation
//! boundary across all editable campaign files.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

use super::Tech;
use super::native::TechnologyCatalog;

#[derive(Default)]
pub struct TraitWeights {
    pub economy: i32,
    pub science: i32,
    pub military: i32,
}

pub struct StrategyCatalog {
    pub crisis_economy_bonus: i32,
    pub war_military_bonus: i32,
    pub preparation_military_bonus: i32,
    pub space_science_bonus: i32,
    pub space_max_missing_techs: usize,
    pub space_min_city_shields: i32,
    pub space_research_want: i32,
    pub deficit_reserve_turns: i32,
    pub upkeep_buffer_turns: i32,
    pub reserve_refill_turns: i32,
    pub research_interest_want: i32,
    pub traits: BTreeMap<String, TraitWeights>,
}

pub struct RelationshipPolicy {
    pub trade_gain: i32,
    pub support_gain: i32,
    pub breach_grievance: i32,
    /// Grievance an AI leader holds when the human turns away its audience.
    pub audience_grievance: i32,
    pub rebuild_gain: i32,
    pub trade_cooldown_turns: i32,
    pub support_cooldown_turns: i32,
    pub decay_turns: i32,
    pub positive_decay: i32,
    pub grievance_decay: i32,
    pub caution_threshold: i32,
    pub attitude_divisor: i32,
    pub trade_score_divisor: i32,
    pub maximum_trade_adjustment_percent: i32,
    pub war_threshold_per_score: i32,
}

pub struct NegotiationPolicy {
    pub aid_minimum_trust: i32,
    pub aid_surplus_percent: i32,
    pub maximum_aid: i32,
    pub map_minimum_trust: i32,
    pub map_minimum_tiles: usize,
    pub map_tiles_per_gold: i64,
    pub map_seller_percent: i64,
    pub map_trait_bonus_percent: i64,
    pub maximum_map_value: i64,
    pub peace_income_horizon: i32,
    pub peace_visible_force_ratio: i64,
    pub peace_force_value: i64,
    pub maximum_peace_value: i64,
    /// Trust (love) lost for a demand, granted or not.
    pub demand_resentment: i32,
}

/// AI valuation of the Civ III treaty clauses beyond gold, technology, maps and
/// cities (contacts, workers, Right of Passage, Mutual Protection, Trade
/// Embargo and Military Alliance). The Conquests Civilopedia (`GCON_Agreements`)
/// defines the clauses but gives no values; these are the AI's own pricing,
/// covered by the AGENTS.md recorded exception "Civ III treaty clauses and
/// espionage unlock". The valuation logic that reads them lives in
/// `civcraft-sim/src/sim/politics/diplomacy/clauses.rs`.
pub struct ClausePolicy {
    /// What the AI will not do for an embargo it has no quarrel with.
    pub embargo_base_cost: i64,
    /// Extra embargo cost per trade route with the target.
    pub embargo_route_cost: i64,
    /// What the AI asks for letting another nation's army cross its land.
    pub passage_cost: i64,
    /// What the AI gains from passage through another nation's land.
    pub passage_value: i64,
    /// Love at which an exchange of passage costs a nation nothing.
    pub passage_friend_love: i64,
    /// What going to war for an ally is worth to one already fighting.
    pub ally_gained_value: i64,
    /// What it costs one who dislikes the target anyway.
    pub willing_war_cost: i64,
    /// What it costs anyone else.
    pub war_cost: i64,
    /// Love below which the AI will not go to war beside another nation
    /// (`ALLIANCE_TRUST_LOVE` in AGENTS.md): the threshold the former alliance
    /// pact asked for ("We simply do not trust you with an alliance yet").
    pub alliance_trust_love: i32,
    /// Turns before a computer player raises these pacts with someone again.
    pub ask_turns: i32,
    /// What giving an introduction costs.
    pub contact_cost: i64,
    /// What receiving an introduction is worth.
    pub contact_value: i64,
    /// Mutual Protection needs real friendship: love at which it breaks even.
    pub protection_break_even_love: i64,
    /// Value per point of love above (or below) the break-even love.
    pub protection_love_weight: i64,
    /// A worker is worth this many gold per shield it cost.
    pub worker_gold_per_shield: i64,
}

pub struct DiplomacyCatalog {
    pub cadence_turns: i32,
    /// Turns before an AI leader makes the human another proactive proposal,
    /// however the last one was answered (Freeciv's `asked_about_peace`).
    pub human_ask_cooldown_turns: i32,
    pub technologies_per_side: usize,
    pub seller_percent: i64,
    pub commercial_margin_percent: i64,
    pub liquidity_discount_percent: i64,
    pub scientific_bonus_percent: i64,
    pub trait_bonus_percent: i64,
    pub research_goal_bonus_percent: i64,
    pub military_need_bonus_percent: i64,
    pub military_minimum_trust: i32,
    pub military_minimum_power: i32,
    pub victory_technologies: Vec<String>,
    pub interests: BTreeMap<String, Vec<String>>,
    pub relationships: RelationshipPolicy,
    pub negotiations: NegotiationPolicy,
    pub clauses: ClausePolicy,
}

/// Situational AI government bias (custom, owner-authorized). No
/// government is barred: these percentages only scale advisor scores.
pub struct GovernmentSituationCatalog {
    /// Governments favored while the nation is at peace.
    pub peace: Vec<String>,
    /// Governments favored while at war with a real civilization.
    pub war: Vec<String>,
    /// Score bonus for the favored family of the current situation.
    pub situation_bias_percent: i32,
    /// Share of the wartime bias felt by a nation without a wartime trait.
    pub unwarlike_war_scale_percent: i32,
    /// Extra score bonus for the war family, in peace or war, for a nation
    /// with one of `wartime_traits`.
    pub trait_war_bias_percent: i32,
    /// Verified civilization traits that bias a nation toward the war family.
    pub wartime_traits: Vec<String>,
    /// A different government replaces the current one only when its biased
    /// score exceeds the current biased score by this percent.
    pub retention_margin_percent: i32,
    /// Extra percent a challenger must beat the current government by for
    /// each expected turn of anarchy, so a switch repays its cost. A design
    /// choice, not measured.
    pub anarchy_margin_percent_per_turn: i32,
}

pub struct VassalageCatalog {
    pub required_technology: String,
    pub voluntary_minimum_turns: i32,
    pub independence_size_percent: i64,
    pub retained_land_percent: i64,
    pub negotiation_cooldown_turns: i32,
    pub submission_force_ratio: i64,
    pub voluntary_minimum_trust: i32,
    pub minimum_peace_value: i64,
    pub maximum_protection_pressure_percent: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReligionAiRules {
    pub culture_goal_points: i64,
    pub culture_goal_bonus: i32,
    pub religious_culture_bonus: i32,
    pub recovery_gold_bonus: i32,
    pub content_growth_value: i32,
    pub content_unrest_value: i32,
    pub adoption_city_value: i32,
    pub switching_city_cost: i32,
    pub diplomacy_value: i32,
    pub ally_weight: i32,
    pub friend_weight: i32,
    pub local_defense_percent: i32,
    pub spread_percent: i32,
    pub foreign_spread_value: i32,
    pub research_cap_per_city: i32,
    pub research_native_priority_per_city: i32,
    pub research_max_steps: usize,
    pub research_cost_scale: i32,
    pub maximum_cities: usize,
    pub maximum_spread_targets: usize,
}

/// Stable faith identifier shared by the rules catalog and campaign saves.
/// Catalog and campaign validation check whether the numeric ID is known.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReligionId(u32);

impl ReligionId {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

// Scenario check details include IDs in debug-formatted tuples. Keep their numeric output.
impl std::fmt::Debug for ReligionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}

impl std::fmt::Display for ReligionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaithDefinition {
    pub id: ReligionId,
    pub name: String,
    pub tech: String,
    #[serde(skip)]
    pub resolved_tech: Option<Tech>,
    #[serde(default)]
    pub content: i32,
    #[serde(default)]
    pub culture: i32,
    #[serde(default)]
    pub gold: i32,
    #[serde(default)]
    pub science: i32,
    #[serde(default)]
    pub local_pressure: i32,
    #[serde(default)]
    pub outgoing_pressure: i32,
    #[serde(default)]
    pub trade_pressure: i32,
}

impl FaithDefinition {
    pub fn tech(&self) -> Tech {
        self.resolved_tech.expect("validated faith technology")
    }

    pub fn tech_name(&self) -> &'static str {
        self.tech().name()
    }

    pub fn bonus_description(&self) -> String {
        let mut parts = Vec::new();
        for (v, label) in [
            (self.content, "content citizen"),
            (self.culture, "culture"),
            (self.gold, "gold"),
            (self.science, "science"),
            (self.local_pressure, "local influence"),
            (self.outgoing_pressure, "outgoing pressure"),
            (self.trade_pressure, "trade spread pressure"),
        ] {
            if v > 0 {
                parts.push(format!("+{v} {label}"));
            }
        }
        parts.join(", ")
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReligionCatalog {
    pub faiths: Vec<FaithDefinition>,
    pub ai: ReligionAiRules,
    pub founding_influence: i32,
    pub maximum_influence: i32,
    pub unaligned_weight: i32,
    pub presence_percent: i32,
    pub conversion_percent: i32,
    pub retention_percent: i32,
    pub lead_percent: i32,
    pub decay_divisor: i32,
    pub holy_pressure: i32,
    pub community_pressure: i32,
    pub local_distance: i32,
    pub local_pressure: i32,
    pub trade_pressure: i32,
    pub incoming_cap: i32,
    pub cooldown_turns: i32,
    pub tolerant_culture: i32,
    pub devout_content: i32,
    pub devout_pressure: i32,
    pub missionary_pressure: i32,
    pub shared_attitude: i32,
    pub devout_difference: i32,
    pub missionary_difference: i32,
    pub ai_minimum_improvement: i32,
}

pub fn default_strategy() -> StrategyCatalog {
    let w = |economy, science, military| TraitWeights {
        economy,
        science,
        military,
    };
    StrategyCatalog {
        crisis_economy_bonus: 60,
        war_military_bonus: 40,
        preparation_military_bonus: 20,
        space_science_bonus: 40,
        space_max_missing_techs: 9,
        space_min_city_shields: 8,
        space_research_want: 200,
        deficit_reserve_turns: 3,
        upkeep_buffer_turns: 2,
        reserve_refill_turns: 5,
        research_interest_want: 4,
        traits: BTreeMap::from([
            ("agricultural".to_owned(), w(15, 0, 0)),
            ("commercial".to_owned(), w(20, 0, 0)),
            ("expansionist".to_owned(), w(10, 0, 5)),
            ("industrious".to_owned(), w(20, 0, 0)),
            ("militaristic".to_owned(), w(0, 0, 25)),
            ("religious".to_owned(), w(10, 0, 0)),
            ("scientific".to_owned(), w(0, 25, 0)),
            ("seafaring".to_owned(), w(10, 5, 0)),
        ]),
    }
}

pub fn default_diplomacy() -> DiplomacyCatalog {
    let list = |names: &[&str]| names.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let interests = BTreeMap::from([
        (
            "agricultural".to_owned(),
            list(&["Pottery", "Construction", "Sanitation"]),
        ),
        (
            "commercial".to_owned(),
            list(&["Currency", "Banking", "Economics", "The Corporation"]),
        ),
        (
            "expansionist".to_owned(),
            list(&["Map Making", "Navigation", "Magnetism", "Steam Power"]),
        ),
        (
            "industrious".to_owned(),
            list(&[
                "Masonry",
                "Construction",
                "Engineering",
                "Steam Power",
                "Industrialization",
                "Replaceable Parts",
            ]),
        ),
        (
            "militaristic".to_owned(),
            list(&[
                "Iron Working",
                "Feudalism",
                "Chivalry",
                "Military Tradition",
                "Nationalism",
                "Motorized Transportation",
                "Rocketry",
            ]),
        ),
        (
            "religious".to_owned(),
            list(&[
                "Ceremonial Burial",
                "Mysticism",
                "Polytheism",
                "Monarchy",
                "Theology",
            ]),
        ),
        (
            "scientific".to_owned(),
            list(&[
                "Writing",
                "Literature",
                "Education",
                "Theory of Gravity",
                "Scientific Method",
                "Computers",
            ]),
        ),
        (
            "seafaring".to_owned(),
            list(&["Map Making", "Navigation", "Magnetism", "Combustion"]),
        ),
    ]);
    DiplomacyCatalog {
        cadence_turns: 6,
        human_ask_cooldown_turns: 12,
        technologies_per_side: 8,
        seller_percent: 75,
        commercial_margin_percent: 10,
        liquidity_discount_percent: 10,
        scientific_bonus_percent: 10,
        trait_bonus_percent: 20,
        research_goal_bonus_percent: 35,
        military_need_bonus_percent: 25,
        military_minimum_trust: 1000,
        military_minimum_power: 3,
        victory_technologies: list(&["Space Flight", "Satellites", "Superconductor"]),
        interests,
        relationships: RelationshipPolicy {
            trade_gain: 8,
            support_gain: 20,
            breach_grievance: 50,
            // Owner decision (2026-12-10): turning away an audience lowers the
            // leader's attitude a little, a fifth of a broken pact.
            audience_grievance: 10,
            rebuild_gain: 4,
            trade_cooldown_turns: 6,
            support_cooldown_turns: 12,
            decay_turns: 12,
            positive_decay: 10,
            grievance_decay: 5,
            caution_threshold: 40,
            attitude_divisor: 5,
            trade_score_divisor: 10,
            maximum_trade_adjustment_percent: 10,
            war_threshold_per_score: 20,
        },
        negotiations: NegotiationPolicy {
            aid_minimum_trust: 5000,
            aid_surplus_percent: 25,
            maximum_aid: 200,
            map_minimum_trust: 1000,
            map_minimum_tiles: 8,
            map_tiles_per_gold: 2,
            map_seller_percent: 65,
            map_trait_bonus_percent: 25,
            maximum_map_value: 300,
            peace_income_horizon: 6,
            peace_visible_force_ratio: 2,
            peace_force_value: 10,
            maximum_peace_value: 500,
            demand_resentment: 3000,
        },
        clauses: ClausePolicy {
            embargo_base_cost: 80,
            embargo_route_cost: 30,
            passage_cost: 60,
            passage_value: 30,
            passage_friend_love: 100,
            ally_gained_value: 120,
            willing_war_cost: 60,
            war_cost: 600,
            alliance_trust_love: 100,
            ask_turns: 30,
            contact_cost: 50,
            contact_value: 40,
            protection_break_even_love: 150,
            protection_love_weight: 3,
            worker_gold_per_shield: 2,
        },
    }
}

pub fn default_government_situation() -> GovernmentSituationCatalog {
    let list = |names: &[&str]| names.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    GovernmentSituationCatalog {
        peace: list(&["Republic", "Democracy"]),
        war: list(&["Monarchy", "Communism", "Fascism", "Feudalism"]),
        situation_bias_percent: 20,
        unwarlike_war_scale_percent: 50,
        trait_war_bias_percent: 20,
        wartime_traits: list(&["militaristic"]),
        retention_margin_percent: 15,
        anarchy_margin_percent_per_turn: 3,
    }
}

pub fn default_vassalage() -> VassalageCatalog {
    VassalageCatalog {
        required_technology: "Feudalism".to_owned(),
        voluntary_minimum_turns: 10,
        independence_size_percent: 50,
        retained_land_percent: 50,
        negotiation_cooldown_turns: 10,
        submission_force_ratio: 3,
        voluntary_minimum_trust: 5000,
        minimum_peace_value: 100,
        maximum_protection_pressure_percent: 150,
    }
}

impl ReligionAiRules {
    fn validate(&self) -> Result<(), String> {
        if !(1..=20000).contains(&self.culture_goal_points) {
            return Err("religion ai.culture_goal_points out of 1..=20000".into());
        }
        for v in [
            self.culture_goal_bonus,
            self.religious_culture_bonus,
            self.recovery_gold_bonus,
            self.content_growth_value,
            self.content_unrest_value,
            self.adoption_city_value,
            self.switching_city_cost,
            self.diplomacy_value,
            self.local_defense_percent,
            self.spread_percent,
            self.foreign_spread_value,
            self.research_cap_per_city,
            self.research_native_priority_per_city,
        ] {
            if !(0..=200).contains(&v) {
                return Err(format!("religion AI parameter {v} out of 0..=200"));
            }
        }
        if !(1..=5).contains(&self.ally_weight) || !(1..=5).contains(&self.friend_weight) {
            return Err("religion AI ally/friend weights out of 1..=5".into());
        }
        if !(1..=10).contains(&self.research_max_steps)
            || !(1..=1000).contains(&self.research_cost_scale)
            || !(1..=32).contains(&self.maximum_cities)
            || !(1..=128).contains(&self.maximum_spread_targets)
        {
            return Err("religion AI search limits out of range".into());
        }
        Ok(())
    }
}

pub fn parse_religion(
    source: &str,
    technologies: &TechnologyCatalog,
) -> Result<ReligionCatalog, String> {
    let mut r: ReligionCatalog = toml::from_str(source).map_err(|err| err.to_string())?;
    if !(1..=10000).contains(&r.maximum_influence)
        || !(1..=r.maximum_influence).contains(&r.founding_influence)
        || !(1..=1000).contains(&r.unaligned_weight)
        || !(1..=1000).contains(&r.decay_divisor)
    {
        return Err("religion influence/decay constants out of range".into());
    }
    if !(1..=100).contains(&r.presence_percent)
        || r.presence_percent > r.retention_percent
        || r.retention_percent >= r.conversion_percent
        || r.conversion_percent > 100
        || !(1..=100).contains(&r.lead_percent)
    {
        return Err("religion threshold percentages invalid".into());
    }
    for v in [
        r.holy_pressure,
        r.community_pressure,
        r.local_pressure,
        r.trade_pressure,
        r.incoming_cap,
        r.devout_pressure,
        r.missionary_pressure,
    ] {
        if !(0..=100).contains(&v) {
            return Err(format!("religion pressure value {v} out of 0..=100"));
        }
    }
    if !(1..=10).contains(&r.local_distance) || !(1..=100).contains(&r.cooldown_turns) {
        return Err("religion distance or cooldown out of range".into());
    }
    for v in [
        r.tolerant_culture,
        r.devout_content,
        r.ai_minimum_improvement,
    ] {
        if !(0..=10).contains(&v) {
            return Err(format!("religion bonus/threshold {v} out of 0..=10"));
        }
    }
    if !(0..=20).contains(&r.shared_attitude)
        || !(-20..=0).contains(&r.devout_difference)
        || !(-20..=0).contains(&r.missionary_difference)
    {
        return Err("religion attitude modifiers out of range".into());
    }
    r.ai.validate()?;
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    if r.faiths.len() != 7 {
        return Err(format!("expected 7 faiths, found {}", r.faiths.len()));
    }
    for f in &mut r.faiths {
        if !(1..=7).contains(&f.id.get()) || !ids.insert(f.id) || !names.insert(f.name.clone()) {
            return Err(format!("invalid or duplicate faith {} ({})", f.id, f.name));
        }
        let tech_record = technologies
            .technologies
            .iter()
            .find(|t| t.id == f.tech)
            .ok_or_else(|| format!("faith {:?} references unknown tech {:?}", f.name, f.tech))?;
        f.resolved_tech = Some(Tech(tech_record.runtime_index));
        for v in [
            f.content,
            f.culture,
            f.gold,
            f.science,
            f.local_pressure,
            f.outgoing_pressure,
            f.trade_pressure,
        ] {
            if !(0..=2).contains(&v) {
                return Err(format!("faith {:?} bonus {v} out of 0..=2", f.name));
            }
        }
    }
    Ok(r)
}

#[cfg(test)]
mod technology_name_tests {
    use super::*;
    use crate::rules::Tech;

    /// Policy lists match `Tech::name()` exactly, so a name that is not a Civ III
    /// advance would silently never match. Every listed name must be real.
    #[test]
    fn diplomacy_policy_names_only_civ3_advances() {
        let policy = default_diplomacy();
        let names = policy
            .victory_technologies
            .iter()
            .chain(policy.interests.values().flatten());
        for name in names {
            let tech = Tech::from_name(name)
                .unwrap_or_else(|| panic!("{name:?} is not a Civ III advance"));
            assert_eq!(tech.name(), name, "use the advance's display name");
        }
    }
}

#[cfg(test)]
mod clause_policy_tests {
    use super::*;

    /// Pins the treaty-clause valuations moved here from the simulation's
    /// `clauses.rs`/`offers.rs` constants, so the move changes no AI pricing.
    #[test]
    fn clause_valuations_keep_their_recorded_exception_values() {
        let policy = default_diplomacy();
        let c = &policy.clauses;
        assert_eq!(
            [
                c.embargo_base_cost,
                c.embargo_route_cost,
                c.passage_cost,
                c.passage_value,
                c.passage_friend_love,
                c.ally_gained_value,
                c.willing_war_cost,
                c.war_cost,
                c.contact_cost,
                c.contact_value,
                c.protection_break_even_love,
                c.protection_love_weight,
                c.worker_gold_per_shield,
            ],
            [80, 30, 60, 30, 100, 120, 60, 600, 50, 40, 150, 3, 2]
        );
        assert_eq!((c.alliance_trust_love, c.ask_turns), (100, 30));
        assert_eq!(policy.negotiations.demand_resentment, 3000);
    }
}
