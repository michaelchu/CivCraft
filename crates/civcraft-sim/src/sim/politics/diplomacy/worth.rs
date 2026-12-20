//! What treaties, targets and a bad name are worth to a nation (DIP-06).
//! Divisions drop the remainder at every step, in the order written.

use super::record::Deed;
use super::{BARBARIANS, Pact, Simulation};
use crate::sim::Attitude;
use crate::sim::military::war_weariness::is_combat_unit;

/// A nation wronged by another, and how often.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BadName {
    pub(super) victim: usize,
    pub(super) count: i32,
}

/// Per cent of its worth that goods cost after attitude (`0x43a000`):
/// aggression and difficulty raise it, and so does the score, twice as much
/// when hostile.
fn price_percent(aggression: i32, difficulty: i32, score: i32, limit: i32) -> i64 {
    let markup = i64::from((aggression + 2) * difficulty);
    let feeling = markup * i64::from(score) * if score > 0 { 2 } else { 1 } / i64::from(limit);
    feeling + markup + 100
}

/// A protection pact (`0x43a1e0`) with the nation in this place by power.
fn pact_value(living: i64, place: i64, pacts: i64, wars: i64) -> i64 {
    20 * (living - place + 2) * (pacts * pacts + 1) * (wars * wars + 1)
}

/// Passage through the land of a nation (`0x43a2e0`).
fn passage_value(living: i64, place: i64, cities: i64, distance: i64) -> i64 {
    20 * ((living + 1 - place) / 4 + 4 * cities / distance.max(1) + 1)
}

/// What a word adds to the wish to fight a nation.
fn grudge(word: Attitude) -> i64 {
    match word {
        Attitude::Gracious => 0,
        Attitude::Polite => 1,
        Attitude::Cautious => 2,
        Attitude::Annoyed => 4,
        Attitude::Furious => 8,
    }
}

/// What holds a nation back from a war with another.
#[derive(Clone, Copy, Debug, Default)]
struct Restraint {
    resource_trade: bool,
    shared_enemies: i32,
    overseas: bool,
    /// The target has a protection pact with anyone; with us.
    protected: bool,
    our_pact: bool,
    /// Nations the target is allied with us against.
    common_causes: i64,
    /// What it did to us beyond what we did to it, for each of our cities.
    hurt: i64,
}

impl Restraint {
    /// The last steps, the same for an alliance and for a target.
    fn temper(&self, mut value: i64) -> i64 {
        for holds in [self.overseas, self.protected, self.our_pact] {
            if holds {
                value /= 2;
            }
        }
        value / (1 + self.common_causes) / (1 + self.hurt)
    }
}

/// A nation somebody might fight.
#[derive(Clone, Copy, Debug)]
struct Foe {
    grudge: i64,
    /// From our capital to its nearest city.
    distance: Option<i64>,
    restraint: Restraint,
}

impl Foe {
    fn nearness(&self) -> i64 {
        self.distance.map_or(0, |distance| 64 / distance.max(1))
    }

    /// An alliance against it (`0x43a540`) with a partner in `place`.
    fn alliance_value(&self, living: i64, place: i64, at_war: bool) -> i64 {
        let held = &self.restraint;
        let mut value = 2 * (living + 1 - place) + 1 + self.nearness() + self.grudge;
        if at_war {
            return 20 * (value + held.hurt);
        }
        value /= 2;
        if held.resource_trade {
            value /= 2;
        }
        for _ in 0..held.shared_enemies {
            value /= 2;
        }
        20 * held.temper(value)
    }

    /// The wish to attack it (`0x43b090`).
    fn war_value(
        &self,
        living: i64,
        place: i64,
        units_per_city: i64,
        anarchy: bool,
        dominant_human: bool,
    ) -> i64 {
        let held = &self.restraint;
        let weakness = match units_per_city {
            0 => 4,
            1 => 2,
            2 => 1,
            _ => 0,
        };
        let mut value = 2 * (living + 1 - place)
            + self.nearness()
            + self.grudge
            + weakness
            + i64::from(anarchy);
        if dominant_human {
            value *= 2;
        }
        if held.resource_trade {
            value = value * 3 / 4;
        }
        for _ in 0..held.shared_enemies {
            value = value * 2 / 3;
        }
        held.temper(value)
    }
}

