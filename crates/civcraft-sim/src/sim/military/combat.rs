//! Combat outcome calculation and the state changes caused by attacks.

use super::super::movement_rules::{MovementRules, campaign_move_fragments};
use super::super::{
    BARBARIANS, Base, Building, POWER_FACTOR, combat_rules::OBJECT_STRENGTH, military_observation,
};
use super::fight::{Fight, Fighter, ODDS_SCALE, round_odds};
use super::retreat::{Retreat, RetreatSide};
use super::war_weariness::{damage, fire_damage, kill_damage};
use crate::rules::engine_rules::ActionId;
use crate::sim::UnitId;
use crate::sim::{City, CityId};
use crate::sim::{EffectKind, Simulation, Unit, UnitKind, VisualEvent, lifecycle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PhysicalAttackResult {
    Allowed,
    NonNativeTarget,
    Unreachable,
}

/// One pair of fighters in an Army's battle. Visual proxies keep the Army's
/// map id so normal playback hides the carrier and restores it later.
struct ArmyVisualExchange {
    combat: super::super::presentation::CombatVisual,
}

/// Hit points left and rounds fought when a fight ends.
struct CombatRounds {
    att_hp: i32,
    def_hp: i32,
    rounds: i32,
    /// A fast unit that fled the fight with 1 hit point.
    retreat: Option<Retreat>,
}

/// Facts about the fight's start that only the combat trace reads.
struct CombatObservation {
    city_before: Option<(CityId, usize)>,
    attacker_elite: bool,
    defender_elite: bool,
    attacker_army_members: usize,
    defender_army_members: usize,
    defender_was_damaged: bool,
}

/// Great Leader eligibility and the roll made after a kill.
struct CombatLeaderRoll {
    attacker_ineligible: Option<&'static str>,
    defender_ineligible: Option<&'static str>,
    attacker_can_lead: bool,
    defender_can_lead: bool,
    powerless_combat: bool,
    denominator: Option<i32>,
    created_id: Option<UnitId>,
}

/// Everything the combat trace event is built from.
struct CombatTraceInputs<'a> {
    observation: &'a CombatObservation,
    attacker: &'a Unit,
    defender: &'a Unit,
    tile: (i32, i32),
    /// Attack and defense the fight opened with.
    powers: (i32, i32),
    hp: (i32, i32),
    rounds: i32,
    leader: &'a CombatLeaderRoll,
    attacker_occupied_tile: bool,
    missile_expended: bool,
}

impl Simulation {
    /// The unit a battle shows fighting: an Army's member stands in for it,
    /// under the Army's map id.
    fn combat_visual_actor(&self, root: &Unit, fighter: &Fighter) -> Unit {
        let mut unit = self.unit_by_id(fighter.id).unwrap_or(root).clone();
        unit.id = root.id;
        unit.facing = root.facing;
        unit.state = root.state;
        unit.moved = root.moved;
        unit.moves_left = root.moves_left;
        unit.transport = root.transport;
        unit
    }

    pub fn attack_power(unit: &Unit) -> i32 {
        unit.veteran_attack_power()
    }

    #[cfg(test)]
    pub(in crate::sim) fn attack_power_against(&self, attacker: &Unit, x: i32, y: i32) -> i32 {
        self.attack_power_against_with_base_for_action(
            attacker,
            x,
            y,
            self.unit_attack_strength(attacker),
            self.combat_action_for_unit(attacker),
        )
    }

    /// Apply the shared attack bonuses to an explicitly mapped
    /// content strength. Civ III air units retain their source `bombard_strength`
    /// for the C2C3 Bombard action even when their ordinary attack is zero.
    #[cfg(test)]
    pub(in crate::sim) fn attack_power_against_with_base(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
        attack: i32,
    ) -> i32 {
        self.attack_power_against_with_base_for_action(attacker, x, y, attack, ActionId::Attack)
    }

    pub(in crate::sim) fn attack_power_against_with_base_for_action(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
        attack: i32,
        action: ActionId,
    ) -> i32 {
        let barbarians = if self.any_unit_at(x, y, |unit| unit.owner == BARBARIANS) {
            self.barbarian_combat_bonus(attacker.owner, BARBARIANS)
        } else {
            0
        };
        attack * (POWER_FACTOR + self.attack_bonus(attacker, x, y, action) + barbarians)
    }

    #[cfg(test)]
    pub fn defense_power(&self, unit: &Unit, x: i32, y: i32) -> i32 {
        self.defense_power_against(unit, x, y, unit.kind)
    }

    /// The defense of `unit` on (x, y) against an attacker type, wherever it
    /// stands: no river is crossed and no barbarian bonus counted. A whole
    /// fight is [`Simulation::fight`].
    pub fn defense_power_against(&self, unit: &Unit, x: i32, y: i32, attacker: UnitKind) -> i32 {
        self.defense_power_with_attacker(unit, x, y, Some(attacker), None, None, None)
    }

    /// [`Self::defense_power_against`] with the city on (x, y) read from
    /// `known_city`, a copy holding only what an observer knows of it (an
    /// agent seat's view leaves out buildings it cannot see) and the radar
    /// towers `seat` knows of. Every other
    /// stage is the same code.
    pub(in crate::sim) fn defense_power_against_known_city(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
        attacker: UnitKind,
        known_city: Option<&City>,
        seat: usize,
    ) -> i32 {
        self.defense_power_with_attacker(unit, x, y, Some(attacker), None, known_city, Some(seat))
    }

