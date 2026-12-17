//! Civ III war weariness and war happiness (COM-61 to COM-63).
//!
//! Every nation keeps signed points about every other nation
//! (`Leader+0xcb0`). A declaration moves them, each turn of war adds the
//! damage the two did to each other, and peace lets them fade. Positive points
//! make the citizens of a Republic, Feudalism or Democracy unhappy; negative
//! points make the citizens of any nation happy. Both last only while the war
//! does.

use crate::sim::state::deeds::Deed;
use crate::sim::{
    Attitude, BARBARIANS, Building, City, Government, Pact, Simulation, Unit, UnitKind,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Points a declaration of war adds to the declarer, by its attitude.
const GRACIOUS_DECLARER: i32 = 60;
const POLITE_DECLARER: i32 = 30;
/// Points a declaration of war takes from its target.
const DECLARED_ON: i32 = -30;
/// Points above which a quiet turn of war calms the citizens, and above
/// which they are unhappy at all.
const CALM_POINTS: i32 = 30;

/// What every nation holds against every other one. Absent entries are zero.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::sim) struct WarWeariness {
    /// Signed points of the first nation about the second.
    pub(in crate::sim) points: BTreeMap<(usize, usize), i32>,
    /// Retired save slots: damage and caught spies are in the records of
    /// `diplomacy/record.rs`, and no attitude is stored.
    #[serde(deserialize_with = "crate::sim::io::save::retired")]
    damage: BTreeMap<(usize, usize), i32>,
    #[serde(deserialize_with = "crate::sim::io::save::retired")]
    caught_spies: BTreeMap<(usize, usize), i32>,
    #[serde(deserialize_with = "crate::sim::io::save::retired")]
    hidden_attitude: BTreeMap<(usize, usize), i32>,
}

impl WarWeariness {
    /// The points `seat` knows: its own.
    pub(in crate::sim) fn known_to(&self, seat: usize) -> Self {
        let own = self.points.iter().filter(|((owner, _), _)| *owner == seat);
        Self {
            points: own.map(|(&pair, &points)| (pair, points)).collect(),
            ..Self::default()
        }
    }

    /// Whether every pair names two different civilizations of this game.
    pub(in crate::sim) fn valid(&self, players: usize) -> bool {
        self.points.keys().all(|&(a, b)| {
            a != b && a < players && b < players && a != BARBARIANS && b != BARBARIANS
        })
    }
}

/// A unit that makes its nation an invader, or its enemy one (`0x50a7bf`).
pub(in crate::sim) fn is_combat_unit(kind: UnitKind) -> bool {
    let stats = kind.stats();
    stats.attack > 0
        || stats.defense > 0
        || kind.bombard_strength() > 0
        || kind.is_nuclear_weapon()
        || kind == UnitKind::CruiseMissile
}

/// Unhappy citizens of one war (`0x4c4de0`): `rating` 1 counts half the
/// city, 2 all of it.
fn war_weariness_of(size: i32, rating: i32, points: i32) -> i32 {
    let base = match rating {
        ..=0 => return 0,
        1 => size / 2,
        _ => size,
    };
    match points {
        ..=CALM_POINTS => 0,
        31..=60 => base / 2,
        61..=120 => base,
        _ => base * 2,
    }
}

impl Simulation {
    /// `owner`'s points about each living enemy it is at war with.
    pub(in crate::sim) fn war_points(&self, owner: usize) -> impl Iterator<Item = i32> {
        self.diplomacy
            .weariness
            .points
            .range((owner, 0)..(owner + 1, 0))
            .filter(move |&(&(_, enemy), _)| {
                self.diplomatic_at_war(owner, enemy) && self.player_alive(enemy)
            })
            .map(|(_, &points)| points)
    }

    /// Unhappy faces war weariness gives `city` under `government`.
    pub(in crate::sim) fn city_war_weariness_under(
        &self,
        city: &City,
        government: Government,
    ) -> i32 {
        let rating = government.war_weariness();
        if rating <= 0 {
            return 0;
        }
        let mut weary: i32 = self
            .war_points(city.owner)
            .map(|points| war_weariness_of(city.size, rating, points))
            .sum();
        if weary == 0 {
            return 0;
        }
        if city.has_building(Building::POLICE_STATION) {
            weary = (weary - city.size / 4).max(0);
        }
        if self.has_active_wonder(city.owner, Building::UNIVERSAL_SUFFRAGE) {
            weary = (weary - 1).max(0);
        }
        weary.min(city.size)
    }

