//! Bombardment rules for every bombard-capable unit: aircraft, artillery and
//! ships. Target checks, the repeated and precision bombard entry points, and
//! resolution of a single bombard shot.

use super::{
    City, MoveResult, PillageTarget, Simulation, Unit, UnitId, UnitKind, UnitOrder, UnitState,
    VisualEvent, lifecycle, military_observation, presentation,
};
use crate::rules::engine_rules::{ActionId, BombardDefense};
use crate::sim::CityId;
use crate::sim::combat_rules::OBJECT_STRENGTH;
use crate::sim::military::war_weariness::{damage, fire_damage};

pub(super) enum CityBombardTarget {
    Unit(Unit),
    Population(CityId),
    Building(CityId, crate::rules::Building),
}

pub(in crate::sim) fn bombardable_terrain_improvements(
    sim: &Simulation,
    x: i32,
    y: i32,
) -> Vec<PillageTarget> {
    if sim.city_at(x, y).is_some() || sim.any_unit_at(x, y, |_| true) {
        return Vec::new();
    }
    let tile = sim.tile(x, y);
    if tile.railroad {
        return vec![PillageTarget::Railroad];
    }

    let mut infrastructure = Vec::new();
    if tile.road {
        infrastructure.push(PillageTarget::Road);
    }
    if tile.mine {
        infrastructure.push(PillageTarget::Mine);
    }
    if tile.irrigation {
        infrastructure.push(PillageTarget::Irrigation);
    }
    if !infrastructure.is_empty() {
        return infrastructure;
    }

    let mut other = Vec::new();
    if tile.farmland {
        other.push(PillageTarget::Farmland);
    }
    if tile.oil_well {
        other.push(PillageTarget::OilWell);
    }
    if tile.oil_platform {
        other.push(PillageTarget::OilPlatform);
    }
    if let Some(base) = tile.base {
        other.push(PillageTarget::Base(base));
    }
    other
}

/// Terrain defence percent a bombard target on (x, y) gets: the conquests.biq
/// TERR `defenseBonus` of the tile (Volcano 80, Marsh 20, ...) plus RULE
/// `riverDefensiveBonus` on a river. Bases add nothing to bombard defence.
fn bombard_terrain_defense_pct(sim: &Simulation, x: i32, y: i32) -> i32 {
    let tile = sim.tile(x, y);
    tile.terrain.defense_bonus()
        + if tile.river {
            BombardDefense::CAMPAIGN.river_pct
        } else {
            0
        }
}

/// A terrain improvement outside a city defends as a building: RULE
/// `buildingDefensiveBonus` 16 × (1 + terrain defence).
pub(super) fn terrain_bombard_defense(sim: &Simulation, x: i32, y: i32) -> i32 {
    BombardDefense::scaled(
        BombardDefense::CAMPAIGN.building,
        bombard_terrain_defense_pct(sim, x, y),
        0,
    )
}

/// RULE town/city/metropolis defence percent for a city of this size; the
/// steps fall after RULE `maxCity1Size` and `maxCity2Size`.
fn city_size_bombard_defense_pct(size: i32) -> i32 {
    let economy = &crate::rules::native::economy().city;
    let rules = BombardDefense::CAMPAIGN;
    if size <= economy.town_max_size {
        rules.town_pct
    } else if size <= economy.city_max_size {
        rules.city_pct
    } else {
        rules.metropolis_pct
    }
}

/// The fortification a bombard against `city` must destroy first, and its
/// own bombard defence: Walls (BLDG `bombardDefence` 8) only in a town and
/// only against non-naval bombard, Coastal Fortress (BLDG
/// `navalBombardDefence` 8) only against naval bombard. They are separate
/// targets, not bonuses added to the city (AGENTS.md "Bombardment defence").
/// Walls answer only the BIQ's non-naval `bombardDefence`, which covers land
/// artillery and aircraft alike.
pub(in crate::sim) fn city_bombard_fortification(
    city: &City,
    attacker: UnitKind,
) -> Option<(crate::rules::Building, i32)> {
    let rules = BombardDefense::CAMPAIGN;
    if attacker.is_naval() {
        city.has_building(crate::rules::Building::COASTAL_DEFENSE)
            .then_some((
                crate::rules::Building::COASTAL_DEFENSE,
                rules.coastal_fortress_naval,
            ))
    } else {
        (city.size <= crate::rules::native::economy().city.town_max_size
            && city.has_building(crate::rules::Building::CITY_WALLS))
        .then_some((crate::rules::Building::CITY_WALLS, rules.walls))
    }
}

