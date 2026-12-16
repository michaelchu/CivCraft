//! Civ III war weariness and war happiness (COM-61 to COM-63).
//!
//! Every nation keeps signed points about every other nation
//! (`Leader+0xcb0`). A declaration moves them, each turn of war adds the
//! damage the two did to each other, and peace lets them fade. Positive points
//! make the citizens of a Republic, Feudalism or Democracy unhappy; negative
//! points make the citizens of any nation happy. Both last only while the war
//! does.

use crate::sim::{
    BARBARIANS, Building, City, Government, Pact, Simulation, Unit, UnitKind,
    agent_api::Attitude,
    diplomacy::{DiplomacyState, WarReason},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What the losses of a war add to both sides' points (`0x56f450`).
pub(in crate::sim) mod damage {
    pub(in crate::sim) const UNIT_KILLED: i32 = 2;
    /// A Cruise Missile that destroys its target counts half.
    pub(in crate::sim) const UNIT_KILLED_BY_CRUISE_MISSILE: i32 = 1;
    pub(in crate::sim) const UNIT_RETREATED: i32 = 1;
    /// Bombardment or defensive fire brought a unit down to its last point.
    pub(in crate::sim) const UNIT_CRIPPLED: i32 = 1;
    pub(in crate::sim) const UNIT_CAPTURED: i32 = 1;
    /// A building or a citizen lost to bombardment.
    pub(in crate::sim) const CITY_BOMBARDED: i32 = 1;
    pub(in crate::sim) const IMPROVEMENT_LOST: i32 = 1;
    pub(in crate::sim) const COLONY_TAKEN: i32 = 2;
    pub(in crate::sim) const RADAR_TOWER_TAKEN: i32 = 2;
    pub(in crate::sim) const NUCLEAR_STRIKE: i32 = 8;
    pub(in crate::sim) const CITY_TAKEN: i32 = 16;
    /// The citizen who dies when a city falls.
    pub(in crate::sim) const CAPTURE_DEATH: i32 = 1;
}

/// Points a declaration of war adds to the declarer, by its attitude.
const GRACIOUS_DECLARER: i32 = 60;
const POLITE_DECLARER: i32 = 30;
/// Points a declaration of war takes from its target.
const DECLARED_ON: i32 = -30;
/// Points above which a quiet turn of war calms the citizens, and above
/// which they are unhappy at all.
const CALM_POINTS: i32 = 30;
/// One chance in this many per turn that a caught spy is forgotten.
const SPY_FORGOTTEN_ODDS: i32 = 32;

/// What every nation holds against every other one. Absent entries are zero.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::sim) struct WarWeariness {
    /// Signed points of the first nation about the second.
    pub(in crate::sim) points: BTreeMap<(usize, usize), i32>,
    /// This turn's damage the first nation took from the second.
    pub(in crate::sim) damage: BTreeMap<(usize, usize), i32>,
    /// Spies of the second nation the first has caught and not forgotten.
    pub(in crate::sim) caught_spies: BTreeMap<(usize, usize), i32>,
    /// How far the attitude the program works out for a person's or an
    /// agent's nation has drifted from its recorded trust, in points of love.
    /// Only a declaration of war reads it.
    pub(in crate::sim) hidden_attitude: BTreeMap<(usize, usize), i32>,
}

impl WarWeariness {
    /// The part `seat` knows itself: its own points, and the damage it dealt
    /// or took.
    pub(in crate::sim) fn known_to(&self, seat: usize) -> Self {
        let own = |map: &BTreeMap<(usize, usize), i32>| {
            map.iter()
                .filter(|((owner, _), _)| *owner == seat)
                .map(|(&key, &value)| (key, value))
                .collect()
        };
        Self {
            points: own(&self.points),
            damage: self
                .damage
                .iter()
                .filter(|((victim, doer), _)| *victim == seat || *doer == seat)
                .map(|(&key, &value)| (key, value))
                .collect(),
            caught_spies: own(&self.caught_spies),
            hidden_attitude: own(&self.hidden_attitude),
        }
    }

