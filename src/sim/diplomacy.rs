//! Diplomatic state, contact, offers, treaties, and war planning.

use super::{BARBARIANS, EffectKind, HUMAN, Resource, Simulation, Tech, Tile, Unit};

pub(in crate::sim) use deals::DealState;

/// Everything the campaign records about how civilizations relate: pacts and
/// contact, standing treaties, vassalage and the United Nations.
#[derive(Clone, Default)]
pub(in crate::sim) struct DiplomacyState {
    /// Each pair's pact and history, keyed with the lower slot first.
    pub(in crate::sim) relations: std::collections::BTreeMap<(usize, usize), Relation>,
    pub(in crate::sim) deals: DealState,
    pub(in crate::sim) vassalage: vassalage::VassalState,
    pub(in crate::sim) united_nations: super::united_nations::UnitedNations,
    /// The turn until which each pair stays in diplomatic contact.
    pub(in crate::sim) contact_until: std::collections::BTreeMap<(usize, usize), i32>,
}
#[cfg(any(test, feature = "desktop"))]
pub(crate) use deals::DealVerdict;
mod attitude;
mod clauses;
mod contact;
pub(in crate::sim) mod deals;
mod espionage;
mod needs;
pub(crate) mod observation;
mod observer;
mod offers;
mod pacts;
pub(in crate::sim) mod relationships;
mod trade_policy;
mod transitions;
pub(in crate::sim) mod vassalage;
mod vision;
#[cfg(any(test, feature = "scenarios"))]
pub(crate) use vassalage::VassalKind;
pub(crate) use vassalage::VassalTerms;
mod war_planning;
#[cfg(feature = "desktop")]
#[cfg(any(test, feature = "desktop"))]
pub(crate) use espionage::{EspionageAssets, EspionageRivalView};
pub(crate) use espionage::{EspionageMission, EspionageRisk};
#[cfg(test)]
pub(in crate::sim) use war_planning::war_planning_game;
#[cfg(test)]
#[path = "diplomacy/contact_tests.rs"]
mod contact_tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Pact {
    #[default]
    War,
    Ceasefire,
    Armistice,
    Peace,
    Alliance,
}

impl Pact {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::War => "War",
            Self::Ceasefire => "Ceasefire",
            Self::Armistice => "Armistice",
            Self::Peace => "Peace",
            Self::Alliance => "Alliance",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TreatyMap {
    World,
    Sea,
    /// Only the tiles inside the giver's borders (Civ III's territory map).
    Territory,
}

impl TreatyMap {
    pub(crate) const ALL: [Self; 3] = [Self::World, Self::Sea, Self::Territory];

    fn flag(self) -> u64 {
        match self {
            Self::World => 2,
            Self::Sea => 4,
            Self::Territory => 8,
        }
    }

