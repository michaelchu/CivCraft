//! Civ III deals that keep flowing: gold and resources per turn.
use super::record::Deed;
use super::{BARBARIANS, Concessions, Pact, Resource, Simulation, Tech, TreatyOffer};
use crate::sim::military::war_weariness::is_combat_unit;
use crate::sim::{Building, City, DealId, PlayerSlot, UnitKind};

mod counter;
mod expiry;
mod renew_peace;

// Tradeable resources in conquests.biq GOOD record order.
const GOODS: [Resource; 16] = {
    use Resource::*;
    [
        Horses, Iron, Saltpeter, Coal, Oil, Rubber, Aluminum, Uranium, Wine, Furs, Dyes, Incense,
        Spice, Ivory, Silk, Gems,
    ]
};

/// `(good_index, supplier, receiver)` order from `0x58b6b0`.
type DealLapseKey = (usize, usize, usize);

/// A deal cannot be cancelled before it has run this long.
///
/// Source: Civ III's minimum term for ongoing agreements (docs/DEALS.md, "Term
/// and endings"). Neither `conquests.biq` RULE nor the Conquests Civilopedia
/// (`GCON_Agreements`) states the number, so it is part of the AGENTS.md
/// recorded exception "Civ III treaty clauses and espionage unlock", which
/// names `DEAL_TURNS` as the term of every ongoing clause.
pub const DEAL_TURNS: i32 = 20;

// 0x43d360 uses the extra faces from the next luxury, not existing unrest.
fn luxury_price(cities: i64, markets: i64, nth: usize, scarcity: i64) -> i64 {
    const FACES: [i64; 12] = [0, 1, 2, 4, 6, 9, 12, 16, 20, 24, 28, 32];
    let n = nth.clamp(1, 11);
    let value = cities + markets * (FACES[n] - FACES[n - 1] - 1);
    if value == 0 {
        return 0;
    }
    i64::from(DEAL_TURNS) * ((value + scarcity + 1) / 2)
}

fn strategic_price(uses: i64, cities: i64, scarcity: i64) -> i64 {
    i64::from(DEAL_TURNS) * (uses * (1 + cities / 3) + 2 * scarcity)
}

/// Conquests 442f60 and 4434c6 discount both streams equally.
pub(super) const GPT_VALUE: i64 = 18;

/// One agreement's per-turn items. The arrays are indexed like
/// `TreatyOffer::terms`: what each party gives, ordered by player id.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Deal {
    pub id: DealId,
    pub parties: (usize, usize),
    pub gold_per_turn: [i32; 2],
    pub resources: [Vec<Resource>; 2],
    pub started: i32,
    /// Peace signed in the same bundle as these ongoing items.
    #[serde(skip)]
    pub peace: bool,
    /// Right of Passage each side grants the other.
    #[serde(default)]
    pub passage: [bool; 2],
    /// A Mutual Protection pact binds both sides.
    #[serde(default)]
    pub protection: bool,
    /// Original offer lists, retained for save compatibility. A clause
    /// on either side binds both parties (Civilopedia GCON_Agreements).
    #[serde(default)]
    pub embargo: [Vec<usize>; 2],
    /// Civilizations the two have agreed to fight together.
    #[serde(default)]
    pub alliance: Vec<usize>,
}

