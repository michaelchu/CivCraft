//! When a computer nation plans a war (`0x4490f1`): a row of rolls each turn,
//! all of which must come up, and then the nation most worth fighting. Nobody
//! is told. The war is declared by the first land unit to attack (`0x5c3f50`),
//! and until then the plan stands.

use crate::rules::game_rules::Difficulty;
use crate::sim::UnitKind;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{BARBARIANS, Building, Government, Simulation, Unit};

/// A nation's forces for each of its cities.
#[derive(Clone, Copy, Debug)]
struct Forces {
    cities: i32,
    attackers: i32,
    defenders: i32,
}

impl Forces {
    /// Each of the three it falls short of costs another roll of two.
    fn shortfalls(self) -> usize {
        let Self {
            cities,
            attackers,
            defenders,
        } = self;
        [
            attackers < cities / 2 || defenders < cities,
            attackers < cities / 2 || defenders < 2 * cities,
            attackers < cities || defenders < 2 * cities,
        ]
        .into_iter()
        .filter(|&short| short)
        .count()
    }
}

impl Simulation {
    /// Whether `owner` secretly plans a war on `target`.
    pub(in crate::sim) fn plans_war_on(&self, owner: usize, target: usize) -> bool {
        self.ai.memory.war_plans.contains(&(owner, target))
    }

    /// Whether a unit of `owner` may begin the war it plans on `target`: a
    /// land unit that shows its nationality.
    pub(in crate::sim) fn opens_war_on(&self, owner: usize, kind: UnitKind, target: usize) -> bool {
        self.plans_war_on(owner, target)
            && !kind.is_naval()
            && !kind.is_aircraft()
            && !kind.is_missile()
            && !kind.hides_nationality()
            && self.pact_transition_allowed(owner, target)
    }

    /// Declares the planned war a unit begins by attacking or entering the
    /// tile. Empty land begins none.
    pub(in crate::sim) fn open_planned_war(&mut self, unit: &Unit, (x, y): (i32, i32)) {
        let Some(target) = self
            .occupier(x, y)
            .filter(|&target| self.opens_war_on(unit.owner, unit.kind, target))
        else {
            return;
        };
        let able = if self.any_unit_at(x, y, |other| other.owner == target) {
            self.unit_attack_strength(unit) > 0
        } else {
            self.class_can_occupy_city(unit.kind)
        };
        if able {
            self.declare_ai_war_now(unit.owner, target);
            if self.tile(x, y).owner == Some(target) {
                self.invoke_mutual_protection(unit.owner, target);
            }
        }
    }

    pub(in crate::sim) fn advance_ai_war_plans_for(&mut self, owner: usize) {
        if owner == BARBARIANS
            || !self.is_classic(owner)
            || !self.player_alive(owner)
            || self.vassal_master(owner).is_some()
            || !self.rolls_for_war(owner)
        {
            return;
        }
        if let Some(target) = self.war_target(owner) {
            self.plan_war_on(owner, target);
        }
    }

    pub(in crate::sim) fn plan_war_on(&mut self, owner: usize, target: usize) {
        if self.contacted_pact(owner, target) == Some(crate::sim::Pact::War)
            || !self.ai.memory.war_plans.insert((owner, target))
        {
            return;
        }
        self.trace_diplomacy(
            owner,
            target,
            "war_planned",
            "most_worth_a_war",
            self.contacted_pact(owner, target),
            None,
        );
        self.choose_land_targets(owner);
    }

    fn rolls_for_war(&mut self, owner: usize) -> bool {
        let place = self.power_place(owner);
        if !self.one_in(place) {
            return false;
        }
        if self.game_rules.difficulty == Difficulty::Chieftain && !self.one_in(32) {
            return false;
        }
        if !self.one_in(12 - 2 * self.effective_aggression(owner)) {
            return false;
        }
        if (self.war_enemies(owner).next().is_some() || self.prepares_war(owner))
            && !self.one_in(16)
        {
            return false;
        }
        let government = self.players[owner].government;
        if government == Government::ANARCHY && !self.one_in(8) {
            return false;
        }
        let Some(home) = self
            .capital_of(owner)
            .map(|capital| self.landmass(capital.x, capital.y))
        else {
            return false;
        };
        let cities = self.cities_owned_by(owner).count() as i32;
        if cities < 2 * self.optimal_cities(owner)
            && home.is_some_and(|land| self.free_city_sites(owner, Some(land)).0)
            && !self.one_in(2)
        {
            return false;
        }
        if government.war_weariness() != 0 && !self.one_in(2) {
            return false;
        }
        let with_role = |role| {
            self.units_owned_by(owner)
                .filter(|unit| unit.kind.has_ai_strategy(role))
                .count() as i32
        };
        let forces = Forces {
            cities,
            attackers: with_role(Role::Offense),
            defenders: with_role(Role::Defense),
        };
        for _ in 0..forces.shortfalls() {
            if !self.one_in(2) {
                return false;
            }
        }
        let savings = i32::from(
            self.cities_owned_by(owner)
                .any(|city| city.has_building(Building::WALL_STREET)),
        );
        self.players[owner].gold > 16 * cities + 1000 * savings || self.one_in(2)
    }