    /// Whether `giver` can pass on what it knows of this tile in the map.
    pub(crate) fn includes(self, tile: &Tile, giver: usize) -> bool {
        match self {
            Self::World => true,
            Self::Sea => tile.terrain.is_water(),
            Self::Territory => tile.owner == Some(giver),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::World => "World map",
            Self::Sea => "Sea map",
            Self::Territory => "Territory map",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Concessions {
    pub(crate) gold: i32,
    pub(crate) technology: Option<Tech>,
    #[serde(default)]
    pub(in crate::sim) additional_technologies: Vec<Tech>,
    // Map flags remain packed; city clauses are a list because Freeciv permits
    // several distinct cities in one treaty.
    access: u64,
    cities: Vec<u32>,
    /// Per-turn items: these start a deal instead of changing hands once.
    pub(crate) gold_per_turn: i32,
    resources: Vec<Resource>,
    /// Right of Passage: the giver lets the receiver's military cross its
    /// borders while they are at peace.
    #[serde(default)]
    passage: bool,
    /// Mutual Protection: the giver defends the receiver. Treaties require it
    /// on both sides or neither.
    #[serde(default)]
    protection: bool,
    /// Trade Embargo: the giver stops trading with these civilizations.
    #[serde(default)]
    embargo: Vec<usize>,
    /// Military Alliance: the giver goes to war with these civilizations.
    /// Treaties require the same ones on both sides.
    #[serde(default)]
    alliances: Vec<usize>,
    /// Civilizations the giver introduces to the receiver.
    #[serde(default)]
    contacts: Vec<usize>,
    /// Worker units the giver hands over.
    #[serde(default)]
    workers: Vec<u32>,
}

impl Concessions {
    const VALID_MASK: u64 = 14;

    pub(crate) fn set_gold(&self, gold: i32) -> Self {
        Self {
            gold: gold.max(0),
            ..self.clone()
        }
    }

    pub(crate) fn set_technology(&self, technology: Option<Tech>) -> Self {
        Self {
            technology,
            additional_technologies: Vec::new(),
            ..self.clone()
        }
    }

    pub(crate) fn technologies(&self) -> impl Iterator<Item = Tech> + '_ {
        self.technology
            .into_iter()
            .chain(self.additional_technologies.iter().copied())
    }

    pub(crate) fn add_technology(&self, tech: Tech) -> Self {
        let mut changed = self.clone();
        if !changed.technologies().any(|existing| existing == tech) {
            if changed.technology.is_none() {
                changed.technology = Some(tech);
            } else {
                changed.additional_technologies.push(tech);
            }
        }
        changed
    }

    pub(crate) fn remove_technology(&self, tech: Tech) -> Self {
        let mut changed = self.clone();
        if changed.technology == Some(tech) {
            changed.technology = if changed.additional_technologies.is_empty() {
                None
            } else {
                Some(changed.additional_technologies.remove(0))
            };
        } else {
            changed
                .additional_technologies
                .retain(|&candidate| candidate != tech);
        }
        changed
    }

    pub(in crate::sim) fn technologies_are_unique(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        self.technologies().all(|tech| seen.insert(tech.0))
            && (self.technology.is_some() || self.additional_technologies.is_empty())
    }

    pub(crate) fn set_map(&self, map: Option<TreatyMap>) -> Self {
        let mut access = self.access;
        if let Some(map) = map {
            access |= map.flag();
        } else {
            access &= !Self::VALID_MASK;
        }
        Self {
            access,
            ..self.clone()
        }
    }

    pub(crate) fn remove_map(&self, map: TreatyMap) -> Self {
        Self {
            access: self.access & !map.flag(),
            ..self.clone()
        }
    }

    pub(crate) fn set_city(&self, city: Option<u32>) -> Self {
        let mut changed = self.clone();
        if let Some(id) = city {
            if !changed.cities.contains(&id) {
                changed.cities.push(id);
            }
        } else {
            changed.cities.clear();
        }
        changed
    }

    pub(crate) fn remove_city(&self, city: u32) -> Self {
        let mut changed = self.clone();
        changed.cities.retain(|&id| id != city);
        changed
    }

    pub(crate) fn cities(&self) -> &[u32] {
        &self.cities
    }

    pub(crate) fn cities_are_unique(&self) -> bool {
        let mut ids = std::collections::BTreeSet::new();
        self.cities.iter().all(|&id| ids.insert(id))
    }

    #[cfg(test)]
    fn with_city(&self, id: u32) -> Self {
        self.set_city(Some(id))
    }

    fn valid_access(&self) -> bool {
        self.access & !Self::VALID_MASK == 0
    }

    pub(crate) fn maps(&self) -> impl Iterator<Item = TreatyMap> + '_ {
        TreatyMap::ALL
            .into_iter()
            .filter(|map| self.access & map.flag() != 0)
    }

    pub(crate) fn passage(&self) -> bool {
        self.passage
    }

    pub(crate) fn set_passage(&self, passage: bool) -> Self {
        Self {
            passage,
            ..self.clone()
        }
    }

    pub(crate) fn protection(&self) -> bool {
        self.protection
    }

    pub(crate) fn set_protection(&self, protection: bool) -> Self {
        Self {
            protection,
            ..self.clone()
        }
    }

    pub(crate) fn alliances(&self) -> &[usize] {
        &self.alliances
    }

    pub(crate) fn add_alliance(&self, target: usize) -> Self {
        let mut changed = self.clone();
        if !changed.alliances.contains(&target) {
            changed.alliances.push(target);
        }
        changed
    }

    pub(crate) fn remove_alliance(&self, target: usize) -> Self {
        let mut changed = self.clone();
        changed.alliances.retain(|&known| known != target);
        changed
    }

    pub(crate) fn embargoes(&self) -> &[usize] {
        &self.embargo
    }

    pub(crate) fn add_embargo(&self, target: usize) -> Self {
        let mut changed = self.clone();
        if !changed.embargo.contains(&target) {
            changed.embargo.push(target);
        }
        changed
    }

    pub(crate) fn remove_embargo(&self, target: usize) -> Self {
        let mut changed = self.clone();
        changed.embargo.retain(|&known| known != target);
        changed
    }

    pub(crate) fn contacts(&self) -> &[usize] {
        &self.contacts
    }

    pub(crate) fn add_contact(&self, other: usize) -> Self {
        let mut changed = self.clone();
        if !changed.contacts.contains(&other) {
            changed.contacts.push(other);
        }
        changed
    }

    pub(crate) fn remove_contact(&self, other: usize) -> Self {
        let mut changed = self.clone();
        changed.contacts.retain(|&known| known != other);
        changed
    }

    pub(crate) fn workers(&self) -> &[u32] {
        &self.workers
    }

    pub(crate) fn add_worker(&self, unit: u32) -> Self {
        let mut changed = self.clone();
        if !changed.workers.contains(&unit) {
            changed.workers.push(unit);
        }
        changed
    }

    pub(crate) fn remove_worker(&self, unit: u32) -> Self {
        let mut changed = self.clone();
        changed.workers.retain(|&known| known != unit);
        changed
    }

    fn lists_are_unique(&self) -> bool {
        fn unique<T: Ord + Copy>(items: &[T]) -> bool {
            let mut seen = std::collections::BTreeSet::new();
            items.iter().all(|&item| seen.insert(item))
        }
        unique(&self.embargo)
            && unique(&self.alliances)
            && unique(&self.contacts)
            && unique(&self.workers)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct TreatyOffer {
    #[serde(default)]
    pub(crate) vassalage: Option<VassalTerms>,
    pub(crate) pact: Option<Pact>,
    // Terms are ordered by player ID.
    pub(crate) terms: [Concessions; 2],
}

impl TreatyOffer {
    pub(crate) fn bundled(&self) -> bool {
        self.vassalage.is_some() || self.terms != [Concessions::default(), Concessions::default()]
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum WarReason {
    Spoils,
    Hatred,
    Excuse,
    Alliance,
    Space,
    Behavior,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct WarPlan {
    pub(super) countdown: i32,
    pub(super) reason: WarReason,
    pub(super) objective: Option<WarObjective>,
    #[serde(default)]
    pub(super) readiness_waited: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum WarObjectiveKind {
    #[default]
    Land,
    Naval,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct WarObjective {
    pub(crate) city: u32,
    pub(crate) muster_city: u32,
    pub(crate) staging: (i32, i32),
    #[serde(default)]
    pub(crate) kind: WarObjectiveKind,
}

// ai/aitraits.c clips the effective trait before daidiplomacy.c computes
// its threshold in love units. Our diplomatic trust uses ten units per love.
fn aggression_war_threshold(value: i32) -> i32 {
    let aggression = value.clamp(1, 2500) as f32;
    ((1000.0 * (0.70 + aggression.sqrt() / 50.0 / 2.0) - 1000.0) as i32) * 10
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct DiplomaticIntel {
    allied_with_enemy: Option<usize>,
    at_war_with_ally: Option<usize>,
    allied_with_ally: Option<usize>,
}

#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct DiplomaticMemory {
    pub(super) spam: i32,
    pub(super) asked_peace: i32,
    pub(super) asked_alliance: i32,
    #[serde(default)]
    pub(super) asked_clause_after: i32,
    pub(super) asked_ceasefire: i32,
    pub(super) strongest_pact: Pact,
}

impl DiplomaticMemory {
    fn for_pair(a: usize, b: usize) -> Self {
        // daidata.c:dai_diplomacy_defaults starts spam deterministically.
        Self {
            spam: ((a + b) % 5) as i32,
            ..Self::default()
        }
    }
}

// Retain source incident categories even where the bundled rules do not
// currently grant a casus belli for that action.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(super) enum DiplomaticIncident {
    Snooping,
    Theft,
    UnitWeakening,
    UnitLoss,
    CityLoss,
    BuildingLoss,
    PopulationLoss,
    TerrainLoss,
    ExtraLoss,
    Misc,
    Nuclear,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Relation {
    pub(super) pact: Pact,
    pub(super) until: i32,
    first_contact: Option<i32>,
    cause_until: [i32; 2],
    pub(super) trust: [i32; 2],
    pub(super) offer: Option<TreatyOffer>,
    embassy: [bool; 2],
    #[serde(default)]
    spy: [Option<espionage::SpyAsset>; 2],
    #[serde(default)]
    failed_spy_plant_turn: [Option<i32>; 2],
    #[serde(default)]
    military_plans_until: [i32; 2],
    /// Earliest turn for another proactive economic evaluation of this pair.
    offer_after: i32,
    /// Turn the current war began, if it began by a recorded transition.
    #[serde(default)]
    pub(super) war_since: Option<i32>,
    /// Nation that declared the current war; `None` for a war it was drawn into.
    #[serde(default)]
    pub(super) war_aggressor: Option<usize>,
}

impl crate::sim::diplomacy::DiplomacyState {
    pub(in crate::sim) fn relation_key(a: usize, b: usize) -> (usize, usize) {
        (a.min(b), a.max(b))
    }
    /// Returns a treaty only after first contact. Freeciv's no-contact
    /// diplomatic state is distinct from an explicit war despite both using
    /// `Pact::War` as this model's default storage value.
    pub(crate) fn contacted_pact(&self, a: usize, b: usize) -> Option<Pact> {
        self.relations
            .get(&Self::relation_key(a, b))
            .filter(|relation| relation.first_contact.is_some())
            .map(|relation| relation.pact)
    }
}

impl Simulation {
    pub(crate) fn contacted_pact(&self, a: usize, b: usize) -> Option<Pact> {
        self.diplomacy.contacted_pact(a, b)
    }
}

#[cfg(any(test, feature = "scenarios"))]
impl Simulation {
    pub(in crate::sim) fn set_scenario_diplomacy(
        &mut self,
        first: usize,
        second: usize,
        pact: Pact,
        first_contact: i32,
        mut trust: [i32; 2],
    ) {
        // Signing peace during play starts an armistice. A fixture can
        // start after that armistice has already expired.
        self.sign_pact(
            first,
            second,
            if pact == Pact::Armistice {
                Pact::Peace
            } else {
                pact
            },
        );
        let relation = self
            .diplomacy
            .relations
            .entry(Self::relation_key(first, second))
            .or_default();
        if pact == Pact::Peace {
            relation.pact = Pact::Peace;
            relation.until = 0;
        }
        relation.first_contact = Some(first_contact);
        if first > second {
            trust.swap(0, 1);
        }
        relation.trust = trust;
    }
}

impl Simulation {
    fn scenario_contact_mut(&mut self, first: usize, second: usize) -> &mut Relation {
        assert!(
            first != second && first < self.civilization_count && second < self.civilization_count
        );
        let relation = self
            .diplomacy
            .relations
            .get_mut(&Self::relation_key(first, second));
        relation
            .filter(|relation| relation.first_contact.is_some())
            .expect("set up diplomatic contact before granting scenario access")
    }

    /// Whether an embassy or planted spy tells `owner` of `other`'s dealings.
    pub(super) fn informed_about(&self, owner: usize, other: usize) -> bool {
        self.has_embassy(owner, other)
            || self
                .diplomacy
                .relations
                .get(&Self::relation_key(owner, other))
                .is_some_and(|relation| relation.spy[usize::from(owner > other)].is_some())
    }

    pub(super) fn grant_scenario_embassy(&mut self, holder: usize, host: usize) {
        self.scenario_contact_mut(holder, host).embassy[usize::from(holder > host)] = true;
    }

    pub(super) fn relation_key(a: usize, b: usize) -> (usize, usize) {
        DiplomacyState::relation_key(a, b)
    }

    pub(super) fn record_diplomatic_incident(
        &mut self,
        violator: usize,
        victim: Option<usize>,
        incident: DiplomaticIncident,
        international: bool,
    ) {
        if violator >= self.players.len() {
            return;
        }
        let badness = match incident {
            DiplomaticIncident::Snooping | DiplomaticIncident::ExtraLoss => 2,
            DiplomaticIncident::Theft
            | DiplomaticIncident::UnitLoss
            | DiplomaticIncident::BuildingLoss
            | DiplomaticIncident::PopulationLoss => 5,
            DiplomaticIncident::UnitWeakening => 3,
            DiplomaticIncident::CityLoss => 10,
            DiplomaticIncident::TerrainLoss => 4,
            DiplomaticIncident::Misc => 1,
            DiplomaticIncident::Nuclear => 0,
        };
        for receiver in 0..self.players.len() {
            if receiver == violator
                || receiver == BARBARIANS
                || !self.players[receiver].ai
                || (!international && victim != Some(receiver))
            {
                continue;
            }
            let loss = if matches!(incident, DiplomaticIncident::Nuclear) {
                if victim == Some(receiver) {
                    300
                } else if victim == Some(violator) {
                    50
                } else {
                    100
                }
            } else if victim == Some(receiver) {
                badness * 1000 * if international { 2 } else { 1 } / 35
            } else if victim == Some(violator) {
                badness
            } else {
                badness * 2
            };
            let relation = self
                .diplomacy
                .relations
                .entry(Self::relation_key(receiver, violator))
                .or_default();
            let love = &mut relation.trust[usize::from(receiver > violator)];
            *love = (love.saturating_div(10).saturating_sub(loss)).saturating_mul(10);
        }
    }

    fn pact_rank(pact: Pact) -> i32 {
        match pact {
            Pact::War => 0,
            Pact::Ceasefire => 1,
            Pact::Armistice | Pact::Peace => 2,
            Pact::Alliance => 3,
        }
    }

    fn record_war_incident(&mut self, violator: usize, victim: usize, prior: Pact) {
        // call_incident(VICTIM_ONLY) dispatches through the victim's callback;
        // dai_incident returns immediately when that victim is human.
        if !self.players[victim].ai {
            return;
        }
        let strongest = [(violator, victim), (victim, violator)]
            .iter()
            .filter_map(|key| {
                self.ai
                    .memory
                    .diplomatic_memory
                    .get(key)
                    .map(|memory| memory.strongest_pact)
            })
            .chain([prior])
            .max_by_key(|&pact| Self::pact_rank(pact))
            .unwrap_or(Pact::War);
        for receiver in 0..self.players.len() {
            if receiver == violator
                || receiver == BARBARIANS
                || !self.players[receiver].ai
                || self.benefits_from_ally_support(receiver, violator, victim)
            {
                continue;
            }
            let loss = 33
                + match strongest {
                    Pact::Peace | Pact::Armistice => 33,
                    Pact::Alliance => 100,
                    _ => 0,
                };
            let relation = self
                .diplomacy
                .relations
                .entry(Self::relation_key(receiver, violator))
                .or_default();
            let trust = &mut relation.trust[usize::from(receiver > violator)];
            let mut love = trust.saturating_div(10).saturating_sub(loss);
            if receiver == victim {
                love = love.saturating_sub(333).min(-1);
            }
            *trust = love.saturating_mul(10);
        }
    }

    pub(super) fn record_provocation(&mut self, victim: usize, offender: usize) {
        if victim != offender && victim != BARBARIANS && offender != BARBARIANS {
            self.initialize_diplomatic_contact(victim, offender);
            let relation = self
                .diplomacy
                .relations
                .entry(Self::relation_key(victim, offender))
                .or_default();
            relation.first_contact.get_or_insert(self.turn);
            relation.cause_until[usize::from(victim > offender)] = self.turn + 2;
        }
    }

    pub(in crate::sim) fn set_scenario_provocation(&mut self, victim: usize, offender: usize) {
        self.record_provocation(victim, offender);
        if let Some(relation) = self
            .diplomacy
            .relations
            .get_mut(&Self::relation_key(victim, offender))
        {
            relation.cause_until[usize::from(victim > offender)] = self.turn + 3;
        }
    }

    pub(super) fn action_success_casus_belli(
        &mut self,
        actor: &Unit,
        action: &str,
        victim: Option<usize>,
        target: (i32, i32),
    ) {
        let context =
            super::action_rules::SimulationRequirementContext::for_unit_at(self, actor, target)
                .with_action(action)
                .with_relation_target(victim);
        let value = context.effect(EffectKind::CasusBelliSuccess);
        if value > 0
            && let Some(victim) = victim
        {
            self.record_provocation(victim, actor.owner);
        }
    }

    pub(super) fn action_caught_casus_belli(
        &mut self,
        actor: &Unit,
        action: &str,
        victim: Option<usize>,
        target: (i32, i32),
    ) {
        let context =
            super::action_rules::SimulationRequirementContext::for_unit_at(self, actor, target)
                .with_action(action)
                .with_relation_target(victim);
        let value = context.effect(EffectKind::CasusBelliCaught);
        if value > 0
            && let Some(victim) = victim
        {
            self.record_provocation(victim, actor.owner);
        }
    }

    pub(in crate::sim) fn advance_diplomacy(&mut self) {
        self.advance_vassalage();
        let turn = self.turn;
        let failed_plant_flags: Vec<_> = self
            .diplomacy
            .relations
            .iter()
            .flat_map(|(&key, relation)| {
                (0..2).filter_map(move |side| {
                    relation.failed_spy_plant_turn[side]
                        .filter(|failed_turn| turn > *failed_turn)
                        .map(|_| (key, side))
                })
            })
            .collect();
        for (key, side) in failed_plant_flags {
            if self.rand_below(3) == 0
                && let Some(relation) = self.diplomacy.relations.get_mut(&key)
            {
                relation.failed_spy_plant_turn[side] = None;
            }
        }
        let mut transitions = Vec::new();
        for (&(a, b), relation) in &mut self.diplomacy.relations {
            if relation.until > 0 && relation.until <= self.turn {
                let previous = relation.pact;
                relation.pact = if relation.pact == Pact::Armistice {
                    Pact::Peace
                } else {
                    Pact::War
                };
                relation.until = 0;
                relation.offer = None;
                if relation.pact == Pact::War {
                    // An expired ceasefire resumes the same war with its
                    // original start turn and declarer; only a war that
                    // somehow lost its record starts counting now.
                    relation.war_since.get_or_insert(self.turn);
                }
                transitions.push((a, b, previous, relation.pact));
            }
        }
        for (a, b, previous, pact) in transitions {
            let changes = self.plan_group_pact(a, b, pact, 0);
            let newly_expired: Vec<_> = changes
                .iter()
                .filter(|c| {
                    c.pact == Pact::Peace && self.pact(c.first, c.second) == Pact::Armistice
                })
                .map(|c| (c.first, c.second))
                .collect();
            self.commit_pact_changes(changes);
            for (first, second) in newly_expired {
                self.expel_armistice_units(first, second);
            }
            self.trace_diplomacy(
                a,
                b,
                "pact_changed",
                "treaty_timer_expired",
                Some(previous),
                None,
            );
            if pact == Pact::War {
                self.break_mutual_alliances_after_war(a, b);
                self.refresh_visibility();
            }
            if pact == Pact::Peace {
                self.expel_armistice_units(a, b);
            }
            if a == HUMAN || b == HUMAN {
                let other = if a == HUMAN { b } else { a };
                self.add_event(format!(
                    "{} with {}.",
                    if pact == Pact::Peace {
                        "Peace entered into force"
                    } else {
                        "Ceasefire expired"
                    },
                    self.players[other].name
                ));
            }
        }
    }

    pub(super) fn begin_diplomatic_phase(&mut self) {
        // daidata.c runs phase-begin love against the preceding intelligence,
        // then refreshes intelligence before unit activities progress.
        self.advance_ai_love();
        self.refresh_diplomatic_intelligence();
    }

    pub(super) fn run_begin_phase_diplomacy(&mut self) {
        // srv_main.c:begin_phase runs each player's complete diplomacy action
        // pass after unit activities and revolutions, before unit planning.
        for owner in self.campaign_civilizations() {
            self.advance_ai_war_plans_for(owner);
            self.advance_diplomatic_offers_for(owner);
        }
    }

    pub(super) fn treaty_blocks_move(&self, unit: &Unit, x: i32, y: i32) -> bool {
        let blocked = |owner| {
            !self.diplomacy.military_access(unit.owner, owner) && !self.at_war(unit.owner, owner)
        };
        let occupied = self.any_unit_at(x, y, |other| blocked(other.owner))
            || self
                .city_at_cached(x, y)
                .is_some_and(|city| blocked(city.owner));
        occupied
            || !unit.kind.is_civilian()
                && self.tile(x, y).owner.is_some_and(|owner| {
                    self.pact(unit.owner, owner) == Pact::Peace
                        && !self.diplomacy.military_access(unit.owner, owner)
                        && !self.diplomacy.passage_granted(owner, unit.owner)
                })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod parity_tests;
