//! Steam Conquests 43D920. A quote changes the draft only. The leader
//! honors the unchanged quote. Edits require a new evaluation.
use super::{Concessions, DEAL_TURNS, Pact, Simulation, Tech, TreatyOffer};
use crate::sim::TreatyMap;

// 43DB3A, 43DD0C. Stop as soon as the first sufficient pair is found.
// A tie for the smaller slot replaces the second slot.
fn pair<T: Copy>(
    goods: impl Iterator<Item = (T, i64)>,
    gap: &mut i64,
    asking: bool,
) -> std::iter::Flatten<std::array::IntoIter<Option<T>, 2>> {
    let mut items = [None; 2];
    let mut prices = [0; 2];
    for (item, value) in goods {
        let slot = usize::from(prices[0] >= prices[1]);
        if value <= prices[slot] || (!asking && value + prices[1 - slot] > *gap) {
            continue;
        }
        items[slot] = Some(item);
        prices[slot] = value;
        if prices[0] + prices[1] >= *gap {
            break;
        }
    }
    *gap -= prices[0] + prices[1];
    items.into_iter().flatten()
}

// 43C180 prices a whole stream. Conversion to a payment per turn
// happens only when the offer is written (43E060).
fn payment(gap: &mut i64, cap: i32, asking: bool, stream: bool) -> i32 {
    if *gap <= 0 || cap <= 0 {
        return 0;
    }
    let turns = if stream { i64::from(DEAL_TURNS) } else { 1 };
    let cap = i64::from(cap) * turns;
    let mut n = if asking && stream {
        (*gap * 10 + 8) / 9
    } else {
        *gap
    };
    n = n.min(cap);
    if asking && n > 25 {
        n = ((n + 9) / 10 * 10).min(cap);
    } else if !asking && n > 20 {
        n = n / 10 * 10;
    }
    *gap -= if asking && stream { n * 9 / 10 } else { n };
    ((n + if asking { turns - 1 } else { 0 }) / turns) as i32
}

