//! What two computers settle between them (DIP-06, `0x4401d0`): peace,
//! passage, protection pacts, alliances and embargoes.

use super::record::Deed;
use super::{BARBARIANS, Concessions, Pact, Simulation, TreatyOffer};
use crate::sim::Attitude;

/// War points under which a nation's people are not weary yet.
const WEARY: i32 = 60;

/// What keeps two nations at war.
#[derive(Clone, Copy, Debug, Default)]
struct WarWill {
    /// Alliances either side has in this war.
    alliances: i32,
    /// How many of the two have fewer than twice the optimal cities, fewer
    /// than two wars, a place in the stronger half, people who are not
    /// weary, and an army marching on a city of the other.
    small: i32,
    single_war: i32,
    strong: i32,
    fresh: i32,
    marching: i32,
    /// Neither suffered less than half of what the other did.
    even_damage: bool,
    same_continent: bool,
    /// The aggression of both together.
    aggression: i32,
}

impl WarWill {
    /// Peace comes with a chance of 1 in this many.
    fn odds(&self) -> i32 {
        let will = 4 * self.alliances
            + self.small
            + self.single_war
            + self.strong
            + 2 * (self.fresh + self.marching + i32::from(self.same_continent))
            + i32::from(self.even_damage)
            + self.aggression;
        (will - 1).max(1)
    }
}

/// What the proposer pays for an agreement worth this much to each side, or
/// `None` if it makes no offer: its value must not be below the other's, nor
/// above it by more than twice its gold.
fn payment(ours: i64, theirs: i64, gold: i32) -> Option<i32> {
    let gold = gold.max(0);
    let difference = ours - theirs;
    (0..=2 * i64::from(gold))
        .contains(&difference)
        .then(|| difference.min(i64::from(gold)) as i32)
}

impl Simulation {
    pub(super) fn settle_with_computers(&mut self, owner: usize) {
        for other in 0..self.players.len() {
            if other == owner
                || other == BARBARIANS
                || !self.is_classic(other)
                || !self.player_alive(other)
                || self.diplomacy.same_vassal_group(owner, other)
                || !self.diplomatic_meeting_possible(owner, other)
            {
                continue;
            }
            let Some(pact) = self.contacted_pact(owner, other) else {
                continue;
            };
            if self.rand_below(4) != 0 {
                continue;
            }
            if pact == Pact::War {
                self.settle_peace(owner, other);
            } else if self.attitude_towards(owner, other) != Attitude::Furious
                && !self.plans_war_on(owner, other)
                && !self.plans_war_on(other, owner)
            {
                self.settle_agreements(owner, other);
            }
        }
    }

    fn settle_peace(&mut self, owner: usize, other: usize) {
        if self.diplomacy.war_cooldown(owner, other, self.turn) {
            return;
        }
        let odds = self.war_will(owner, other).odds();
        if self.rand_below(odds) != 0 {
            return;
        }
        let values = [(owner, other), (other, owner)].map(|(a, b)| self.peace_value(a, b));
        let payer = if values[0] >= values[1] { owner } else { other };
        let gold = (values[0] - values[1])
            .abs()
            .min(i64::from(self.players[payer].gold.max(0))) as i32;
        let mut offer = TreatyOffer {
            pact: Some(Pact::Peace),
            ..TreatyOffer::default()
        };
        offer.terms[usize::from(payer == owner.max(other))].gold = gold;
        self.settle(owner, other, &offer, "war_settled");
    }