impl Simulation {
    /// The nation `breaker` wronged most that `judge` would hear it from:
    /// itself, or one it has met and, if that lives, is not at war with. Its
    /// own broken deals win a tie (`0x50ad20`); being deserted or struck from
    /// inside weighs four times as much with it (`0x50ade0`, `0x50aea0`).
    pub(super) fn bad_name(&self, judge: usize, breaker: usize, deed: Deed) -> Option<BadName> {
        (0..self.players.len())
            .filter(|&victim| victim != breaker && victim != BARBARIANS)
            .filter(|&victim| {
                victim == judge
                    || self
                        .contacted_pact(judge, victim)
                        .is_some_and(|pact| pact != Pact::War || !self.player_alive(victim))
            })
            .map(|victim| BadName {
                victim,
                count: self.diplomacy.record(victim, breaker)[deed],
            })
            .filter(|name| name.count > 0)
            .max_by_key(|name| {
                let own = name.victim == judge;
                let weight = if own && deed != Deed::BrokeDeal { 4 } else { 1 };
                // 50AD20 prefers the judge on an ordinary breach tie.
                // 50ADE0/50AEA0 keep the first seat on weighted ties.
                (
                    i64::from(name.count) * weight,
                    own && deed == Deed::BrokeDeal,
                    std::cmp::Reverse(name.victim),
                )
            })
    }

    /// What a person pays more for `deed` in dealing with `seller`; more
    /// still if the seller was the victim.
    fn penalty(&self, person: usize, seller: usize, deed: Deed, victim_factor: i64) -> i64 {
        if self.is_classic(person) {
            return 1;
        }
        self.bad_name(seller, person, deed).map_or(1, |name| {
            let own = if name.victim == seller {
                victim_factor
            } else {
                1
            };
            (1 + 4 * i64::from(name.count)) * own
        })
    }

    /// Per cent of their worth that `owner` asks `buyer` for goods. Computers
    /// ask each other the plain worth.
    pub(in crate::sim) fn asking_percent(&self, owner: usize, buyer: usize) -> i64 {
        if !self.is_classic(owner) || self.is_classic(buyer) {
            return 100;
        }
        price_percent(
            self.effective_aggression(owner),
            self.game_rules.difficulty as i32,
            self.attitude_score(owner, buyer),
            self.attitude_limit(),
        )
    }

    /// What `owner` wants in return for everything it gives, or `None` if it
    /// will not deal. Someone known for broken deals pays more when it is to
    /// pay over time (`0x4436a2`), and the nation it wronged refuses.
    pub(in crate::sim) fn full_price(
        &self,
        owner: usize,
        other: usize,
        cost: i64,
        pays_over_time: bool,
    ) -> Option<i64> {
        let price = cost * self.asking_percent(owner, other) / 100;
        if !pays_over_time {
            return Some(price);
        }
        match self.bad_name(owner, other, Deed::BrokeDeal) {
            Some(name) if name.victim == owner => None,
            Some(name) => Some(price * (1 + 4 * i64::from(name.count))),
            None => Some(price),
        }
    }

    pub(super) fn living_nations(&self) -> i64 {
        (0..self.players.len())
            .filter(|&owner| owner != BARBARIANS && self.player_alive(owner))
            .count() as i64
    }

    fn place(&self, owner: usize) -> i64 {
        i64::from(self.power_place(owner))
    }

    /// Living nations `owner` has a protection pact with.
    pub(super) fn protection_pacts(&self, owner: usize) -> i64 {
        let partners = self.diplomacy.protectors_of(owner);
        partners.iter().filter(|&&p| self.player_alive(p)).count() as i64
    }

    /// Living nations `owner` fights.
    pub(super) fn enemies_of(&self, owner: usize) -> Vec<usize> {
        (0..self.players.len())
            .filter(|&other| other != BARBARIANS && self.diplomatic_at_war(owner, other))
            .filter(|&other| self.player_alive(other))
            .collect()
    }

    fn shared_enemies(&self, a: usize, b: usize) -> i32 {
        let theirs = self.enemies_of(b);
        let ours = self.enemies_of(a);
        ours.iter().filter(|enemy| theirs.contains(enemy)).count() as i32
    }

    /// What a protection pact with `other` is worth to `owner`.
    pub(super) fn protection_value(&self, owner: usize, other: usize) -> i64 {
        let wars = self.enemies_of(owner).len() as i64;
        pact_value(
            self.living_nations(),
            self.place(other),
            self.protection_pacts(owner),
            wars,
        ) * self.penalty(owner, other, Deed::DesertedUs, 16)
    }

    /// What passage through `other`'s land is worth to `owner`.
    pub(super) fn right_of_passage_value(&self, owner: usize, other: usize) -> i64 {
        let penalty = self.penalty(owner, other, Deed::StruckFromInside, 256);
        let bound = self.diplomacy.protection_between(owner, other)
            || self.shared_enemies(owner, other) > 0;
        if bound && penalty == 1 {
            return 0;
        }
        let distance = match (self.capital_of(owner), self.capital_of(other)) {
            (Some(a), Some(b)) => self.civ3_distance(a.x, a.y, b.x, b.y),
            _ => i32::MAX,
        };
        passage_value(
            self.living_nations(),
            self.place(other),
            self.cities_owned_by(other).count() as i64,
            i64::from(distance),
        ) * penalty
    }