/// Bombard defence of a city's citizen or building target. Walls and Coastal
/// Fortress defend with their own value; citizens and other buildings with
/// RULE `citizenDefensiveBonus` / `buildingDefensiveBonus` 16 × (1 + terrain
/// defence + city-size defence). A shot hits with B / (B + D).
pub(super) fn city_object_bombard_defense(
    sim: &Simulation,
    city: &City,
    attacker: UnitKind,
    target: &CityBombardTarget,
) -> i32 {
    let rules = BombardDefense::CAMPAIGN;
    let base = match *target {
        CityBombardTarget::Building(_, building) => {
            if let Some((fortification, defense)) = city_bombard_fortification(city, attacker)
                && fortification == building
            {
                return defense;
            }
            rules.building
        }
        CityBombardTarget::Population(_) => rules.citizen,
        CityBombardTarget::Unit(_) => unreachable!("units defend with their combat strength"),
    };
    BombardDefense::scaled(
        base,
        bombard_terrain_defense_pct(sim, city.x, city.y),
        city_size_bombard_defense_pct(city.size),
    )
}

fn bombard_terrain_improvement(sim: &mut Simulation, x: i32, y: i32, target: PillageTarget) {
    sim.tile_mut(x, y).remove_improvement(target);
}

/// Actions that take precedence over a bombardment of the same tile.
pub(in crate::sim) const BOMBARD_BLOCKED_BY: &[ActionId] = &[ActionId::CaptureUnits];

impl Simulation {
    /// The attack power `attacker` bombards (x, y) with. The preserved Civ III
    /// unit record stores bombard strength separately from its ordinary
    /// attack value (a Bomber has attack 0 and bombard strength 12). Feed that
    /// explicit content mapping through the shared selected-ruleset
    /// tired-attack/effect pipeline.
    pub(in crate::sim) fn bombard_attack_power(&self, attacker: &Unit, x: i32, y: i32) -> i32 {
        self.attack_power_against_with_base_for_action(
            attacker,
            x,
            y,
            attacker.kind.bombard_strength(),
            ActionId::Bombard,
        )
    }

    /// The shots `attacker` fires at each target: its bombard rate, scaled
    /// by its health where the combat rules say so.
    pub(in crate::sim) fn bombard_shots(&self, attacker: &Unit) -> i32 {
        let base_rate = attacker.kind.bombard_rate();
        if crate::sim::combat_rules::selected().damage_reduces_bombard_rate && base_rate > 0 {
            (base_rate * attacker.hp / attacker.max_hit_points()).max(1)
        } else {
            base_rate
        }
    }

    /// Civ III Conquests bombard range.
    pub(in crate::sim) fn fixed_wing_bombard_range(kind: UnitKind) -> i32 {
        if kind.bombard_range() > 0 {
            kind.bombard_range()
        } else if kind.is_aircraft() {
            kind.operational_range()
        } else {
            0
        }
    }

    pub(in crate::sim) fn bombard_blocked_by_action(
        &self,
        actor: &Unit,
        x: i32,
        y: i32,
        blocked_by: &[ActionId],
    ) -> bool {
        self.tile_units_ordered(x, y).any(|target| {
            if !self.unit_visible_to(actor.owner, target) {
                return false;
            }
            blocked_by.iter().any(|&action| {
                self.action_available_for_unit_against_unit(actor, action, target)
                    .unwrap_or(true)
            })
        })
    }

