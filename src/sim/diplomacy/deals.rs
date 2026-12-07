//! Civ III deals that keep flowing: gold and resources per turn.
// Callers arrive task by task; removed once the stage is wired up.
#![allow(dead_code)]
use super::*;

/// A deal cannot be cancelled before it has run this long.
pub(crate) const DEAL_TURNS: i32 = 20;

/// One agreement's per-turn items. The arrays are indexed like
/// `TreatyOffer::terms`: what each party gives, ordered by player id.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Deal {
    pub(crate) id: u32,
    pub(crate) parties: (usize, usize),
    pub(crate) gold_per_turn: [i32; 2],
    pub(crate) resources: [Vec<Resource>; 2],
    pub(crate) started: i32,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct DealState {
    deals: Vec<Deal>,
    next_id: u32,
    /// Treasury change over each player's own processing last turn.
    income: std::collections::BTreeMap<usize, i32>,
}

impl Concessions {
    pub(crate) fn set_gold_per_turn(&self, gold_per_turn: i32) -> Self {
        Self {
            gold_per_turn: gold_per_turn.max(0),
            ..self.clone()
        }
    }

    pub(crate) fn add_resource(&self, resource: Resource) -> Self {
        let mut changed = self.clone();
        if !changed.resources.contains(&resource) {
            changed.resources.push(resource);
        }
        changed
    }

    pub(crate) fn remove_resource(&self, resource: Resource) -> Self {
        let mut changed = self.clone();
        changed.resources.retain(|&known| known != resource);
        changed
    }

    pub(crate) fn resources(&self) -> &[Resource] {
        &self.resources
    }

    pub(crate) fn has_per_turn(&self) -> bool {
        self.gold_per_turn != 0 || !self.resources.is_empty()
    }
}

impl Simulation {
    /// Records a deal under a fresh id.
    pub(in crate::sim) fn add_deal(&mut self, mut deal: Deal) -> u32 {
        self.deals.next_id += 1;
        deal.id = self.deals.next_id;
        self.deals.deals.push(deal);
        self.advisor_cache.memos().clear_connected_resources();
        self.deals.next_id
    }

    pub(crate) fn deals_between(&self, a: usize, b: usize) -> impl Iterator<Item = &Deal> {
        let key = Self::relation_key(a, b);
        self.deals
            .deals
            .iter()
            .filter(move |deal| deal.parties == key)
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

    /// Gold per turn `owner` can still promise out of last turn's income.
    pub(crate) fn spare_income(&self, owner: usize) -> i32 {
        let promised: i32 = self
            .deals
            .deals
            .iter()
            .map(|deal| match deal.parties {
                (a, _) if a == owner => deal.gold_per_turn[0],
                (_, b) if b == owner => deal.gold_per_turn[1],
                _ => 0,
            })
            .sum();
        (self.deals.income.get(&owner).copied().unwrap_or(0) - promised).max(0)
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
            && terms.gold_per_turn >= 0
            && terms.gold_per_turn <= self.spare_income(giver)
            && resources.iter().enumerate().all(|(index, &resource)| {
                !resources[..index].contains(&resource) && self.spare_copies(giver, resource) > 0
            })
            && (resources.is_empty() || self.capitals_connected(giver, receiver))
    }

    /// Notes what a turn of its own earned `owner`, before deal payments.
    pub(in crate::sim) fn record_turn_income(&mut self, owner: usize, income: i32) {
        self.deals.income.insert(owner, income);
    }

    /// Starts the deal for an accepted offer's per-turn items, if it has any.
    pub(super) fn start_deal(&mut self, a: usize, b: usize, offer: &TreatyOffer) {
        if offer.terms.iter().any(Concessions::has_per_turn) {
            self.add_deal(Deal {
                id: 0,
                parties: Self::relation_key(a, b),
                gold_per_turn: std::array::from_fn(|side| offer.terms[side].gold_per_turn),
                resources: std::array::from_fn(|side| offer.terms[side].resources().to_vec()),
                started: self.turn,
            });
        }
    }

    /// Copies free to sell: one is always kept and each export uses another.
    pub(crate) fn spare_copies(&self, owner: usize, resource: Resource) -> i32 {
        let exported = self
            .deals
            .deals
            .iter()
            .filter(|deal| {
                let (a, b) = deal.parties;
                (a == owner && deal.resources[0].contains(&resource))
                    || (b == owner && deal.resources[1].contains(&resource))
            })
            .count() as i32;
        (self.resource_copies(owner, resource) - 1 - exported).max(0)
    }

    /// The city holding the owner's Palace.
    pub(crate) fn capital_of(&self, owner: usize) -> Option<&City> {
        self.cities_owned_by(owner)
            .find(|city| city.has_building(Building::PALACE))
    }

    /// Whether goods can travel between the two capitals.
    pub(crate) fn capitals_connected(&self, a: usize, b: usize) -> bool {
        let (Some(a), Some(b)) = (self.capital_of(a), self.capital_of(b)) else {
            return false;
        };
        let (a, b) = (a.id, b.id);
        let components = self.connected_trade_city_components();
        components.contains_key(&a) && components.get(&a) == components.get(&b)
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

#[cfg(test)]
mod tests;