    fn one_in(&mut self, chances: i32) -> bool {
        self.rand_below(chances.max(1)) == 0
    }

    /// The nation most worth a war among those it may attack (`0x43b360`).
    fn war_target(&mut self, owner: usize) -> Option<usize> {
        let mut best = (0, None);
        for target in 0..self.players.len() {
            if target == owner
                || target == BARBARIANS
                || !self.player_alive(target)
                || self.contacted_pact(owner, target).is_none()
                || self.at_war(owner, target)
                || !self.pact_transition_allowed(owner, target)
                || !self.may_attack(owner, target)
            {
                continue;
            }
            let value = self.war_value(owner, target);
            if value > best.0 {
                best = (value, Some(target));
            }
        }
        best.1
    }

    pub(in crate::sim) fn ai_potentially_hostile(&self, owner: usize, other: usize) -> bool {
        owner != other
            && !self.diplomacy.same_vassal_group(owner, other)
            && (self.at_war(owner, other)
                || self.plans_war_on(owner, other)
                || self
                    .diplomacy
                    .relations
                    .get(&Self::relation_key(owner, other))
                    .is_none_or(|relation| relation.first_contact.is_none()))
    }

    pub(in crate::sim) fn advisor_player_dangerous(&self, owner: usize, other: usize) -> bool {
        if self.diplomacy.same_vassal_group(owner, other) {
            return false;
        }
        // advdata.c:adv_is_player_dangerous and the default-AI override.
        // Do not substitute the stricter military target predicate or the
        // alive/contact-filtered default-AI diplomatic intelligence cache.
        if self.is_classic(owner) && self.plans_war_on(owner, other) {
            return true;
        }
        if owner == other {
            return false;
        }
        if self.diplomatic_at_war(owner, other) {
            return true;
        }
        let allied_with_enemy = (0..self.players.len())
            .any(|third| self.allied(other, third) && self.diplomatic_at_war(owner, third));
        if allied_with_enemy {
            return true;
        }
        self.contacted_pact(owner, other).is_none() || !self.friendly_towards(owner, other)
    }

    /// A ship that can still win the game; none while the space race is off.
    pub(in crate::sim) fn ai_space_threat(&self, owner: usize) -> bool {
        self.victory_enabled(crate::rules::engine_rules::VictoryCondition::SpaceRace)
            && self.space_race.ship(owner).started()
    }

    pub(in crate::sim) fn ai_space_race_leader(&self) -> Option<usize> {
        (0..self.players.len())
            .filter(|&owner| owner != BARBARIANS && self.player_alive(owner))
            .filter(|&owner| self.ai_space_threat(owner))
            .max_by_key(|&owner| {
                (
                    self.space_race.ship(owner).parts_built(),
                    std::cmp::Reverse(owner),
                )
            })
    }

    pub(in crate::sim) fn declare_ai_war_now(&mut self, owner: usize, target: usize) {
        if !self.pact_transition_allowed(owner, target) {
            return;
        }
        let previous = self.contacted_pact(owner, target);
        while !self.at_war(owner, target) {
            if !self.cancel_pact(owner, target) {
                self.ai.memory.war_plans.remove(&(owner, target));
                return;
            }
        }
        self.trace_diplomacy(
            owner,
            target,
            "war_declared",
            "prepared_ai_war",
            previous,
            None,
        );
        if self.is_viewer(target) {
            self.add_contextual_notification(
                format!("{} declared war on you.", self.players[owner].name),
                crate::sim::notifications::NotificationCategory::Diplomacy,
                crate::sim::notifications::NotificationPriority::Important,
                None,
                Some(owner),
            );
            self.in_script_words(
                "SUMMARY_THEY_DECLARE_WAR_ON_US",
                &[("$CIVNOUN0", self.civilization_noun(owner))],
            );
        }
        self.refresh_visibility();
    }
}

#[cfg(test)]
mod tests;
