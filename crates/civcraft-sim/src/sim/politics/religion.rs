//! Owner-authorized religion: bounded influence, automatic spread and public faith.
use crate::rules::native::ReligionCatalog;
pub use crate::rules::native::{FaithDefinition, ReligionId};
use crate::sim::CityId;
#[cfg(test)]
use crate::sim::HUMAN;
use crate::sim::notifications::{NotificationCategory, NotificationPriority};
use crate::sim::{BARBARIANS, City, MAX_CIVILIZATIONS, Simulation, trace};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod spread;
#[cfg(test)]
mod tests;

pub(in crate::sim) fn rules() -> &'static ReligionCatalog {
    crate::rules::native::religion()
}
pub(in crate::sim) fn definition(id: ReligionId) -> Option<&'static FaithDefinition> {
    rules().faiths.iter().find(|f| f.id == id)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FaithPolicy {
    #[default]
    Tolerant,
    Devout,
    Missionary,
}
impl FaithPolicy {
    pub const ALL: [Self; 3] = [Self::Tolerant, Self::Devout, Self::Missionary];
    pub fn name(self) -> &'static str {
        match self {
            Self::Tolerant => "Tolerant",
            Self::Devout => "Devout",
            Self::Missionary => "Missionary",
        }
    }
    #[cfg(feature = "desktop")]
    pub fn description(self) -> String {
        let r = rules();
        match self {
            Self::Tolerant => format!(
                "+{} culture in cities with a dominant faith; no different-faith penalty.",
                r.tolerant_culture
            ),
            Self::Devout => format!(
                "+{} content citizen, +{} local influence in declared-faith cities; {} attitude to other faiths.",
                r.devout_content, r.devout_pressure, r.devout_difference
            ),
            Self::Missionary => format!(
                "+{} outgoing declared-faith pressure; {} attitude to other faiths.",
                r.missionary_pressure, r.missionary_difference
            ),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Religion {
    pub id: ReligionId,
    pub name: String,
    pub emblem: u8,
    pub founder: usize,
    pub holy_city: CityId,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(in crate::sim) struct CityFaith {
    pub(in crate::sim) influence: BTreeMap<ReligionId, i32>,
    dominant: Option<ReligionId>,
    announced: BTreeSet<ReligionId>,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct NationalFaith {
    pub declared: Option<ReligionId>,
    pub policy: FaithPolicy,
    changed: Option<i32>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(in crate::sim) struct ReligionState {
    pub religions: Vec<Religion>,
    pub(in crate::sim) cities: BTreeMap<CityId, CityFaith>,
    nations: BTreeMap<usize, NationalFaith>,
}
#[derive(Serialize)]
struct ReligionEvent {
    action: &'static str,
    owner: usize,
    city: Option<CityId>,
    faith: Option<ReligionId>,
    policy: Option<FaithPolicy>,
}
impl trace::Payload for ReligionEvent {
    const KIND: &'static str = "religion.change";
}

fn dominant(state: &CityFaith) -> Option<ReligionId> {
    let r = rules();
    let total = r.unaligned_weight + state.influence.values().sum::<i32>();
    let candidate = state
        .influence
        .iter()
        .max_by_key(|(id, v)| (**v, std::cmp::Reverse(**id)));
    if let Some((&id, &value)) = candidate {
        let second = state
            .influence
            .iter()
            .filter(|(other, _)| **other != id)
            .map(|(_, v)| *v)
            .max()
            .unwrap_or(0);
        if value * 100 >= total * r.conversion_percent
            && (value - second) * 100 >= total * r.lead_percent
        {
            return Some(id);
        }
    }
    state.dominant.filter(|id| {
        state.influence.get(id).copied().unwrap_or(0) * 100 >= total * r.retention_percent
    })
}
impl ReligionState {
    /// What `seat` knows of the world's faiths, for an imagined game
    /// (`agent_api/imagined.rs`): which faiths have been founded (the
    /// Religion screen shows every seat), each with its founder and holy
    /// city only when the seat founded it, otherwise the barbarian slot and
    /// no city as unknowns; the faith of its own cities, as their screens
    /// show it; and its own national faith. `assumed` faiths count as
    /// founded elsewhere too. Convert the agent’s raw catalog numbers here.
    pub(in crate::sim) fn known_to(
        &self,
        seat: usize,
        seat_cities: &[CityId],
        assumed: &[u32],
    ) -> Self {
        let unknown = |id: ReligionId| {
            definition(id).map(|faith| Religion {
                id,
                name: faith.name.clone(),
                emblem: id.get().saturating_sub(1) as u8,
                founder: BARBARIANS,
                holy_city: CityId::new(0),
            })
        };
        let mut religions: Vec<Religion> = self
            .religions
            .iter()
            .filter_map(|religion| {
                if religion.founder == seat {
                    Some(religion.clone())
                } else {
                    unknown(religion.id)
                }
            })
            .collect();
        for id in assumed.iter().copied().map(ReligionId::new) {
            if !religions.iter().any(|religion| religion.id == id)
                && let Some(religion) = unknown(id)
            {
                religions.push(religion);
            }
        }
        Self {
            religions,
            cities: self
                .cities
                .iter()
                .filter(|(city, _)| seat_cities.contains(city))
                .map(|(&city, faith)| (city, faith.clone()))
                .collect(),
            nations: self
                .nations
                .get(&seat)
                .map(|&faith| BTreeMap::from([(seat, faith)]))
                .unwrap_or_default(),
        }
    }

    pub fn national_faith(&self, owner: usize) -> NationalFaith {
        self.nations.get(&owner).copied().unwrap_or_default()
    }
    pub(in crate::sim) fn religion_name(&self, id: ReligionId) -> &str {
        self.religions
            .iter()
            .find(|f| f.id == id)
            .map_or("Unknown faith", |f| f.name.as_str())
    }
    pub(in crate::sim) fn religion_cooldown(&self, owner: usize, turn: i32) -> i32 {
        self.national_faith(owner).changed.map_or(0, |t| {
            t.saturating_add(rules().cooldown_turns)
                .saturating_sub(turn)
                .max(0)
        })
    }
    pub(in crate::sim) fn faith_present(&self, city: CityId, id: ReligionId) -> bool {
        self.cities.get(&city).is_some_and(|s| {
            s.influence.get(&id).copied().unwrap_or(0) * 100
                >= rules().presence_percent
                    * (rules().unaligned_weight + s.influence.values().sum::<i32>())
        })
    }
    pub(in crate::sim) fn religion_attitude(&self, owner: usize, other: usize) -> i32 {
        let a = self.national_faith(owner);
        let b = self.national_faith(other);
        match (a.declared, b.declared) {
            (Some(x), Some(y)) if x == y => rules().shared_attitude,
            (Some(_), Some(_)) => match a.policy {
                FaithPolicy::Tolerant => 0,
                FaithPolicy::Devout => rules().devout_difference,
                FaithPolicy::Missionary => rules().missionary_difference,
            },
            _ => 0,
        }
    }
    pub(in crate::sim) fn religion_culture(&self, city: &City) -> i32 {
        (if self.national_faith(city.owner).policy == FaithPolicy::Tolerant
            && self.city_dominant_faith(city.id).is_some()
        {
            rules().tolerant_culture
        } else {
            0
        }) + self.city_faith_definition(city).map_or(0, |f| f.culture)
    }
    pub(in crate::sim) fn religion_content(&self, city: &City) -> i32 {
        let n = self.national_faith(city.owner);
        (if n.policy == FaithPolicy::Devout
            && n.declared.is_some()
            && n.declared == self.city_dominant_faith(city.id)
        {
            rules().devout_content
        } else {
            0
        }) + self.city_faith_definition(city).map_or(0, |f| f.content)
    }
    pub(in crate::sim) fn city_faith_definition(
        &self,
        city: &City,
    ) -> Option<&'static FaithDefinition> {
        self.city_dominant_faith(city.id).and_then(definition)
    }
    pub(in crate::sim) fn religion_output(&self, city: &City, kind: &str) -> i32 {
        self.city_faith_definition(city).map_or(0, |f| match kind {
            "Science" => f.science,
            "Gold" => f.gold,
            _ => 0,
        })
    }
    pub(in crate::sim) fn city_dominant_faith(&self, city: CityId) -> Option<ReligionId> {
        self.cities.get(&city).and_then(|s| s.dominant)
    }
    pub(in crate::sim) fn religion_catalog(&self) -> &[Religion] {
        &self.religions
    }
    pub(in crate::sim) fn remove_city_religion(&mut self, city: CityId) {
        self.cities.remove(&city);
    }
}
impl Simulation {
    pub fn national_faith(&self, owner: usize) -> NationalFaith {
        self.religion.national_faith(owner)
    }
    pub(crate) fn religion_cooldown(&self, owner: usize) -> i32 {
        self.religion.religion_cooldown(owner, self.turn)
    }
    pub fn religion_attitude(&self, owner: usize, other: usize) -> i32 {
        self.religion.religion_attitude(owner, other)
    }
    pub fn city_dominant_faith(&self, city: CityId) -> Option<ReligionId> {
        self.religion.city_dominant_faith(city)
    }
    pub fn religion_catalog(&self) -> &[Religion] {
        self.religion.religion_catalog()
    }
    pub(crate) fn can_found_religion(&self, owner: usize, city: CityId, id: ReligionId) -> bool {
        owner < self.civilization_count
            && owner != BARBARIANS
            && self.game_over.is_none()
            && self.city_by_id(city).is_some_and(|c| c.owner == owner)
            && !self
                .religion
                .religions
                .iter()
                .any(|f| f.founder == owner || f.id == id)
            && definition(id).is_some_and(|f| self.has_tech(owner, f.tech()))
    }
    pub(in crate::sim) fn found_religion(
        &mut self,
        owner: usize,
        city: CityId,
        id: ReligionId,
    ) -> bool {
        if !self.can_found_religion(owner, city, id) {
            return false;
        }
        let f = definition(id).unwrap();
        let name = &f.name;
        self.religion.religions.push(Religion {
            id,
            name: name.clone(),
            emblem: (id.get() - 1) as u8,
            founder: owner,
            holy_city: city,
        });
        let state = self.religion.cities.entry(city).or_default();
        state.influence.insert(id, rules().founding_influence);
        state.dominant = dominant(state);
        state.announced.insert(id);
        self.religion_event("founded", owner, Some(city), Some(id), None);
        if self.is_viewer(owner) {
            self.add_contextual_notification(
                format!("You founded {name}. Choose a declared faith and policy in Religion."),
                NotificationCategory::Religion,
                NotificationPriority::Important,
                Some(city),
                Some(owner),
            );
        }
        true
    }
    pub fn eligible_faiths(&self, owner: usize) -> Vec<ReligionId> {
        self.religion
            .religions
            .iter()
            .filter(|f| {
                self.cities
                    .iter()
                    .filter(|c| c.owner == owner)
                    .any(|c| self.religion.faith_present(c.id, f.id))
            })
            .map(|f| f.id)
            .collect()
    }
    pub(in crate::sim) fn declare_faith(
        &mut self,
        owner: usize,
        faith: Option<ReligionId>,
        policy: FaithPolicy,
    ) -> bool {
        if owner >= self.civilization_count
            || owner == BARBARIANS
            || self.game_over.is_some()
            || self.religion_cooldown(owner) > 0
            || faith.is_some_and(|id| !self.eligible_faiths(owner).contains(&id))
        {
            return false;
        }
        let old = self.national_faith(owner);
        if old.declared == faith && old.policy == policy {
            return false;
        }
        self.religion.nations.insert(
            owner,
            NationalFaith {
                declared: faith,
                policy,
                changed: Some(self.turn),
            },
        );
        self.religion_event("declared", owner, None, faith, Some(policy));
        if self.is_viewer(owner) || self.contacted_pact(self.viewer(), owner).is_some() {
            let subject = if self.is_viewer(owner) {
                "You".to_owned()
            } else {
                self.players[owner].name.clone()
            };
            let label = faith.map_or("no declared faith", |id| self.religion.religion_name(id));
            self.add_contextual_notification(
                format!("{subject}: {label}; {} policy.", policy.name()),
                NotificationCategory::Religion,
                if self.is_viewer(owner) {
                    NotificationPriority::Important
                } else {
                    NotificationPriority::Routine
                },
                None,
                Some(owner),
            );
        }
        true
    }
    fn religion_event(
        &mut self,
        action: &'static str,
        owner: usize,
        city: Option<CityId>,
        faith: Option<ReligionId>,
        policy: Option<FaithPolicy>,
    ) {
        let mut entities = vec![trace::Entity::Civilization(owner)];
        if let Some(id) = city {
            entities.push(trace::Entity::City(id));
        }
        self.trace.emit(
            self.turn,
            || entities,
            || ReligionEvent {
                action,
                owner,
                city,
                faith,
                policy,
            },
        );
    }
    #[cfg(feature = "desktop")]
    pub fn city_religion_summary(&self, city: CityId) -> String {
        let Some(c) = self.city(city).filter(|c| self.is_viewer(c.owner)) else {
            return "Religion: unavailable".into();
        };
        let Some(s) = self.religion.cities.get(&c.id) else {
            return "Religion: unaligned 100%".into();
        };
        let total = rules().unaligned_weight + s.influence.values().sum::<i32>();
        let mut used = 0;
        let shares: Vec<_> = s
            .influence
            .iter()
            .map(|(&id, &v)| {
                let pct = v * 100 / total;
                used += pct;
                format!(
                    "{} {}%{}",
                    self.religion.religion_name(id),
                    pct,
                    if s.dominant == Some(id) {
                        " (dominant)"
                    } else {
                        ""
                    }
                )
            })
            .collect();
        format!("{} · Unaligned {}%", shares.join(" · "), 100 - used)
    }

    pub(in crate::sim) fn valid_religion(&self) -> bool {
        let state = &self.religion;
        let valid_id = |id| state.religions.iter().any(|r| r.id == id);
        let mut ids = BTreeSet::new();
        let mut founders = BTreeSet::new();
        let mut names = BTreeSet::new();
        if state.religions.len() > self.civilization_count
            || state.religions.iter().any(|f| {
                f.id.get() == 0
                    || f.id.get() > MAX_CIVILIZATIONS as u32
                    || !ids.insert(f.id)
                    || f.founder >= self.civilization_count
                    || f.founder == BARBARIANS
                    || !founders.insert(f.founder)
                    || definition(f.id)
                        .is_none_or(|d| d.name != f.name || f.emblem != (f.id.get() - 1) as u8)
                    || f.name.trim() != f.name
                    || f.name.is_empty()
                    || f.name.chars().count() > 32
                    || f.name.chars().any(char::is_control)
                    || !names.insert(f.name.to_lowercase())
            })
        {
            return false;
        }
        state.cities.iter().all(|(id, s)| {
            self.city_by_id(*id).is_some()
                && s.influence
                    .iter()
                    .all(|(f, v)| valid_id(*f) && (1..=rules().maximum_influence).contains(v))
                && s.dominant.is_none_or(|f| {
                    valid_id(f)
                        && s.influence.get(&f).copied().unwrap_or(0) * 100
                            >= rules().retention_percent
                                * (rules().unaligned_weight + s.influence.values().sum::<i32>())
                })
                && s.announced.iter().all(|f| valid_id(*f))
        }) && state.nations.iter().all(|(owner, n)| {
            *owner < self.civilization_count
                && *owner != BARBARIANS
                && n.declared.is_none_or(valid_id)
                && n.changed.is_none_or(|t| t >= 0 && t <= self.turn)
        })
    }
}

#[cfg(feature = "desktop")]
pub struct CityFaithShare {
    pub name: String,
    pub percent: i32,
    pub dominant: bool,
}

#[cfg(feature = "desktop")]
pub struct ReligionManagementView {
    pub cities: Vec<(CityId, String)>,
    pub founding: Vec<FoundingOption>,
    pub faiths: Vec<(ReligionId, String)>,
    pub current: NationalFaith,
    pub cooldown: i32,
}
#[cfg(feature = "desktop")]
impl Simulation {
    /// Local influence shares, visible only for the human player's own cities.
    pub fn city_faith_shares(&self, city: CityId) -> Vec<CityFaithShare> {
        if self.city(city).is_none_or(|c| !self.is_viewer(c.owner)) {
            return Vec::new();
        }
        let state = self.religion.cities.get(&city);
        let total =
            rules().unaligned_weight + state.map_or(0, |s| s.influence.values().sum::<i32>());
        let mut shares = Vec::new();
        let mut used = 0;
        if let Some(state) = state {
            for (&id, &influence) in &state.influence {
                let percent = influence * 100 / total;
                used += percent;
                shares.push(CityFaithShare {
                    name: self.religion.religion_name(id).to_owned(),
                    percent,
                    dominant: state.dominant == Some(id),
                });
            }
        }
        shares.push(CityFaithShare {
            name: "Unaligned".into(),
            percent: 100 - used,
            dominant: false,
        });
        shares
    }

    pub fn religion_management_view(&self) -> ReligionManagementView {
        let n = self.national_faith(self.viewer());
        let eligible = self.eligible_faiths(self.viewer());
        ReligionManagementView {
            cities: self
                .cities
                .iter()
                .filter(|c| self.is_viewer(c.owner))
                .map(|c| (c.city_id(), c.name.clone()))
                .collect(),
            faiths: self
                .religion
                .religions
                .iter()
                .filter(|f| eligible.contains(&f.id) || n.declared == Some(f.id))
                .map(|f| (f.id, f.name.clone()))
                .collect(),
            founding: rules()
                .faiths
                .iter()
                .map(|f| FoundingOption {
                    id: f.id,
                    name: f.name.clone(),
                    requirement: f.tech_name().into(),
                    bonus: f.bonus_description(),
                    founded: self.religion.religions.iter().any(|r| r.id == f.id),
                    eligible: self
                        .cities
                        .iter()
                        .any(|c| self.can_found_religion(self.viewer(), c.id, f.id)),
                })
                .collect(),
            current: n,
            cooldown: self.religion_cooldown(self.viewer()),
        }
    }
    pub fn public_faith_summary(&self, owner: usize) -> String {
        if !self.is_viewer(owner) && self.contacted_pact(self.viewer(), owner).is_none() {
            return String::new();
        }
        let n = self.national_faith(owner);
        let name = n
            .declared
            .map_or("No declared faith", |id| self.religion.religion_name(id));
        format!(
            "{name} · {} · religion attitude {:+}",
            n.policy.name(),
            self.religion_attitude(owner, self.viewer())
        )
    }
}

#[derive(Clone, Serialize)]
pub struct ReligionSnapshot {
    religions: Vec<Religion>,
    nations: BTreeMap<usize, NationalFaith>,
    cities: Vec<ReligionCitySnapshot>,
}
#[derive(Clone, Serialize)]
struct ReligionCitySnapshot {
    city: CityId,
    owner: usize,
    influence: BTreeMap<ReligionId, i32>,
    dominant: Option<ReligionId>,
    unaligned_weight: i32,
}
impl Simulation {
    pub fn observe_religion(&self) -> ReligionSnapshot {
        ReligionSnapshot {
            religions: self.religion_catalog().to_vec(),
            nations: (0..self.civilization_count)
                .map(|id| (id, self.national_faith(id)))
                .collect(),
            cities: self
                .cities
                .iter()
                .map(|c| {
                    let s = self.religion.cities.get(&c.id).cloned().unwrap_or_default();
                    ReligionCitySnapshot {
                        city: c.id,
                        owner: c.owner,
                        influence: s.influence,
                        dominant: s.dominant,
                        unaligned_weight: rules().unaligned_weight,
                    }
                })
                .collect(),
        }
    }
}
#[cfg(any(test, feature = "scenarios"))]
impl CityFaith {
    pub(in crate::sim) fn fixture(
        influence: BTreeMap<ReligionId, i32>,
        dominant: Option<ReligionId>,
    ) -> Self {
        Self {
            influence,
            dominant,
            ..Default::default()
        }
    }
}

#[cfg(feature = "desktop")]
pub struct FoundingOption {
    pub id: ReligionId,
    pub name: String,
    pub requirement: String,
    pub bonus: String,
    pub founded: bool,
    pub eligible: bool,
}

#[cfg(feature = "desktop")]
impl Simulation {
    pub fn religion_research_unlocks(tech: crate::sim::Tech) -> Vec<&'static str> {
        rules()
            .faiths
            .iter()
            .filter(|f| f.tech() == tech)
            .map(|f| f.name.as_str())
            .collect()
    }
}
