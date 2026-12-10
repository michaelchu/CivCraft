//! The campaign's engine rules: effects, action enablers, extras, disasters and
//! settings, as Rust tables, plus the shared requirement evaluator.
//!
//! This module owns data shapes and shared conditional evaluation. It does not
//! own gameplay transitions; simulation subsystems provide a context that
//! resolves rule universals against their current state.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

mod action_enablers;
mod campaign;
mod combat;
mod disasters;
mod effect_table;
mod evaluator;
mod extras;
mod great_leader;
mod identifiers;
mod loader;
mod settlement_ai;
mod trade_routes;
mod veterancy;
pub use campaign::{
    CivilWarRulesetSettings, DISASTER_FREQUENCY, IGTER_COST, INITIAL_CITY_RADIUS_SQ, MIGRATION_PML,
    MOVE_FRAGMENTS, POWER_FACTOR, VeterancySettings,
};
pub use combat::{
    BombardDefense, CombatBonusKind, CombatRulesetSettings, TransportDefense, UnitCombatBonus,
};
pub use disasters::{Disaster, DisasterEffect, campaign_disasters};
#[cfg(test)]
pub use evaluator::action_enabled;
use evaluator::evaluate_indexed_action_enablers;
pub use evaluator::{
    ActionEvaluationError, EffectContext, EffectEvaluationError, RequirementContext,
    RequirementEvaluationError, campaign_effect, effect_value, requirements_met, sum_effects,
};
pub use extras::{
    ExtraRule, RoadRule, campaign_extras, extra_by_any_name, extra_by_name, road_by_name,
};
pub use great_leader::GreatLeaderSettings;
pub use identifiers::{EffectKind, RequirementKind, TerrainFlag};
pub use settlement_ai::SettlementAiSettings;
pub use trade_routes::{
    CaravanBonusStyle, GoodsSelection, TradeGoodFlag, TradeGoodRulesetRecord, TradeRevenueStyle,
    TradeRouteBonus, TradeRouteCancellation, TradeRouteRulesetSettings, TradeRouteType,
    TradeRouteTypeSettings,
};
pub use veterancy::{VeteranLevel, VeteranSystem};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesetData {
    pub effects: EffectSet,
    pub action_enablers: Vec<ActionEnabler>,
    action_index: RuleNameIndex,
}

/// Immutable name-to-record positions, built in file order at load time.
/// Query comparison folds ASCII without allocating a lowercase string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RuleNameIndex(Vec<(String, Vec<usize>)>);

impl RuleNameIndex {
    fn new(names: impl IntoIterator<Item = (String, usize)>) -> Self {
        let mut entries = std::collections::BTreeMap::<String, Vec<usize>>::new();
        for (name, index) in names {
            let positions = entries.entry(name.to_ascii_lowercase()).or_default();
            if positions.last() != Some(&index) {
                positions.push(index);
            }
        }
        Self(entries.into_iter().collect())
    }