impl Simulation {
    pub(crate) fn asking_price(&self, other: usize, wanted: &TreatyOffer) -> Option<TreatyOffer> {
        let person = self.viewer();
        if !self.computer_answers_for(other)
            || !self.can_negotiate(other)
            || self.renewing_peace(other)
        {
            return None;
        }
        let ours = usize::from(person > other);
        let asking = wanted.pact.is_some() || wanted.terms[1 - ours] != Concessions::default();
        if asking && self.would_accept(other, wanted) {
            return Some(wanted.clone());
        }
        if wanted.vassalage.is_some()
            || wanted
                .pact
                .is_some_and(|p| self.pact_refusal(other, person, p).is_some())
        {
            return None;
        }
        let after = wanted.pact.unwrap_or_else(|| self.pact(other, person));
        let value = self
            .table_value(
                other,
                person,
                &wanted.terms[1 - ours],
                &wanted.terms[ours],
                after,
            )
            .ok()?;
        let mut advantage = value.gain - value.price;
        let mut ongoing = value.ongoing;
        if let Some(pact) = wanted.pact {
            let treaty = self.pact_clause_value(other, person, pact);
            advantage += treaty;
            ongoing += treaty;
            if pact == Pact::Peace && !wanted.bundled() {
                let mut offer = wanted.clone();
                offer.terms[ours] = self.price_of_peace(other, person)?;
                return Some(offer);
            }
        }
        let (giver, receiver, side, mut gap) = if asking && advantage < 0 {
            (person, other, ours, -advantage - advantage / 10)
        } else if !asking && advantage > 0 {
            // Largest cost whose marked-up, truncated price fits.
            let percent = self.asking_percent(other, person).max(1);
            let cost = advantage.min(((advantage + 1) * 100 - 1) / percent);
            (other, person, 1 - ours, cost - cost / 10)
        } else {
            return None;
        };
        let opposite = &wanted.terms[1 - side];
        let mut terms = wanted.terms[side].clone();
        // 43D9D5 and 43DA11 inspect the two outputs of 442CD0.
        let trusted = !self.promise_distrusted(other, person);
        let credit = !asking || ongoing == advantage || trusted;
        let immediate = asking || ongoing == 0 || trusted;
        if credit && after != Pact::War && self.capitals_connected(giver, receiver) {
            let available = self.wanted_spares(giver, receiver);
            let goods = super::GOODS
                .into_iter()
                .filter(|r| available.contains(r) && !terms.resources().contains(r))
                .map(|r| (r, self.resource_value(receiver, r)));
            for r in pair(goods, &mut gap, asking) {
                terms = terms.add_resource(r);
            }
        }
        if immediate && gap > 0 {
            let mut best = None;
            let mut value = 0;
            for target in self.treaty_trade_contacts(giver, receiver) {
                let price = self.contact_worth(receiver, target);
                if !terms.contacts().contains(&target) && price > value && (asking || price <= gap)
                {
                    best = Some(target);
                    value = price;
                }
            }
            if let Some(target) = best {
                terms = terms.add_contact(target);
                gap -= value;
            }
        }
        if immediate && gap > 0 && after != Pact::War {
            let goods = Self::biq_advances()
                .filter(|&tech| !terms.technologies().any(|t| t == tech))
                // 43DD6C calls the recipient's 44AB10 in trade mode.
                .filter_map(|tech| {
                    self.tech_trade_quote(giver, receiver, tech)
                        .map(|(value, _)| (tech, i64::from(value)))
                });
            for tech in pair(goods, &mut gap, asking) {
                terms = terms.add_technology(tech);
            }
        }
        if immediate
            && gap > 0
            && terms.maps().next().is_none()
            && self.either_knows(giver, receiver, Tech::NAVIGATION)
        {
            for map in TreatyMap::ALL {
                let price = self.map_price(giver, receiver, map);
                if price > 0 && (asking || price <= gap) {
                    terms = terms.set_map(Some(map));
                    gap -= price;
                    break;
                }
            }
        }
        // 43DA3F. No gold for gold, including two different payment schedules.
        let money_only = Concessions {
            gold: opposite.gold,
            gold_per_turn: opposite.gold_per_turn,
            ..Default::default()
        };
        if wanted.pact.is_some() || opposite != &money_only {
            if immediate && opposite.gold == 0 {
                terms.gold += payment(
                    &mut gap,
                    self.players[giver].gold.saturating_sub(terms.gold),
                    asking,
                    false,
                );
            }
            if credit && opposite.gold_per_turn == 0 && after != Pact::War {
                terms.gold_per_turn += payment(
                    &mut gap,
                    self.trade_income(giver).saturating_sub(terms.gold_per_turn),
                    asking,
                    true,
                );
            }
        }
        if (asking && gap > 0) || (!asking && gap < 0) || terms == wanted.terms[side] {
            return None;
        }
        let mut offer = wanted.clone();
        offer.terms[side] = terms;
        Some(offer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cash_then_discounted_stream() {
        let mut gap = 110;
        assert_eq!(payment(&mut gap, 40, true, false), 40);
        assert_eq!(payment(&mut gap, 8, true, true), 4);
        assert_eq!(gap, -2);
        assert_eq!(payment(&mut 25, 100, true, false), 25);
        assert_eq!(payment(&mut 26, 100, true, false), 30);
        assert_eq!(payment(&mut 26, 28, true, false), 28);
        assert_eq!(payment(&mut 29, 100, false, false), 20);
        assert_eq!(payment(&mut 79, 100, false, true), 3);
    }

    #[test]
    fn first_sufficient_pair_stops_the_search() {
        let goods = [('a', 12), ('b', 10), ('c', 13), ('d', 14)];
        let mut gap = 24;
        let chosen: Vec<_> = pair(goods.into_iter(), &mut gap, true).collect();
        assert_eq!(chosen, ['c', 'a']);
        assert_eq!(gap, -1);
        let mut gap = 24;
        let chosen: Vec<_> = pair(goods.into_iter(), &mut gap, false).collect();
        assert_eq!(chosen, ['b', 'a']);
        assert_eq!(gap, 2);
    }
}
