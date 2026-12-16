//! Diplomatic state, contact, offers, treaties, and war planning.

use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{BARBARIANS, EffectKind, HUMAN, Resource, Simulation, Tech, Unit};
use crate::sim::{Pact, TreatyMap};

pub(in crate::sim) use borders::Trespass;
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
    /// War weariness points, and what feeds them.
    pub(in crate::sim) weariness: crate::sim::military::war_weariness::WarWeariness,
    /// What an owner of land holds against a guest, as (owner, guest).
    pub(in crate::sim) trespasses: std::collections::BTreeMap<(usize, usize), Trespass>,
}
impl DiplomacyState {
    /// The one place that records what `doer` did to `victim` in war.
    pub(in crate::sim) fn record_war_damage(&mut self, doer: usize, victim: usize, amount: i32) {
        // A Privateer's victims know of no war.
        if amount > 0 && self.at_war(doer, victim) && doer != BARBARIANS && victim != BARBARIANS {
            *self.weariness.damage.entry((victim, doer)).or_default() += amount;
        }
    }
}

impl Simulation {
    fn remember_hidden_attitude(&mut self, owner: usize, other: usize, offset: i32) {
        self.diplomacy
            .weariness
            .hidden_attitude
            .insert((owner, other), offset);
    }
}

mod attitude;
pub(in crate::sim) mod borders;
mod clauses;
mod contact;
pub(in crate::sim) mod deals;
mod espionage;
mod needs;
mod news;
pub mod observation;
mod observer;
mod offers;
mod pacts;
pub(in crate::sim) mod relationships;
mod transitions;
pub(in crate::sim) mod vassalage;
mod vision;
#[cfg(feature = "desktop")]
pub use espionage::{EspionageAssets, EspionageRivalView};
pub use espionage::{EspionageMission, EspionageRisk};
#[cfg(any(test, feature = "scenarios"))]
pub use vassalage::VassalKind;
#[cfg(any(test, feature = "desktop"))]
pub use vassalage::VassalTerms;
// The offer types live in state so a computer seat's `Brain` can name them;
// their methods stay here.
pub use crate::sim::model::{Concessions, TreatyOffer};
#[cfg(test)]
mod contact_tests;

// The bit values are packed into the saved `Concessions.access`, so they stay
// beside it rather than with the shared `TreatyMap` type in state/model.
impl TreatyMap {
    fn flag(self) -> u64 {
        match self {
            Self::World => 2,
            Self::Territory => 8,
        }
    }
}

/// Adds `item` to a concession list unless it is already there.
pub(in crate::sim) fn insert_once<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// Removes every copy of `item` from a concession list.
pub(in crate::sim) fn remove_every<T: PartialEq>(list: &mut Vec<T>, item: &T) {
    list.retain(|known| known != item);
}

impl Concessions {
    const VALID_MASK: u64 = 10;

    /// A copy with one edit applied: concessions are values, so every setter
    /// returns a changed copy and leaves the offer it was called on alone.
    pub(in crate::sim) fn edited(&self, edit: impl FnOnce(&mut Self)) -> Self {
        let mut changed = self.clone();
        edit(&mut changed);
        changed
    }

    pub fn set_gold(&self, gold: i32) -> Self {
        self.edited(|c| c.gold = gold.max(0))
    }

    pub(crate) fn set_technology(&self, technology: Option<Tech>) -> Self {
        self.edited(|c| {
            c.technology = technology;
            c.additional_technologies.clear();
        })
    }