    fn get(&self, name: &str) -> &[usize] {
        self.0
            .binary_search_by(|(key, _)| {
                key.bytes()
                    .cmp(name.bytes().map(|byte| byte.to_ascii_lowercase()))
            })
            .map(|index| self.0[index].1.as_slice())
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarSettings {
    pub start_year: i32,
    pub skip_year_0: bool,
    pub fragments_per_year: u32,
    pub positive_label: String,
    pub negative_label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResearchCostStyle {
    Linear,
    Conquests,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TechnologyLeakageStyle {
    Embassies,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TechnologyUpkeepStyle {
    Cities,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreeTechnologyStyle {
    Cheapest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevolutionType {
    RandomQuick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitUpkeepOutput {
    Food,
    Shield,
    Gold,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingUnitUpkeepOutputSettings {
    pub protected_flags: Vec<String>,
    /// Ordered Freeciv action names attempted when this output cannot be paid.
    pub actions: Vec<String>,
    pub wipe: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingUnitUpkeepSettings {
    pub food: MissingUnitUpkeepOutputSettings,
    pub shield: MissingUnitUpkeepOutputSettings,
    pub gold: MissingUnitUpkeepOutputSettings,
}

impl MissingUnitUpkeepSettings {
    pub fn for_output(&self, output: UnitUpkeepOutput) -> &MissingUnitUpkeepOutputSettings {
        match output {
            UnitUpkeepOutput::Food => &self.food,
            UnitUpkeepOutput::Shield => &self.shield,
            UnitUpkeepOutput::Gold => &self.gold,
        }
    }
}

/// Effective C2C3 research and revolution inputs. The selected ruleset is the
/// authority: settings that Freeciv leaves at engine defaults are materialized
/// explicitly in CivCraft's editable derivative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResearchRulesetSettings {
    pub cost_style: ResearchCostStyle,
    pub base_tech_cost: i32,
    pub min_tech_cost: i32,
    pub leakage_style: TechnologyLeakageStyle,
    pub upkeep_style: TechnologyUpkeepStyle,
    pub upkeep_divider: i32,
    pub free_technology_style: FreeTechnologyStyle,
    pub tech_steal_allow_holes: bool,
    pub tech_trade_allow_holes: bool,
    pub tech_trade_loss_allow_holes: bool,
    pub tech_parasite_allow_holes: bool,
    pub tech_loss_allow_holes: bool,
    pub sciencebox_percent: i32,
    pub tech_penalty_percent: i32,
    pub tech_leak_percent: i32,
    pub tech_loss_forgiveness_percent: i32,
    pub tech_loss_restore_percent: i32,
    pub tech_lost_recv_percent: i32,
    pub tech_lost_donor_percent: i32,
    pub diplomatic_bulb_cost_percent: i32,
    pub revolution_type: RevolutionType,
    pub revolution_length: i32,
}

#[allow(
    dead_code,
    reason = "complete Freeciv option set; the campaign selects a subset"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VictoryCondition {
    SpaceRace,
    Domination,
    Diplomatic,
    Culture,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    /// Freeciv universal type, e.g. `Tech`, `Terrain`, or `UnitTypeFlag`,
    /// resolved from the rule file's spelling once at load.
    pub kind: RequirementKind,
    /// A string, integer, or boolean universal value. Native rulesets use
    /// strings for most names and may use integers for numeric universals.
    pub name: RequirementValue,
    /// Runtime identity resolved during ruleset loading for stable campaign
    /// catalogs; the original spelling remains available for diagnostics.
    pub resolved: Option<ResolvedRequirementValue>,
    pub range: RequirementRange,
    pub present: bool,
    pub survives: bool,
    pub quiet: bool,
    pub source: RuleSourceLocation,
}

impl Requirement {
    pub fn matches_name(&self, expected: &str) -> bool {
        match (&self.resolved, &self.name) {
            (Some(ResolvedRequirementValue::Tech(value)), _) => {
                value.name().eq_ignore_ascii_case(expected)
            }
            (Some(ResolvedRequirementValue::Building(value)), _) => {
                value.data().name.eq_ignore_ascii_case(expected)
            }
            (Some(ResolvedRequirementValue::Terrain(value)), _) => {
                value.name().eq_ignore_ascii_case(expected)
            }
            (Some(ResolvedRequirementValue::UnitClassFlag(value)), _) => {
                value.name().eq_ignore_ascii_case(expected)
            }
            (_, RequirementValue::String(value)) => value.eq_ignore_ascii_case(expected),
            (_, RequirementValue::Integer(value)) => {
                value.to_string().eq_ignore_ascii_case(expected)
            }
            (_, RequirementValue::Bool(value)) => {
                (*value && expected.eq_ignore_ascii_case("TRUE"))
                    || (!*value && expected.eq_ignore_ascii_case("FALSE"))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolvedRequirementValue {
    Tech(crate::rules::Tech),
    Building(crate::rules::Building),
    Terrain(crate::world::Terrain),
    UnitClassFlag(crate::rules::unit_capabilities::UnitClassFlag),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleSourceLocation {
    pub file: PathBuf,
    pub section: String,
    pub key: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "the tables name universals by string; numeric values are part of the Freeciv model"
)]
pub enum RequirementValue {
    String(String),
    Integer(i64),
    Bool(bool),
}

#[allow(
    dead_code,
    reason = "complete Freeciv range set; the tables use a subset"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequirementRange {
    Local,
    Tile,
    CAdjacent,
    Adjacent,
    City,
    Traderoute,
    Continent,
    Player,
    Team,
    Alliance,
    World,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectRecord {
    pub rule_name: String,
    /// Effect identifiers are defined by the Freeciv engine. Rule files are
    /// resolved to the typed identifier once at load.
    pub kind: EffectKind,
    pub value: i64,
    pub multiplier: Option<String>,
    pub requirements: Vec<Requirement>,
}

/// A ruleset's effects in file order, indexed by engine effect type so that
/// evaluating one type never visits the records of another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EffectSet {
    records: Vec<EffectRecord>,
    /// Record positions per [`EffectKind`], preserving file order.
    by_kind: Vec<Vec<usize>>,
}

impl EffectSet {
    /// Effects of one engine type, in table order.
    pub fn of_kind(&self, kind: EffectKind) -> impl Iterator<Item = &EffectRecord> + '_ {
        self.by_kind
            .get(kind as usize)
            .into_iter()
            .flatten()
            .map(|&index| &self.records[index])
    }
}

impl From<Vec<EffectRecord>> for EffectSet {
    fn from(records: Vec<EffectRecord>) -> Self {
        let mut by_kind = vec![Vec::new(); EffectKind::ALL.len()];
        for (index, record) in records.iter().enumerate() {
            by_kind[record.kind as usize].push(index);
        }
        Self { records, by_kind }
    }
}

impl std::ops::Deref for EffectSet {
    type Target = [EffectRecord];

    fn deref(&self) -> &Self::Target {
        &self.records
    }
}

impl<'a> IntoIterator for &'a EffectSet {
    type Item = &'a EffectRecord;
    type IntoIter = std::slice::Iter<'a, EffectRecord>;

    fn into_iter(self) -> Self::IntoIter {
        self.records.iter()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionEnabler {
    pub rule_name: String,
    pub action: String,
    pub actor_requirements: Vec<Requirement>,
    pub target_requirements: Vec<Requirement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadError {
    pub file: Option<PathBuf>,
    pub section: Option<String>,
    pub key: Option<String>,
    pub line: Option<usize>,
    pub message: String,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(file) = &self.file {
            write!(f, "{}", file.display())?;
        }
        if let Some(line) = self.line {
            write!(f, ":{line}")?;
        }
        if let Some(section) = &self.section {
            write!(f, " [{section}")?;
            if let Some(key) = &self.key {
                write!(f, ".{key}")?;
            }
            write!(f, "]")?;
        }
        if self.file.is_some() || self.section.is_some() {
            write!(f, ": ")?;
        }
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for LoadError {}

impl RulesetData {
    fn build_lookup_indexes(&mut self) {
        self.action_index = RuleNameIndex::new(
            self.action_enablers
                .iter()
                .enumerate()
                .map(|(index, enabler)| (enabler.action.clone(), index)),
        );
    }

    pub fn action_enabled<A: RequirementContext, T: RequirementContext>(
        &self,
        action: &str,
        actor: &A,
        target: &T,
    ) -> Result<bool, ActionEvaluationError> {
        evaluate_indexed_action_enablers(
            &self.action_enablers,
            self.action_index.get(action),
            action,
            actor,
            target,
        )
    }

    /// Cache the single CivCraft campaign package once.
    pub fn campaign_default() -> &'static Self {
        static RULESET: OnceLock<RulesetData> = OnceLock::new();
        RULESET.get_or_init(|| {
            Self::build_campaign()
                .unwrap_or_else(|error| panic!("failed to load campaign ruleset: {error}"))
        })
    }
}

impl RulesetData {
    /// The government-only contribution. Contextual effects remain part of
    /// the full evaluator for callers that supply a player or city.
    pub fn government_base_effect(&self, government: &str, kind: EffectKind) -> i64 {
        self.effects
            .of_kind(kind)
            .filter(|effect| {
                matches!(&effect.requirements[..], [requirement]
                    if requirement.kind == RequirementKind::Gov
                        && requirement.range == RequirementRange::Player
                        && requirement.present
                        && requirement.matches_name(government))
            })
            .map(|effect| {
                assert!(
                    effect.multiplier.is_none(),
                    "a government base effect must be a scalar"
                );
                effect.value
            })
            .sum()
    }
}

impl LoadError {
    fn at_line(
        file: &Path,
        section: &str,
        key: &str,
        line: usize,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: Some(file.to_owned()),
            section: Some(section.to_owned()),
            key: Some(key.to_owned()),
            line: Some(line),
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests;