    pub(crate) fn can_begin_bombard(&self, unit: &Unit) -> bool {
        (self.is_viewer(unit.owner) || self.is_computer_controlled(unit.owner))
            && self.has_bombard_capability(unit.kind)
            && unit.moves_left > 0
            && (unit.kind == UnitKind::CruiseMissile
                || unit.kind.fuel_capacity() == 0
                || self.refuel_site(unit.owner, unit.kind, unit.x, unit.y)
                || self.aboard_refueling_transport(unit))
    }

    pub(in crate::sim) fn bombard_action_available_at_tile(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
    ) -> bool {
        let city_action = self.city_at(x, y).is_some_and(|city| {
            self.tile(x, y).known_by[unit.owner]
                && city.owner != unit.owner
                && self.at_war(unit.owner, city.owner)
        });
        let unit_action = self.tile_units_ordered(x, y).any(|target| {
            target.owner != unit.owner
                && self.at_war(unit.owner, target.owner)
                && target.transport.is_none()
                && !(unit.kind.fuel_capacity() > 0 && target.kind.fuel_capacity() > 0)
                && self.unit_visible_to(unit.owner, target)
                && self.combat_target_reachable(unit.kind, target.kind, x, y)
        });
        let terrain_action = !city_action
            && !self.any_unit_at(x, y, |_| true)
            && !bombardable_terrain_improvements(self, x, y).is_empty();
        city_action || unit_action || terrain_action
    }

    pub(super) fn bombard_target_available_for_order(&self, unit: &Unit, x: i32, y: i32) -> bool {
        if !self.has_bombard_capability(unit.kind)
            || (unit.transport.is_some() && !self.aboard_refueling_transport(unit))
            || !(0..self.map_wrap.width()).contains(&x)
            || !(0..self.map_wrap.height()).contains(&y)
            || (x, y) == (unit.x, unit.y)
            || self.map_wrap.step_distance(unit.x, unit.y, x, y)
                > Self::fixed_wing_bombard_range(unit.kind)
        {
            return false;
        }
        !self.bombard_blocked_by_action(unit, x, y, BOMBARD_BLOCKED_BY)
            && self.bombard_action_available_at_tile(unit, x, y)
    }

    fn bombard_action_available_for_tile(&self, unit: &Unit, x: i32, y: i32) -> bool {
        unit.moves_left >= 1 && self.bombard_target_available_for_order(unit, x, y)
    }

    /// Whether `owner` can pick (x, y) as a bombard target. A person at the
    /// client and an agent seat aim at what the seat currently sees, so a
    /// remembered tile out of sight tells them nothing; the classic AI aims
    /// at tiles its nation knows, whichever slot it holds (AD-6).
    fn bombard_target_in_view(&self, owner: usize, x: i32, y: i32) -> bool {
        if self.is_interactive_viewer(owner) || self.is_agent(owner) {
            self.seat_sees_at(owner, x, y)
        } else {
            self.tile(x, y).known_by[owner]
        }
    }

    pub(in crate::sim) fn repeated_bombard_target_remains(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
    ) -> bool {
        self.bombard_target_in_view(unit.owner, x, y)
            && self.bombard_target_available_for_order(unit, x, y)
    }

    pub(in crate::sim) fn repeated_precision_bombard_target_remains(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
    ) -> bool {
        self.bombard_target_in_view(unit.owner, x, y) && self.can_precision_bomb_tile(unit, x, y)
    }

    pub(crate) fn can_bombard_tile(&self, unit: &Unit, x: i32, y: i32) -> bool {
        if !self.can_begin_bombard(unit)
            || !(0..self.map_wrap.width()).contains(&x)
            || !(0..self.map_wrap.height()).contains(&y)
            || !self.bombard_target_in_view(unit.owner, x, y)
        {
            return false;
        }
        self.bombard_action_available_for_tile(unit, x, y)
    }

