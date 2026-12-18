//! Foreign units on our land in peace (LAT-07, LAT-08). Anyone may enter, but
//! a person and a computer count each other's trespassers, and once their
//! patience is gone either may demand that the units leave or it is war.
//! Two computers never ask this of each other.

use super::attitude::Trespassing;
use super::record::Deed;
use super::{BARBARIANS, Pact, Simulation, Unit};
use crate::sim::lifecycle;
use crate::sim::movement_rules::MovementRules;
use crate::sim::{Attitude, UnitId};
use serde::{Deserialize, Serialize};

/// Points at which a warning becomes "remove them or declare war" (`0x448a5c`).
const LIMIT: i32 = 512;

/// What one nation holds against another for its units on our land.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::sim) struct Trespass {
    points: i32,
    /// Units were in sight, without a Right of Passage, as our turn began.
    present: bool,
    /// What a computer is about to say to a person.
    demand: Option<BorderDemand>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BorderDemand {
    /// A request to leave, which costs nothing to ignore.
    Warning,
    /// Leave at once, or it is war.
    Final,
}

/// Points of one unit: on water, on land, and beside one of our cities.
fn points(armed: bool, water: bool, beside_city: bool) -> i32 {
    let points = match (water, beside_city) {
        (true, _) => 32,
        (false, true) => 256,
        (false, false) => 128,
    };
    if armed { points } else { points / 8 }
}

impl Trespass {
    /// Adds this turn's points, or halves the total on a turn without any
    /// (`0x4489df`). A Right of Passage only silences the demand.
    fn count(&mut self, seen: i32, passage: bool) {
        self.present = seen > 0 && !passage;
        self.demand = None;
        if seen == 0 {
            self.points /= 2;
            return;
        }
        let first = self.points == 0;
        self.points += seen;
        if !passage {
            self.demand = if self.past_limit() {
                Some(BorderDemand::Final)
            } else {
                first.then_some(BorderDemand::Warning)
            };
        }
    }
}

impl Trespass {
    pub(super) fn past_limit(&self) -> bool {
        self.points >= LIMIT
    }

    /// What the attitude makes of it (`0x4420e9`).
    pub(super) fn offence(&self) -> Trespassing {
        if self.past_limit() {
            Trespassing::Intolerable
        } else if self.present {
            Trespassing::Present
        } else {
            Trespassing::None
        }
    }
}

impl Simulation {
    /// Counts the units on `owner`'s land as its turn begins (`0x448650`).
    pub(in crate::sim) fn count_trespassers(&mut self, owner: usize) {
        let mut seen = std::collections::BTreeMap::<usize, i32>::new();
        let mine = self.is_human_controlled(owner);
        for other in 0..self.players.len() {
            if other != owner
                && other != BARBARIANS
                && mine != self.is_human_controlled(other)
                && (mine || self.is_computer_controlled(owner))
                && self.player_alive(other)
                && self.contacted_pact(owner, other) == Some(Pact::Peace)
                && !self.diplomacy.same_vassal_group(owner, other)
            {
                seen.insert(other, 0);
            }
        }
        for unit in &self.units {
            let (x, y) = (unit.x, unit.y);
            let Some(sum) = seen.get_mut(&unit.owner) else {
                continue;
            };
            if self.tile(x, y).owner != Some(owner)
                || unit.kind.hides_nationality()
                || !self.unit_visible_to(owner, unit)
            {
                continue;
            }
            let stats = unit.kind.stats();
            let armed = stats.attack > 0
                || stats.defense > 0
                || unit.kind.bombard_strength() > 0
                || unit.kind.is_nuclear_weapon();
            let beside_city = self
                .map_wrap
                .eight_way_neighbors(x, y)
                .any(|(x, y)| self.any_city_at(x, y, |city| city.owner == owner));
            *sum += points(armed, self.tile(x, y).terrain.is_water(), beside_city);
        }
        for (other, sum) in seen {
            let passage = self.diplomacy.passage_granted(owner, other);
            let record = self.diplomacy.trespasses.entry((owner, other)).or_default();
            record.count(sum, passage);
            if !mine && record.demand == Some(BorderDemand::Final) {
                self.diplomacy.remember(other, owner, Deed::OrderedOut);
            }
            if self.diplomacy.trespasses[&(owner, other)] == Trespass::default() {
                self.diplomacy.trespasses.remove(&(owner, other));
            }
        }
    }

    /// War, peace and a Right of Passage start the count again.
    pub(in crate::sim) fn forget_trespasses(&mut self, a: usize, b: usize) {
        self.diplomacy.trespasses.remove(&(a, b));
        self.diplomacy.trespasses.remove(&(b, a));
    }

    /// Puts `owner`'s last demand to `guest` on the table.
    #[cfg(any(test, feature = "desktop"))]
    pub(in crate::sim) fn set_border_demand(&mut self, owner: usize, guest: usize) {
        let record = Trespass {
            points: LIMIT,
            present: true,
            demand: Some(BorderDemand::Final),
        };
        self.diplomacy.trespasses.insert((owner, guest), record);
    }

