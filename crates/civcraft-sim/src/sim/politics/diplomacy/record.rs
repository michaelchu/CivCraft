//! What every nation holds against, or for, every other one (DIP-06): Civ
//! III's numbers r0 to r18 (`Leader+0x1b0`), who writes them and how they fade.

use super::{BARBARIANS, DiplomacyState, Simulation};
pub(in crate::sim) use crate::sim::state::deeds::{Deed, Record};

/// Each number above 0 loses 1 a turn with a chance of 1 in this many
/// (`0x448a8e`). Gifts and this turn's damage have their own rules.
const FADE_ODDS: [i32; 19] = [
    128, 256, 512, 512, 32, 4, 64, 32, 32, 0, 16, 1024, 256, 2, 0, 1024, 1024, 128, 32,
];
/// Gifts lose this much every turn while above it.
const GIFTS_FADE: i32 = 10;

pub(in crate::sim) type Records = std::collections::BTreeMap<(usize, usize), Record>;

impl DiplomacyState {
    /// What `holder` holds about `other`.
    pub(in crate::sim) fn record(&self, holder: usize, other: usize) -> Record {
        self.records
            .get(&(holder, other))
            .copied()
            .unwrap_or_default()
    }

    pub(in crate::sim) fn remember(&mut self, holder: usize, other: usize, deed: Deed) {
        self.remember_many(holder, other, deed, 1);
    }

    pub(in crate::sim) fn remember_many(
        &mut self,
        holder: usize,
        other: usize,
        deed: Deed,
        count: i32,
    ) {
        if holder == other || holder == BARBARIANS || other == BARBARIANS || count <= 0 {
            return;
        }
        let number = &mut self.records.entry((holder, other)).or_default()[deed];
        *number = number.saturating_add(count);
    }

    /// A citizen or unit of `nation` died of what its holder did or let
    /// happen: used up, worked or starved to death, or lost to disease.
    pub(in crate::sim) fn remember_dead_of(&mut self, nation: usize, holder: usize) {
        self.remember(nation, holder, Deed::KilledCitizens);
    }

    /// The one place that records what `doer` did to `victim` in war.
    pub(in crate::sim) fn record_war_damage(&mut self, doer: usize, victim: usize, amount: i32) {
        // A Privateer's victims know of no war.
        if self.at_war(doer, victim) {
            self.remember_many(victim, doer, Deed::Damage, amount);
            self.remember_many(victim, doer, Deed::DamageThisTurn, amount);
        }
    }

    /// Peace halves the war damage both ways and clears this turn's (`0x50c280`).
    pub(super) fn settle_damage_by_peace(&mut self, a: usize, b: usize) {
        for pair in [(a, b), (b, a)] {
            if let Some(record) = self.records.get_mut(&pair) {
                record[Deed::Damage] /= 2;
                record[Deed::DamageThisTurn] = 0;
            }
        }
    }

    /// How much more `victim` suffered from `doer` than the other way round.
    pub(in crate::sim) fn excess_damage(&self, victim: usize, doer: usize) -> i32 {
        let suffered = |a, b| self.record(a, b)[Deed::Damage];
        (suffered(victim, doer) - suffered(doer, victim)).max(0)
    }

    pub(in crate::sim) fn records_valid(&self, players: usize) -> bool {
        self.records.iter().all(|(&(a, b), record)| {
            a != b
                && a < players
                && b < players
                && a != BARBARIANS
                && b != BARBARIANS
                && record.0.iter().all(|&number| number >= 0)
        })
    }

    /// The part of the records `seat` knows itself: its own, and the war
    /// damage it dealt.
    pub(in crate::sim) fn records_known_to(&self, seat: usize) -> Records {
        let known = self.records.iter().filter_map(|(&pair, &record)| {
            if pair.0 == seat {
                return Some((pair, record));
            }
            let mut dealt = Record::default();
            dealt[Deed::Damage] = record[Deed::Damage];
            dealt[Deed::DamageThisTurn] = record[Deed::DamageThisTurn];
            (pair.1 == seat && dealt != Record::default()).then_some((pair, dealt))
        });
        known.collect()
    }
}

impl Simulation {
    /// `holder`'s memory of the living nations fades as its turn begins.
    pub(in crate::sim) fn fade_records(&mut self, holder: usize) {
        for other in 0..self.players.len() {
            let Some(mut record) = self.diplomacy.records.get(&(holder, other)).copied() else {
                continue;
            };
            if !self.player_alive(other) {
                continue;
            }
            for (number, odds) in record.0.iter_mut().zip(FADE_ODDS) {
                if *number > 0 && odds > 0 && self.rand_below(odds) == 0 {
                    *number -= 1;
                }
            }
            if record[Deed::Gifts] > GIFTS_FADE {
                record[Deed::Gifts] -= GIFTS_FADE;
            }
            record[Deed::DamageThisTurn] = 0;
            if record == Record::default() {
                self.diplomacy.records.remove(&(holder, other));
            } else {
                self.diplomacy.records.insert((holder, other), record);
            }
        }
    }

    /// An attack, bombardment, strike or pillage on `victim` at (x, y), also
    /// by a unit that hides its nationality (`0x5c40cd`). On land nobody owns,
    /// each nation with a border beside it remembers it too (`0x5c3d1e`).
    pub(in crate::sim) fn remember_attack(
        &mut self,
        attacker: usize,
        victim: Option<usize>,
        (x, y): (i32, i32),
    ) {
        if let Some(victim) = victim {
            self.diplomacy.remember(victim, attacker, Deed::Attacked);
            if self.tile(x, y).owner == Some(victim) {
                self.invoke_mutual_protection(attacker, victim);
            }
        }
        if victim == Some(BARBARIANS) || self.tile(x, y).owner.is_some() {
            return;
        }
        let beside: std::collections::BTreeSet<usize> = self
            .map_wrap
            .eight_way_neighbors(x, y)
            .filter_map(|(x, y)| self.tile(x, y).owner)
            .filter(|&owner| self.player_alive(owner))
            .collect();
        for owner in beside {
            self.diplomacy.remember(owner, attacker, Deed::Attacked);
        }
    }
}

#[cfg(test)]
mod tests;