    fn war_will(&self, a: usize, b: usize) -> WarWill {
        let sides = [(a, b), (b, a)];
        let living = self.living_nations();
        let count = |holds: &dyn Fn(usize, usize) -> bool| {
            sides.iter().filter(|&&(us, them)| holds(us, them)).count() as i32
        };
        let suffered = sides.map(|(us, them)| self.diplomacy.record(us, them)[Deed::Damage]);
        WarWill {
            alliances: sides
                .iter()
                .map(|&(us, them)| self.causes_against(us, them) as i32)
                .sum(),
            small: count(&|us, _| {
                (self.cities_owned_by(us).count() as i32) < 2 * self.optimal_cities(us)
            }),
            single_war: count(&|us, _| self.enemies_of(us).len() < 2),
            strong: count(&|us, _| i64::from(self.power_place(us)) <= living / 2),
            fresh: count(&|us, them| {
                let points = &self.diplomacy.weariness.points;
                self.players[us].government.war_weariness() == 0
                    || points.get(&(us, them)).is_none_or(|&points| points < WEARY)
            }),
            marching: count(&|us, them| {
                self.capital_of(us)
                    .and_then(|capital| self.landmass(capital.x, capital.y))
                    .and_then(|land| self.land_target(us, land))
                    .is_some_and(|city| city.owner == them)
            }),
            even_damage: suffered[0] >= suffered[1] / 2 && suffered[1] >= suffered[0] / 2,
            same_continent: self.share_a_continent(a, b),
            aggression: self.effective_aggression(a) + self.effective_aggression(b),
        }
    }

    fn settle_agreements(&mut self, owner: usize, other: usize) {
        let bad_name = |game: &Self, deed| {
            game.bad_name(owner, other, deed).is_some()
                || game.bad_name(other, owner, deed).is_some()
        };
        let none = Concessions::default();
        if self.rand_below(4) == 0 && !bad_name(self, Deed::StruckFromInside) {
            let terms = none.set_passage(true);
            let offer = TreatyOffer {
                terms: [terms.clone(), terms],
                ..TreatyOffer::default()
            };
            self.settle(owner, other, &offer, "treaty_clause");
        }
        if self.rand_below(16) == 0
            && !bad_name(self, Deed::DesertedUs)
            && [owner, other]
                .iter()
                .all(|&side| self.protection_pacts(side) < 2)
        {
            let terms = none.set_protection(true);
            let values = [
                self.protection_value(owner, other),
                self.protection_value(other, owner),
            ];
            self.settle_for_gold(owner, other, values, [terms.clone(), terms]);
        }
        for enemy in self.enemies_of(owner) {
            if self.contacted_pact(other, enemy) != Some(Pact::Peace)
                || [owner, other]
                    .iter()
                    .any(|&side| self.attitude_towards(side, enemy) == Attitude::Gracious)
            {
                continue;
            }
            let alliance = self.rand_below(2) == 0;
            if self.rand_below(2) != 0 {
                continue;
            }
            if !alliance {
                let values = [
                    self.embargo_value(owner, other, enemy),
                    self.embargo_value(other, owner, enemy),
                ];
                let terms = none.add_embargo(enemy);
                // 0x440d70–0x440d97 passes the same embargo list for both sides.
                self.settle_for_gold(owner, other, values, [terms.clone(), terms]);
            } else if !self.diplomacy.war_cooldown(other, enemy, self.turn)
                && !bad_name(self, Deed::DesertedUs)
            {
                let values = [
                    self.alliance_value(owner, other, enemy),
                    self.alliance_value(other, owner, enemy),
                ];
                let terms = none.add_alliance(enemy);
                self.settle_for_gold(owner, other, values, [terms.clone(), terms]);
            }
        }
    }

    /// Signs terms, ours first, if their worth to us and to them allows it;
    /// we pay the difference as far as our gold goes.
    fn settle_for_gold(
        &mut self,
        owner: usize,
        other: usize,
        [ours, theirs]: [i64; 2],
        [mut give, receive]: [Concessions; 2],
    ) {
        let Some(gold) = payment(ours, theirs, self.players[owner].gold) else {
            return;
        };
        give.gold = gold;
        let mut terms = [give, receive];
        if owner > other {
            terms.reverse();
        }
        let offer = TreatyOffer {
            terms,
            ..TreatyOffer::default()
        };
        self.settle(owner, other, &offer, "treaty_clause");
    }
}

#[cfg(test)]
mod tests;