    /// What the computer `other` has to say about our units on its land.
    pub fn border_demand(&self, other: usize) -> Option<BorderDemand> {
        self.diplomacy
            .trespasses
            .get(&(other, self.viewer()))
            .and_then(|record| record.demand)
    }

    /// The first computer waiting to speak about its borders.
    pub fn border_demand_due(&self) -> Option<usize> {
        (0..self.players.len()).find(|&other| self.border_demand(other).is_some())
    }

    /// What we may say to `other` about its units on our land.
    pub fn border_complaint(&self, other: usize) -> Option<BorderDemand> {
        let record = self.diplomacy.trespasses.get(&(self.viewer(), other))?;
        record.present.then_some(if record.past_limit() {
            BorderDemand::Final
        } else {
            BorderDemand::Warning
        })
    }

    /// The city nearest to one of `viewer`'s units on `other`'s land, which
    /// the warning names; an unarmed unit counts as 16 times as far.
    pub fn border_demand_city(&self, other: usize) -> Option<&str> {
        let us = self.viewer();
        self.units
            .iter()
            .filter(|unit| unit.owner == us && self.tile(unit.x, unit.y).owner == Some(other))
            .flat_map(|unit| {
                let weight = if unit.kind.is_military() { 1 } else { 16 };
                self.cities_owned_by(other).map(move |city| {
                    let distance = self.map_distance(unit.x, unit.y, city.x, city.y);
                    (distance * weight, city.name.as_str())
                })
            })
            .min()
            .map(|(_, name)| name)
    }

    /// A person's answer to `other`'s demand. A warning costs nothing either
    /// way. To the last one, staying is a declaration of war.
    pub(in crate::sim) fn answer_border_demand(&mut self, other: usize, leave: bool) -> bool {
        let actor = self.actor();
        let Some(demand) = self.border_demand(other) else {
            return false;
        };
        if !self.is_viewer(actor) {
            return false;
        }
        if demand == BorderDemand::Final {
            if leave {
                self.expel(actor, other);
            } else {
                return self.cancel_pact(actor, other);
            }
        }
        if let Some(record) = self.diplomacy.trespasses.get_mut(&(other, actor)) {
            record.demand = None;
            if demand == BorderDemand::Final {
                record.points = 0;
            }
        }
        true
    }

    /// A person's "remove your forces or declare war" (`0x512440`): the
    /// computer leaves at once, or declares war. Returns whether it left.
    pub(in crate::sim) fn demand_withdrawal(&mut self, other: usize) -> bool {
        let actor = self.actor();
        if !self.is_viewer(actor) || self.border_complaint(other) != Some(BorderDemand::Final) {
            return false;
        }
        self.diplomacy.remember(other, actor, Deed::OrderedOut);
        let planned = self.plans_war_on(other, actor);
        if (self.provoked_to_war(other, actor) || planned) && self.cancel_pact(other, actor) {
            return false;
        }
        self.expel(other, actor);
        if let Some(record) = self.diplomacy.trespasses.get_mut(&(actor, other)) {
            record.present = false;
        }
        true
    }

    /// Whether a computer answers a provocation with war (`0x442940`).
    pub(super) fn provoked_to_war(&mut self, computer: usize, person: usize) -> bool {
        let living = self.living_nations() as i32;
        let mood = match self.attitude_towards(computer, person) {
            Attitude::Gracious => -living,
            Attitude::Polite => -1,
            Attitude::Cautious => 0,
            Attitude::Annoyed => 1,
            Attitude::Furious => living,
        };
        let hurt = self.diplomacy.excess_damage(computer, person);
        let cities = self.cities_owned_by(computer).count().max(1) as i32;
        let resolve = self.effective_aggression(computer)
            - self.players[computer].government.war_weariness()
            + mood
            - hurt / cities;
        let (ours, theirs) = (self.power_place(computer), self.power_place(person));
        resolve + self.rand_below(theirs) >= ours
    }

    /// `owner`'s place among the living nations by power, 1 the strongest.
    pub(in crate::sim) fn power_place(&self, owner: usize) -> i32 {
        let power = self.nation_power(owner);
        1 + (0..self.players.len())
            .filter(|&other| {
                other != BARBARIANS
                    && other != owner
                    && self.player_alive(other)
                    && (self.nation_power(other), owner) > (power, other)
            })
            .count() as i32
    }