    /// Whether every pair names two different civilizations of this game.
    pub(in crate::sim) fn valid(&self, players: usize) -> bool {
        [
            &self.points,
            &self.damage,
            &self.caught_spies,
            &self.hidden_attitude,
        ]
        .into_iter()
        .flat_map(BTreeMap::keys)
        .all(|&(a, b)| a != b && a < players && b < players && a != BARBARIANS && b != BARBARIANS)
            && self.damage.values().all(|&amount| amount > 0)
            && self.caught_spies.values().all(|&count| count > 0)
    }

    /// The losses `victim` suffered this turn count for nobody.
    pub(in crate::sim) fn forget_losses_of(&mut self, victim: usize) {
        self.damage.retain(|&(sufferer, _), _| sufferer != victim);
    }

    /// Peace clears this turn's damage both ways; the points stay.
    pub(in crate::sim) fn forget_damage_between(&mut self, a: usize, b: usize) {
        self.damage.remove(&(a, b));
        self.damage.remove(&(b, a));
    }
}

impl DiplomacyState {
    /// The one place that records what `doer` did to `victim` in war.
    pub(in crate::sim) fn record_war_damage(&mut self, doer: usize, victim: usize, amount: i32) {
        if amount > 0 && doer != victim && doer != BARBARIANS && victim != BARBARIANS {
            *self.weariness.damage.entry((victim, doer)).or_default() += amount;
        }
    }
}

/// Damage bombardment or defensive fire by `weapon` does by bringing a unit
/// from `before` to `after` hit points.
pub(in crate::sim) fn fire_damage(weapon: UnitKind, before: i32, after: i32) -> i32 {
    let killed = if after <= 0 { kill_damage(weapon) } else { 0 };
    // On the way to its death a unit passes its last point too.
    if before > 1 && after <= 1 && weapon != UnitKind::CruiseMissile {
        killed + damage::UNIT_CRIPPLED
    } else {
        killed
    }
}

/// Damage a unit destroyed by `weapon` does.
pub(in crate::sim) fn kill_damage(weapon: UnitKind) -> i32 {
    if weapon == UnitKind::CruiseMissile {
        damage::UNIT_KILLED_BY_CRUISE_MISSILE
    } else {
        damage::UNIT_KILLED
    }
}

/// A unit that makes its nation an invader, or its enemy one (`0x50a7bf`).
fn is_combat_unit(kind: UnitKind) -> bool {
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
    fn war_points(&self, owner: usize) -> impl Iterator<Item = i32> {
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
        let joins_ally = self
            .ai
            .memory
            .war_plans
            .get(&(declarer, target))
            .is_some_and(|plan| matches!(plan.reason, WarReason::Alliance));
        let caught_spy = self
            .diplomacy
            .weariness
            .caught_spies
            .contains_key(&(declarer, target));
        if joins_ally || caught_spy || declarer == BARBARIANS || target == BARBARIANS {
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
                let losses = &self.diplomacy.weariness.damage;
                let losses: i32 = [(owner, other), (other, owner)]
                    .iter()
                    .filter_map(|pair| losses.get(pair))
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
            self.forget_caught_spies(owner);
        }
        self.diplomacy.weariness.damage.clear();
    }

    /// A submarine nothing of `observer`'s detects. The original's test is
    /// for invisible units only, not for the fog of war.
    fn unseen_submarine(&self, unit: &Unit, observer: usize) -> bool {
        self.unit_vision_layer_for(unit.kind).requires_detection()
            && !self.unit_is_visible_from_sources(observer, unit)
    }

    /// Each caught spy may be forgotten on its captor's turn (`0x448b41`).
    fn forget_caught_spies(&mut self, owner: usize) {
        let remembered: Vec<_> = self
            .diplomacy
            .weariness
            .caught_spies
            .range((owner, 0)..(owner + 1, 0))
            .map(|(&pair, _)| pair)
            .collect();
        for pair in remembered {
            if self.rand_below(SPY_FORGOTTEN_ODDS) != 0 {
                continue;
            }
            let spies = &mut self.diplomacy.weariness.caught_spies;
            match spies.get_mut(&pair) {
                Some(count) if *count > 1 => *count -= 1,
                _ => {
                    spies.remove(&pair);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