impl Deal {
    pub(in crate::sim) fn embargo_targets(&self) -> impl Iterator<Item = usize> + '_ {
        let [first, second] = &self.embargo;
        first
            .iter()
            .chain(second.iter().filter(|id| !first.contains(id)))
            .copied()
    }

    /// Whether anything is paid or delivered turn by turn.
    pub(crate) fn has_payments(&self) -> bool {
        self.gold_per_turn != [0; 2] || self.resources.iter().any(|items| !items.is_empty())
    }

    fn partner_of(&self, party: usize) -> usize {
        let (a, b) = self.parties;
        if party == a { b } else { a }
    }

    /// Whether `party` still gives anything turn by turn.
    fn owed_by(&self, party: usize) -> bool {
        let side = usize::from(party == self.parties.1);
        self.gold_per_turn[side] != 0
            || !self.resources[side].is_empty()
            || self.passage[side]
            || self.protection
            || self.embargo_targets().next().is_some()
            || !self.alliance.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DealEnd {
    War,
    Cancelled,
    Unpaid,
    ResourceLost,
    Disconnected,
}

impl DealEnd {
    /// The same reason, as an agent seat is told it.
    fn news_reason(self) -> crate::sim::DealEndReason {
        use crate::sim::DealEndReason;
        match self {
            Self::War => DealEndReason::War,
            Self::Cancelled => DealEndReason::Cancelled,
            Self::Unpaid => DealEndReason::Unpaid,
            Self::ResourceLost => DealEndReason::ResourceLost,
            Self::Disconnected => DealEndReason::Disconnected,
        }
    }

    fn reason(self) -> &'static str {
        match self {
            Self::War => "war",
            Self::Cancelled => "it was cancelled",
            Self::Unpaid => "a payment was missed",
            Self::ResourceLost => "a resource is no longer available",
            Self::Disconnected => "the capitals are no longer connected",
        }
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct DealState {
    pub(in crate::sim) deals: Vec<Deal>,
    next_id: u32,
    /// Treasury change over each player's own processing last turn.
    income: std::collections::BTreeMap<usize, i32>,
}

impl DealState {
    /// What `seat` knows of the deals: its own, under their ids, and its own
    /// income. New ids count on from its highest, so the number of deals
    /// between others stays hidden.
    pub(in crate::sim) fn known_to(&self, seat: usize) -> Self {
        let deals: Vec<Deal> = self
            .deals
            .iter()
            .filter(|deal| deal.parties.0 == seat || deal.parties.1 == seat)
            .cloned()
            .collect();
        Self {
            next_id: deals.iter().map(|deal| deal.id.get()).max().unwrap_or(0),
            deals,
            income: self
                .income
                .get(&seat)
                .map(|&income| std::collections::BTreeMap::from([(seat, income)]))
                .unwrap_or_default(),
        }
    }
}

impl Concessions {
    pub fn set_gold_per_turn(&self, gold_per_turn: i32) -> Self {
        self.edited(|c| c.gold_per_turn = gold_per_turn.max(0))
    }

    pub fn add_resource(&self, resource: Resource) -> Self {
        self.edited(|c| super::insert_once(&mut c.resources, resource))
    }

    pub fn remove_resource(&self, resource: Resource) -> Self {
        self.edited(|c| super::remove_every(&mut c.resources, &resource))
    }

    pub fn resources(&self) -> &[Resource] {
        &self.resources
    }

    pub fn has_per_turn(&self) -> bool {
        self.gold_per_turn != 0
            || !self.resources.is_empty()
            || self.passage()
            || self.protection()
            || !self.embargoes().is_empty()
            || !self.alliances().is_empty()
    }
}

impl crate::sim::diplomacy::DiplomacyState {
    /// Whether the two are bound to fight `target` together.
    pub(crate) fn allied_against(&self, a: usize, b: usize, target: usize) -> bool {
        self.deals_between(a, b)
            .any(|deal| deal.alliance.contains(&target))
    }

    pub(crate) fn deals_between(&self, a: usize, b: usize) -> impl Iterator<Item = &Deal> {
        let key = Self::relation_key(a, b);
        self.deals
            .deals
            .iter()
            .filter(move |deal| deal.parties == key)
    }

    /// Whether either of the two is bound not to trade with the other.
    pub(crate) fn embargoed(&self, a: usize, b: usize) -> bool {
        a != b && (self.embargoes_target(a, b) || self.embargoes_target(b, a))
    }

    /// Whether `embargoer` has promised to stop trading with `target`.
    pub(in crate::sim) fn embargoes_target(&self, embargoer: usize, target: usize) -> bool {
        self.deals.deals.iter().any(|deal| {
            (deal.parties.0 == embargoer || deal.parties.1 == embargoer)
                && deal.embargo_targets().any(|id| id == target)
        })
    }

    /// Gold `owner` has promised to pay each turn.
    pub(in crate::sim) fn gold_promised(&self, owner: usize) -> i32 {
        self.deals
            .deals
            .iter()
            .map(|deal| {
                if deal.parties.0 == owner {
                    deal.gold_per_turn[0]
                } else if deal.parties.1 == owner {
                    deal.gold_per_turn[1]
                } else {
                    0
                }
            })
            .sum()
    }

    /// Resources `owner` is receiving from other civilizations.
    pub(in crate::sim) fn imported_resources(&self, owner: usize) -> Vec<Resource> {
        let mut found = Vec::new();
        for deal in &self.deals.deals {
            let from = match deal.parties {
                (a, _) if a == owner => 1,
                (_, b) if b == owner => 0,
                _ => continue,
            };
            for &resource in &deal.resources[from] {
                if !found.contains(&resource) {
                    found.push(resource);
                }
            }
        }
        found
    }

    /// Gold per turn coming in from deals, less what goes out.
    pub(in crate::sim) fn net_deal_gold(&self, owner: usize) -> i32 {
        let others: i32 = self
            .deals
            .deals
            .iter()
            .map(|deal| {
                if deal.parties.0 == owner {
                    deal.gold_per_turn[1]
                } else if deal.parties.1 == owner {
                    deal.gold_per_turn[0]
                } else {
                    0
                }
            })
            .sum();
        others - self.gold_promised(owner)
    }

    /// Whether `giver` lets `mover`'s military enter its borders by treaty.
    pub(crate) fn passage_granted(&self, giver: usize, mover: usize) -> bool {
        let key = Self::relation_key(giver, mover);
        let side = usize::from(giver == key.1);
        self.deals
            .deals
            .iter()
            .any(|deal| deal.parties == key && deal.passage[side])
    }

    /// Whether a Mutual Protection pact binds the two.
    pub(crate) fn protection_between(&self, a: usize, b: usize) -> bool {
        let key = Self::relation_key(a, b);
        self.deals
            .deals
            .iter()
            .any(|deal| deal.parties == key && deal.protection)
    }

    /// The protectors a victim's Mutual Protection pacts call on.
    pub(super) fn protectors_of(&self, victim: usize) -> Vec<usize> {
        let mut found: Vec<usize> = self
            .deals
            .deals
            .iter()
            .filter(|deal| deal.protection)
            .filter_map(|deal| match deal.parties {
                (a, b) if a == victim => Some(b),
                (a, b) if b == victim => Some(a),
                _ => None,
            })
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Notes what a turn of its own earned `owner`, before deal payments.
    pub(in crate::sim) fn record_turn_income(&mut self, owner: usize, income: i32) {
        self.deals.income.insert(owner, income);
    }

    /// Gold per turn `owner` can still promise: last turn's earnings plus what
    /// deals bring in, less what they already pay out.
    pub fn spare_income(&self, owner: usize) -> i32 {
        self.net_deal_income(owner).max(0)
    }

    pub(super) fn net_deal_income(&self, owner: usize) -> i32 {
        let from_deals: i32 = self
            .deals
            .deals
            .iter()
            .map(|deal| match deal.parties {
                (a, _) if a == owner => deal.gold_per_turn[1] - deal.gold_per_turn[0],
                (_, b) if b == owner => deal.gold_per_turn[0] - deal.gold_per_turn[1],
                _ => 0,
            })
            .sum();
        self.deals.income.get(&owner).copied().unwrap_or(0) + from_deals
    }
}

impl Simulation {
    pub(crate) fn deals_between(&self, a: usize, b: usize) -> impl Iterator<Item = &Deal> {
        self.diplomacy.deals_between(a, b)
    }
    /// Records a deal under a fresh id.
    pub(in crate::sim) fn add_deal(&mut self, mut deal: Deal) -> DealId {
        self.diplomacy.deals.next_id += 1;
        let id = DealId::new(self.diplomacy.deals.next_id);
        deal.id = id;
        if deal.passage.iter().any(|&granted| granted) {
            self.forget_trespasses(deal.parties.0, deal.parties.1);
        }
        self.diplomacy.deals.deals.push(deal);
        self.ai.advisor_cache.memos().clear_connected_resources();
        id
    }

    /// A running Military Alliance between `a` and `b` against `target`,
    /// without the treaty's checks, valuation or declarations of war.
    #[cfg(any(test, feature = "scenarios"))]
    pub(in crate::sim) fn set_scenario_military_alliance(
        &mut self,
        a: usize,
        b: usize,
        target: usize,
    ) {
        self.add_deal(Deal {
            id: crate::sim::DealId::default(),
            parties: Self::relation_key(a, b),
            gold_per_turn: [0; 2],
            resources: Default::default(),
            started: self.turn,
            peace: false,
            passage: [false; 2],
            protection: false,
            embargo: Default::default(),
            alliance: vec![target],
        });
    }

    /// Test shorthand: `a` and `b` allied against the first other nation.
    #[cfg(test)]
    pub(in crate::sim) fn ally_for_test(&mut self, a: usize, b: usize) {
        let target = (0..self.players.len())
            .find(|&target| target != a && target != b && target != BARBARIANS)
            .expect("a third nation to ally against");
        self.set_scenario_military_alliance(a, b, target);
    }

    /// Removes a deal and tells the human if it was theirs. `breaker` is the
    /// party at fault, if either is: one that still owed something inside the
    /// term has broken the deal, and its partner remembers (`0x50d7b0`).
    /// Returns whether it was broken.
    pub(in crate::sim) fn end_deal(
        &mut self,
        id: DealId,
        end: DealEnd,
        breaker: Option<usize>,
    ) -> bool {
        let Some(index) = self
            .diplomacy
            .deals
            .deals
            .iter()
            .position(|deal| deal.id == id)
        else {
            return false;
        };
        let deal = self.diplomacy.deals.deals.remove(index);
        self.ai.advisor_cache.memos().clear_connected_resources();
        let broken = breaker
            .filter(|&breaker| self.turn - deal.started < DEAL_TURNS && deal.owed_by(breaker));
        if let Some(breaker) = broken {
            self.diplomacy
                .remember(deal.partner_of(breaker), breaker, Deed::BrokeDeal);
        }
        let (a, b) = deal.parties;
        let previous = self.contacted_pact(a, b);
        self.trace_diplomacy(a, b, "deal_ended", end.reason(), previous, None);
        for (seat, with) in [(a, b), (b, a)] {
            self.tell_agent(
                seat,
                crate::sim::DiplomaticNews::DealEnded {
                    with,
                    deal: deal.id,
                    reason: end.news_reason(),
                    broken_by: breaker,
                },
            );
        }
        if self.is_viewer(a) || self.is_viewer(b) {
            let other = &self.players[if self.is_viewer(a) { b } else { a }].name;
            self.add_event(format!(
                "Your deal with {other} has ended: {}.",
                end.reason()
            ));
        }
        self.report_deal_ended(&deal);
        broken.is_some()
    }

    /// Ends every deal between the two, for war or the like. Returns whether
    /// `breaker` broke one.
    pub(super) fn end_deals_between(&mut self, a: usize, b: usize, breaker: Option<usize>) -> bool {
        let ids: Vec<DealId> = self.deals_between(a, b).map(|deal| deal.id).collect();
        let ended: Vec<bool> = ids
            .into_iter()
            .map(|id| self.end_deal(id, DealEnd::War, breaker))
            .collect();
        ended.contains(&true)
    }

    /// Ends a deal once its term is over. Explicitly cancelling a bundle
    /// containing peace means war (50D723–50D76F, 50D968).
    pub(in crate::sim) fn cancel_deal_for(&mut self, owner: PlayerSlot, id: DealId) -> bool {
        let owner = owner.index();
        let Some(deal) = self.diplomacy.deals.deals.iter().find(|deal| {
            deal.id == id
                && (deal.parties.0 == owner || deal.parties.1 == owner)
                && self.turn - deal.started >= DEAL_TURNS
        }) else {
            return false;
        };
        if deal.peace {
            return self.cancel_pact(owner, deal.partner_of(owner));
        }
        self.end_deal(id, DealEnd::Cancelled, None);
        true
    }

    /// Whether `observer` knows of a deal that `other` broke (`0x50ad20`).
    pub(crate) fn promise_distrusted(&self, observer: usize, other: usize) -> bool {
        self.bad_name(observer, other, Deed::BrokeDeal).is_some()
    }

    /// Like `deal_lapse`, also returning the `(good_index, supplier, receiver)`
    /// sweep key from `0x58b6b0` for deterministic multi-deal lapse ordering.
    fn deal_lapse_with_key(&self, deal: &Deal) -> Option<(DealLapseKey, DealEnd, Option<usize>)> {
        let (a, b) = deal.parties;
        if self.at_war(a, b) {
            return Some(((usize::MAX, a, b), DealEnd::War, None));
        }
        if deal.resources.iter().all(Vec::is_empty) {
            return None;
        }
        // 0x58b6b0 sweeps GOOD index, then supplier leader, then receiver leader.
        // Removing the whole package on one failure consumes the reverse leg.
        let connected = self.capitals_connected(a, b);
        for (good_index, &resource) in GOODS.iter().enumerate() {
            // Parties are stored in ascending order (a < b), so check supplier a then b.
            for (side, seller, receiver) in [(0, a, b), (1, b, a)] {
                if !deal.resources[side].contains(&resource) {
                    continue;
                }
                if !connected {
                    return Some((
                        (good_index, seller, receiver),
                        DealEnd::Disconnected,
                        Some(seller),
                    ));
                }
                // Older deals keep first claim on the copies that are left.
                let claimed = self
                    .diplomacy
                    .deals
                    .deals
                    .iter()
                    .filter(|other| {
                        other.id <= deal.id
                            && ((other.parties.0 == seller
                                && other.resources[0].contains(&resource))
                                || (other.parties.1 == seller
                                    && other.resources[1].contains(&resource)))
                    })
                    .count() as i32;
                if self.resource_copies(seller, resource) <= claimed {
                    return Some((
                        (good_index, seller, receiver),
                        DealEnd::ResourceLost,
                        Some(seller),
                    ));
                }
            }
        }
        None
    }

    /// Why a deal can no longer run, through nobody's choice at this moment.
    /// The nation that sends the resource is blamed for a cut route or a
    /// source it lost (`0x58b78b`).
    fn deal_lapse(&self, deal: &Deal) -> Option<(DealEnd, Option<usize>)> {
        self.deal_lapse_with_key(deal)
            .map(|(_, end, exporter)| (end, exporter))
    }

    /// Runs `owner`'s deals at the start of their turn: drops the ones that
    /// can no longer run, then pays what they owe.
    pub(in crate::sim) fn advance_deals_for(&mut self, owner: usize) {
        let dead: Vec<DealId> = self
            .diplomacy
            .deals
            .deals
            .iter()
            .filter(|deal| !self.player_alive(deal.parties.0) || !self.player_alive(deal.parties.1))
            .map(|deal| deal.id)
            .collect();
        self.diplomacy
            .deals
            .deals
            .retain(|deal| !dead.contains(&deal.id));
        let mine: Vec<DealId> = self
            .diplomacy
            .deals
            .deals
            .iter()
            .filter(|deal| deal.parties.0 == owner || deal.parties.1 == owner)
            .map(|deal| deal.id)
            .collect();
        // Lapse failed resource trades in 0x58b6b0 (GOOD, supplier, receiver) order.
        let mut lapses: Vec<((usize, usize, usize), DealId)> = mine
            .iter()
            .copied()
            .filter_map(|id| {
                let deal = self
                    .diplomacy
                    .deals
                    .deals
                    .iter()
                    .find(|deal| deal.id == id)?;
                self.deal_lapse_with_key(deal).map(|(key, _, _)| (key, id))
            })
            .collect();
        lapses.sort_by_key(|&(key, id)| (key, id));
        for (_, id) in lapses {
            let Some(deal) = self
                .diplomacy
                .deals
                .deals
                .iter()
                .find(|deal| deal.id == id)
                .cloned()
            else {
                continue;
            };
            if let Some((end, exporter)) = self.deal_lapse(&deal) {
                // 58B78B calls the supplier. A failed resource in a peace
                // bundle goes straight to war (50D968), whose own cleanup
                // ends the deals. Normal expiry never takes this path.
                if deal.peace
                    && let Some(seller) = exporter
                    && self.cancel_pact(seller, deal.partner_of(seller))
                {
                    continue;
                }
                self.end_deal(id, end, exporter);
            }
        }
        let mut selected = Vec::new();
        for id in mine {
            let Some(deal) = self
                .diplomacy
                .deals
                .deals
                .iter()
                .find(|deal| deal.id == id)
                .cloned()
            else {
                continue;
            };
            if self.turn - deal.started >= DEAL_TURNS
                && self.review_expired_deal(owner, &deal, &mut selected)
            {
                continue;
            }
            let side = usize::from(deal.parties.1 == owner);
            let due = deal.gold_per_turn[side];
            if due == 0 {
                continue;
            }
            if self.players[owner].gold < due {
                self.end_deal(id, DealEnd::Unpaid, Some(owner));
                continue;
            }
            let payee = [deal.parties.1, deal.parties.0][side];
            self.players[owner].gold -= due;
            self.players[payee].gold += due;
        }
    }

    /// Conquests 569df0 supplies net income. An AI keeps one gold per
    /// city plus one in reserve when evaluating trade commitments.
    pub(in crate::sim) fn trade_income(&self, giver: usize) -> i32 {
        let income = self.diplomacy.spare_income(giver);
        if self.is_human_controlled(giver) {
            income
        } else {
            (income - self.cities_owned_by(giver).count() as i32 - 1).max(0)
        }
    }

    /// Whether `giver` can promise the per-turn items of `terms` right now.
    pub(in crate::sim) fn per_turn_terms_valid(
        &self,
        giver: usize,
        receiver: usize,
        terms: &Concessions,
        after: Pact,
    ) -> bool {
        if !terms.has_per_turn() {
            return true;
        }
        let resources = terms.resources();
        after != Pact::War
            && self.relational_terms_valid(giver, receiver, terms, after)
            && terms.gold_per_turn >= 0
            && terms.gold_per_turn <= self.diplomacy.spare_income(giver)
            && resources.iter().enumerate().all(|(index, &resource)| {
                (resource.is_luxury() || resource.is_strategic())
                    && !resources[..index].contains(&resource)
                    && self.spare_copies(giver, resource) > 0
            })
            && (resources.is_empty() || self.capitals_connected(giver, receiver))
    }

    /// Whether the passage, protection and embargo clauses `giver` makes are
    /// ones the two sides can keep.
    pub(in crate::sim) fn relational_terms_valid(
        &self,
        giver: usize,
        receiver: usize,
        terms: &Concessions,
        after: Pact,
    ) -> bool {
        if terms.passage()
            && (after != Pact::Peace
                || !self.can_promise(giver, receiver, Tech::MAP_MAKING)
                || self.vassal_master(giver).is_some()
                || self.vassal_master(receiver).is_some()
                || self.diplomacy.passage_granted(giver, receiver))
        {
            return false;
        }
        if terms.protection()
            && (after != Pact::Peace
                || !self.can_promise(giver, receiver, Tech::NATIONALISM)
                || self.diplomacy.protection_between(giver, receiver))
        {
            return false;
        }
        let may_ally = terms.alliances().iter().all(|&target| {
            after != Pact::War
                && self.can_promise(giver, receiver, Tech::WRITING)
                && target != giver
                && target != receiver
                && target < self.players.len()
                && target != BARBARIANS
                && self.player_alive(target)
                && self.contacted_pact(giver, target).is_some()
                && !self.player_has_no_diplomacy(target)
                && !self.diplomacy.same_vassal_group(giver, target)
                && (self.at_war(giver, target) || self.at_war(receiver, target))
                && (self.at_war(giver, target)
                    || !self.allied(giver, target) && self.pact_transition_allowed(giver, target))
                && !self.diplomacy.allied_against(giver, receiver, target)
        });
        may_ally
            && terms.embargoes().iter().all(|&target| {
                self.can_promise(giver, receiver, Tech::NATIONALISM)
                    && target != giver
                    && target != receiver
                    && target < self.players.len()
                    && target != BARBARIANS
                    && self.player_alive(target)
                    && self.contacted_pact(giver, target).is_some()
                    && !self.player_has_no_diplomacy(target)
                    && !self.allied(giver, target)
                    && !self.diplomacy.same_vassal_group(giver, target)
                    && !self.allied(receiver, target)
                    && !self.diplomacy.same_vassal_group(receiver, target)
                    // The same target may be covered by a different partnership.
                    && !self.diplomacy.deals_between(giver, receiver)
                        .any(|deal| deal.embargo_targets().any(|id| id == target))
            })
    }

    /// Peace between `a` and `b` ends the alliances either holds against the
    /// other. Making it early deserts the partner and breaks the deal
    /// (`0x50c4e3`). So does leaving a protection pact's partner at war with
    /// an enemy it sees on its land (`0x50c6e1`).
    pub(super) fn break_alliances_by_peace(&mut self, a: usize, b: usize) {
        let mut deserted = Vec::new();
        for deal in &self.diplomacy.deals.deals {
            for (peacemaker, enemy) in [(a, b), (b, a)] {
                if deal.parties.0 != peacemaker && deal.parties.1 != peacemaker {
                    continue;
                }
                let partner = deal.partner_of(peacemaker);
                if self.turn - deal.started < DEAL_TURNS
                    && (deal.alliance.contains(&enemy)
                        || deal.protection && self.invaded_by(partner, enemy))
                {
                    deserted.push((deal.id, partner, peacemaker));
                }
            }
        }
        for (id, partner, peacemaker) in deserted {
            self.diplomacy
                .remember(partner, peacemaker, Deed::DesertedUs);
            self.end_deal(id, DealEnd::Cancelled, Some(peacemaker));
            if self.is_viewer(partner) || self.is_viewer(peacemaker) {
                self.add_event(format!(
                    "{} made peace and broke its alliance with {}.",
                    self.players[peacemaker].name, self.players[partner].name
                ));
            }
        }
        // An alliance that has run its term ends without blame.
        for deal in &mut self.diplomacy.deals.deals {
            for (peacemaker, enemy) in [(a, b), (b, a)] {
                if deal.parties.0 == peacemaker || deal.parties.1 == peacemaker {
                    deal.alliance.retain(|&known| known != enemy);
                }
            }
        }
    }

    /// Whether `host` is at war with `enemy` and sees a combat unit of it on
    /// its land.
    fn invaded_by(&self, host: usize, enemy: usize) -> bool {
        self.at_war(host, enemy)
            && self.units_owned_by(enemy).any(|unit| {
                is_combat_unit(unit.kind)
                    && self.tile(unit.x, unit.y).owner == Some(host)
                    && self.unit_visible_to(host, unit)
            })
    }

    /// What a resource is worth to `buyer` in gold over a deal's term: nothing
    /// if it has the resource.
    pub(in crate::sim) fn resource_value(&self, buyer: usize, resource: Resource) -> i64 {
        let Some(capital) = self.capital_of(buyer) else {
            return 0;
        };
        let supplied = self.connected_resources(capital);
        if supplied.contains(&resource) {
            return 0;
        }
        let luxuries = supplied.iter().filter(|r| r.is_luxury()).count();
        self.resource_price(buyer, resource, luxuries + 1)
    }

    /// What a resource is worth to a nation whether or not it has it: a luxury
    /// as the last of those it has.
    pub(in crate::sim) fn resource_worth(&self, owner: usize, resource: Resource) -> i64 {
        let luxuries = self.capital_of(owner).map_or(0, |capital| {
            let supplied = self.connected_resources(capital);
            supplied.iter().filter(|r| r.is_luxury()).count()
        });
        if resource.is_luxury() && luxuries == 0 {
            return 0;
        }
        self.resource_price(owner, resource, luxuries)
    }

    /// The price of a resource to a nation, of a luxury as its `nth`.
    fn resource_price(&self, buyer: usize, resource: Resource, nth: usize) -> i64 {
        let cities = self.cities_owned_by(buyer).count() as i64;
        let scarcity = || {
            let living = (0..self.civilization_count)
                .filter(|&p| self.player_alive(p))
                .count();
            let sources = self
                .tiles
                .iter()
                .filter(|tile| tile.resource == Some(resource))
                .count();
            living.saturating_sub(sources) as i64
        };
        if resource.is_luxury() {
            let markets = self
                .cities_owned_by(buyer)
                .filter(|c| c.has_building(Building::MARKETPLACE))
                .count() as i64;
            return luxury_price(cities, markets, nth, scarcity());
        }
        if !resource.is_strategic() {
            return 0;
        }
        let uses = self.strategic_uses(buyer, resource);
        if uses == 0 {
            return 0;
        }
        strategic_price(uses, cities, scarcity())
    }

    // Conquests 0x43d150. Test nationwide eligibility without requiring
    // possession of the very resource being priced.
    fn strategic_uses(&self, buyer: usize, resource: Resource) -> i64 {
        use crate::rules::Requirement;
        let era = self.research_era(buyer);
        // Railroad is the only stock TFRM job with GOOD requirements.
        let mut points = i64::from(
            matches!(resource, Resource::Iron | Resource::Coal)
                && self.has_tech(buyer, Tech::STEAM_POWER),
        );
        for kind in UnitKind::all() {
            if kind.required_resources().contains(&resource) && self.unit_available(buyer, kind) {
                points += 1;
                if kind.required_tech().is_some_and(|t| t.era() == era) {
                    points += era as i64 + i64::from(kind.unit_class().is_ground());
                }
            }
        }
        for building in Building::all() {
            let requirements = building.data().requirements;
            if !requirements.iter().any(|&(req, present)| {
                present
                    && matches!(req,Requirement::Resource(id)
                if crate::sim::buildings::requirement_resource(id)==Some(resource))
            }) {
                continue;
            }
            let tech = requirements.iter().find_map(|&(req, present)| match req {
                Requirement::Tech(id) if present => Some(Tech(id)),
                _ => None,
            });
            if tech.is_some_and(|t| !self.has_tech(buyer, t))
                || !self.trade_project_available(buyer, building)
            {
                continue;
            }
            points += 1;
            if tech.is_some_and(|t| t.era() == era) {
                points += era as i64;
            }
        }
        points
    }

    // 0x576740. Only stock resource-dependent projects reach this check.
    fn trade_project_available(&self, buyer: usize, building: Building) -> bool {
        use crate::rules::Genus;
        use crate::sim::Production;
        let part = crate::sim::buildings::spaceship_part(building);
        if self.players[buyer].mobilized
            && part.is_none()
            && !matches!(
                building,
                Building::COASTAL_DEFENSE | Building::SAM_BATTERY | Building::MANHATTAN_PROJECT
            )
        {
            return false;
        }
        if self.building_excluded(building) {
            return false;
        }
        let owns = |b| self.cities_owned_by(buyer).any(|c| c.has_building(b));
        let queued = || {
            self.cities_owned_by(buyer).any(|city| {
                let item = Production::Building(building);
                city.production == item || city.worklist.contains(&item)
            })
        };
        if let Some((slot, limit)) = part {
            return owns(Building::APOLLO_PROGRAM)
                && self.space_race.ship(buyer).built[slot] < limit
                && !queued();
        }
        match building.data().genus {
            Genus::GreatWonder => self.great_wonder_available(building) && !queued(),
            Genus::SmallWonder => !owns(building) && !queued(),
            _ => true,
        }
    }

    /// Starts the deal for an accepted offer's per-turn items, if it has any.
    pub(super) fn start_deal(&mut self, a: usize, b: usize, offer: &TreatyOffer) {
        if offer.terms.iter().any(Concessions::has_per_turn) {
            let deal = Deal {
                id: crate::sim::DealId::default(),
                parties: Self::relation_key(a, b),
                gold_per_turn: std::array::from_fn(|side| offer.terms[side].gold_per_turn),
                resources: std::array::from_fn(|side| offer.terms[side].resources().to_vec()),
                started: self.turn,
                peace: offer.pact == Some(Pact::Peace),
                passage: std::array::from_fn(|side| offer.terms[side].passage()),
                protection: offer.terms.iter().all(Concessions::protection),
                embargo: std::array::from_fn(|side| offer.terms[side].embargoes().to_vec()),
                alliance: offer.terms[0].alliances().to_vec(),
            };
            self.report_deal_signed(&deal);
            self.add_deal(deal);
            let previous = self.contacted_pact(a, b);
            self.trace_diplomacy(a, b, "deal_started", "per_turn", previous, Some(offer));
        }
    }

    #[cfg(test)]
    pub(in crate::sim) fn promise_gold_per_turn(&mut self, from: usize, to: usize, gold: i32) {
        let parties = Self::relation_key(from, to);
        let mut gold_per_turn = [0; 2];
        gold_per_turn[usize::from(from != parties.0)] = gold;
        self.add_deal(Deal {
            id: crate::sim::DealId::default(),
            parties,
            gold_per_turn,
            resources: [Vec::new(), Vec::new()],
            started: self.turn,
            ..Default::default()
        });
    }

    /// Copies free to sell: one is always kept and each export uses another.
    pub(crate) fn spare_copies(&self, owner: usize, resource: Resource) -> i32 {
        (self.resource_copies(owner, resource) - 1 - self.exported_copies(owner, resource)).max(0)
    }

    fn exported_copies(&self, owner: usize, resource: Resource) -> i32 {
        self.diplomacy
            .deals
            .deals
            .iter()
            .filter(|deal| {
                let (a, b) = deal.parties;
                (a == owner && deal.resources[0].contains(&resource))
                    || (b == owner && deal.resources[1].contains(&resource))
            })
            .count() as i32
    }

    /// The city holding the owner's Palace.
    pub(crate) fn capital_of(&self, owner: usize) -> Option<&City> {
        self.cities_owned_by(owner)
            .find(|city| city.has_building(Building::PALACE))
    }

    /// Whether goods can travel between the two capitals: over the network of
    /// either nation (`0x58bde6`).
    pub(crate) fn capitals_connected(&self, a: usize, b: usize) -> bool {
        let (Some(a), Some(b)) = (self.capital_of(a), self.capital_of(b)) else {
            return false;
        };
        !self.trade_closed(a.owner, b.owner)
            && (self.trade_network_joins(a, b) || self.trade_network_joins(b, a))
    }

    /// Tiles of `resource` on the capital's own network.
    pub(crate) fn resource_copies(&self, owner: usize, resource: Resource) -> i32 {
        self.capital_of(owner).map_or(0, |capital| {
            self.city_resource_flood(capital)
                .0
                .into_iter()
                .find(|&(known, _)| known == resource)
                .map_or(0, |(_, copies)| copies)
        })
    }
}

/// The leader's response. The advisor groups the last four as total
/// refusals. A reputation refusal identifies the nation that was wronged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DealVerdict {
    Acceptable,
    Insufficient,
    Neutral,
    Strong,
    Never,
    BrokenDeal(usize),
    PassageViolation(usize),
    MilitaryRetract(usize),
}

impl DealVerdict {
    // 44376F–4437BC and the advisor at 5213BD. Equal offers are
    // accepted, equality at either lower threshold stays in the lower band.
    fn from_price(gain: i64, price: i64) -> Self {
        if gain >= price {
            Self::Acceptable
        } else if gain > 7 * price / 8 {
            Self::Insufficient
        } else if gain > price / 2 {
            Self::Neutral
        } else {
            Self::Strong
        }
    }
}

impl Simulation {
    fn would_accept(&self, other: usize, offer: &TreatyOffer) -> bool {
        self.computer_answers_for(other)
            && self.can_negotiate(other)
            && match offer.vassalage {
                Some(terms) => {
                    offer.pact.is_none()
                        && offer.terms == [Concessions::default(), Concessions::default()]
                        && self.plan_vassalage(self.viewer(), other, terms).is_ok()
                        && self.ai_accepts_vassalage(self.viewer(), other, terms)
                }
                None => self.accepted_gifts(self.viewer(), other, offer).is_some(),
            }
    }

    pub(crate) fn deal_verdict(&self, other: usize, offer: &TreatyOffer) -> DealVerdict {
        let person = self.viewer();
        if self.would_accept(other, offer) {
            return DealVerdict::Acceptable;
        }
        if !self.computer_answers_for(other)
            || !self.can_negotiate(other)
            || offer.vassalage.is_some()
            || self.accepted_gifts_as(person, other, offer, true).is_none()
        {
            return DealVerdict::Never;
        }
        let ours = usize::from(person > other);
        let mut value = match self.table_value(
            other,
            person,
            &offer.terms[1 - ours],
            &offer.terms[ours],
            offer.pact.unwrap_or_else(|| self.pact(person, other)),
        ) {
            Ok(value) => value,
            Err(reason) => return reason,
        };
        if offer.pact == Some(Pact::Peace) {
            value.gain += self.peace_value(other, person);
            value.price += self.peace_value(person, other);
        }
        let band = DealVerdict::from_price(value.gain, value.price);
        if band == DealVerdict::Strong {
            return self.strong_refusal(other, person, &offer.terms, value.credit);
        }
        band
    }

    // 4437B8–443884. The military flag includes alliances (442E1F,
    // 44326A) as well as protection. Each test accepts either list.
    fn strong_refusal(
        &self,
        judge: usize,
        person: usize,
        terms: &[Concessions; 2],
        credit: bool,
    ) -> DealVerdict {
        if terms
            .iter()
            .any(|t| t.protection() || !t.alliances().is_empty())
            && let Some(name) = self.bad_name(judge, person, Deed::DesertedUs)
        {
            return DealVerdict::MilitaryRetract(name.victim);
        }
        if terms.iter().any(|t| t.passage())
            && let Some(name) = self.bad_name(judge, person, Deed::StruckFromInside)
        {
            return DealVerdict::PassageViolation(name.victim);
        }
        if credit && let Some(name) = self.bad_name(judge, person, Deed::BrokeDeal) {
            return DealVerdict::BrokenDeal(name.victim);
        }
        DealVerdict::Strong
    }
}

#[cfg(test)]
mod tests;
