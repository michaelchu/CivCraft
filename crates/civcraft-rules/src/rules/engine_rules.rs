//! The campaign's engine rules: effects, action enablers, extras and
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
mod effect_table;
mod evaluator;
mod extras;
mod great_leader;
mod identifiers;
mod loader;
mod settlement_ai;
mod veterancy;
pub use campaign::{IGTER_COST, INITIAL_CITY_RADIUS_SQ, MOVE_FRAGMENTS, POWER_FACTOR};
pub use combat::{BombardDefense, CombatRulesetSettings, TransportDefense};
#[cfg(test)]
pub use evaluator::action_enabled;
use evaluator::evaluate_indexed_action_enablers;
pub use evaluator::{
    ActionEvaluationError, EffectEvaluationError, RequirementContext, RequirementEvaluationError,
    campaign_effect, effect_value, requirements_met, sum_effects,
};
pub use extras::{
    ExtraRule, RoadRule, campaign_extras, extra_by_any_name, extra_by_name, road_by_name,
};
pub use great_leader::GreatLeaderSettings;
pub use identifiers::{ActionId, EffectKind, ExtraFlag, RequirementKind, TechFlag, TerrainFlag};
pub use settlement_ai::SettlementAiSettings;
pub use veterancy::{VeteranLevel, VeteranSystem};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesetData {
    pub effects: EffectSet,
    pub action_enablers: Vec<ActionEnabler>,
    action_index: ActionIndex,
}

/// Each action's enabler positions, in file order, built at load time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ActionIndex(Vec<Vec<usize>>);

impl ActionIndex {
    fn new(actions: impl IntoIterator<Item = (ActionId, usize)>) -> Self {
        let mut entries = vec![Vec::new(); ActionId::ALL.len()];
        for (action, index) in actions {
            entries[action as usize].push(index);
        }
        Self(entries)
    }

    fn get(&self, action: ActionId) -> &[usize] {
        self.0
            .get(action as usize)
            .map(Vec::as_slice)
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
    pub action: ActionId,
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
        self.action_index = ActionIndex::new(
            self.action_enablers
                .iter()
                .enumerate()
                .map(|(index, enabler)| (enabler.action, index)),
        );
    }

