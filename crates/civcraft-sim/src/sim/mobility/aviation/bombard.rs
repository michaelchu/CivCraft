//! Bombardment rules for every bombard-capable unit: aircraft, artillery and
//! ships. Target checks, the repeated and precision bombard entry points, and
//! resolution of a single bombard shot.

use super::{
    City, MoveResult, PillageTarget, Simulation, Unit, UnitId, UnitKind, UnitOrder, UnitState,
    VisualEvent, lifecycle, military_observation, presentation,
};
use crate::sim::state::war_damage::{damage, fire_damage};

use crate::rules::engine_rules::ActionId;
use crate::sim::Tile;
use crate::sim::military::bombardment::Shots;
use crate::sim::military::fight::ODDS_SCALE;
use crate::sim::movement_rules::campaign_move_fragments;

/// What a bombardment of a city is aimed at.
enum CityBombardTarget {
    Unit(Unit),
    /// Missed outright in a city of one.
    Population,
    /// Missed outright in a city without one.
    Building(Option<crate::rules::Building>),
}

/// The improvements on (x, y) one hit by `owner` takes away: the railroad,
/// then road, mine and irrigation together, then the rest. None while a unit
/// that is not its enemy stands there; an enemy there that can be damaged
/// takes the shots itself ([`Simulation::bombard_unit_target`]). Shelling the
/// land of a nation at peace would be war (`0x5c3bf0`), so it takes one.
pub(in crate::sim) fn bombardable_terrain_improvements(
    sim: &Simulation,
    owner: usize,
    x: i32,
    y: i32,
) -> Vec<PillageTarget> {
    let spared = |other| !sim.at_war(owner, other);
    if sim.city_at(x, y).is_some()
        || sim.has_colony_at(x, y)
        || sim.any_unit_at(x, y, |unit| spared(unit.owner))
        || (sim.tile(x, y).owner).is_some_and(|other| other != owner && spared(other))
    {
        return Vec::new();
    }
    improvements_hit_first(sim.tile(x, y))
}

/// What one hit takes of a tile's improvements.
fn improvements_hit_first(tile: &Tile) -> Vec<PillageTarget> {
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
    if let Some(base) = tile.base {
        other.push(PillageTarget::Base(base));
    }
    other
}

/// Whether a missile finds something to bombard on (x, y) besides its units:
/// a city or an improvement.
pub(in crate::sim) fn missile_hits_place(sim: &Simulation, x: i32, y: i32) -> bool {
    sim.city_at(x, y).is_some() || !improvements_hit_first(sim.tile(x, y)).is_empty()
}

/// Actions that take precedence over a bombardment of the same tile.
pub(in crate::sim) const BOMBARD_BLOCKED_BY: &[ActionId] = &[ActionId::CaptureUnits];