    pub fn bombardable_targets_in_range(&self, id: UnitId) -> Vec<(i32, i32)> {
        let Some(unit) = self.unit(id) else {
            return Vec::new();
        };
        if !self.can_begin_bombard(unit) {
            return Vec::new();
        }
        self.map_wrap
            .tiles_within_steps(unit.x, unit.y, Self::fixed_wing_bombard_range(unit.kind))
            .into_iter()
            .filter_map(|(x, y, _)| self.can_bombard_tile(unit, x, y).then_some((x, y)))
            .collect()
    }

    pub(in crate::sim) fn start_repeated_bombard(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        if self.try_ranged_bombard(id, x, y) == MoveResult::Blocked {
            return false;
        }
        let Some(index) = self.unit_index_by_id(id) else {
            return true;
        };
        self.units[index].order = Some(UnitOrder::Bombard { x, y });
        true
    }

    pub(in crate::sim) fn start_repeated_precision_bombard(
        &mut self,
        id: UnitId,
        x: i32,
        y: i32,
    ) -> bool {
        if self.try_precision_bombard(id, x, y) == MoveResult::Blocked {
            return false;
        }
        if let Some(index) = self.unit_index_by_id(id) {
            self.units[index].order = Some(UnitOrder::PrecisionBombard { x, y });
        }
        true
    }

    pub fn precision_bombardable_targets_in_range(&self, id: UnitId) -> Vec<(i32, i32)> {
        let Some(unit) = self.unit(id) else {
            return Vec::new();
        };
        if !self.can_precision_bomb(unit) {
            return Vec::new();
        }
        self.map_wrap
            .tiles_within_steps(unit.x, unit.y, Self::fixed_wing_bombard_range(unit.kind))
            .into_iter()
            .filter_map(|(x, y, _)| self.can_precision_bomb_tile(unit, x, y).then_some((x, y)))
            .collect()
    }

    fn can_precision_bomb_tile(&self, unit: &Unit, x: i32, y: i32) -> bool {
        if !self.can_precision_bomb(unit)
            || (unit.x, unit.y) == (x, y)
            || self.map_wrap.step_distance(unit.x, unit.y, x, y)
                > Self::fixed_wing_bombard_range(unit.kind)
            || !(0..self.map_wrap.width()).contains(&x)
            || !(0..self.map_wrap.height()).contains(&y)
            || !self.tile(x, y).known_by[unit.owner]
            || (self.is_agent(unit.owner) && !self.seat_sees_at(unit.owner, x, y))
        {
            return false;
        }
        self.city_at(x, y).is_some_and(|city| {
            city.owner != unit.owner
                && self.at_war(unit.owner, city.owner)
                && (city.size > 1
                    || city
                        .buildings
                        .iter()
                        .any(|b| b.data().genus == crate::rules::Genus::Improvement))
        })
    }

    pub(in crate::sim) fn try_precision_bombard(
        &mut self,
        id: UnitId,
        x: i32,
        y: i32,
    ) -> MoveResult {
        let Some(attacker) = self.unit_by_id(id).cloned() else {
            return MoveResult::Blocked;
        };
        if attacker.moves_left < 1 || !self.can_precision_bomb_tile(&attacker, x, y) {
            return MoveResult::Blocked;
        }
        self.try_bombard_mode(&attacker, x, y, true)
    }

    pub(in crate::sim) fn try_ranged_bombard(&mut self, id: UnitId, x: i32, y: i32) -> MoveResult {
        let Some(attacker) = self.unit_by_id(id).cloned() else {
            return MoveResult::Blocked;
        };
        if !self.can_bombard_tile(&attacker, x, y) {
            return MoveResult::Blocked;
        }
        self.try_bombard(&attacker, x, y)
    }