    pub fn action_enabled<A: RequirementContext, T: RequirementContext>(
        &self,
        action: ActionId,
        actor: &A,
        target: &T,
    ) -> Result<bool, ActionEvaluationError> {
        evaluate_indexed_action_enablers(
            &self.action_enablers,
            self.action_index.get(action),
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

/// Nominal published city-level effect percentages and content counts for one
/// building from the campaign's authoritative effect table.
///
/// This summary represents static, nominal building contributions under the
/// supported requirement subset (see [`RulesetData::published_building_effects`]).
/// It does **not** evaluate live city state, obsolescence, active wonders, or
/// mutual-exclusion replacement; use the full gameplay evaluator for effective
/// city-specific outputs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PublishedBuildingEffects {
    /// Nominal percentage bonus to city gold output (e.g. 50 for Marketplace/Bank/Stock Exchange,
    /// 75/50 for Palace under Despotism/Monarchy).
    pub gold_bonus_pct: i32,
    /// Nominal percentage bonus to city luxury output (e.g. 50 for Marketplace/Bank/Stock Exchange).
    pub luxury_bonus_pct: i32,
    /// Nominal percentage bonus to city science output (e.g. 50 for Library/University/Research Lab).
    pub science_bonus_pct: i32,
    /// Nominal percentage bonus to city shield output (e.g. 50 for Factory/Mfg. Plant/Power/Hydro/Solar
    /// Plant, 100 for Nuclear Plant).
    pub shield_bonus_pct: i32,
    /// Nominal unhappy citizens made content in the building's own city (e.g. 1 Temple, 2 Colosseum,
    /// 3 Cathedral).
    pub make_content: i32,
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
            .map(|effect| effect.value)
            .sum()
    }

    /// Nominal published city-level output bonuses and content faces owned by
    /// `building` under `government`, read directly from the authoritative
    /// effect table.
    ///
    /// # Contract
    ///
    /// - **Positive requirements:** Accepts `Building` at `City` range (matching
    ///   `building`), `Gov` at `Player` range (matching `government`), and (for
    ///   `OutputBonus` only) `OutputType` at `Local` range.
    /// - **Building prerequisites & power plants:** For `OutputBonus`, a city-level
    ///   `Factory` prerequisite alongside another building (such as `Mfg. Plant`,
    ///   `Power Plant`, `Hydro Plant`, `Solar Plant`, or `Nuclear Plant`) is
    ///   attributed to the plant itself rather than to `Factory`.
    /// - **Negative requirements & mutual exclusion:** Only negated `Building`
    ///   requirements at `City` range naming a *different* building (e.g.
    ///   `not(Building, "Nuclear Plant", City)` or `not(Building, "Palace", City)`)
    ///   are permitted as mutual-exclusion guards; each building reports its own
    ///   nominal standalone contribution. All other negated requirements (such as
    ///   negated `Gov`, `Tech`, or `MinSize`) are rejected.
    /// - **Government restrictions & missing context:** Government-gated effects
    ///   are included only when `government` is `Some(name)` matching the
    ///   requirement; passing `None` excludes government-gated effects.
    /// - **Wonder-derived bonuses & obsolescence:** Effects requiring `Player`-
    ///   or `Continent`-range buildings (e.g. Oracle, Sistine Chapel, Hoover Dam,
    ///   Internet) and live obsolescence checks are excluded.
    /// - **Unsupported combinations:** Any other requirement kind, range, or
    ///   negated guard causes the effect to be ignored so unsupported conditional
    ///   effects cannot silently leak into nominal summaries.
    pub fn published_building_effects(
        &self,
        building: crate::rules::Building,
        government: Option<&str>,
    ) -> PublishedBuildingEffects {
        let applies_to_building = |effect: &EffectRecord| {
            let mut names_target = false;
            for req in &effect.requirements {
                if !req.present {
                    // Only allow city-level mutual-exclusion guards against a different building
                    // (e.g. power-plant replacement or Forbidden Palace excluding Palace).
                    let is_other_city_building = req.kind == RequirementKind::Building
                        && req.range == RequirementRange::City
                        && matches!(
                            req.resolved,
                            Some(ResolvedRequirementValue::Building(other)) if other != building
                        );
                    if !is_other_city_building {
                        return false;
                    }
                    continue;
                }
                match req.kind {
                    RequirementKind::Building => {
                        if req.range != RequirementRange::City {
                            return false;
                        }
                        let Some(ResolvedRequirementValue::Building(req_building)) = req.resolved
                        else {
                            return false;
                        };
                        if req_building == building {
                            names_target = true;
                        } else if effect.kind == EffectKind::OutputBonus
                            && building != crate::rules::Building::FACTORY
                            && req_building == crate::rules::Building::FACTORY
                        {
                            // Power plants and Mfg. Plant require a Factory in the same city;
                            // attribute their nominal shield bonus to the plant itself.
                        } else {
                            return false;
                        }
                    }
                    RequirementKind::Gov => {
                        if req.range != RequirementRange::Player
                            || !government.is_some_and(|gov| req.matches_name(gov))
                        {
                            return false;
                        }
                    }
                    RequirementKind::OutputType => {
                        if effect.kind != EffectKind::OutputBonus
                            || req.range != RequirementRange::Local
                        {
                            return false;
                        }
                    }
                    _ => return false,
                }
            }
            names_target
        };

        let mut summary = PublishedBuildingEffects::default();
        for effect in self.effects.of_kind(EffectKind::OutputBonus) {
            if !applies_to_building(effect) {
                continue;
            }
            let value = effect.value as i32;
            for req in &effect.requirements {
                if req.present && req.kind == RequirementKind::OutputType {
                    if req.matches_name("Gold") {
                        summary.gold_bonus_pct += value;
                    } else if req.matches_name("Luxury") {
                        summary.luxury_bonus_pct += value;
                    } else if req.matches_name("Science") {
                        summary.science_bonus_pct += value;
                    } else if req.matches_name("Shield") {
                        summary.shield_bonus_pct += value;
                    }
                }
            }
        }
        for effect in self.effects.of_kind(EffectKind::MakeContent) {
            if applies_to_building(effect) {
                summary.make_content += effect.value as i32;
            }
        }
        summary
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