    /// Happy faces of a nation others attacked (`0x4c4d30`), under any
    /// government.
    pub(in crate::sim) fn city_war_happiness(&self, city: &City) -> i32 {
        self.war_points(city.owner)
            .filter(|&points| points < 0)
            .map(|_| city.size / 4)
            .sum::<i32>()
            .min(city.size)
    }

    /// Citizens of `city` whose own nation is at war with its owner.
    pub(in crate::sim) fn city_enemy_citizens(&self, city: &City) -> i32 {
        city.foreign_citizens
            .iter()
            .filter(|&&(nation, _)| {
                nation != BARBARIANS
                    && self.diplomatic_at_war(city.owner, nation)
                    && self.player_alive(nation)
            })
            .map(|&(_, count)| count)
            .sum()
    }

    /// A nation's own choice to declare war (`0x50bbb0`), called while the
    /// two are still at peace. Joining an ally's war moves no points, nor
    /// does a war on a nation whose spy the declarer has caught.
    pub(in crate::sim) fn record_war_declaration(&mut self, declarer: usize, target: usize) {
        let caught_spy = self.diplomacy.record(declarer, target)[Deed::SpyCaught] > 0;
        if caught_spy || declarer == BARBARIANS || target == BARBARIANS {
            return;
        }
        let declared = match self.attitude_towards(declarer, target) {
            Attitude::Gracious => GRACIOUS_DECLARER,
            Attitude::Polite => POLITE_DECLARER,
            _ => 0,
        };
        self.change_war_points(declarer, target, |points| points + declared);
        self.change_war_points(target, declarer, |points| points + DECLARED_ON);
    }

    fn change_war_points(&mut self, owner: usize, other: usize, change: impl Fn(i32) -> i32) {
        let points = &mut self.diplomacy.weariness.points;
        let next = change(points.get(&(owner, other)).copied().unwrap_or(0));
        if next == 0 {
            points.remove(&(owner, other));
        } else {
            points.insert((owner, other), next);
        }
    }

    /// The turn's change of every nation's points (`0x50a6f0`), run once all
    /// nations have moved.
    ///
    /// The original moves its computers first and then runs every nation's
    /// cities and this update; we run the cities first. Each computer still
    /// forgets its losses as its move begins and this still follows the last
    /// move, so the same losses count: a person's always, a computer's only
    /// from the moves after its own began.
    pub(in crate::sim) fn advance_war_weariness(&mut self) {
        let nations: Vec<usize> = (0..self.players.len())
            .filter(|&owner| owner != BARBARIANS && self.player_alive(owner))
            .collect();
        // Whose combat units stand in whose territory, and which of them the
        // territory's owner can see.
        let mut invading = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for unit in self.units.iter().filter(|unit| is_combat_unit(unit.kind)) {
            let Some(host) = self.tile(unit.x, unit.y).owner else {
                continue;
            };
            if host != unit.owner {
                invading.insert((unit.owner, host));
                if !self.unseen_submarine(unit, host) {
                    seen.insert((unit.owner, host));
                }
            }
        }
        for &owner in &nations {
            for &other in &nations {
                let Some(pact) = self.contacted_pact(owner, other).filter(|_| owner != other)
                else {
                    continue;
                };
                let mobilized = self.players[owner].mobilized;
                if pact == Pact::Peace {
                    if !mobilized {
                        self.change_war_points(owner, other, |points| {
                            if points > 0 { points * 19 / 20 } else { points }
                        });
                    }
                    continue;
                }
                let losses: i32 = [(owner, other), (other, owner)]
                    .map(|(a, b)| self.diplomacy.record(a, b)[Deed::DamageThisTurn])
                    .iter()
                    .sum();
                let abroad = invading.contains(&(owner, other));
                let invaded = seen.contains(&(other, owner));
                self.change_war_points(owner, other, |points| {
                    let points = points + losses;
                    let points = if abroad {
                        points + 1
                    } else if !invaded && points > CALM_POINTS {
                        points - 1
                    } else {
                        points
                    };
                    points + i32::from(mobilized)
                });
            }
        }
    }

    /// A submarine nothing of `observer`'s detects. The original's test is
    /// for invisible units only, not for the fog of war.
    fn unseen_submarine(&self, unit: &Unit, observer: usize) -> bool {
        self.unit_vision_layer_for(unit.kind).requires_detection()
            && !self.unit_is_visible_from_sources(observer, unit)
    }
}

#[cfg(test)]
mod tests;