    pub fn technologies(&self) -> impl Iterator<Item = Tech> + '_ {
        self.technology
            .into_iter()
            .chain(self.additional_technologies.iter().copied())
    }

    pub fn add_technology(&self, tech: Tech) -> Self {
        self.edited(|c| {
            if c.technologies().any(|existing| existing == tech) {
                return;
            }
            if c.technology.is_none() {
                c.technology = Some(tech);
            } else {
                c.additional_technologies.push(tech);
            }
        })
    }

    pub fn remove_technology(&self, tech: Tech) -> Self {
        self.edited(|c| {
            if c.technology == Some(tech) {
                c.technology = if c.additional_technologies.is_empty() {
                    None
                } else {
                    Some(c.additional_technologies.remove(0))
                };
            } else {
                remove_every(&mut c.additional_technologies, &tech);
            }
        })
    }

    pub(in crate::sim) fn technologies_are_unique(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        self.technologies().all(|tech| seen.insert(tech.0))
            && (self.technology.is_some() || self.additional_technologies.is_empty())
    }

    pub fn set_map(&self, map: Option<TreatyMap>) -> Self {
        self.edited(|c| match map {
            Some(map) => c.access |= map.flag(),
            None => c.access &= !Self::VALID_MASK,
        })
    }

    pub fn remove_map(&self, map: TreatyMap) -> Self {
        self.edited(|c| c.access &= !map.flag())
    }

    pub fn set_city(&self, city: Option<CityId>) -> Self {
        self.edited(|c| match city {
            Some(id) => insert_once(&mut c.cities, id),
            None => c.cities.clear(),
        })
    }

    pub fn remove_city(&self, city: CityId) -> Self {
        self.edited(|c| remove_every(&mut c.cities, &city))
    }

    pub fn cities(&self) -> &[CityId] {
        &self.cities
    }

    pub(crate) fn cities_are_unique(&self) -> bool {
        let mut ids = std::collections::BTreeSet::new();
        self.cities.iter().all(|&id| ids.insert(id))
    }

    #[cfg(test)]
    fn with_city(&self, id: CityId) -> Self {
        self.set_city(Some(id))
    }

    fn valid_access(&self) -> bool {
        self.access & !Self::VALID_MASK == 0
    }

    pub fn maps(&self) -> impl Iterator<Item = TreatyMap> + '_ {
        TreatyMap::ALL
            .into_iter()
            .filter(|map| self.access & map.flag() != 0)
    }

    pub fn passage(&self) -> bool {
        self.passage
    }

    pub fn set_passage(&self, passage: bool) -> Self {
        self.edited(|c| c.passage = passage)
    }

    pub fn protection(&self) -> bool {
        self.protection
    }

    pub fn set_protection(&self, protection: bool) -> Self {
        self.edited(|c| c.protection = protection)
    }

    pub fn alliances(&self) -> &[usize] {
        &self.alliances
    }

    pub fn add_alliance(&self, target: usize) -> Self {
        self.edited(|c| insert_once(&mut c.alliances, target))
    }

    pub fn remove_alliance(&self, target: usize) -> Self {
        self.edited(|c| remove_every(&mut c.alliances, &target))
    }

    pub fn embargoes(&self) -> &[usize] {
        &self.embargo
    }

    pub fn add_embargo(&self, target: usize) -> Self {
        self.edited(|c| insert_once(&mut c.embargo, target))
    }

    pub fn remove_embargo(&self, target: usize) -> Self {
        self.edited(|c| remove_every(&mut c.embargo, &target))
    }

    pub fn contacts(&self) -> &[usize] {
        &self.contacts
    }

    pub fn add_contact(&self, other: usize) -> Self {
        self.edited(|c| insert_once(&mut c.contacts, other))
    }

    pub fn remove_contact(&self, other: usize) -> Self {
        self.edited(|c| remove_every(&mut c.contacts, &other))
    }

    pub fn workers(&self) -> &[UnitId] {
        &self.workers
    }

    pub fn add_worker(&self, unit: UnitId) -> Self {
        self.edited(|c| insert_once(&mut c.workers, unit))
    }

    pub fn remove_worker(&self, unit: UnitId) -> Self {
        self.edited(|c| remove_every(&mut c.workers, &unit))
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

impl TreatyOffer {
    pub fn bundled(&self) -> bool {
        self.vassalage.is_some() || self.terms != [Concessions::default(), Concessions::default()]
    }

    /// This offer with a mutual protection pact added. A pact binds both
    /// nations, so it is written on both sides of the table.
    #[must_use]
    pub fn with_mutual_protection(&self) -> Self {
        let mut offer = self.clone();
        offer.terms = offer.terms.map(|side| side.set_protection(true));
        offer
    }

    /// This offer with a military alliance against `target` added. An alliance
    /// binds both nations, so it is written on both sides of the table.
    #[must_use]
    pub fn with_mutual_alliance(&self, target: usize) -> Self {
        let mut offer = self.clone();
        offer.terms = offer.terms.map(|side| side.add_alliance(target));
        offer
    }

    /// This offer with the mutual protection pact taken off both sides of the
    /// table, the inverse of [`Self::with_mutual_protection`].
    #[must_use]
    pub fn without_mutual_protection(&self) -> Self {
        let mut offer = self.clone();
        offer.terms = offer.terms.map(|side| side.set_protection(false));
        offer
    }

    /// This offer with the military alliance against `target` taken off both
    /// sides of the table, the inverse of [`Self::with_mutual_alliance`].
    #[must_use]
    pub fn without_mutual_alliance(&self, target: usize) -> Self {
        let mut offer = self.clone();
        offer.terms = offer.terms.map(|side| side.remove_alliance(target));
        offer
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) enum WarReason {
    Spoils,
    Hatred,
    Excuse,
    Alliance,
    Space,
    Behavior,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct WarPlan {
    pub(in crate::sim) countdown: i32,
    pub(in crate::sim) reason: WarReason,
    pub(in crate::sim) objective: Option<WarObjective>,
    #[serde(default)]
    pub(in crate::sim) readiness_waited: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WarObjectiveKind {
    #[default]
    Land,
    Naval,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WarObjective {
    pub city: CityId,
    pub muster_city: CityId,
    pub staging: (i32, i32),
    #[serde(default)]
    pub kind: WarObjectiveKind,
}

// ai/aitraits.c clips the effective trait before daidiplomacy.c computes
// its threshold in love units. Our diplomatic trust uses ten units per love.
pub(in crate::sim) fn aggression_war_threshold(value: i32) -> i32 {
    let aggression = value.clamp(1, 2500) as f32;
    ((1000.0 * (0.70 + aggression.sqrt() / 50.0 / 2.0) - 1000.0) as i32) * 10
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(in crate::sim) struct DiplomaticIntel {
    allied_with_enemy: Option<usize>,
    pub(in crate::sim) at_war_with_ally: Option<usize>,
    pub(in crate::sim) allied_with_ally: Option<usize>,
}

#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct DiplomaticMemory {
    pub(in crate::sim) spam: i32,
    pub(in crate::sim) asked_peace: i32,
    #[serde(default)]
    pub(in crate::sim) asked_clause_after: i32,
    pub(in crate::sim) strongest_pact: Pact,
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
pub(in crate::sim) enum DiplomaticIncident {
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
pub(in crate::sim) struct Relation {
    pub(in crate::sim) pact: Pact,
    pub(in crate::sim) first_contact: Option<i32>,
    pub(in crate::sim) cause_until: [i32; 2],
    pub(in crate::sim) trust: [i32; 2],
    pub(in crate::sim) offer: Option<TreatyOffer>,
    embassy: [bool; 2],
    #[serde(default)]
    spy: [Option<espionage::SpyAsset>; 2],
    #[serde(default)]
    failed_spy_plant_turn: [Option<i32>; 2],
    #[serde(default)]
    military_plans_until: [i32; 2],
    /// Earliest turn for another proactive economic evaluation of this pair.
    pub(in crate::sim) offer_after: i32,
    /// Turn the current war began, if it began by a recorded transition.
    /// Kept in the save layout; no rule reads this or `war_aggressor`.
    #[serde(default)]
    pub(in crate::sim) war_since: Option<i32>,
    /// Nation that declared the current war; `None` for a war it was drawn into.
    #[serde(default)]
    pub(in crate::sim) war_aggressor: Option<usize>,
}

impl Relation {
    /// What `seat`, one side of this pair, may know of it: the pact, first
    /// contact, when the current war began and who declared it, and its own
    /// embassy. Trust, grievances, offers, offer timing, both spies and
    /// military plans stay out. Builds an imagined game's diplomacy
    /// (`agent_api/imagined.rs`).
    pub(in crate::sim) fn public_to(&self, seat: usize, other: usize) -> Self {
        let side = usize::from(seat > other);
        let mut embassy = [false; 2];
        embassy[side] = self.embassy[side];
        Self {
            pact: self.pact,
            first_contact: self.first_contact,
            cause_until: [0; 2],
            trust: [0; 2],
            offer: None,
            embassy,
            spy: [None, None],
            failed_spy_plant_turn: [None; 2],
            military_plans_until: [0; 2],
            offer_after: 0,
            war_since: self.war_since,
            war_aggressor: self.war_aggressor,
        }
    }
}

#[cfg(test)]
impl Relation {
    /// Fills what this pair's `side` keeps to itself (embassy, spy, failed
    /// plant, military plans) and the pair's trust, grievance clocks and
    /// offers, for tests that a seat on the other side cannot learn them.
    pub(in crate::sim) fn fill_private_for_test(&mut self, side: usize) {
        self.embassy[side] = true;
        self.spy[side] = Some(espionage::SpyAsset { veteran: true });
        self.failed_spy_plant_turn[side] = Some(3);
        self.military_plans_until[side] = 99;
        self.trust = [4321, -1234];
        self.cause_until = [17, 19];
        self.offer = Some(TreatyOffer::default());
        self.offer_after = 42;
    }
}

impl crate::sim::diplomacy::DiplomacyState {
    pub(in crate::sim) fn relation_key(a: usize, b: usize) -> (usize, usize) {
        (a.min(b), a.max(b))
    }
    /// Returns a treaty only after first contact. Freeciv's no-contact
    /// diplomatic state is distinct from an explicit war despite both using
    /// `Pact::War` as this model's default storage value.
    pub fn contacted_pact(&self, a: usize, b: usize) -> Option<Pact> {
        self.relations
            .get(&Self::relation_key(a, b))
            .filter(|relation| relation.first_contact.is_some())
            .map(|relation| relation.pact)
    }
}

impl Simulation {
    pub fn contacted_pact(&self, a: usize, b: usize) -> Option<Pact> {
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
        self.sign_pact(first, second, pact);
        let relation = self
            .diplomacy
            .relations
            .entry(Self::relation_key(first, second))
            .or_default();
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
    pub(in crate::sim) fn informed_about(&self, owner: usize, other: usize) -> bool {
        self.has_embassy(owner, other)
            || self
                .diplomacy
                .relations
                .get(&Self::relation_key(owner, other))
                .is_some_and(|relation| relation.spy[usize::from(owner > other)].is_some())
    }

    pub(in crate::sim) fn grant_scenario_embassy(&mut self, holder: usize, host: usize) {
        self.scenario_contact_mut(holder, host).embassy[usize::from(holder > host)] = true;
    }

    pub(in crate::sim) fn relation_key(a: usize, b: usize) -> (usize, usize) {
        DiplomacyState::relation_key(a, b)
    }

    pub(in crate::sim) fn record_diplomatic_incident(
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
                || !self.is_classic(receiver)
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
            Pact::Peace => 1,
        }
    }

    fn record_war_incident(&mut self, violator: usize, victim: usize, prior: Pact) {
        // call_incident(VICTIM_ONLY) dispatches through the victim's callback;
        // dai_incident returns immediately when that victim is human.
        if !self.is_classic(victim) {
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
                || !self.is_classic(receiver)
                || self.benefits_from_ally_support(receiver, violator, victim)
            {
                continue;
            }
            let loss = 33
                + match strongest {
                    Pact::Peace => 33,
                    Pact::War => 0,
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

    pub(in crate::sim) fn record_provocation(&mut self, victim: usize, offender: usize) {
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

    /// Whether `victim` holds a current cause for war against `offender`.
    #[cfg(test)]
    pub(in crate::sim) fn has_provocation(&self, victim: usize, offender: usize) -> bool {
        self.diplomacy
            .relations
            .get(&Self::relation_key(victim, offender))
            .is_some_and(|relation| {
                relation.cause_until[usize::from(victim > offender)] > self.turn
            })
    }

    #[cfg(any(test, feature = "scenarios"))]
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

    pub(in crate::sim) fn action_success_casus_belli(
        &mut self,
        actor: &Unit,
        action: crate::rules::engine_rules::ActionId,
        victim: Option<usize>,
        target: (i32, i32),
    ) {
        let context = crate::sim::action_rules::SimulationRequirementContext::for_unit_at(
            self, actor, target,
        )
        .with_action(action)
        .with_relation_target(victim);
        let value = context.effect(EffectKind::CasusBelliSuccess);
        if value > 0
            && let Some(victim) = victim
        {
            self.record_provocation(victim, actor.owner);
        }
    }

    pub(in crate::sim) fn action_caught_casus_belli(
        &mut self,
        actor: &Unit,
        action: crate::rules::engine_rules::ActionId,
        victim: Option<usize>,
        target: (i32, i32),
    ) {
        let context = crate::sim::action_rules::SimulationRequirementContext::for_unit_at(
            self, actor, target,
        )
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
    }

    pub(in crate::sim) fn begin_diplomatic_phase(&mut self) {
        // daidata.c runs phase-begin love against the preceding intelligence,
        // then refreshes intelligence before unit activities progress.
        self.advance_ai_love();
        self.refresh_diplomatic_intelligence();
    }

    pub(in crate::sim) fn run_begin_phase_diplomacy(&mut self) {
        // srv_main.c:begin_phase runs each player's complete diplomacy action
        // pass after unit activities and revolutions, before unit planning.
        for owner in self.campaign_civilizations() {
            self.advance_ai_war_plans_for(owner);
            self.advance_diplomatic_offers_for(owner);
        }
    }

    /// Whether a nation we are not at war with holds (x, y) with a unit or a
    /// city. Its open land is free to enter (`0x5c4620`, LAT-07).
    pub(in crate::sim) fn treaty_blocks_move(&self, unit: &Unit, x: i32, y: i32) -> bool {
        let blocked = |owner| {
            !self.diplomacy.military_access(unit.owner, owner) && !self.at_war(unit.owner, owner)
        };
        self.any_unit_at(x, y, |other| {
            blocked(other.owner) && !self.may_fight((unit.owner, unit.kind), other)
        }) || self
            .city_at_cached(x, y)
            .is_some_and(|city| blocked(city.owner))
    }
}

impl Simulation {
    /// Whether (x, y) is land of a nation at peace with `owner` that gave it
    /// no Right of Passage.
    pub(in crate::sim) fn is_foreign_land(&self, owner: usize, x: i32, y: i32) -> bool {
        self.tile(x, y).owner.is_some_and(|host| {
            self.pact(owner, host) == Pact::Peace
                && !self.diplomacy.military_access(owner, host)
                && !self.diplomacy.passage_granted(host, owner)
        })
    }
}

/// Relation edits that computer players make. The step 5 boundary in
/// `docs/SIM_SPLIT_PLAN.md` keeps `agents/` and the AI diplomacy files from
/// writing `diplomacy` directly.
impl Simulation {
    /// Sets one side's trust in the pair `key` (`relation_key` order).
    pub(in crate::sim) fn set_relation_trust(
        &mut self,
        key: (usize, usize),
        side: usize,
        trust: i32,
    ) {
        self.diplomacy.relations.get_mut(&key).unwrap().trust[side] = trust;
    }

    /// Lowers `owner`'s trust in `target` by `amount`, down to `floor` at most.
    pub(in crate::sim) fn lower_trust(
        &mut self,
        owner: usize,
        target: usize,
        amount: i32,
        floor: i32,
    ) {
        let side = usize::from(owner > target);
        let relation = self
            .diplomacy
            .relations
            .get_mut(&Self::relation_key(owner, target))
            .unwrap();
        relation.trust[side] = (relation.trust[side] - amount).max(floor);
    }

    /// Drops `owner`'s trust in `target` for a war it prepared and withdraws
    /// the treaty offer pending between them.
    pub(in crate::sim) fn reset_trust_for_declared_war(&mut self, owner: usize, target: usize) {
        let relation = self
            .diplomacy
            .relations
            .get_mut(&Self::relation_key(owner, target))
            .unwrap();
        let trust = &mut relation.trust[usize::from(owner > target)];
        let love = *trust / 10;
        *trust = (if love > 0 { -1 } else { love } - 125) * 10;
        relation.offer = None;
    }

    /// Leaves a treaty offer pending for the other nation to answer.
    pub(in crate::sim) fn post_treaty_offer(&mut self, key: (usize, usize), offer: TreatyOffer) {
        self.diplomacy.relations.get_mut(&key).unwrap().offer = Some(offer);
    }

    /// Sets the earliest turn for the pair's next proactive economic review.
    pub(in crate::sim) fn schedule_trade_review(&mut self, key: (usize, usize), after: i32) {
        self.diplomacy.relations.get_mut(&key).unwrap().offer_after = after;
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod parity_tests;

#[cfg(test)]
mod agent_tests;

#[cfg(test)]
use crate::sim::Terrain;

/// Three nations with cities and a peace treaty between the human and
/// nation 1; shared by the diplomacy and AI war-planning tests.
#[cfg(test)]
pub(in crate::sim) fn war_planning_game() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    for (owner, (x, y)) in [(HUMAN, (8, 20)), (1, (12, 24)), (2, (18, 30))] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.create_city(owner, x, y);
    }
    game.turn = 30;
    game.sign_pact(HUMAN, 1, Pact::Peace);
    let relation = game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
    relation.first_contact = Some(1);
    relation.trust[1] = -5000;
    game.make_diplomatic_contact(HUMAN, 1);
    game
}
