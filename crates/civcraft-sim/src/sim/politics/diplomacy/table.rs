//! Conquests 442CD0, the local leader's response to the player's table.
//! Each side values what it receives. The leader marks up only what it gives.
use super::{
    Concessions, Pact, Simulation,
    deals::{DealVerdict, GPT_VALUE},
};

pub(in crate::sim) struct TableValue {
    pub(in crate::sim) gain: i64,
    pub(in crate::sim) price: i64,
    pub(in crate::sim) gift: bool,
    pub(super) ongoing: i64,
    pub(super) credit: bool,
}

impl Simulation {
    // The two switch tables at 4438C8 and 4438F4 use the same recipient
    // prices. 50C9D0 includes all agreements in the ongoing subtotal.
    fn table_side(
        &self,
        giver: usize,
        buyer: usize,
        terms: &Concessions,
        proposer: Option<usize>,
    ) -> Option<(i64, i64)> {
        let mut ongoing = i64::from(terms.gold_per_turn) * GPT_VALUE;
        for &r in terms.resources() {
            ongoing += self.resource_value(buyer, r);
        }
        if terms.passage() {
            ongoing += self.right_of_passage_value(buyer, giver);
        }
        if terms.protection() {
            ongoing += self.protection_value(buyer, giver);
        }
        for &target in terms.alliances() {
            ongoing += self.alliance_value(buyer, giver, target);
        }
        for &target in terms.embargoes() {
            ongoing += self.embargo_value(buyer, giver, target);
        }
        let mut total = ongoing + i64::from(terms.gold);
        for &target in terms.contacts() {
            total += self.contact_worth(buyer, target);
        }
        for &unit in terms.workers() {
            total += self.worker_worth(unit, buyer);
        }
        // World includes territory, even if territory was added first.
        if let Some(map) = terms.maps().next() {
            total += self.map_price(giver, buyer, map);
        }
        for &id in terms.cities() {
            let city = self.city_by_id(id).filter(|c| c.owner == giver)?;
            total += i64::from(self.city_clause_value(city, buyer));
        }
        for tech in terms.technologies() {
            // 44306F checks 439B20 on incoming tech. All stock advances
            // pass its flag and flavour gates (scripts/civ3_advance_values.py).
            // 443092 and 443561 both use 44AB10 in trade mode.
            total += if let Some(owner) = proposer {
                let giving = owner == giver;
                self.diplomatic_technology_value(
                    owner,
                    if giving { buyer } else { giver },
                    tech,
                    giving,
                )
                .ok()?
            } else {
                i64::from(self.tech_sell_price(giver, buyer, tech)?)
            };
        }
        Some((total, ongoing))
    }

    pub(in crate::sim) fn table_value(
        &self,
        owner: usize,
        person: usize,
        give: &Concessions,
        receive: &Concessions,
        after: Pact,
    ) -> Result<TableValue, DealVerdict> {
        self.price_terms(owner, person, give, receive, after, false)
    }

    pub(in crate::sim) fn price_terms(
        &self,
        owner: usize,
        person: usize,
        give: &Concessions,
        receive: &Concessions,
        after: Pact,
        proposal: bool,
    ) -> Result<TableValue, DealVerdict> {
        let proposer = proposal.then_some(owner);
        // 442CD0 credits only what the other leader can pay. Signing
        // still checks the unmodified promise in accepted_gifts_as.
        let cap = self.trade_income(person);
        let limited;
        let credited = if receive.gold_per_turn > cap {
            limited = receive.set_gold_per_turn(cap);
            &limited
        } else {
            receive
        };
        if give.gold_per_turn > self.trade_income(owner)
            || !self.per_turn_terms_valid(owner, person, give, after)
            || !self.per_turn_terms_valid(person, owner, credited, after)
        {
            return Err(DealVerdict::Never);
        }
        let (gain, incoming) = self
            .table_side(person, owner, credited, proposer)
            .ok_or(DealVerdict::Never)?;
        let (cost, outgoing) = self
            .table_side(owner, person, give, proposer)
            .ok_or(DealVerdict::Never)?;
        // The peace clause itself is added separately by pact_clause_value.
        let peace = after == Pact::Peace && self.at_war(owner, person);
        let (price, ongoing) = if peace {
            (cost, outgoing)
        } else {
            // 44361F and 443632 truncate each adjusted value independently.
            // 44369E tests any incoming promise against an immediate cost,
            // even when our own promises are worth more than theirs.
            let percent = self.asking_percent(owner, person);
            let ongoing = outgoing * percent / 100;
            let exposed = incoming > 0 && cost * percent / 100 > ongoing;
            // 443703. A direct victim refuses before the city and price tests.
            let price = self
                .full_price(owner, person, cost, exposed)
                .ok_or(DealVerdict::BrokenDeal(owner))?;
            (price, ongoing)
        };
        // 44371D. In peace talks at least one list must consist solely of
        // peace. Otherwise the leader must be giving up nothing of value.
        if !give.cities().is_empty() || !receive.cities().is_empty() {
            let none = Concessions::default();
            if (peace && give != &none && receive != &none) || (!peace && price > 0) {
                return Err(DealVerdict::Never);
            }
        }
        Ok(TableValue {
            gain,
            price,
            gift: cost == 0,
            ongoing: incoming - ongoing,
            credit: !peace && incoming > 0 && price > ongoing,
        })
    }
}