    fn choose_city_bombard_target(
        &mut self,
        city: &City,
        unit_targets: &[Unit],
    ) -> Option<CityBombardTarget> {
        // Prima's PTW combat chapter describes 25% population, 25% buildings,
        // and 50% garrison selection. Conquests confirms those target classes
        // but not the weights, so keep this source-derived split isolated.
        match self.rand_below(100) {
            0..=24 if city.size > 1 => Some(CityBombardTarget::Population(city.id)),
            25..=49 => {
                let buildings: Vec<_> = city
                    .buildings
                    .iter()
                    .copied()
                    .filter(|building| building.data().genus == crate::rules::Genus::Improvement)
                    .collect();
                (!buildings.is_empty()).then(|| {
                    let index = self.rand_below(buildings.len() as i32) as usize;
                    CityBombardTarget::Building(city.id, buildings[index])
                })
            }
            50..=99 => (!unit_targets.is_empty()).then(|| {
                let index = self.rand_below(unit_targets.len() as i32) as usize;
                CityBombardTarget::Unit(unit_targets[index].clone())
            }),
            _ => None,
        }
    }

    fn choose_precision_city_bombard_target(&mut self, city: &City) -> Option<CityBombardTarget> {
        let buildings: Vec<_> = city
            .buildings
            .iter()
            .copied()
            .filter(|building| building.data().genus == crate::rules::Genus::Improvement)
            .collect();
        if buildings.is_empty() {
            return (city.size > 1).then_some(CityBombardTarget::Population(city.id));
        }
        let index = self.rand_below(buildings.len() as i32) as usize;
        Some(CityBombardTarget::Building(city.id, buildings[index]))
    }

    pub(in crate::sim) fn try_bombard(&mut self, attacker: &Unit, x: i32, y: i32) -> MoveResult {
        self.try_bombard_mode(attacker, x, y, false)
    }