    fn foe(&self, owner: usize, target: usize) -> Foe {
        let distance = self.capital_of(owner).and_then(|capital| {
            self.cities_owned_by(target)
                .map(|city| self.civ3_distance(capital.x, capital.y, city.x, city.y))
                .min()
        });
        let cities = self.cities_owned_by(owner).count().max(1) as i32;
        Foe {
            grudge: grudge(self.attitude_towards(owner, target)),
            distance: distance.map(i64::from),
            restraint: Restraint {
                resource_trade: self
                    .deals_between(owner, target)
                    .any(|deal| deal.resources.iter().any(|side| !side.is_empty())),
                shared_enemies: self.shared_enemies(owner, target),
                overseas: !self.share_a_continent(owner, target),
                protected: self.protection_pacts(target) > 0,
                our_pact: self.diplomacy.protection_between(owner, target),
                common_causes: self.causes_against(target, owner),
                hurt: i64::from(self.diplomacy.excess_damage(owner, target) / cities),
            },
        }
    }

    pub(super) fn share_a_continent(&self, a: usize, b: usize) -> bool {
        let labels = self.continent_labels();
        let label = |city: &crate::sim::City| labels[self.map_wrap.index(city.x, city.y)];
        let ours: Vec<usize> = self.cities_owned_by(a).map(label).collect();
        self.cities_owned_by(b)
            .any(|city| ours.contains(&label(city)))
    }

    /// Nations `owner` is allied with against `target` (`0x50ac60`).
    pub(super) fn causes_against(&self, owner: usize, target: usize) -> i64 {
        (0..self.players.len())
            .filter(|&other| self.diplomacy.allied_against(owner, other, target))
            .count() as i64
    }

    /// What an alliance with `partner` against `target` is worth to `owner`.
    pub(super) fn alliance_value(&self, owner: usize, partner: usize, target: usize) -> i64 {
        self.foe(owner, target).alliance_value(
            self.living_nations(),
            self.place(partner),
            self.at_war(owner, target),
        ) * self.penalty(owner, partner, Deed::DesertedUs, 16)
    }

    /// What `partner` ending its trade with `target` is worth to `owner`
    /// (`0x43a840`): a quarter of the goods it could have sold it.
    pub(super) fn embargo_value(&self, owner: usize, partner: usize, target: usize) -> i64 {
        if self.at_war(owner, target) || self.at_war(partner, target) {
            return 0;
        }
        let goods: i64 = self
            .wanted_spares(partner, target)
            .into_iter()
            .map(|resource| self.resource_value(target, resource))
            .sum();
        goods / 4
    }

    /// The wish of `owner` to attack `target`.
    pub(in crate::sim) fn war_value(&self, owner: usize, target: usize) -> i64 {
        let cities = self.cities_owned_by(target).count().max(1);
        let units = self
            .units_owned_by(target)
            .filter(|unit| is_combat_unit(unit.kind))
            .count();
        // 0x43b211 compares first place with rank 30, the runner-up.
        let place = self.place(target);
        let dominant_human = self.is_human_controlled(target) && place == 1 && {
            let runner_up = (0..self.players.len())
                .filter(|&other| other != BARBARIANS && other != target && self.player_alive(other))
                .map(|other| self.nation_power(other))
                .max();
            runner_up
                .is_some_and(|second| i64::from(self.nation_power(target)) > 2 * i64::from(second))
        };
        self.foe(owner, target).war_value(
            self.living_nations(),
            place,
            (units / cities) as i64,
            self.players[target].government == crate::sim::Government::ANARCHY,
            dominant_human,
        )
    }

    /// Whether `owner` may pick `target` this time (`0x43af90`).
    pub(in crate::sim) fn may_attack(&mut self, owner: usize, target: usize) -> bool {
        if self.diplomacy.war_cooldown(owner, target, self.turn) {
            return false;
        }
        if self.is_human_controlled(target) && self.power_place(target) == 1 {
            return true;
        }
        let ties = 1
            + 2 * self.shared_enemies(owner, target)
            + 2 * i32::from(self.diplomacy.protection_between(owner, target))
            + 2 * self.causes_against(target, owner) as i32;
        self.rand_below(ties) == 0
    }
}

#[cfg(test)]
mod tests;
