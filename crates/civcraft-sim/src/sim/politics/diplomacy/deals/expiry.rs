//! Review ongoing terms without resetting their original start date.
use super::{
    BARBARIANS, Concessions, DEAL_TURNS, Deal, DealEnd, Resource, Simulation, TreatyOffer,
};

impl Deal {
    fn has_item(&self, side: usize) -> bool {
        self.peace
            || self.gold_per_turn[side] != 0
            || !self.resources[side].is_empty()
            || self.passage[side]
            || self.protection
            || !self.embargo[side].is_empty()
            || !self.alliance.is_empty()
    }

    fn ongoing_offer(&self) -> TreatyOffer {
        TreatyOffer {
            terms: std::array::from_fn(|side| Concessions {
                gold_per_turn: self.gold_per_turn[side],
                resources: self.resources[side].clone(),
                passage: self.passage[side],
                protection: self.protection,
                embargo: self.embargo[side].clone(),
                alliances: self.alliance.clone(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
}

impl Simulation {
    /// True when this bundle was removed, so no more payments are due.
    pub(super) fn review_expired_deal(
        &mut self,
        owner: usize,
        deal: &Deal,
        selected: &mut Vec<usize>,
    ) -> bool {
        // 0x43c441 checks the two actual lists only at equality, before seats.
        if self.turn - deal.started == DEAL_TURNS && (!deal.has_item(0) || !deal.has_item(1)) {
            self.end_deal(deal.id, DealEnd::Cancelled, None);
            return true;
        }
        if !self.is_classic(owner) {
            return false;
        }
        let partner = deal.partner_of(owner);
        if self.is_classic(partner) {
            if !self.ai_ends_expired_deal(owner, partner, deal) {
                return false;
            }
            self.end_deal(deal.id, DealEnd::Cancelled, None);
            return true;
        }
        // 0x43c3fa resets the selection for each partner. Only a decision
        // to reopen talks consumes it (0x43c748, 0x43c9a0).
        if !self.is_human_controlled(partner) || selected.contains(&partner) {
            return false;
        }
        if deal.peace {
            selected.push(partner);
            self.renew_mixed_peace(deal, owner, partner);
            return true;
        }
        // 0x43c975–993 with "always renegotiate" off.
        if self.accepts_continuation(owner, partner, deal) {
            return false;
        }
        selected.push(partner);
        self.end_deal(deal.id, DealEnd::Cancelled, None);
        true
    }

    /// 0x56a7c0 tests the owner's own row entry. Exports consume spare
    /// copies first, then clear that entry (0x56ad69–9f).
    pub(in crate::sim) fn retained_domestic(
        &self,
        owner: usize,
        resource: Resource,
        copies: i32,
    ) -> bool {
        copies > self.exported_copies(owner, resource)
    }

    // 0x56a7f0 accepts any usable entry, including imports. 0x56adc2–adfc
    // writes (present, usable) = (1,0) for exports and (1,1) for imports.
    fn has_usable_supply(&self, owner: usize, resource: Resource) -> bool {
        self.retained_domestic(owner, resource, self.resource_copies(owner, resource))
            || self.diplomacy.imported_resources(owner).contains(&resource)
    }

    // 0x43b420 first inspects what the partner gives, then our own exports.
    pub(super) fn ai_ends_expired_deal(&self, owner: usize, partner: usize, deal: &Deal) -> bool {
        let side = usize::from(owner == deal.parties.1);
        if !deal.alliance.is_empty()
            || deal.embargo[1 - side]
                .iter()
                .any(|&target| !self.diplomatic_at_war(owner, target))
            || deal.resources[1 - side]
                .iter()
                .any(|&r| self.retained_domestic(owner, r, self.resource_copies(owner, r)))
            || deal.resources[side]
                .iter()
                .any(|&r| !self.has_usable_supply(owner, r))
        {
            return true;
        }
        if !deal.protection {
            return false;
        }
        let mut has_enemy = false;
        for other in 0..self.civilization_count {
            if other == owner || other == BARBARIANS || !self.player_alive(other) {
                continue;
            }
            let at_war = self.diplomatic_at_war(owner, other);
            if other != partner && self.diplomatic_at_war(partner, other) && !at_war {
                return true;
            }
            has_enemy |= at_war || self.plans_war_on(owner, other);
        }
        !has_enemy
    }

    fn accepts_continuation(&mut self, owner: usize, partner: usize, deal: &Deal) -> bool {
        // Evaluate as a replacement. Counting the old deal too would consume
        // the same export twice or veto an already active right of passage.
        let deals = &mut self.diplomacy.deals.deals;
        let Some(index) = deals.iter().position(|item| item.id == deal.id) else {
            return false;
        };
        let current = deals.remove(index);
        self.ai.advisor_cache.memos().clear_connected_resources();
        let accepted = self
            .accepted_gifts(owner, partner, &deal.ongoing_offer())
            .is_some();
        self.diplomacy.deals.deals.insert(index, current);
        self.ai.advisor_cache.memos().clear_connected_resources();
        accepted
    }
}