    /// conquests.biq RACE aggression, shifted by the difficulty and the
    /// aggression chosen for the game (`0x5446f0`).
    pub(in crate::sim) fn effective_aggression(&self, owner: usize) -> i32 {
        use crate::rules::game_rules::Aggression;
        let shift = match self.game_rules.aggression {
            Aggression::Least => return -2,
            Aggression::Most => return 2,
            Aggression::Less => -1,
            Aggression::Normal => 0,
            Aggression::More => 1,
        };
        let nation = self.players[owner]
            .civilization_id
            .as_deref()
            .map_or(0, crate::rules::civilizations::aggression);
        (nation - 1 + self.game_rules.difficulty as i32 / 2 + shift).clamp(-2, 2)
    }

    /// Moves every unit of `guest` that `host` sees on its land to the best
    /// tile for it, or destroys one with nowhere to go (`0x571790`).
    fn expel(&mut self, guest: usize, host: usize) {
        let guests: Vec<UnitId> = self
            .units
            .iter()
            .filter(|unit| {
                unit.owner == guest
                    && unit.transport.is_none()
                    && !unit.kind.hides_nationality()
                    && self.tile(unit.x, unit.y).owner == Some(host)
                    && self.unit_visible_to(host, unit)
            })
            .map(|unit| unit.id)
            .collect();
        let mut lost = Vec::new();
        for &id in &guests {
            let Some(unit) = self.unit_by_id(id).cloned() else {
                continue;
            };
            if let Some(at) = self.refuge(&unit) {
                self.relocate_stack(id, at);
            } else {
                lost.push(id);
            }
        }
        if !lost.is_empty() {
            self.remove_units_with_cargo_because(lost, lifecycle::UnitRemoval::Expelled);
        }
        if !guests.is_empty() {
            self.prune_unit_ai_state();
            self.refresh_visibility();
        }
        if self.is_viewer(guest) {
            let text = format!("Our units have left {} territory.", self.players[host].name);
            self.add_event(text);
        }
    }

    pub(in crate::sim) fn relocate_stack(&mut self, id: UnitId, (x, y): (i32, i32)) {
        let Some(index) = self.unit_index_by_id(id) else {
            return;
        };
        self.goto_orders.cancel(id);
        self.explorer_paths.remove(&id);
        self.ai.memory.explorers.remove(&id);
        let unit = &mut self.units[index];
        (unit.x, unit.y) = (x, y);
        unit.order = None;
        unit.automated = false;
        unit.clear_work();
        unit.state = crate::sim::UnitState::Idle;
        self.list_order.unit(unit);
        self.move_cargo(id, x, y);
    }

    pub(in crate::sim) fn seek_refuge(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id) else {
            return;
        };
        if let Some(at) = self.refuge(unit) {
            self.relocate_stack(id, at);
        } else {
            self.remove_units_with_cargo_because(vec![id], lifecycle::UnitRemoval::Expelled);
        }
    }

    /// Where an expelled unit goes: the free or own tile with the lowest way
    /// there plus a quarter of the distance to its nearest city. Without a way
    /// there the distance counts a hundredfold, and so does another continent.
    fn refuge(&self, unit: &Unit) -> Option<(i32, i32)> {
        let cities: Vec<_> = self
            .cities_owned_by(unit.owner)
            .map(|city| (city.x, city.y))
            .collect();
        let tiles: Vec<(i32, i32)> = (0..self.tiles.len())
            .map(|index| self.map_wrap.position(index))
            .filter(|&(x, y)| {
                let owner = self.tile(x, y).owner;
                let city = self.city_at(x, y);
                owner.is_none_or(|owner| owner == unit.owner)
                    && city.is_none_or(|city| city.owner == unit.owner)
                    && !self.any_unit_at(x, y, |other| other.owner != unit.owner)
                    && if unit.kind.is_air_domain() {
                        city.is_some()
                    } else {
                        (city.is_some_and(|city| !unit.kind.is_naval() || self.is_port(city))
                            || self.pf_movement_native_tile(unit.kind, x, y))
                            && (!unit.kind.is_naval()
                                || city.is_some()
                                || self.ship_safe_at(unit.owner, unit.kind, x, y))
                    }
            })
            .collect();
        let labels = self.continent_labels();
        let label = |(x, y): (i32, i32)| labels[self.map_wrap.index(x, y)];
        // Civ III counts a way in thirds of a move, as its roads do.
        let third = (MovementRules::campaign().move_fragments() / 3).max(1);
        let costs = self.route_costs_to_many(unit, &tiles);
        tiles
            .into_iter()
            .zip(costs)
            .min_by_key(|&(at, cost)| {
                let way = cost.map_or_else(
                    || 100 * i64::from(self.map_distance(unit.x, unit.y, at.0, at.1)),
                    |cost| i64::from(cost.get() / third),
                );
                let home = cities
                    .iter()
                    .map(|&(x, y)| self.map_distance(at.0, at.1, x, y))
                    .min()
                    .unwrap_or(0);
                let score = way + i64::from(home / 4);
                if label(at) == label((unit.x, unit.y)) {
                    score
                } else {
                    score * 100
                }
            })
            .map(|(at, _)| at)
    }
}

#[cfg(test)]
mod tests;