impl Simulation {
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
            && Self::may_attack_again(unit)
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
            (self.is_classic(unit.owner) || self.tile(x, y).known_by[unit.owner])
                && city.owner != unit.owner
                && self.at_war(unit.owner, city.owner)
        });
        city_action
            || self.bombard_unit_target(unit, x, y, None).is_some()
            || !bombardable_terrain_improvements(self, unit.owner, x, y).is_empty()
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
    /// at any tile, explored or not, as in Conquests (`0x44e330`).
    fn bombard_target_in_view(&self, owner: usize, x: i32, y: i32) -> bool {
        if self.is_interactive_viewer(owner) || self.is_agent(owner) {
            self.seat_sees_at(owner, x, y)
        } else {
            self.is_classic(owner) || self.tile(x, y).known_by[owner]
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
            || !self.is_classic(unit.owner) && !self.tile(x, y).known_by[unit.owner]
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
                        .any(|building| building.can_be_bombarded()))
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

    /// What a bombardment of `city` is aimed at: the Walls or Coastal
    /// Fortress while they stand, then as [`Self::bombard_city_shares`] says.
    fn choose_city_bombard_target(&mut self, attacker: &Unit, city: &City) -> CityBombardTarget {
        let (x, y) = (city.x, city.y);
        if let Some((walls, _)) = self.bombard_fortification_shots(city, attacker.kind, None) {
            return CityBombardTarget::Building(Some(walls));
        }
        let shares = self.bombard_city_shares(attacker, x, y, None);
        let mut pick = shares.die.map_or(2, |sides| self.rand_below(sides));
        if pick >= 2 {
            if let Some(unit) = self.bombard_unit_target(attacker, x, y, None).cloned() {
                return CityBombardTarget::Unit(unit);
            }
            pick = self.rand_below(2);
        }
        if pick == 0 {
            CityBombardTarget::Population
        } else {
            CityBombardTarget::Building(self.choose_bombarded_building(city))
        }
    }

    fn choose_bombarded_building(&mut self, city: &City) -> Option<crate::rules::Building> {
        let buildings: Vec<_> = city
            .buildings
            .iter()
            .copied()
            .filter(|building| building.can_be_bombarded())
            .collect();
        (!buildings.is_empty()).then(|| buildings[self.rand_below(buildings.len() as i32) as usize])
    }

    /// A precision strike goes for a building, or a citizen when the city
    /// has none it can destroy.
    fn choose_precision_bombard_target(&mut self, city: &City) -> CityBombardTarget {
        match self.choose_bombarded_building(city) {
            None => CityBombardTarget::Population,
            building => CityBombardTarget::Building(building),
        }
    }

    pub(in crate::sim) fn try_bombard(&mut self, attacker: &Unit, x: i32, y: i32) -> MoveResult {
        self.try_bombard_mode(attacker, x, y, false)
    }

    /// Fire one bombardment's shots until one hits.
    fn bombard_hits(&mut self, shots: Shots) -> bool {
        (0..shots.count).any(|_| self.rand_below(ODDS_SCALE) >= shots.miss)
    }

    /// A hit on a citizen or building of `city`. Says what was lost: a
    /// building's name, or how many citizens, with the notice to show over
    /// the city.
    fn damage_bombarded_city(
        &mut self,
        attacker: &Unit,
        city: &City,
        building: Option<crate::rules::Building>,
    ) -> CityLoss {
        let Some(building) = building else {
            let lost = self.reduce_city_population_from_bombard(city.id, attacker.owner);
            return CityLoss {
                building: None,
                population: i32::from(lost),
                notice: (lost && self.is_viewer(city.owner))
                    .then(|| self.last_notice_to_caption())
                    .flatten(),
            };
        };
        if let Some(live) = self.cities.iter_mut().find(|live| live.id == city.id) {
            live.buildings.retain(|&current| current != building);
            live.forget_culture_building(building);
        }
        if self.is_viewer(attacker.owner) || self.is_viewer(city.owner) {
            self.add_event(format!(
                "{}'s {} was destroyed by bombardment.",
                city.name,
                building.data().name
            ));
        }
        CityLoss {
            building: Some(building.data().name),
            population: 0,
            notice: None,
        }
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
        let victim = self
            .city_at(x, y)
            .map(|city| city.owner)
            .or_else(|| {
                let target = self.bombard_unit_target(attacker, x, y, None);
                target.map(|unit| unit.owner)
            })
            .or(self.tile(x, y).owner);
        self.remember_attack(attacker.owner, victim, (x, y));
        // A run meets the city's SAM Battery, then the anti-air units under
        // it, and last the fighters on patrol.
        if let Some(aa_kind) = self.try_anti_aircraft_defense(attacker.id, x, y) {
            self.trace_intercepted_bombard(attacker, precision, (x, y), aa_kind);
            return MoveResult::Fought;
        }
        if attacker.kind.is_fixed_wing_aircraft()
            && !self.try_air_superiority_interceptions(attacker.id, (x, y))
        {
            self.trace_intercepted_bombard(attacker, precision, (x, y), "intercepted");
            return MoveResult::Fought;
        }
        let Some(attacker) = self.unit_by_id(attacker.id).cloned() else {
            return MoveResult::Fought;
        };

        let city = self
            .city_at(x, y)
            .filter(|city| city.owner != attacker.owner && self.at_war(attacker.owner, city.owner))
            .cloned();
        let city_target = city.as_ref().map(|city| {
            if precision {
                self.choose_precision_bombard_target(city)
            } else {
                self.choose_city_bombard_target(&attacker, city)
            }
        });
        // The one unit all shots go at.
        let target = match &city_target {
            Some(CityBombardTarget::Unit(unit)) => Some(unit.clone()),
            Some(_) => None,
            None => self.bombard_unit_target(&attacker, x, y, None).cloned(),
        };
        let terrain_targets = if target.is_none() && city.is_none() {
            bombardable_terrain_improvements(self, attacker.owner, x, y)
        } else {
            Vec::new()
        };
        if target.is_none() && city.is_none() && terrain_targets.is_empty() {
            return MoveResult::Blocked;
        }
        let mut total_damage = 0;
        let is_fixed_wing = attacker.kind.is_fixed_wing_aircraft();
        let is_cruise_missile = attacker.kind == UnitKind::CruiseMissile;
        let mut air_bombard_defender: Option<(Unit, i32, i32)> = None;
        let mut killed = false;

        if let Some(target) = &target {
            let shots = self.bombard_unit_shots(&attacker, target, x, y, None);
            let floor = i32::from(!attacker.kind.has_lethal_bombard_against(target.kind));
            let mut hp = target.hp;
            let mut hp_steps = vec![(attacker.hp, hp)];
            for _ in 0..shots.count {
                if hp <= floor {
                    break;
                }
                if self.rand_below(ODDS_SCALE) >= shots.miss {
                    hp -= 1;
                    hp_steps.push((attacker.hp, hp));
                }
            }
            total_damage = target.hp - hp;
            killed = hp <= 0;
            if killed {
                // 0x4ab08c credits a bombard kill at defensive Leader odds.
                if self.unit_is_elite(&attacker) {
                    self.roll_great_leader(attacker.id, target, false);
                } else {
                    self.promote_unit_after_combat(
                        attacker.id,
                        target.owner == crate::sim::BARBARIANS,
                    );
                }
                self.remove_units_with_cargo_because(
                    vec![target.id],
                    lifecycle::UnitRemoval::Combat,
                );
            } else if let Some(live) = self.units.iter_mut().find(|unit| unit.id == target.id) {
                live.hp = hp;
            }
            self.diplomacy.record_war_damage(
                attacker.owner,
                target.owner,
                fire_damage(attacker.kind, target.hp, hp),
            );
            self.sync_army_damage(target.id);
            if self.visual_events.enabled {
                if is_fixed_wing || is_cruise_missile {
                    air_bombard_defender = Some((target.clone(), target.hp, hp));
                } else {
                    let water = self.tile(x, y).terrain.is_water();
                    let trajectory = attacker
                        .kind
                        .has_bombard_effects()
                        .then(|| self.visual_events.next_trajectory(total_damage > 0, water));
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
        }

        let mut building_destroyed = None;
        let mut population_lost = 0;
        // Said over the city once the shot that did it is published.
        let mut citizen_lost_notice = None;
        if let (Some(city), Some(target)) = (&city, &city_target) {
            // A precision strike runs in a second time once in 32.
            let runs = 1 + i32::from(precision && self.rand_below(32) == 0);
            for run in 0..runs {
                let again = (run > 0)
                    .then(|| self.city_by_id(city.id).cloned())
                    .flatten()
                    .map(|city| self.choose_precision_bombard_target(&city));
                let (shots, building) = match again.as_ref().unwrap_or(target) {
                    CityBombardTarget::Unit(_) | CityBombardTarget::Building(None) => break,
                    CityBombardTarget::Population => {
                        (self.bombard_citizen_shots(attacker.kind, x, y, None), None)
                    }
                    &CityBombardTarget::Building(Some(building)) => (
                        self.bombard_fortification_shots(city, attacker.kind, None)
                            .filter(|&(fortification, _)| !precision && fortification == building)
                            .map_or_else(
                                || self.bombard_building_shots(attacker.kind, x, y, None),
                                |(_, shots)| shots,
                            ),
                        Some(building),
                    ),
                };
                if self.bombard_hits(shots) {
                    let loss = self.damage_bombarded_city(&attacker, city, building);
                    if loss.building.is_some() || loss.population > 0 {
                        self.diplomacy.record_war_damage(
                            attacker.owner,
                            city.owner,
                            damage::CITY_BOMBARDED,
                        );
                    }
                    building_destroyed = building_destroyed.or(loss.building);
                    population_lost += loss.population;
                    citizen_lost_notice = loss.notice.or(citizen_lost_notice);
                }
            }
        }

        let mut terrain_damage = Vec::new();
        if !terrain_targets.is_empty() {
            let shots = self.bombard_building_shots(attacker.kind, x, y, None);
            if self.bombard_hits(shots) {
                for &target in &terrain_targets {
                    self.tile_mut(x, y).remove_improvement(target);
                }
                self.record_improvement_loss(attacker.owner, x, y);
                // 0x5c3b82 tests what remains after this hit.
                if attacker.kind.conquests_rule().creates_craters
                    && improvements_hit_first(self.tile(x, y)).is_empty()
                {
                    self.tile_mut(x, y).craters = true;
                }
                terrain_damage = terrain_targets;
            }
        }

        // Shots at units were published above with their defender.
        if self.visual_events.enabled && target.is_none() && !is_fixed_wing && !is_cruise_missile {
            let hit =
                building_destroyed.is_some() || population_lost > 0 || !terrain_damage.is_empty();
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

        if is_cruise_missile {
            self.remove_units_with_cargo_because(
                vec![attacker.id],
                lifecycle::UnitRemoval::Expended,
            );
        } else if let Some(bomber) = self.units.iter_mut().find(|unit| unit.id == attacker.id) {
            // A bombardment is an attack and costs one move.
            bomber.moves_left = (bomber.moves_left - campaign_move_fragments()).max(0);
            bomber.moved = true;
            bomber.attacked = true;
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
            let target_kind = match &city_target {
                Some(CityBombardTarget::Unit(_)) => "city_unit",
                Some(CityBombardTarget::Building(Some(_))) => "city_building",
                Some(CityBombardTarget::Population) => "city_population",
                Some(CityBombardTarget::Building(None)) => "city_empty",
                None if target.is_some() => "field_units",
                None => "terrain",
            };
            let target_owner = city
                .as_ref()
                .map(|c| c.owner)
                .or_else(|| target.as_ref().map(|unit| unit.owner))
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
                units_hit: usize::from(total_damage > 0),
                units_killed: usize::from(killed),
                building_destroyed,
                population_lost,
                terrain_destroyed: terrain_damage.iter().map(|t| t.name()).collect(),
                missile_expended: is_cruise_missile,
            });
        }
        if self.is_viewer(attacker.owner)
            || target
                .as_ref()
                .is_some_and(|unit| self.is_viewer(unit.owner))
        {
            // Civ III's bombardment and bombing run results, ours or theirs.
            let ours = self.is_viewer(attacker.owner);
            let air = attacker.kind.is_aircraft();
            let tag = match (terrain_damage.is_empty(), target.is_none()) {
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
            } else if let Some(target) = &target {
                self.add_event(format!(
                    "A {} dealt {total_damage} damage to {}.",
                    attacker.kind.name(),
                    target.kind.name(),
                ));
            } else if let Some(city) = self.city_at(x, y) {
                self.add_event(format!(
                    "A {} bombarded {}.",
                    attacker.kind.name(),
                    city.name
                ));
            }
            if self.last_notification_id() != before {
                self.in_script_words(tag, &[]);
            }
        }
        MoveResult::Fought
    }
}

/// What a hit on a city took from it.
struct CityLoss {
    building: Option<&'static str>,
    population: i32,
    notice: Option<u64>,
}