    /// Score an unfortified virtual defender without an attacking unit type:
    /// its terrain, and no city or building bonus.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(in crate::sim) fn virtual_defense_power(
        &self,
        owner: usize,
        kind: UnitKind,
        x: i32,
        y: i32,
    ) -> i32 {
        let unit = self.make_unit(UnitId::VIRTUAL, owner, kind, x, y);
        self.defense_power_with_attacker(&unit, x, y, None, None, None, None)
    }

    /// Freeciv `get_fortified_defense_power(NULL, unit)`: defense with no
    /// attacker (so no Defend_Bonus) and the fortified stage applied when the
    /// unit can fortify. The AI's garrison rating reads this so its terrain
    /// and fortification are the ones combat uses.
    pub(in crate::sim) fn fortified_defense_power_without_attacker(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
    ) -> i32 {
        let mut fortified = unit.clone();
        if unit.kind.can_fortify() {
            fortified.state = crate::sim::UnitState::Fortified;
        }
        self.defense_power_with_attacker(&fortified, x, y, None, None, None, None)
    }

    #[cfg(test)]
    pub(in crate::sim) fn defense_power_with_building(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
        attacker: UnitKind,
        building: Option<Building>,
    ) -> i32 {
        self.defense_power_with_attacker(unit, x, y, Some(attacker), building, None, None)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The shared body of the defense powers above."
    )]
    fn defense_power_with_attacker(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
        attacker: Option<UnitKind>,
        building: Option<Building>,
        known_city: Option<&City>,
        seat: Option<usize>,
    ) -> i32 {
        let radar = attacker.map_or(0, |_| self.radar_tower_bonus(unit.owner, x, y, seat));
        self.unit_defense_strength(unit)
            * (POWER_FACTOR
                + self.defense_bonus(unit, x, y, attacker, building, known_city)
                + radar)
    }

    pub(in crate::sim) fn defend_bonus_against(
        &self,
        defender_owner: usize,
        attacker: UnitKind,
        x: i32,
        y: i32,
        building: Option<Building>,
    ) -> i32 {
        self.defend_bonus_against_city(defender_owner, attacker, x, y, building, None)
    }

    /// [`Self::defend_bonus_against`] with the city on (x, y) read from
    /// `known_city` when given.
    pub(in crate::sim) fn defend_bonus_against_city(
        &self,
        defender_owner: usize,
        attacker: UnitKind,
        x: i32,
        y: i32,
        building: Option<Building>,
        known_city: Option<&City>,
    ) -> i32 {
        // A city in resistance defends no better than open ground.
        let resisting = match known_city {
            Some(city) => city.resisting() > 0,
            None => self
                .cities
                .iter()
                .any(|city| (city.x, city.y) == (x, y) && city.resisting() > 0),
        };
        if resisting {
            return 0;
        }
        let attacker_type = Unit::new(UnitId::VIRTUAL, defender_owner, attacker, x, y);
        let context = crate::sim::action_rules::SimulationRequirementContext::for_unit_at(
            self,
            &attacker_type,
            (x, y),
        )
        .with_building_override(building)
        .with_known_city(known_city);
        let defend_bonus = context.effect(EffectKind::DefendBonus);
        i32::try_from(defend_bonus).expect("campaign C2C3 defender bonus fits in i32")
    }

    /// How a stack picks its defender: the highest defense × hit points, 25%
    /// more for a fortified unit. Who attacks, the terrain and the city make
    /// no difference. An Army counts its members' rounded average defense.
    /// Ties go to the unit carrying fewer others, then the one with the lower
    /// attack, bombard strength and maximum hit points. A king (GameLoss)
    /// defends only when nobody else can.
    pub(in crate::sim) fn defender_rank(&self, defender: &Unit) -> [i32; 6] {
        let members = self.army_members_in_order(defender, false);
        let defense = if members.is_empty() {
            defender.kind.stats().defense
        } else {
            let count = members.len() as i32;
            let total: i32 = members.iter().map(|unit| unit.kind.stats().defense).sum();
            (2 * total + count) / (2 * count)
        };
        let fortified = if defender.state == crate::sim::UnitState::Fortified {
            125
        } else {
            100
        };
        let king = super::super::native_unit_rules::get(defender.kind).game_loss;
        [
            i32::from(!king),
            defense * fortified * defender.hp / 100,
            -(self.cargo_count(defender.id) as i32),
            -defender.kind.attack_strength(),
            -defender.kind.bombard_strength(),
            -defender.max_hit_points(),
        ]
    }

    pub(in crate::sim) fn combat_target_reachable(
        &self,
        attacker: UnitKind,
        defender: UnitKind,
        x: i32,
        y: i32,
    ) -> bool {
        if self.city_at(x, y).is_some() {
            return true;
        }
        let can_target = crate::sim::action_rules::unit_can_target_class(attacker, defender)
            .expect("campaign C2C3 combat target classes are explicitly mapped");
        if can_target {
            return true;
        }

        self.base_native_to(defender, x, y)
    }

    /// The destination half of `unit_attack_unit_at_tile_result`: the target
    /// tile is native to the attacker, or the attacker may attack non-native
    /// tiles (`can_attack_non_native_hard_reqs`).
    pub(in crate::sim) fn attack_destination_allowed(
        &self,
        attacker: UnitKind,
        x: i32,
        y: i32,
    ) -> bool {
        self.pf_movement_native_tile(attacker, x, y)
            || super::super::native_unit_rules::can_attack_non_native_hard_reqs(attacker)
    }

    fn physical_attack_result(
        &self,
        attacker: UnitKind,
        defender: UnitKind,
        x: i32,
        y: i32,
    ) -> PhysicalAttackResult {
        if !self.attack_destination_allowed(attacker, x, y) {
            return PhysicalAttackResult::NonNativeTarget;
        }

        if !self.combat_target_reachable(attacker, defender, x, y) {
            return PhysicalAttackResult::Unreachable;
        }
        PhysicalAttackResult::Allowed
    }

    /// Whether an `attacker` unit type may physically attack one `defender`
    /// unit type at `(x, y)`: the executor's per-defender rule, shared by AI
    /// danger and hunter predictions.
    pub(in crate::sim) fn attack_physically_possible(
        &self,
        attacker: UnitKind,
        defender: UnitKind,
        x: i32,
        y: i32,
    ) -> bool {
        self.physical_attack_result(attacker, defender, x, y) == PhysicalAttackResult::Allowed
    }

    /// The executor's whole-stack rule for an attacker type, read by both
    /// the move executor and the PF default action.
    pub(in crate::sim) fn physical_attack_stack_allowed_for_kind(
        &self,
        attacker: UnitKind,
        x: i32,
        y: i32,
    ) -> bool {
        self.physical_attack_stack_allowed_with_policy(
            attacker,
            x,
            y,
            super::super::combat_rules::selected().unreachable_protects,
        )
    }

    fn physical_attack_stack_allowed_with_policy(
        &self,
        attacker: UnitKind,
        x: i32,
        y: i32,
        unreachable_protects: bool,
    ) -> bool {
        let mut any_untransported_unit = false;
        let mut any_reachable_unit = false;
        let mut any_neverprotect_unit = false;

        for defender in self
            .tile_units_ordered(x, y)
            .filter(|unit| unit.transport.is_none())
        {
            any_untransported_unit = true;
            let result = self.physical_attack_result(attacker, defender.kind, x, y);
            if unreachable_protects {
                if result == PhysicalAttackResult::Unreachable
                    && super::super::native_unit_rules::get(defender.kind).never_protects
                {
                    any_neverprotect_unit = true;
                    continue;
                }
                if result != PhysicalAttackResult::Allowed {
                    return false;
                }
                any_reachable_unit = true;
            } else if result == PhysicalAttackResult::Allowed {
                return true;
            }
        }

        if unreachable_protects {
            // An empty tile is physically valid. A stack made only of
            // unreachable NeverProtects units is not a valid attack target.
            any_reachable_unit || !any_neverprotect_unit
        } else {
            !any_untransported_unit
        }
    }

    /// Mirror `unit_attack_units_at_tile_result` for the selected ruleset's
    /// whole-stack policy. Actor action enablers are checked by the action
    /// caller; this handles source combat reachability, native destination
    /// restrictions, transported-unit exclusion, and NeverProtects.
    pub(in crate::sim) fn physical_attack_stack_allowed(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
    ) -> bool {
        self.physical_attack_stack_allowed_for_kind(attacker.kind, x, y)
    }

    pub(in crate::sim) fn combat_action_for_unit(&self, attacker: &Unit) -> ActionId {
        if super::super::native_unit_rules::get(attacker.kind)
            .has_class_flag(crate::rules::unit_capabilities::UnitClassFlag::Missile)
        {
            ActionId::SuicideAttack
        } else {
            ActionId::Attack
        }
    }

    /// Mirror `common/movement.c::can_exist_at_tile` for a campaign unit.
    /// C2C3 `citymindist` is currently 3, so its one-tile city-channel exception cannot
    /// apply; cities still admit BuildAnywhere classes and classes native at
    /// the city center or an adjacent tile.
    fn combat_unit_can_exist_at_tile(&self, unit: &Unit, x: i32, y: i32) -> bool {
        let (class, class_rules) = MovementRules::campaign_unit_movement_data(unit.kind);
        let native_at = |tx, ty| self.pf_movement_native_to_class(*class, tx, ty);
        let tile = self.tile(x, y);
        if self.city_at(x, y).is_some() {
            return native_at(x, y)
                || self.city_admits_class(class_rules.build_anywhere, x, y, native_at);
        }

        let coast_strict = super::super::native_unit_rules::get(unit.kind).coast_strict;
        if coast_strict && tile.terrain.is_water() && !self.safe_ocean_at(x, y, None) {
            return false;
        }
        native_at(x, y)
    }

    /// Mirror `common/movement.c::can_unit_survive_at_tile` for the selected
    /// C2C3 class and retained Civ III unit. A survivable location must allow
    /// physical existence and must not require an unavailable refuel point or
    /// lose hit points each turn.
    pub(in crate::sim) fn unit_can_survive_at_tile(&self, unit: &Unit, x: i32, y: i32) -> bool {
        if !self.combat_unit_can_exist_at_tile(unit, x, y) {
            return false;
        }
        // Freeciv `can_unit_survive_at_tile` accepts any city tile, not only
        // an owned one: this is survival, not the refuel point that
        // `refuel_site` answers for fuel and rebasing.
        if self.city_at(x, y).is_some() {
            return true;
        }

        // Freeciv `tile_has_refuel_extra`, shared with every other refuel
        // check (aviation/refuel.rs).
        if self.tile_has_refuel_extra(unit.kind, x, y) {
            return true;
        }

        if super::super::native_unit_rules::get(unit.kind).coast && self.safe_ocean_at(x, y, None) {
            return true;
        }
        if unit.kind.fuel_capacity() > 0 {
            return false;
        }

        true
    }

    /// `common/movement.c::unit_can_defend_here`: carried units only defend
    /// when their selected `tp_defense` policy permits it. `Alight` requires
    /// both a legal on-tile existence and a ruleset-enabled deboard/unload.
    pub(in crate::sim) fn combat_unit_can_defend_here(&self, unit: &Unit) -> bool {
        if self.is_army_member(unit) {
            return false;
        }
        let Some(carrier_id) = unit.transport else {
            return self.combat_unit_can_exist_at_tile(unit, unit.x, unit.y);
        };
        let Some(carrier) = self.unit_by_id(carrier_id) else {
            return false;
        };
        let transport_defense = match crate::sim::action_rules::unit_transport_defense(unit.kind) {
            Some(policy) => policy,
            None if crate::sim::action_rules::unit_class_rule_name(unit.kind).is_some() => {
                // Unmapped Civ III identities use Freeciv's selected engine
                // default from ruleload.c: TDT_ALIGHT.
                crate::rules::engine_rules::TransportDefense::Alight
            }
            None => return false,
        };
        match transport_defense {
            crate::rules::engine_rules::TransportDefense::Blocked => false,
            crate::rules::engine_rules::TransportDefense::Always => true,
            crate::rules::engine_rules::TransportDefense::Alight => {
                self.combat_unit_can_exist_at_tile(unit, unit.x, unit.y)
                    && (self.action_available_for_unit_fail_closed(
                        unit,
                        ActionId::TransportDeboard,
                        (carrier.x, carrier.y),
                    ) || self.action_available_for_unit_fail_closed(
                        carrier,
                        ActionId::TransportUnload,
                        (unit.x, unit.y),
                    ))
            }
        }
    }

    pub(in crate::sim) fn best_defender_id(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
    ) -> Option<UnitId> {
        let mut best = None;
        let mut best_rank = None;
        for defender in self.tile_units_ordered(x, y).filter(|unit| {
            self.at_war(unit.owner, attacker.owner)
                && self.may_defend_against(unit, attacker.kind)
                && self.attack_physically_possible(attacker.kind, unit.kind, x, y)
        }) {
            let rank = self.defender_rank(defender);
            if best_rank.is_none() || best_rank.is_some_and(|current| rank > current) {
                best = Some(defender.id);
                best_rank = Some(rank);
            }
        }
        best
    }

    /// What the AI would attack on (x, y): the unit that would defend, or,
    /// when nothing there can, one an armed unit takes by walking in.
    pub(in crate::sim) fn attack_target_id(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
    ) -> Option<UnitId> {
        self.best_defender_id(attacker, x, y).or_else(|| {
            let enemy = |unit: &&Unit| self.at_war(unit.owner, attacker.owner);
            (self.can_overrun(attacker)
                && !self
                    .tile_units_ordered(x, y)
                    .any(|unit| enemy(&unit) && self.guards_its_tile(unit)))
            .then(|| self.tile_units_ordered(x, y).find(enemy))
            .flatten()
            .map(|unit| unit.id)
        })
    }

    /// Whether `unit` takes part in the defense of its tile against an
    /// `attacker` type. Missiles and aircraft also reach units that cannot
    /// defend; they strike them as ordinary fights.
    fn may_defend_against(&self, unit: &Unit, attacker: UnitKind) -> bool {
        if attacker.is_missile() || attacker.is_aircraft() {
            (!unit.kind.is_fixed_wing_aircraft() || attacker.is_fixed_wing_aircraft())
                && self.combat_unit_can_defend_here(unit)
        } else {
            self.guards_its_tile(unit)
        }
    }

    /// Whether `unit` can defend the tile it stands on, and so keeps enemies
    /// out of it: it has a defense, and is no aircraft on the ground, ship in
    /// port, cargo at sea or Army member.
    pub(in crate::sim) fn guards_its_tile(&self, unit: &Unit) -> bool {
        self.unit_defense_strength(unit) > 0
            && !unit.kind.is_fixed_wing_aircraft()
            && !(unit.kind.is_naval() && self.city_at(unit.x, unit.y).is_some())
            && self.combat_unit_can_defend_here(unit)
    }

    pub(in crate::sim) fn stack_vulnerable(&self, x: i32, y: i32) -> bool {
        // common/combat.c:is_stack_vulnerable. The selected ruleset contains
        // no NoStackDeath extras; city tiles are the only protected locations.
        super::super::combat_rules::selected().killstack
            && !self.cities.iter().any(|city| (city.x, city.y) == (x, y))
    }

    pub(in crate::sim) fn combat_stack_losses<'a>(
        &'a self,
        loser: &'a Unit,
        winner: &'a Unit,
    ) -> impl Iterator<Item = &'a Unit> {
        let (x, y) = (loser.x, loser.y);
        let stack_vulnerable = self.stack_vulnerable(x, y);
        let winner_kind = winner.kind;
        let winner_owner = winner.owner;
        self.units.iter().filter(move |unit| {
            unit.id == loser.id
                || (stack_vulnerable
                    && (unit.x, unit.y) == (x, y)
                    && self.at_war(unit.owner, winner_owner)
                    && self.combat_target_reachable(winner_kind, unit.kind, x, y))
        })
    }

    fn remove_combat_losses(&mut self, loser: &Unit, winner: &Unit) {
        let losses = self
            .combat_stack_losses(loser, winner)
            .map(|unit| unit.id)
            .collect();
        let before = self.units.len();
        self.remove_units_with_cargo_because(losses, lifecycle::UnitRemoval::Combat);
        self.nation_scores[winner.owner].units_killed += (before - self.units.len()) as i32;
        self.diplomacy
            .record_war_damage(winner.owner, loser.owner, kill_damage(winner.kind));
    }

    /// Conquests units with Bombard strength can fire one defensive shot
    /// when their tile is attacked or when a nearby Fortress unit fires at
    /// a passing enemy. The reaction is nonlethal and is spent whether it hits
    /// or misses.
    pub(in crate::sim) fn try_defensive_bombard(
        &mut self,
        attacker_id: UnitId,
        x: i32,
        y: i32,
    ) -> bool {
        let Some(attacker) = self.unit_by_id(attacker_id).cloned() else {
            return false;
        };
        let mut shooter = None;
        for (sx, sy, _) in self.map_wrap.tiles_within_steps(x, y, 1) {
            if (sx, sy) != (x, y) && !self.tile(sx, sy).base.is_some_and(Base::has_fortress) {
                continue;
            }
            shooter = self
                .tile_units_ordered(sx, sy)
                .find(|unit| {
                    self.at_war(unit.owner, attacker.owner)
                        && unit.transport.is_none()
                        && unit.kind.bombard_strength() > 0
                        && unit.kind.bombard_rate() > 0
                        && !unit.defensive_bombarded
                })
                .cloned();
            if shooter.is_some() {
                break;
            }
        }
        if shooter.is_none() && attacker.kind.is_naval() {
            let coastal_fortress = self.cities.iter().find(|city| {
                self.at_war(city.owner, attacker.owner)
                    && city.has_building(crate::rules::Building::COASTAL_DEFENSE)
                    && self.map_wrap.step_distance(city.x, city.y, x, y) == 1
            });
            if let Some(fortress_owner) = coastal_fortress.map(|city| city.owner) {
                // Civ III's Coastal Fortress has naval bombardment strength 8
                // (the manual documents the reaction shot, the value is from
                // the Civ III unit/building reference).
                let attack = 8 * OBJECT_STRENGTH;
                let defense = self.defense_power_against(
                    &attacker,
                    attacker.x,
                    attacker.y,
                    UnitKind::Battleship,
                );
                if attack + defense > 0
                    && self.rand_below(attack + defense) < attack
                    && let Some(unit) = self.units.iter_mut().find(|unit| unit.id == attacker_id)
                {
                    let before = unit.hp;
                    unit.hp = (unit.hp - 1).max(1);
                    let damage = fire_damage(UnitKind::Battleship, before, unit.hp);
                    self.diplomacy
                        .record_war_damage(fortress_owner, attacker.owner, damage);
                }
                self.sync_army_damage(attacker_id);
                return true;
            }
        }
        let Some(shooter) = shooter else {
            return false;
        };

        if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == shooter.id) {
            unit.defensive_bombarded = true;
        }
        let attack = self.attack_power_against_with_base_for_action(
            &shooter,
            attacker.x,
            attacker.y,
            shooter.kind.bombard_strength(),
            ActionId::Bombard,
        ) + self.radar_bombard_power(&shooter, attacker.x, attacker.y, None);
        let defense = self.defense_power_against(&attacker, attacker.x, attacker.y, shooter.kind);
        if attack + defense > 0
            && self.rand_below(attack + defense) < attack
            && let Some(unit) = self.units.iter_mut().find(|unit| unit.id == attacker_id)
        {
            let before = unit.hp;
            unit.hp = (unit.hp - 1).max(1);
            let damage = fire_damage(shooter.kind, before, unit.hp);
            self.diplomacy
                .record_war_damage(shooter.owner, attacker.owner, damage);
        }
        self.sync_army_damage(attacker_id);
        true
    }

    pub(in crate::sim) fn resolve_combat(
        &mut self,
        attacker_id: UnitId,
        defender_id: UnitId,
        nx: i32,
        ny: i32,
        facing: Option<u8>,
    ) {
        self.resolve_combat_inner(attacker_id, defender_id, nx, ny, facing, true);
    }

    pub(in crate::sim) fn resolve_combat_inner(
        &mut self,
        attacker_id: UnitId,
        defender_id: UnitId,
        nx: i32,
        ny: i32,
        facing: Option<u8>,
        check_air_superiority: bool,
    ) {
        if check_air_superiority
            && self
                .unit_by_id(attacker_id)
                .is_some_and(|attacker| attacker.kind.is_aircraft())
            && !self.try_air_superiority_interceptions(attacker_id, (nx, ny))
        {
            return;
        }
        let Some(attacker_index) = self.unit_index_by_id(attacker_id) else {
            return;
        };
        let Some(defender_index) = self.unit_index_by_id(defender_id) else {
            return;
        };
        let mut attacker = self.units[attacker_index].clone();
        if let Some(facing) = facing {
            attacker.facing = facing;
        }
        let defender = self.units[defender_index].clone();
        let observation = self.observe_combat_start(&attacker, &defender, nx, ny);
        let attacker_moves_used = (self.unit_move_rate(&attacker) - attacker.moves_left).max(0);
        let defender_moves_used = (self.unit_move_rate(&defender) - defender.moves_left).max(0);
        let fight = self.fight(&attacker, &defender, nx, ny);
        let result = self.fight_combat_rounds(&attacker, &defender, nx, ny, &fight);
        let CombatRounds {
            att_hp,
            def_hp,
            rounds,
            retreat,
        } = result;
        let fighters = (fight.attacker(att_hp).id, fight.defender(def_hp).id);
        let powers = fight.strengths();
        self.apply_combat_damage(
            &attacker,
            &defender,
            (att_hp, def_hp),
            (attacker_moves_used, defender_moves_used),
            facing,
        );
        if let Some(retreat) = retreat {
            self.apply_retreat(defender.id, retreat);
            let (doer, fled) = match retreat.side {
                RetreatSide::Attacker => (defender.owner, attacker.owner),
                RetreatSide::Defender => (attacker.owner, defender.owner),
            };
            self.diplomacy
                .record_war_damage(doer, fled, damage::UNIT_RETREATED);
        }
        let leader =
            self.settle_combat_promotions(&attacker, &defender, fighters, powers, (att_hp, def_hp));
        let (attacker_occupied_tile, missile_expended) =
            self.settle_combat_losses(&attacker, &defender, fighters, &result, (nx, ny), facing);
        if let Some(leader_id) = leader.created_id {
            let winner = if def_hp <= 0 { &attacker } else { &defender };
            self.settle_born_leader(leader_id, winner);
        }
        if let Some(observation) = &observation {
            self.trace_combat_outcome(&CombatTraceInputs {
                observation,
                attacker: &attacker,
                defender: &defender,
                tile: (nx, ny),
                powers,
                hp: (att_hp, def_hp),
                rounds,
                leader: &leader,
                attacker_occupied_tile,
                missile_expended,
            });
        }
        // Seats with live sight (the viewer, agents) see the result at once.
        if self.holds_live_sight(attacker.owner) || self.holds_live_sight(defender.owner) {
            self.refresh_visibility();
        }
        self.check_game_over_by(&[attacker.owner, defender.owner]);
    }

    /// What the combat trace needs from before the fight, when it is observed.
    fn observe_combat_start(
        &self,
        attacker: &Unit,
        defender: &Unit,
        nx: i32,
        ny: i32,
    ) -> Option<CombatObservation> {
        if !self.trace.wants::<military_observation::CombatEvent>() {
            return None;
        }
        let city_before = self.city_at(nx, ny).map(|city| (city.id, city.owner));
        let attacker_elite = self.unit_is_elite(attacker);
        let defender_elite = self.unit_is_elite(defender);
        let attacker_army_members = if attacker.kind == UnitKind::Army {
            self.cargo_count(attacker.id)
        } else {
            0
        };
        let defender_army_members = if defender.kind == UnitKind::Army {
            self.cargo_count(defender.id)
        } else {
            0
        };
        let defender_was_damaged = defender.hp < defender.max_hit_points();
        Some(CombatObservation {
            city_before,
            attacker_elite,
            defender_elite,
            attacker_army_members,
            defender_army_members,
            defender_was_damaged,
        })
    }

    /// Fight round by round until one side is out of hit points, publishing
    /// the battle for playback. Returns the surviving hit points.
    fn fight_combat_rounds(
        &mut self,
        attacker: &Unit,
        defender: &Unit,
        nx: i32,
        ny: i32,
        fight: &Fight,
    ) -> CombatRounds {
        let (attack_power, defense_power) = fight.strengths();
        let mut att_hp = attacker.hp;
        let mut def_hp = defender.hp;
        if attack_power <= 0 {
            att_hp = 0;
        } else if defense_power <= 0 {
            def_hp = 0;
        }
        let army_battle = attacker.kind == UnitKind::Army || defender.kind == UnitKind::Army;
        let mut army_exchanges: Option<Vec<ArmyVisualExchange>> =
            (self.visual_events.enabled && army_battle).then(Vec::new);
        let mut visual_hp =
            (self.visual_events.enabled && !army_battle).then(|| vec![(attacker.hp, defender.hp)]);
        let mut rounds = 0;
        let mut retreat = None;
        // Hit points left to each fighter of the running exchange; an Army's
        // next member steps in with its own share.
        let mut shares = (0, 0);
        let mut fighters = None;
        while att_hp > 0 && def_hp > 0 {
            let (a, d) = (*fight.attacker(att_hp), *fight.defender(def_hp));
            let previous = fighters.replace((a.id, d.id));
            if previous.is_none_or(|(id, _)| id != a.id) {
                shares.0 = a.hp;
            }
            if previous.is_none_or(|(_, id)| id != d.id) {
                shares.1 = d.hp;
            }
            if let Some(exchanges) = &mut army_exchanges
                && previous != fighters
            {
                exchanges.push(ArmyVisualExchange {
                    combat: super::super::presentation::CombatVisual {
                        hp: vec![shares],
                        attacker: Unit {
                            hp: shares.0,
                            ..self.combat_visual_actor(attacker, &a)
                        },
                        defender: Unit {
                            hp: shares.1,
                            ..self.combat_visual_actor(defender, &d)
                        },
                        city: self.city_at(nx, ny).cloned(),
                        trajectory: None,
                        battle_ended: false,
                    },
                });
            }
            let attacker_wins_round =
                self.rand_below(ODDS_SCALE) >= round_odds(a.strength, d.strength);
            if attacker_wins_round {
                def_hp -= 1;
                shares.1 -= 1;
            } else {
                att_hp -= 1;
                shares.0 -= 1;
            }
            rounds += 1;
            // A fast unit left with its last hit point may retreat, once.
            if attacker_wins_round && def_hp == 1 && att_hp > 1 {
                retreat = self.roll_defender_retreat(fight, attacker, defender);
            } else if !attacker_wins_round && att_hp == 1 && def_hp > 1 {
                retreat = self.roll_attacker_retreat(fight);
            }
            if let Some(hp) = &mut visual_hp {
                hp.push((att_hp, def_hp));
            }
            if let Some(exchange) = army_exchanges.as_mut().and_then(|list| list.last_mut()) {
                exchange.combat.hp.push(shares);
                exchange.combat.battle_ended = att_hp <= 0 || def_hp <= 0;
            }
            if retreat.is_some() {
                break;
            }
        }
        if let Some(exchanges) = army_exchanges {
            if exchanges.is_empty() {
                // An empty Army or a powerless opponent has no selected member exchange.
                visual_hp = Some(vec![(attacker.hp, defender.hp)]);
            } else {
                for exchange in exchanges {
                    self.publish_visual_event(VisualEvent::Combat(Box::new(exchange.combat)));
                }
            }
        }
        if let Some(mut hp) = visual_hp {
            // Each round has recorded its own result; only a battle without
            // rounds still needs one to play.
            if hp.len() == 1 {
                hp.push((att_hp.max(0), def_hp.max(0)));
            }
            self.publish_visual_event(VisualEvent::Combat(Box::new(
                super::super::presentation::CombatVisual {
                    attacker: attacker.clone(),
                    defender: defender.clone(),
                    hp,
                    city: self.city_at(nx, ny).cloned(),
                    trajectory: None,
                    battle_ended: true,
                },
            )));
        }
        CombatRounds {
            att_hp,
            def_hp,
            rounds,
            retreat,
        }
    }

    /// Store the surviving hit points and the post-combat movement allowance.
    fn apply_combat_damage(
        &mut self,
        attacker: &Unit,
        defender: &Unit,
        (att_hp, def_hp): (i32, i32),
        (attacker_moves_used, defender_moves_used): (i32, i32),
        facing: Option<u8>,
    ) {
        let attacker_id = attacker.id;
        let defender_id = defender.id;
        let mut damaged_attacker = attacker.clone();
        damaged_attacker.hp = att_hp;
        let attacker_moves_left = (self.unit_move_rate(&damaged_attacker)
            - attacker_moves_used
            - campaign_move_fragments())
        .max(0);
        let mut damaged_defender = defender.clone();
        damaged_defender.hp = def_hp;
        let defender_moves_left =
            (self.unit_move_rate(&damaged_defender) - defender_moves_used).max(0);

        if let Some(a) = self.units.iter_mut().find(|u| u.id == attacker_id) {
            a.hp = att_hp;
            // unithand.c::do_attack recomputes the allowance from post-combat
            // HP, preserves prior movement used, then action pricing charges
            // the attack's single-move cost.
            a.moves_left = attacker_moves_left;
            a.moved = true;
            a.attacked = true;
            if let Some(facing) = facing {
                a.facing = facing;
            }
        }
        if let Some(d) = self.units.iter_mut().find(|u| u.id == defender_id) {
            d.hp = def_hp;
            d.moves_left = defender_moves_left;
        }
        self.sync_army_damage(attacker_id);
        self.sync_army_damage(defender_id);
    }

    /// Promote the winner of a kill, let it enslave the loser, and roll for a
    /// Great Leader, judged on
    /// the units as they entered the fight. `fighters` fought the last round:
    /// in an Army the member, which alone gains experience.
    fn settle_combat_promotions(
        &mut self,
        attacker: &Unit,
        defender: &Unit,
        fighters: (UnitId, UnitId),
        (attack_power, defense_power): (i32, i32),
        (att_hp, def_hp): (i32, i32),
    ) -> CombatLeaderRoll {
        let attacker_id = attacker.id;
        let defender_id = defender.id;
        // Judged on the units as they entered the fight, so a promotion earned
        // in this fight does not make the winner eligible.
        let attacker_ineligible = self.great_leader_ineligibility_reason(attacker, defender, true);
        let defender_ineligible = self.great_leader_ineligibility_reason(defender, attacker, false);
        let attacker_can_lead = attacker_ineligible.is_none();
        let defender_can_lead = defender_ineligible.is_none();
        // Only a real kill gives experience; a unit that was no match gives none.
        let powerless_combat = attack_power <= 0 || defense_power <= 0;
        if !powerless_combat {
            let winner = if def_hp <= 0 {
                Some(attacker)
            } else {
                (att_hp <= 0).then_some(defender)
            };
            if let Some(army) = winner.filter(|winner| winner.kind == UnitKind::Army) {
                self.players[army.owner].leadership.won_with_army = true;
            }
            if def_hp <= 0 {
                self.promote_unit_after_combat(fighters.0, defender.owner == BARBARIANS);
                self.enslave_after_combat(fighters.0, defender);
            } else if att_hp <= 0 {
                self.promote_unit_after_combat(fighters.1, attacker.owner == BARBARIANS);
                self.enslave_after_combat(fighters.1, attacker);
            }
        }
        // Only a real kill can create a Great Leader, never a powerless attack.
        let mut leader_roll_denominator = None;
        let mut leader_created_id = None;
        if !powerless_combat {
            if def_hp <= 0 && attacker_can_lead {
                leader_roll_denominator = Some(self.great_leader_denominator(attacker.owner, true));
                leader_created_id = self.draw_great_leader(attacker_id, defender, true);
            } else if att_hp <= 0 && defender_can_lead {
                leader_roll_denominator =
                    Some(self.great_leader_denominator(defender.owner, false));
                leader_created_id = self.draw_great_leader(defender_id, attacker, false);
            }
        }

        CombatLeaderRoll {
            attacker_ineligible,
            defender_ineligible,
            attacker_can_lead,
            defender_can_lead,
            powerless_combat,
            denominator: leader_roll_denominator,
            created_id: leader_created_id,
        }
    }

    /// Remove the loser, apply the winner's spoils and occupation, and report
    /// the result to the human players. `fighters` fought the last round: an
    /// Army's victory is also its member's. An attacker whose opponent retreated
    /// has the tile as if it had won. Returns whether the attacker moved
    /// into the tile and whether a cruise missile was spent.
    fn settle_combat_losses(
        &mut self,
        attacker: &Unit,
        defender: &Unit,
        fighters: (UnitId, UnitId),
        result: &CombatRounds,
        (nx, ny): (i32, i32),
        facing: Option<u8>,
    ) -> (bool, bool) {
        let &CombatRounds {
            att_hp,
            def_hp,
            rounds,
            retreat,
        } = result;
        let attacker_id = attacker.id;
        let attacker_name = attacker.kind.name();
        let defender_name = defender.kind.name();
        let attacker_owner = attacker.owner;
        let defender_owner = defender.owner;
        let mut attacker_occupied_tile = false;
        let mut missile_expended = false;
        let defender_fled = retreat.is_some_and(|found| found.side == RetreatSide::Defender);
        if def_hp <= 0 || defender_fled {
            if !defender_fled {
                self.remove_combat_losses(defender, attacker);
                if let Some(fighter) = self.unit_by_id(fighters.0).cloned() {
                    self.golden_age_from_victory(&fighter, defender);
                }
                self.apply_combat_population_loss(attacker, nx, ny);
            }
            if attacker.kind == UnitKind::CruiseMissile {
                missile_expended = true;
                self.remove_units_with_cargo_because(
                    vec![attacker_id],
                    lifecycle::UnitRemoval::Expended,
                );
            }
            // server/unithand.c consumes one `fc_rand(100)` roll for every
            // surviving attacker win, even when the selected chance is 0 or
            // 100. Stack and movement blockers are checked after this roll.
            let occupies = self.unit_by_id(attacker_id).is_some()
                && self.rand_below(100) < super::super::combat_rules::selected().occupychance;
            // Only a unit that can still defend the tile, or one we may not
            // take, keeps the attacker out.
            let occupied = self.units.iter().any(|unit| {
                (unit.x, unit.y) == (nx, ny)
                    && !self.diplomacy.military_access(unit.owner, attacker_owner)
                    && (!self.at_war(unit.owner, attacker_owner) || self.guards_its_tile(unit))
            });
            if occupies
                && !occupied
                && !attacker.kind.is_aircraft()
                && !self.treaty_blocks_move(attacker, nx, ny)
                && let Some(cost) = self.movement_cost_for(attacker, nx, ny)
                && self.cities.iter().all(|city| {
                    (city.x, city.y) != (nx, ny)
                        || !self.at_war(city.owner, attacker_owner)
                        || self.class_can_occupy_city(attacker.kind)
                })
            {
                // Freeciv's occupy_move temporarily restores the unit's full
                // movement allowance so post-attack forced actions (notably
                // the selected Conquer City action) can pass MinMoveFrags.
                // It then charges only the occupation move beyond the attack's
                // single-move cost against the post-combat allowance.
                let old_moves = self
                    .unit_by_id(attacker_id)
                    .map_or(0, |unit| unit.moves_left);
                let full_moves = self.unit_move_rate(attacker);
                if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == attacker_id) {
                    unit.moves_left = full_moves;
                }
                let entered = self.enter_tile(attacker_id, nx, ny, cost, facing);
                attacker_occupied_tile = entered;
                if entered
                    && let Some(unit) = self.units.iter_mut().find(|unit| unit.id == attacker_id)
                {
                    let occupation_cost =
                        (full_moves - unit.moves_left - campaign_move_fragments()).max(0);
                    unit.moves_left = (old_moves - occupation_cost).max(0);
                }
            }
            if !defender_fled && (self.is_viewer(attacker_owner) || self.is_viewer(defender_owner))
            {
                self.add_event(format!(
                    "{attacker_name} defeated {defender_name} after {rounds} combat rounds."
                ));
                if self.is_viewer(defender_owner) {
                    self.in_script_words("UNITDESTROYED", &[("$UNIT0", defender_name.to_owned())]);
                    self.caption_last_notice_at(nx, ny);
                }
            }
        } else if att_hp <= 0 {
            self.remove_combat_losses(attacker, defender);
            if let Some(fighter) = self.unit_by_id(fighters.1).cloned() {
                self.golden_age_from_victory(&fighter, attacker);
            }
            if self.is_viewer(attacker_owner) || self.is_viewer(defender_owner) {
                self.add_event(format!(
                    "{defender_name} held the tile against {attacker_name}."
                ));
                if self.is_viewer(attacker_owner) {
                    self.in_script_words("UNITDESTROYED", &[("$UNIT0", attacker_name.to_owned())]);
                    self.caption_last_notice_at(attacker.x, attacker.y);
                }
            }
        }
        (attacker_occupied_tile, missile_expended)
    }

    /// Emit the combat trace event for a finished fight.
    fn trace_combat_outcome(&mut self, outcome: &CombatTraceInputs) {
        let CombatTraceInputs {
            observation,
            attacker,
            defender,
            tile: (nx, ny),
            powers,
            hp: (att_hp, def_hp),
            rounds,
            leader,
            attacker_occupied_tile,
            missile_expended,
        } = *outcome;
        let CombatObservation {
            city_before,
            attacker_elite,
            defender_elite,
            attacker_army_members,
            defender_army_members,
            defender_was_damaged,
        } = *observation;
        let (attack_power, defense_power) = powers;
        let CombatLeaderRoll {
            attacker_ineligible,
            defender_ineligible,
            attacker_can_lead,
            defender_can_lead,
            powerless_combat,
            denominator: leader_roll_denominator,
            created_id: leader_created_id,
        } = *leader;
        let attacker_id = attacker.id;
        let defender_id = defender.id;
        let attacker_owner = attacker.owner;
        let defender_owner = defender.owner;
        let winner = if def_hp <= 0 {
            "attacker"
        } else if att_hp <= 0 {
            "defender"
        } else {
            "none"
        };
        let (leader_eligible, leader_ineligible_reason) = if powerless_combat {
            (false, Some("powerless_combat"))
        } else if def_hp <= 0 {
            (attacker_can_lead, attacker_ineligible)
        } else if att_hp <= 0 {
            (defender_can_lead, defender_ineligible)
        } else {
            (false, Some("no_kill"))
        };
        let city_captured = city_before.is_some_and(|(city_id, prev_owner)| {
            prev_owner != attacker_owner
                && self
                    .city_by_id(city_id)
                    .is_none_or(|city| city.owner == attacker_owner)
        });
        self.trace_combat(military_observation::CombatEvent {
            attacker_id,
            attacker_owner,
            attacker_kind: attacker.kind.name(),
            attacker_role: military_observation::military_unit_role(attacker.kind),
            attacker_elite,
            attacker_is_army: attacker.kind == UnitKind::Army,
            attacker_army_members,
            attacker_hp_before: attacker.hp,
            attacker_hp_after: att_hp,
            attacker_cost: attacker.kind.stats().cost,
            defender_id,
            defender_owner,
            defender_kind: defender.kind.name(),
            defender_role: military_observation::military_unit_role(defender.kind),
            defender_elite,
            defender_is_army: defender.kind == UnitKind::Army,
            defender_army_members,
            defender_hp_before: defender.hp,
            defender_hp_after: def_hp,
            defender_cost: defender.kind.stats().cost,
            tile: (nx, ny),
            city_id: city_before.map(|(id, _)| id),
            city_owner: city_before.map(|(_, owner)| owner),
            attack_power,
            defense_power,
            rounds,
            winner,
            attacker_occupied_tile,
            city_captured,
            missile_expended,
            powerless_combat,
            defender_was_damaged,
            leader_eligible,
            leader_ineligible_reason,
            leader_roll_denominator,
            leader_created_id,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::Pact;
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::Terrain;

    fn flat_combat_game() -> Simulation {
        Simulation::flat_world(Terrain::Grassland)
    }

    #[test]
    fn physical_attack_checks_the_complete_stack_with_selected_protection_policy() {
        let mut game = flat_combat_game();
        let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        let target = (11, 20);
        game.spawn_unit(1, UnitKind::Warrior, target.0, target.1);
        game.spawn_unit(1, UnitKind::Fighter, target.0, target.1);
        let attacker = game.unit_by_id(attacker_id).unwrap().clone();

        assert!(!game.physical_attack_stack_allowed_with_policy(
            attacker.kind,
            target.0,
            target.1,
            true
        ));
        assert!(game.physical_attack_stack_allowed_with_policy(
            attacker.kind,
            target.0,
            target.1,
            false
        ));

        let transported_fighter = game
            .units
            .iter_mut()
            .find(|unit| unit.kind == UnitKind::Fighter)
            .unwrap();
        transported_fighter.transport = Some(UnitId::new(999));
        assert!(game.physical_attack_stack_allowed_with_policy(
            attacker.kind,
            target.0,
            target.1,
            true
        ));
    }

    /// AI and PF attack legality hold no private copy of the executor's
    /// class-flag rules: no hand-picked shore-attack ship list and no
    /// hardcoded airfield pair. The behavioral matrix lives in
    /// `pf_actions::tests::ai_and_pf_attack_legality_agree_with_the_executor`.
    #[test]
    fn attack_predictions_hold_no_private_copy_of_executor_rules() {
        let galley_pair = ["UnitKind::Galley | UnitKind::", "Submarine"].concat();
        let submarine_pair = ["UnitKind::Submarine | UnitKind::", "Galley"].concat();
        let submarine_check = ["kind != UnitKind::", "Submarine"].concat();
        let airfields = ["Airstrip | Base::", "Airbase"].concat();
        for (file, source) in [
            (
                "mobility/pf_actions.rs",
                include_str!("../mobility/pf_actions.rs"),
            ),
            (
                "mobility/movement.rs",
                include_str!("../mobility/movement.rs"),
            ),
            (
                "mobility/movement/capture.rs",
                include_str!("../mobility/movement/capture.rs"),
            ),
            (
                "mobility/movement/orders.rs",
                include_str!("../mobility/movement/orders.rs"),
            ),
            (
                "mobility/movement/zoc.rs",
                include_str!("../mobility/movement/zoc.rs"),
            ),
            ("agents/offense.rs", include_str!("../agents/offense.rs")),
            (
                "agents/offense/targeting.rs",
                include_str!("../agents/offense/targeting.rs"),
            ),
        ] {
            for copy in [&galley_pair, &submarine_pair, &submarine_check, &airfields] {
                assert!(!source.contains(copy.as_str()), "{file} copies `{copy}`");
            }
        }
    }

    /// Only `Only_Native_Attack` (Freeciv civ2civ3 [unit_submarine]) stops a
    /// Sea- or Trireme-class unit from attacking a non-native tile.
    #[test]
    fn non_native_attack_reads_class_and_type_flags() {
        for kind in UnitKind::all() {
            let capabilities = super::super::super::native_unit_rules::get(kind);
            assert_eq!(
                super::super::super::native_unit_rules::can_attack_non_native_hard_reqs(kind),
                kind.is_naval() && kind != UnitKind::Submarine,
                "{}",
                kind.name()
            );
            assert_eq!(
                capabilities.only_native_attack,
                kind == UnitKind::Submarine,
                "{}",
                kind.name()
            );
        }
        assert!(super::super::super::native_unit_rules::can_attack_non_native(UnitKind::Galley));
    }

    #[test]
    fn physical_attack_accepts_empty_stack_and_respects_non_native_targets() {
        let mut game = flat_combat_game();
        let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        let attacker = game.unit_by_id(attacker_id).unwrap().clone();
        assert!(game.physical_attack_stack_allowed(&attacker, 11, 20));

        let sea_tile = (12, 20);
        game.tile_mut(sea_tile.0, sea_tile.1).terrain = Terrain::Ocean;
        let land_target = game.spawn_unit(1, UnitKind::Warrior, sea_tile.0, sea_tile.1);
        assert!(!game.physical_attack_stack_allowed(&attacker, sea_tile.0, sea_tile.1));

        game.remove_units_with_cargo(vec![land_target]);
        let sea_attacker_id = game.spawn_unit(HUMAN, UnitKind::Battleship, 10, 21);
        let sea_attacker = game.unit_by_id(sea_attacker_id).unwrap().clone();
        let land_tile = (11, 21);
        game.spawn_unit(1, UnitKind::Warrior, land_tile.0, land_tile.1);
        assert!(game.physical_attack_stack_allowed(&sea_attacker, land_tile.0, land_tile.1));
    }

    #[test]
    fn defender_selection_is_per_unit_while_stack_legality_checks_all_units() {
        let mut game = flat_combat_game();
        game.sign_pact(HUMAN, 1, Pact::War);
        let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        let target = (11, 20);
        let defender_id = game.spawn_unit(1, UnitKind::Warrior, target.0, target.1);
        game.spawn_unit(1, UnitKind::Fighter, target.0, target.1);
        let attacker = game.unit_by_id(attacker_id).unwrap().clone();

        assert_eq!(
            game.best_defender_id(&attacker, target.0, target.1),
            Some(defender_id)
        );
        assert!(!game.physical_attack_stack_allowed(&attacker, target.0, target.1));

        let fighter = game
            .units
            .iter()
            .find(|unit| unit.kind == UnitKind::Fighter)
            .unwrap()
            .id;
        game.remove_units_with_cargo(vec![fighter]);
        assert_eq!(
            game.best_defender_id(&attacker, target.0, target.1),
            Some(defender_id)
        );
        assert!(game.physical_attack_stack_allowed(&attacker, target.0, target.1));
    }

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn selected_ruleset_roster_has_no_never_protects_exception_units() {
        assert!(UnitKind::all().all(|kind| {
            crate::sim::action_rules::unit_type_flag(kind, "NeverProtects") == Some(false)
        }));
    }
}
