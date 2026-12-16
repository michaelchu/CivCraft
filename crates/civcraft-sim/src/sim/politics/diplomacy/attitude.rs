//! How one nation feels about another (DIP-06, `0x441ed0`): a score worked
//! out from its records and the present state whenever it is asked for. Lower
//! is friendlier.

use super::record::{Deed, Record};
use super::{BARBARIANS, DiplomaticIntel, Pact, Simulation};
use crate::sim::Attitude;

/// Everything the score reads, from the side of the nation that feels it.
#[derive(Clone, Debug, Default)]
struct Standing {
    /// The observer's own aggression, -2 to 2.
    aggression: i32,
    record: Record,
    /// The observer's units that are of the other's nationality.
    captives: i32,
    allied_against_us: bool,
    embargoes_us: bool,
    at_war: bool,
    trespass: Trespassing,
    government: GovernmentOpinion,
    /// Culture of the observer and of the other.
    culture: [i64; 2],
    embassy: bool,
    same_culture_group: bool,
    resource_trade: bool,
    protection: bool,
    passage: bool,
    alliances: i32,
    /// What the other does about each living nation we fight.
    enemies: Vec<EnemyOfOurs>,
    /// What the nations we know hold against the other.
    reports: Vec<Record>,
    /// Points of the two faiths. Ours: Civ III has no religion.
    religion: i32,
    /// The other ranks above the observer in power.
    stronger: bool,
    /// Half of map width plus height, in Civ III's units.
    limit: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Trespassing {
    #[default]
    None,
    Present,
    /// Past the point where it must leave or it is war.
    Intolerable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum GovernmentOpinion {
    #[default]
    Same,
    Favorite,
    Different,
    Shunned,
}

#[derive(Clone, Copy, Debug)]
enum EnemyOfOurs {
    /// It fights our enemy, which holds this against it.
    Fights(Record),
    Embargoes,
    Neither,
}

impl Standing {
    /// `ignore_power` leaves out the distrust of a stronger nation, as the
    /// United Nations vote does.
    fn score(&self, ignore_power: bool) -> i32 {
        use Deed::*;
        let held = |deed: Deed| self.record[deed];
        let up_to = |limit: i32, points: i32| points.min(limit);
        let when = |fact: bool, points: i32| if fact { points } else { 0 };
        let mut score = self.aggression
            + 4 * held(DeclaredWar)
            + up_to(8, 4 * held(BrokeDeal))
            + up_to(16, 8 * held(DesertedUs))
            + up_to(4, 2 * held(StruckFromInside))
            + 4 * held(SpyCaught)
            + up_to(10, held(Attacked))
            + 2 * held(Demanded)
            - held(GaveIn)
            + held(RefusedDemand)
            - up_to(10, held(Gifts) / 10)
            - up_to(1, held(Traded))
            + 32 * held(NukedUs)
            + 16 * held(NukedOthers)
            + up_to(10, held(Damage))
            + up_to(10, held(DamageThisTurn))
            - up_to(10, held(DeclinedCity))
            + 16 * held(RazedCity)
            + held(KilledCitizens)
            + held(OrderedOut);
        score += self.captives
            + when(self.allied_against_us, 10)
            + when(self.embargoes_us, if self.at_war { 2 } else { 10 });
        score += match self.trespass {
            _ if self.at_war => 5,
            Trespassing::Intolerable => 5,
            Trespassing::Present => 1,
            Trespassing::None => 0,
        };
        score += match self.government {
            GovernmentOpinion::Same => 0,
            GovernmentOpinion::Favorite => -5,
            GovernmentOpinion::Different => 1,
            GovernmentOpinion::Shunned => 5,
        };
        let [ours, theirs] = self.culture;
        score += when(theirs < ours / 2, 1) - when(theirs > 2 * ours, 1);
        score += when(self.embassy, if self.at_war { 1 } else { -2 })
            - when(self.same_culture_group, 1)
            - when(self.resource_trade, 5)
            - when(self.protection, 10)
            - when(self.passage, 5)
            - 2 * self.alliances;
        for enemy in &self.enemies {
            score -= match enemy {
                EnemyOfOurs::Fights(record) => {
                    3 + up_to(1, record[DamageThisTurn])
                        + up_to(2, record[SpyCaught])
                        + up_to(4, record[Attacked])
                        + up_to(5, record[Damage])
                }
                EnemyOfOurs::Embargoes => 2,
                EnemyOfOurs::Neither => 0,
            };
        }
        for report in &self.reports {
            score += up_to(2, report[DeclaredWar])
                + up_to(2, report[BrokeDeal])
                + up_to(3, report[DesertedUs])
                + up_to(1, report[StruckFromInside])
                + up_to(8, report[RazedCity])
                + up_to(1, report[KilledCitizens]);
        }
        score -= self.religion;
        if self.at_war {
            score = score.max(0);
        }
        if self.stronger && !ignore_power && score < 0 {
            score /= 2;
        }
        score.clamp(-self.limit, self.limit)
    }
}

/// The word for a score (`0x4428b0`).
fn word(score: i32, limit: i32) -> Attitude {
    let step = limit / 10;
    match score {
        _ if score < -step => Attitude::Gracious,
        ..0 => Attitude::Polite,
        0 => Attitude::Cautious,
        _ if score <= step => Attitude::Annoyed,
        _ => Attitude::Furious,
    }
}

impl crate::sim::diplomacy::DiplomacyState {
    pub fn diplomatic_at_war(&self, owner: usize, other: usize) -> bool {
        self.relations
            .get(&Self::relation_key(owner, other))
            .is_some_and(|relation| relation.first_contact.is_some() && relation.pact == Pact::War)
    }
}

impl Simulation {
    pub fn diplomatic_at_war(&self, owner: usize, other: usize) -> bool {
        self.diplomacy.diplomatic_at_war(owner, other)
    }
    /// Rebuilds the classic AI's cached view of who is allied with whom,
    /// for every pair. An agent seat keeps no classic AI memory, so no entry
    /// is built for it as the valuing side; readers default to no intel.
    pub(in crate::sim) fn refresh_diplomatic_intelligence(&mut self) {
        let mut cache = std::collections::BTreeMap::new();
        for owner in 0..self.players.len() {
            if owner == BARBARIANS || self.is_agent(owner) {
                continue;
            }
            for other in 0..self.players.len() {
                if other == owner || other == BARBARIANS {
                    continue;
                }
                let mut intel = DiplomaticIntel::default();
                for third in 0..self.players.len() {
                    if third == owner || third == other || !self.player_alive(third) {
                        continue;
                    }
                    if self.allied(other, third) && self.diplomatic_at_war(owner, third) {
                        intel.allied_with_enemy = Some(third);
                    }
                    if self.allied(owner, third) && self.diplomatic_at_war(other, third) {
                        intel.at_war_with_ally = Some(third);
                    }
                    if self.allied(owner, third) && self.allied(other, third) {
                        intel.allied_with_ally = Some(third);
                    }
                }
                cache.insert((owner, other), intel);
            }
        }
        self.ai.memory.diplomatic_intel = cache;
    }

    pub(in crate::sim) fn diplomatic_intel(&self, owner: usize, other: usize) -> DiplomaticIntel {
        self.ai
            .memory
            .diplomatic_intel
            .get(&(owner, other))
            .copied()
            .unwrap_or_default()
    }

    /// The highest score: half of map width plus height in Civ III's units,
    /// where a row is half a tile high (100 on a Standard map).
    pub(in crate::sim) fn attitude_limit(&self) -> i32 {
        (2 * self.map_wrap.width() + self.map_wrap.height()) / 2
    }

    fn standing(&self, owner: usize, other: usize) -> Standing {
        let state = &self.diplomacy;
        let at_war = self.diplomatic_at_war(owner, other);
        let deals = || state.deals_between(owner, other);
        let against_us = state.deals.deals.iter().any(|deal| {
            (deal.parties.0 == other || deal.parties.1 == other) && deal.alliance.contains(&owner)
        });
        let known = |third: usize| {
            third != owner
                && third != other
                && third != BARBARIANS
                && state.contacted_pact(owner, third).is_some()
        };
        let (mut enemies, mut reports) = (Vec::new(), Vec::new());
        for third in (0..self.players.len()).filter(|&third| known(third)) {
            if state.at_war(owner, third) && self.player_alive(third) {
                enemies.push(if self.diplomatic_at_war(other, third) {
                    EnemyOfOurs::Fights(state.record(third, other))
                } else if state.embargoes_target(other, third) {
                    EnemyOfOurs::Embargoes
                } else {
                    EnemyOfOurs::Neither
                });
            } else {
                reports.push(state.record(third, other));
            }
        }
        let group = |owner: usize| {
            self.players[owner]
                .civilization_id
                .as_deref()
                .and_then(crate::rules::civilizations::by_id)
                .map(|nation| nation.culture_group_index)
        };
        Standing {
            aggression: self.effective_aggression(owner),
            record: state.record(owner, other),
            captives: self
                .units
                .iter()
                .filter(|unit| unit.owner == owner && unit.nationality == other)
                .count() as i32,
            allied_against_us: against_us,
            embargoes_us: state.embargoes_target(other, owner),
            at_war,
            trespass: state
                .trespasses
                .get(&(owner, other))
                .map_or(Trespassing::None, |record| record.offence()),
            government: self.opinion_of_government(owner, other),
            culture: [owner, other].map(|owner| self.civilization_culture(owner)),
            embassy: self.has_embassy(owner, other),
            same_culture_group: group(owner).is_some_and(|ours| Some(ours) == group(other)),
            resource_trade: deals().any(|deal| deal.resources.iter().any(|side| !side.is_empty())),
            protection: state.protection_between(owner, other),
            passage: state.passage_granted(owner, other) || state.passage_granted(other, owner),
            alliances: deals().map(|deal| deal.alliance.len() as i32).sum(),
            enemies,
            reports,
            religion: self.religion_attitude(owner, other),
            stronger: false,
            limit: self.attitude_limit(),
        }
    }

    fn opinion_of_government(&self, owner: usize, other: usize) -> GovernmentOpinion {
        let (ours, theirs) = (
            self.players[owner].government,
            self.players[other].government,
        );
        let (favorite, shunned) = self.players[owner]
            .civilization_id
            .as_deref()
            .and_then(crate::rules::civilizations::favorite_and_shunned_governments)
            .unwrap_or_default();
        if ours == theirs {
            if theirs.name() == favorite {
                GovernmentOpinion::Favorite
            } else {
                GovernmentOpinion::Same
            }
        } else if theirs.name() == shunned {
            GovernmentOpinion::Shunned
        } else {
            GovernmentOpinion::Different
        }
    }

    /// `owner`'s score of `other`, whoever plays it.
    pub(in crate::sim) fn attitude_score(&self, owner: usize, other: usize) -> i32 {
        let mut standing = self.standing(owner, other);
        // Power only matters to a friend, and is slow to add up.
        if standing.score(true) < 0 {
            standing.stronger = self.nation_power(other) > self.nation_power(owner);
        }
        standing.score(false)
    }

    /// The score without the distrust of a stronger nation.
    pub(in crate::sim) fn attitude_score_ignoring_power(&self, owner: usize, other: usize) -> i32 {
        self.standing(owner, other).score(true)
    }

    pub(in crate::sim) fn attitude_word(&self, score: i32) -> Attitude {
        word(score, self.attitude_limit())
    }

    /// How `owner` feels about `other`, whoever plays it.
    pub(in crate::sim) fn attitude_towards(&self, owner: usize, other: usize) -> Attitude {
        self.attitude_word(self.attitude_score(owner, other))
    }

    /// Polite or better: the nearest word for our own rules that ask for a
    /// friend.
    pub(in crate::sim) fn friendly_towards(&self, owner: usize, other: usize) -> bool {
        self.attitude_score(owner, other) < 0
    }

    /// Annoyed or worse: the nearest word for our own rules that ask for an
    /// enemy at heart.
    pub(in crate::sim) fn hostile_towards(&self, owner: usize, other: usize) -> bool {
        self.attitude_score(owner, other) > 0
    }
}

#[cfg(test)]
mod tests;