    fn try_bombard_mode(&mut self, attacker: &Unit, x: i32, y: i32, precision: bool) -> MoveResult {
        if !(if precision {
            self.can_precision_bomb_tile(attacker, x, y) && attacker.moves_left > 0
        } else {
            self.bombard_action_available_for_tile(attacker, x, y)
        }) {
            return MoveResult::Blocked;
        }
        if attacker.kind.is_fixed_wing_aircraft() {
            let raided_city = self
                .city_at(x, y)
                .filter(|city| city.owner != attacker.owner)
                .map(|city| (city.owner, city.id));
            if let Some((victim_owner, city_id)) = raided_city {
                self.record_air_threat_contact(victim_owner, attacker.owner, Some(city_id));
            } else {
                let victims: Vec<usize> = self
                    .tile_units_ordered(x, y)
                    .filter(|u| u.owner != attacker.owner && self.at_war(attacker.owner, u.owner))
                    .map(|u| u.owner)
                    .chain(
                        self.tile(x, y)
                            .owner
                            .filter(|&owner| owner != attacker.owner),
                    )
                    .collect();
                for victim_owner in victims {
                    self.record_air_threat_contact(victim_owner, attacker.owner, None);
                }
            }
        }
        if !self.try_air_superiority_interceptions(attacker.id, (x, y)) {
            self.trace_intercepted_bombard(attacker, precision, (x, y), "intercepted");
            return MoveResult::Fought;
        }
        if let Some(aa_kind) = self.try_anti_aircraft_defense(attacker.id, x, y) {
            self.trace_intercepted_bombard(attacker, precision, (x, y), aa_kind);
            return MoveResult::Fought;
        }
        let Some(attacker) = self.unit_by_id(attacker.id).cloned() else {
            return MoveResult::Fought;
        };

        let city = self
            .city_at(x, y)
            .filter(|city| city.owner != attacker.owner && self.at_war(attacker.owner, city.owner))
            .cloned();
        let raw_targets: Vec<_> = self
            .tile_units_ordered(x, y)
            .filter(|target| {
                target.owner != attacker.owner
                    && self.at_war(attacker.owner, target.owner)
                    && target.transport.is_none()
                    && (city.is_some()
                        || !(attacker.kind.fuel_capacity() > 0 && target.kind.fuel_capacity() > 0))
                    && (city.is_some() || self.unit_visible_to(attacker.owner, target))
                    && self.combat_target_reachable(attacker.kind, target.kind, x, y)
            })
            .cloned()
            .collect();
        let city_action = city.is_some();
        let city_target = city.as_ref().and_then(|city| {
            if precision {
                self.choose_precision_city_bombard_target(city)
            } else if let Some((walls, _)) = city_bombard_fortification(city, attacker.kind) {
                // Walls or Coastal Fortress stand in front of everything
                // else in the city until they fall.
                Some(CityBombardTarget::Building(city.id, walls))
            } else {
                self.choose_city_bombard_target(city, &raw_targets)
            }
        });
        let targets: Vec<_> = if city_action {
            match &city_target {
                Some(CityBombardTarget::Unit(target)) => vec![target.clone()],
                _ => Vec::new(),
            }
        } else {
            raw_targets
        };
        let terrain_targets = bombardable_terrain_improvements(self, x, y);
        let has_unit_targets = !targets.is_empty();
        if !has_unit_targets && !city_action && terrain_targets.is_empty() {
            return MoveResult::Blocked;
        }
        let attack = self.bombard_attack_power(&attacker, x, y);
        let rate = self.bombard_shots(&attacker);
        let mut total_damage = 0;
        let mut units_hit = 0;
        let mut units_killed = 0;
        let mut building_destroyed = None;
        let mut population_lost = 0;
        let mut observed_targets = Vec::new();
        let is_fixed_wing = attacker.kind.is_fixed_wing_aircraft();
        let is_cruise_missile = attacker.kind == UnitKind::CruiseMissile;
        let mut air_bombard_defender: Option<(Unit, i32, i32)> = None;

        // Freeciv's unit_bombard() walks every unit on the target tile and
        // fires one rate of attacks at each reachable defender. ACTION_BOMBARD
        // is marked non-lethal by the pinned engine's ruleset loader.
        for target in targets {
            let attack = attack + self.radar_bombard_power(&attacker, x, y, None);
            let defense = self.defense_power_against(&target, x, y, attacker.kind);
            let mut hp = target.hp;
            let mut hp_steps = vec![(attacker.hp, hp)];
            let lethal = attacker.kind.has_lethal_bombard_against(target.kind);
            for _ in 0..rate {
                if self.rand_below(attack + defense) < attack {
                    hp = if lethal {
                        (hp - 1).max(0)
                    } else {
                        (hp - 1).max(1)
                    };
                    hp_steps.push((attacker.hp, hp));
                    if hp == 0 {
                        break;
                    }
                }
            }
            let dealt = target.hp - hp;
            total_damage += dealt;
            if dealt > 0 {
                units_hit += 1;
            }
            if hp == 0 {
                units_killed += 1;
                self.remove_units_with_cargo_because(
                    vec![target.id],
                    lifecycle::UnitRemoval::Combat,
                );
            } else if let Some(defender) = self.units.iter_mut().find(|unit| unit.id == target.id) {
                defender.hp = hp;
            }
            self.diplomacy.record_war_damage(
                attacker.owner,
                target.owner,
                fire_damage(attacker.kind, target.hp, hp),
            );
            self.sync_army_damage(target.id);
            if self.visual_events.enabled {
                if is_fixed_wing || is_cruise_missile {
                    if air_bombard_defender.is_none() || dealt > 0 {
                        air_bombard_defender = Some((target.clone(), target.hp, hp));
                    }
                } else {
                    let water = self.tile(x, y).terrain.is_water();
                    let trajectory = attacker
                        .kind
                        .has_bombard_effects()
                        .then(|| self.visual_events.next_trajectory(dealt > 0, water));
                    self.publish_visual_event(VisualEvent::Combat(Box::new(
                        presentation::CombatVisual {
                            attacker: attacker.clone(),
                            defender: target.clone(),
                            hp: hp_steps,
                            city: self.city_at(x, y).cloned(),
                            trajectory,
                            battle_ended: true,
                        },
                    )));
                }
            }
            observed_targets.push((target.kind, target.owner));
        }

        let mut city_object_hit = false;
        // Said over the city once the shot that did it is published.
        let mut citizen_lost_notice = None;
        if let Some(
            target @ (CityBombardTarget::Population(_) | CityBombardTarget::Building(_, _)),
        ) = city_target.as_ref()
        {
            let Some(city) = city.as_ref() else {
                unreachable!("city bombard target requires its city");
            };
            let defense =
                city_object_bombard_defense(self, city, attacker.kind, target) * OBJECT_STRENGTH;
            for _ in 0..rate {
                if attack + defense > 0 && self.rand_below(attack + defense) < attack {
                    match *target {
                        CityBombardTarget::Population(city_id) => {
                            let before_size =
                                self.city_by_id(city_id).map_or(0, |current| current.size);
                            self.reduce_city_population_from_bombard(city_id, attacker.owner);
                            let after_size =
                                self.city_by_id(city_id).map_or(0, |current| current.size);
                            population_lost += (before_size - after_size).max(0);
                            if after_size < before_size && self.is_viewer(city.owner) {
                                citizen_lost_notice = self.last_notice_to_caption();
                            }
                        }
                        CityBombardTarget::Building(city_id, building) => {
                            if let Some(city) =
                                self.cities.iter_mut().find(|city| city.id == city_id)
                            {
                                city.buildings.retain(|&current| current != building);
                                city.forget_culture_building(building);
                                building_destroyed = Some(building.data().name);
                            }
                            if self.is_viewer(attacker.owner) || self.is_viewer(city.owner) {
                                self.add_event(format!(
                                    "{}'s {} was destroyed by bombardment.",
                                    city.name,
                                    building.data().name
                                ));
                            }
                        }
                        CityBombardTarget::Unit(_) => unreachable!("unit target handled above"),
                    }
                    self.diplomacy.record_war_damage(
                        attacker.owner,
                        city.owner,
                        damage::CITY_BOMBARDED,
                    );
                    city_object_hit = true;
                    break;
                }
            }
        }

        let mut terrain_damage = Vec::new();
        if !has_unit_targets && !city_action && !terrain_targets.is_empty() {
            // Prima's PTW guide gives terrain improvements 16 base defense,
            // one hit point, and the tile's applicable terrain defense bonus.
            // Its priority is railroad first, then roads plus
            // mine/irrigation, then other improvements. Conquests confirmation
            // of these exact priorities is still outstanding.
            for _ in 0..rate {
                let current_targets = bombardable_terrain_improvements(self, x, y);
                let defense = terrain_bombard_defense(self, x, y) * OBJECT_STRENGTH;
                if current_targets.is_empty() || attack + defense <= 0 {
                    break;
                }
                if self.rand_below(attack + defense) < attack {
                    for target in current_targets {
                        bombard_terrain_improvement(self, x, y, target);
                        self.record_improvement_loss(attacker.owner, x, y);
                        terrain_damage.push(target);
                    }
                }
            }
        }

        // Shots at units were published above with their defender.
        if self.visual_events.enabled && !has_unit_targets && !is_fixed_wing && !is_cruise_missile {
            let hit = city_object_hit || !terrain_damage.is_empty();
            let water = self.tile(x, y).terrain.is_water();
            let trajectory = attacker
                .kind
                .has_bombard_effects()
                .then(|| self.visual_events.next_trajectory(hit, water));
            self.publish_visual_event(VisualEvent::Shot(Box::new(presentation::ShotVisual {
                attacker: attacker.clone(),
                target: (x, y),
                city: city.clone(),
                trajectory,
            })));
        }

        let missile_expended = attacker.kind == UnitKind::CruiseMissile;
        if missile_expended {
            self.remove_units_with_cargo_because(
                vec![attacker.id],
                lifecycle::UnitRemoval::Expended,
            );
        } else if let Some(bomber) = self.units.iter_mut().find(|unit| unit.id == attacker.id) {
            bomber.moves_left = 0;
            bomber.moved = true;
            bomber.state = UnitState::Idle;
            bomber.work_left = 0;
        }
        if self.visual_events.enabled && (is_fixed_wing || is_cruise_missile) {
            let kind = if is_cruise_missile {
                presentation::AirMissionVisualKind::CruiseMissileStrike {
                    defender: air_bombard_defender,
                    city: city.clone().map(Box::new),
                }
            } else {
                presentation::AirMissionVisualKind::Bombard {
                    defender: air_bombard_defender,
                    city: city.clone().map(Box::new),
                }
            };
            self.publish_visual_event(VisualEvent::AirMission(Box::new(
                presentation::AirMissionVisual {
                    aircraft: attacker.clone(),
                    from: (attacker.x, attacker.y),
                    to: (x, y),
                    kind,
                },
            )));
        }
        if let Some(notice) = citizen_lost_notice {
            self.publish_visual_event(VisualEvent::Caption { x, y, notice });
        }
        if self.trace.wants::<military_observation::BombardEvent>() {
            let target_kind = if city_action {
                match city_target {
                    Some(CityBombardTarget::Unit(_)) => "city_unit",
                    Some(CityBombardTarget::Building(_, _)) => "city_building",
                    Some(CityBombardTarget::Population(_)) => "city_population",
                    None => "city_empty",
                }
            } else if has_unit_targets {
                "field_units"
            } else {
                "terrain"
            };
            let target_owner = city
                .as_ref()
                .map(|c| c.owner)
                .or_else(|| observed_targets.first().map(|&(_, owner)| owner))
                .or_else(|| self.tile(x, y).owner);
            self.trace_bombard(military_observation::BombardEvent {
                attacker_id: attacker.id,
                attacker_owner: attacker.owner,
                attacker_kind: attacker.kind.name(),
                attacker_role: military_observation::military_unit_role(attacker.kind),
                precision,
                tile: (x, y),
                city_id: city.as_ref().map(|c| c.id),
                target_owner,
                target_kind,
                intercepted: false,
                hp_damage: total_damage,
                units_hit,
                units_killed,
                building_destroyed,
                population_lost,
                terrain_destroyed: terrain_damage.iter().map(|t| t.name()).collect(),
                missile_expended,
            });
        }
        if self.is_viewer(attacker.owner)
            || observed_targets
                .iter()
                .any(|(_, owner)| self.is_viewer(*owner))
        {
            // Civ III's bombardment and bombing run results, ours or theirs.
            let ours = self.is_viewer(attacker.owner);
            let air = attacker.kind.is_aircraft();
            let tag = match (terrain_damage.is_empty(), observed_targets.is_empty()) {
                (false, _) => match (air, ours) {
                    (false, true) => "BOMBARDSUCCEEDED",
                    (false, false) => "THEIRBOMBARDSUCCEEDED",
                    (true, true) => "BOMBSUCCEEDED",
                    (true, false) => "THEIRBOMBSUCCEEDED",
                },
                (true, true) => match (air, ours) {
                    (false, true) => "BOMBARDFAILED",
                    (false, false) => "THEIRBOMBARDFAILED",
                    (true, true) => "BOMBFAILED",
                    (true, false) => "THEIRBOMBFAILED",
                },
                (true, false) => match (air, ours) {
                    (false, true) => "UNITBOMBARDSUCEEDED",
                    (false, false) => "THEIRUNITBOMBARDSUCEEDED",
                    (true, true) => "UNITBOMBSUCEEDED",
                    (true, false) => "THEIRUNITBOMBSUCEEDED",
                },
            };
            let before = self.last_notification_id();
            if !terrain_damage.is_empty() {
                let names = terrain_damage
                    .iter()
                    .map(|target| target.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                self.add_event(format!(
                    "A {} destroyed {names} with bombardment.",
                    attacker.kind.name(),
                ));
            } else if observed_targets.is_empty() {
                if let Some(city) = self.city_at(x, y) {
                    self.add_event(format!(
                        "A {} bombarded {}.",
                        attacker.kind.name(),
                        city.name
                    ));
                }
            } else {
                let names = observed_targets
                    .iter()
                    .map(|(kind, _)| kind.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                self.add_event(format!(
                    "A {} dealt {total_damage} damage to {names}.",
                    attacker.kind.name(),
                ));
            }
            if self.last_notification_id() != before {
                self.in_script_words(tag, &[]);
            }
        }
        MoveResult::Fought
    }
}
