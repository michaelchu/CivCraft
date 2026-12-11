//! AI planning for aircraft missions and refueling.

use crate::rules::engine_rules::ActionId;
use crate::sim::UnitId;
use crate::sim::mobility::aviation::{
    BOMBARD_BLOCKED_BY, bombardable_terrain_improvements, city_bombard_fortification,
    is_air_superiority_unit,
};
use crate::sim::mobility::fuel_paths::FuelPaths;
use crate::sim::normal_paths::{GotoTask, NormalPaths};
use crate::sim::{
    City, EIGHT_WAY_DIRS, MoveResult, Production, Simulation, Unit, UnitKind, UnitOrder,
    combat_win_chance, military_observation,
};

type AircraftAttackPath = (Vec<(i32, i32)>, (i32, i32), f64);
type AircraftBaseRoute = (Vec<(i32, i32)>, (i32, i32));

const NAVAL_BOMBARD_MIN_VALUE: f64 = 4.0;
const NAVAL_SHORE_BOMBARD_MIN_VALUE: f64 = 1.0;
/// Turns a nation stays an observed air threat after it raided or
/// intercepted (`observed_enemy_air_threat`, the danger assessment).
pub(in crate::sim) const OBSERVED_AIR_RAID_TURNS: i32 = 12;
/// Turns an air raid on a city stays unanswered for production advice.
const UNANSWERED_AIR_RAID_TURNS: i32 = 3;

impl Simulation {
    fn aircraft_production_denominator(&self, plane: &Unit) -> i32 {
        // Same owner average the offense advisor memoizes for the pass.
        let cached = self
            .ai
            .advisor_cache
            .memos()
            .average_production(plane.owner);
        let average = cached.unwrap_or_else(|| {
            let mut total = 0;
            let mut count = 0;
            for city in &self.cities {
                if city.owner == plane.owner {
                    total += self.city_forecast(city).shield_surplus();
                    count += 1;
                }
            }
            let average = total / count.max(1);
            if self.ai.advisor_cache.active() {
                self.ai
                    .advisor_cache
                    .memos()
                    .remember_average_production(plane.owner, average);
            }
            average
        });
        let home = plane
            .home_city
            .and_then(|id| self.city_by_id(id))
            .map(|c| self.city_forecast(c).shield_surplus())
            .unwrap_or(1);
        home.max(average).max(1)
    }

    pub(in crate::sim) fn aircraft_target_value(&self, plane: &Unit, x: i32, y: i32) -> f64 {
        let max_output = self.aircraft_production_denominator(plane);
        self.aircraft_target_value_with_output(plane, x, y, max_output)
    }

    fn aircraft_target_value_with_output(
        &self,
        plane: &Unit,
        x: i32,
        y: i32,
        max_output: i32,
    ) -> f64 {
        let (_, war_mask, _) = self.pact_masks(plane.owner);
        let at_war_owner = |other: usize| {
            (other < 64 && ((war_mask >> other) & 1) != 0)
                || (other >= 64 && self.at_war(plane.owner, other))
        };
        if !self.is_ai_controlled(plane.owner) && !self.tile(x, y).known_by[plane.owner]
            || self.any_unit_at(x, y, |u| !at_war_owner(u.owner))
            || self
                .city_at_cached(x, y)
                .is_some_and(|c| !at_war_owner(c.owner))
        {
            return 0.0;
        }
        if plane.id != UnitId::VIRTUAL
            && self
                .city_at_cached(x, y)
                .is_some_and(|city| self.invasion_support(plane.owner, city, plane.id).1 == 0)
        {
            return 0.0;
        }
        let Some(defender) = self
            .best_defender_id(plane, x, y)
            .and_then(|id| self.unit_by_id(id))
        else {
            return 0.0;
        };
        let stats = plane.kind.stats();
        let (win, risk) = if stats.attack == 0 && plane.kind.bombard_strength() > 0 {
            let bombard = f64::from(plane.kind.bombard_strength()) * 10.0;
            let defense = f64::from(
                self.defense_power_against(defender, x, y, plane.kind)
                    .max(1),
            );
            let hit_chance = bombard / (bombard + defense);
            // Bombardment deals non-lethal damage without direct ground retaliation.
            let expected_fraction = (hit_chance * f64::from(plane.kind.bombard_rate().max(1))
                / f64::from(defender.hp.max(1)))
            .min(0.75);
            (expected_fraction, 0.0)
        } else {
            let win = (100.0
                * combat_win_chance(
                    Self::attack_power(plane),
                    plane.hp,
                    self.defense_power_against(defender, x, y, plane.kind),
                    defender.hp,
                ))
            .floor()
                / 100.0;
            let risk = f64::from(stats.cost * stats.hp) / f64::from(plane.hp.max(1));
            (win, risk)
        };
        let mut benefit: i32 = self
            .combat_stack_losses(defender, plane)
            .map(|u| u.kind.stats().cost)
            .sum();
        if benefit == 0 {
            return 0.0;
        }
        if plane.kind.is_missile() {
            benefit -= stats.cost;
        }
        let profit = 17.0 * (f64::from(benefit) * win - risk * (1.0 - win)) - 17.0 + 36.0;
        if profit <= 0.0 {
            return 0.0;
        }
        let eff_attack = stats.attack.max(plane.kind.bombard_strength());
        let balanced = 2 * stats.cost * eff_attack / (eff_attack + stats.defense).max(1);
        profit * (23.0_f64 / 24.0).powi(1 + balanced / max_output)
    }

    /// Count observable enemy fixed-wing air threat pressure against `owner`
    /// without peeking through fog of war: visible hostile aircraft plus
    /// rivals at war (or under a war plan) that launched air raids or air
    /// interceptions against `owner` within the last 12 turns.
    pub(in crate::sim) fn observed_enemy_air_threat(&self, owner: usize) -> usize {
        let relevant_rival = |other: usize| {
            other != owner
                && (self.at_war(owner, other)
                    || self.ai.memory.war_plans.contains_key(&(owner, other)))
        };
        let visible_aircraft = self
            .units
            .iter()
            .filter(|enemy| {
                enemy.kind.is_fixed_wing_aircraft()
                    && relevant_rival(enemy.owner)
                    && self.unit_visible_to(owner, enemy)
            })
            .count();
        let active_raiding_rivals = (0..self.players.len())
            .filter(|&other| {
                relevant_rival(other)
                    && self
                        .ai
                        .memory
                        .air_raid_turn
                        .get(&(owner, other))
                        .is_some_and(|&turn| self.turn - turn <= OBSERVED_AIR_RAID_TURNS)
            })
            .count();
        visible_aircraft + active_raiding_rivals * 2
    }

    /// Estimate the observable air-raid danger to `city` for counter-air
    /// production (`SAM_BATTERY`, `MobileSAM`/`Flak`, and CAP fighters).
    pub(in crate::sim) fn city_air_threat_score(&self, city: &City) -> f64 {
        let global_threat = self.observed_enemy_air_threat(city.owner);
        if global_threat == 0 {
            return 0.0;
        }
        let mut score = 0.0_f64;
        if let Some(&bombed_turn) = self.ai.memory.city_bombed_turn.get(&city.id) {
            let age = (self.turn - bombed_turn).max(0);
            if age <= 10 {
                score += 4.0 - 0.2 * f64::from(age);
            }
        }
        for enemy in &self.units {
            if !enemy.kind.is_fixed_wing_aircraft()
                || enemy.owner == city.owner
                || !(self.at_war(city.owner, enemy.owner)
                    || self
                        .ai
                        .memory
                        .war_plans
                        .contains_key(&(city.owner, enemy.owner)))
                || !self.unit_visible_to(city.owner, enemy)
            {
                continue;
            }
            let dist = self
                .map_wrap
                .step_distance(city.x, city.y, enemy.x, enemy.y);
            if dist <= enemy.kind.operational_range() {
                score += 2.0;
            } else if dist <= enemy.kind.rebase_range() {
                score += 0.75;
            }
        }
        let nearby_raiding_bases = self
            .cities
            .iter()
            .filter(|other| {
                other.owner != city.owner
                    && self.at_war(city.owner, other.owner)
                    && self
                        .ai
                        .memory
                        .air_raid_turn
                        .get(&(city.owner, other.owner))
                        .is_some_and(|&turn| self.turn - turn <= OBSERVED_AIR_RAID_TURNS)
                    && self.tile(other.x, other.y).known_by[city.owner]
                    && self
                        .map_wrap
                        .step_distance(city.x, city.y, other.x, other.y)
                        <= 16
            })
            .count();
        score += (nearby_raiding_bases.min(2) as f64) * 1.75;
        score
    }

    /// A city bombed within the last few turns that has nothing to answer
    /// the raid with: no SAM Battery, no tile AA unit (Mobile SAM, Flak,
    /// AEGIS) and no air-superiority fighter based on it.
    ///
    /// CivCraft policy, not Freeciv. The danger assessment counts aircraft
    /// as Freeciv's `assess_danger` does, and `dai_reevaluate_building`
    /// raises the SAM Battery's building want; but that want is domestic
    /// (at most the domestic maximum, often about 100), and daimilitary.c
    /// lets a defense outrank offensive advice only in severe danger, which
    /// needs a unit that can take the city. Bombers never can, so a bombed
    /// city would keep building attackers or Settlers. This rule lets an
    /// observed, unanswered raid do what severe danger does for counter-air.
    pub(in crate::sim) fn city_under_unanswered_air_attack(&self, city: &City) -> bool {
        let recently_bombed = self
            .ai
            .memory
            .city_bombed_turn
            .get(&city.id)
            .is_some_and(|&turn| self.turn - turn <= UNANSWERED_AIR_RAID_TURNS);
        recently_bombed
            && !city.has_building(crate::rules::Building::SAM_BATTERY)
            && !self.tile_units_ordered(city.x, city.y).any(|unit| {
                unit.owner == city.owner
                    && (unit.kind.air_defense() > 0 || is_air_superiority_unit(unit.kind))
            })
    }

    /// Whether `production` answers air raids: a SAM Battery, a tile AA
    /// unit, or an air-superiority fighter that can fly CAP.
    pub(in crate::sim) fn is_counter_air_production(production: Production) -> bool {
        match production {
            Production::Building(building) => building == crate::rules::Building::SAM_BATTERY,
            Production::Unit(kind) => kind.air_defense() > 0 || is_air_superiority_unit(kind),
        }
    }

    /// Evaluate Civ III counter-air defense production (`SAM_BATTERY` first,
    /// then `MobileSAM` / `Flak` tile AA) when `city` faces an observable
    /// enemy air threat. Returns `None` when no enemy air threat is observed.
    pub(in crate::sim) fn air_defense_production_choice(
        &self,
        city: &City,
    ) -> Option<super::advisors::AiBuildChoice> {
        let threat = self.city_air_threat_score(city);
        if threat <= 0.0 {
            return None;
        }
        let improvements = city
            .buildings
            .iter()
            .filter(|b| b.data().genus == crate::rules::Genus::Improvement)
            .count() as f64;
        let city_importance =
            1.0 + 0.1 * f64::from(city.size.min(16)) + 0.15 * improvements.min(6.0);
        let mut best: Option<super::advisors::AiBuildChoice> = None;

        // 1. City SAM Battery (50% fire chance, 8/(8+D) shootdown, aborts run).
        if !city.has_building(crate::rules::Building::SAM_BATTERY)
            && self
                .building_blocker(city, crate::rules::Building::SAM_BATTERY)
                .is_none()
        {
            let builder_factor = super::ai_traits::builder_building_want_factor();
            let raw_want = (110.0 + threat * 42.0) * city_importance;
            let want = (raw_want * f64::from(builder_factor)).min(480.0);
            best = Some(super::advisors::AiBuildChoice {
                production: Production::Building(crate::rules::Building::SAM_BATTERY),
                want,
            });
        }

        // 2. Tile AA units (Mobile SAM / Flak) when SAM Battery is already
        //    built or unavailable and the city has fewer than 2 AA units.
        let tile_aa_units = self
            .tile_units_ordered(city.x, city.y)
            .filter(|u| u.owner == city.owner && u.kind.air_defense() > 0)
            .count();
        if tile_aa_units < 2 {
            let best_aa_unit = [UnitKind::MobileSAM, UnitKind::Flak]
                .into_iter()
                .find(|&kind| self.unit_buildable(city, kind));
            if let Some(kind) = best_aa_unit {
                let has_sam = city.has_building(crate::rules::Building::SAM_BATTERY);
                let sam_buildable = !has_sam
                    && self
                        .building_blocker(city, crate::rules::Building::SAM_BATTERY)
                        .is_none();
                let aa_scale = if sam_buildable { 0.7 } else { 1.0 };
                let want = ((80.0 + threat * f64::from(kind.air_defense()) * 14.0)
                    * aa_scale
                    * if tile_aa_units == 0 { 1.0 } else { 0.65 })
                .min(340.0);
                if best.is_none_or(|old| want > old.want) {
                    best = Some(super::advisors::AiBuildChoice {
                        production: Production::Unit(kind),
                        want,
                    });
                }
            }
        }
        // A raid the city cannot answer at all outbids every domestic want
        // (Settlers, buildings, wonders cap at the domestic maximum) without
        // becoming a land-defense emergency.
        if let Some(choice) = best.as_mut()
            && self.city_under_unanswered_air_attack(city)
        {
            choice.want = choice
                .want
                .max(super::advisors::DOMESTIC_WANT_MAX + threat * 20.0)
                .min(super::advisors::MILITARY_EMERGENCY_WANT - 1.0);
        }
        best
    }

    pub(in crate::sim) fn aircraft_production_choice(
        &self,
        city: &City,
    ) -> Option<(UnitKind, f64)> {
        let (_, war_mask, _) = self.pact_masks(city.owner);
        let has_war_or_plan = war_mask != 0
            || (0..self.players.len())
                .any(|other| other != city.owner && self.at_war(city.owner, other))
            || self
                .ai
                .memory
                .war_plans
                .keys()
                .any(|&(planner, _)| planner == city.owner);
        if !has_war_or_plan {
            return None;
        }
        let mut best = None;
        let mut best_value = 0.0;
        let mut max_output: Option<i32> = None;
        for kind in UnitKind::all().filter(|kind| kind.fuel_capacity() > 0) {
            // Fuelled aircraft refuel at cities/airbases every turn, so do not
            // reject them for the Air class's field hp_loss_percent.
            if !self.unit_buildable(city, kind) {
                continue;
            }
            let mut plane = self.make_unit(UnitId::VIRTUAL, city.owner, kind, city.x, city.y);
            plane.home_city = Some(city.id);
            plane.set_experience_rank(self.trained_rank(city, kind));
            plane.hp = plane.max_hit_points();
            let output =
                *max_output.get_or_insert_with(|| self.aircraft_production_denominator(&plane));
            let value = if kind.is_fixed_wing_aircraft() {
                self.aircraft_production_value(city, &plane, output)
            } else {
                self.aircraft_attack_path_with_output(&plane, output)
                    .map_or(0.0, |(_, _, v)| v)
            };
            if value > best_value {
                best_value = value;
                best = Some((kind, value));
            }
        }
        best
    }

    /// Score a buildable Civ III fixed-wing aircraft by its bombard mission value
    /// from this city (or reachable forward bases within rebase range) plus CAP
    /// interception value when an observable enemy air threat exists.
    ///
    /// Valuation for Civ III Conquests fixed-wing aircraft.
    fn aircraft_production_value(&self, city: &City, plane: &Unit, max_output: i32) -> f64 {
        let stats = plane.kind.stats();
        let own_cities = self
            .cities
            .iter()
            .filter(|c| c.owner == city.owner)
            .count()
            .max(1);
        let own_fighters = self
            .units
            .iter()
            .filter(|u| u.owner == city.owner && is_air_superiority_unit(u.kind))
            .count();
        let own_bombers = self
            .units
            .iter()
            .filter(|u| {
                u.owner == city.owner
                    && u.kind.is_fixed_wing_aircraft()
                    && !is_air_superiority_unit(u.kind)
            })
            .count();

        let best_local = self.best_bombard_value_from(plane, city.x, city.y);
        let best_forward = if best_local > 0.0 {
            best_local
        } else {
            let rebase_limit = plane.kind.rebase_range();
            self.cities
                .iter()
                .filter(|other| {
                    other.id != city.id
                        && city.owner == other.owner
                        && self
                            .map_wrap
                            .step_distance(city.x, city.y, other.x, other.y)
                            <= rebase_limit
                })
                .map(|other| 0.75 * self.best_bombard_value_from(plane, other.x, other.y))
                .fold(0.0_f64, f64::max)
        };

        // Also allow pre-war buildup against planned war targets' known cities.
        let war_plan_score = if best_forward <= 0.0 {
            let max_reach = plane.kind.operational_range() + plane.kind.rebase_range();
            let has_planned_target = self.cities.iter().any(|other| {
                other.owner != city.owner
                    && self
                        .ai
                        .memory
                        .war_plans
                        .contains_key(&(city.owner, other.owner))
                    && self.tile(other.x, other.y).known_by[city.owner]
                    && self
                        .map_wrap
                        .step_distance(city.x, city.y, other.x, other.y)
                        <= max_reach
            });
            if has_planned_target {
                f64::from(plane.kind.bombard_strength() * plane.kind.bombard_rate()) * 0.25
            } else {
                0.0
            }
        } else {
            0.0
        };

        let is_fighter = is_air_superiority_unit(plane.kind);
        let strike_cap = (own_cities * 2).max(2);
        let bomber_diminishing = if !is_fighter {
            if own_bombers >= strike_cap {
                0.25
            } else {
                1.0 / (1.0 + 0.18 * own_bombers as f64)
            }
        } else {
            1.0 / (1.0 + 0.22 * own_fighters as f64)
        };

        let mut raw_score = (best_forward + war_plan_score) * 28.0 * bomber_diminishing;
        if plane.kind.is_stealth_aircraft() && raw_score > 0.0 {
            raw_score *= 1.2;
        }

        if is_fighter {
            let observed_threat = self.observed_enemy_air_threat(city.owner);
            let desired_fighters = (observed_threat + 1).min(own_cities * 2);
            if observed_threat > 0 && own_fighters < desired_fighters {
                let cap_need = (desired_fighters - own_fighters).min(4) as f64;
                let cap_bonus = (120.0 + cap_need * f64::from(stats.attack.max(1)) * 22.0)
                    * if city.has_building(crate::rules::Building::SAM_BATTERY) {
                        0.85
                    } else {
                        1.0
                    };
                raw_score += cap_bonus;
            }
        }

        if raw_score <= 0.0 {
            return 0.0;
        }
        let eff_attack = stats.attack.max(plane.kind.bombard_strength());
        let balanced = 2 * stats.cost * eff_attack / (eff_attack + stats.defense).max(1);
        raw_score * (23.0_f64 / 24.0).powi(1 + balanced / max_output)
    }

    fn best_bombard_value_from(&self, plane: &Unit, bx: i32, by: i32) -> f64 {
        // Production advice scores the same hypothetical plane from the same
        // forward bases for many cities in one advisor pass.
        if plane.id != UnitId::VIRTUAL || !self.ai.advisor_cache.active() {
            return self.best_bombard_value_from_uncached(plane, bx, by);
        }
        let key = (
            plane.owner,
            plane.kind.index(),
            plane.veteran,
            plane.hp,
            bx,
            by,
        );
        if let Some(value) = self.ai.advisor_cache.memos().bombard_value(key) {
            return value;
        }
        let value = self.best_bombard_value_from_uncached(plane, bx, by);
        self.ai
            .advisor_cache
            .memos()
            .remember_bombard_value(key, value);
        value
    }

    fn best_bombard_value_from_uncached(&self, plane: &Unit, bx: i32, by: i32) -> f64 {
        let range = Self::fixed_wing_bombard_range(plane.kind);
        if range <= 0 {
            return 0.0;
        }
        let mut staged = plane.clone();
        staged.x = bx;
        staged.y = by;
        staged.moves_left = self.unit_move_rate(plane);
        let (_, war_mask, _) = self.pact_masks(plane.owner);
        let mut best = 0.0_f64;
        for (x, y, _) in self.map_wrap.tiles_within_steps(bx, by, range) {
            let hostile_city = self.city_at_cached(x, y).is_some_and(|c| {
                c.owner != plane.owner
                    && ((c.owner < 64 && ((war_mask >> c.owner) & 1) != 0)
                        || (c.owner >= 64 && self.at_war(plane.owner, c.owner)))
            });
            let hostile_unit = self.any_unit_at(x, y, |u| {
                u.owner != plane.owner
                    && ((u.owner < 64 && ((war_mask >> u.owner) & 1) != 0)
                        || (u.owner >= 64 && self.at_war(plane.owner, u.owner)))
            });
            if !hostile_city && !hostile_unit {
                continue;
            }
            if !self.can_bombard_tile(&staged, x, y) {
                continue;
            }
            best = best.max(self.ai_bombard_tile_value(&staged, x, y));
        }
        best
    }

    pub(in crate::sim) fn aircraft_attack_path(&self, plane: &Unit) -> Option<AircraftAttackPath> {
        let max_output = self.aircraft_production_denominator(plane);
        self.aircraft_attack_path_with_output(plane, max_output)
    }

    fn aircraft_attack_path_with_output(
        &self,
        plane: &Unit,
        max_output: i32,
    ) -> Option<AircraftAttackPath> {
        let mut map = FuelPaths::new(self, plane, true)?;
        let (_, war_mask, _) = self.pact_masks(plane.owner);
        let mut best = None;
        let mut best_value = 0.0;
        for (x, y, _) in map.reachable_within(self, plane.moves_left, true, false) {
            if !self.any_unit_at(x, y, |unit| {
                (unit.owner < 64 && ((war_mask >> unit.owner) & 1) != 0)
                    || (unit.owner >= 64 && self.at_war(plane.owner, unit.owner))
            }) {
                continue;
            }
            let value = self.aircraft_target_value_with_output(plane, x, y, max_output);
            if value > best_value {
                best_value = value;
                best = Some((x, y));
            }
        }
        let target = best?;
        Some((map.path(self, target.0, target.1)?, target, best_value))
    }

    pub(in crate::sim) fn aircraft_best_target(&self, plane: &Unit) -> Option<(i32, i32, f64)> {
        if plane.kind.fuel_capacity() > 0 {
            return self
                .aircraft_attack_path(plane)
                .map(|(_, (x, y), value)| (x, y, value));
        }
        let targets: Vec<_> = self
            .units
            .iter()
            .filter(|u| self.at_war(plane.owner, u.owner) && u.transport.is_none())
            .collect();
        let destinations: Vec<_> = targets.iter().map(|u| (u.x, u.y)).collect();
        let route_costs = self.route_costs_to_many_within(plane, &destinations, plane.moves_left);
        targets
            .into_iter()
            .zip(route_costs)
            .filter_map(|(u, cost)| {
                cost?;
                let value = self.aircraft_target_value(plane, u.x, u.y);
                (value > 0.0).then_some((u.x, u.y, value))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
    }

    fn source_unit_can_strike(&self, attacker: &Unit, defender: &Unit) -> bool {
        if (attacker.x, attacker.y) == (defender.x, defender.y) {
            return false;
        }
        let cost = if let Some(mut map) = FuelPaths::new(self, attacker, true) {
            map.movement_cost(self, defender.x, defender.y)
        } else {
            crate::sim::normal_paths::NormalPaths::enemy_map(self, attacker)
                .movement_cost(self, defender.x, defender.y)
        };
        cost.is_some_and(|cost| cost <= attacker.moves_left)
    }

    pub(in crate::sim) fn source_hunter_launch(&mut self, hunter_id: UnitId, primary: UnitId) {
        let Some(hunter) = self.unit_by_id(hunter_id).cloned() else {
            return;
        };
        if !self.units.iter().any(|unit| unit.id == primary) {
            return;
        }
        let missiles: Vec<_> = self
            .cargo_units_ordered(hunter_id)
            .filter(|unit| unit.owner == hunter.owner && unit.kind.is_missile())
            .map(|unit| unit.id)
            .collect();
        for id in missiles {
            let Some(missile) = self.unit_by_id(id).cloned() else {
                continue;
            };
            // Literal daihunter.c: the map describes the HUNTER and its raw
            // move cost is compared with missile MP divided by SINGLE_MOVE.
            let mut map = crate::sim::normal_paths::NormalPaths::enemy_map(self, &hunter);
            let mut target = None;
            // NormalPaths stores costs in movement fragments. Freeciv's
            // `missile->moves_left / SINGLE_MOVE` is therefore already the
            // corresponding fragment budget in CivCraft; do not divide a
            // second time before passing it to reachable_within().
            for (x, y, _) in map.reachable_within(self, missile.moves_left) {
                if self.cities.iter().any(|city| (city.x, city.y) == (x, y))
                    || self.best_defender_id(&hunter, x, y).is_none()
                {
                    continue;
                }
                for victim in self.tile_units_ordered(x, y) {
                    if !self.at_war(hunter.owner, victim.owner) {
                        continue;
                    }
                    if victim.id == primary
                        || victim.kind.stats().attack > hunter.kind.stats().defense
                            && self.source_unit_can_strike(victim, &hunter)
                    {
                        target = Some((x, y));
                        break;
                    }
                }
                if target.is_some() {
                    break;
                }
            }
            if let Some(target) = target {
                let target_owner = self
                    .tile_units_ordered(target.0, target.1)
                    .find(|unit| self.at_war(hunter.owner, unit.owner))
                    .map(|unit| unit.owner);
                let origin = (missile.x, missile.y);
                // Native deboard passes the hunter's id as actor, targeting
                // itself. It is illegal for the supported naval hunters and
                // does not unload the missile; normal GOTO performs departure.
                self.set_goto_order(id, target);
                let result =
                    self.ai_goto_unit(id, target, crate::sim::normal_paths::GotoTask::None);
                if result.alive {
                    let live = self
                        .units
                        .iter()
                        .find(|unit| unit.id == id)
                        .unwrap()
                        .clone();
                    if let Some(primary) = self.unit_by_id(primary)
                        && self
                            .map_wrap
                            .step_distance(live.x, live.y, primary.x, primary.y)
                            == 1
                        && let Some(direction) = EIGHT_WAY_DIRS.iter().position(|&(dx, dy)| {
                            self.map_wrap.eight_way_offset(live.x, live.y, dx, dy)
                                == Some((primary.x, primary.y))
                        })
                    {
                        self.try_move_unit(id, direction);
                    }
                }
                if self.trace.wants::<military_observation::AirMissionEvent>() {
                    let spent_or_moved = self.unit_by_id(id).is_none_or(|unit| {
                        (unit.x, unit.y) != origin || unit.moves_left < missile.moves_left
                    });
                    self.trace_air_mission(military_observation::AirMissionEvent {
                        to: Some(target),
                        target_owner,
                        succeeded: spent_or_moved,
                        ..military_observation::AirMissionEvent::from_parts(
                            missile.owner,
                            id,
                            missile.kind,
                            "missile_launch",
                            origin,
                        )
                    });
                }
                if !self.units.iter().any(|unit| unit.id == primary) {
                    return;
                }
            }
        }
    }

    pub(in crate::sim) fn aircraft_repair_gain(&self, plane: &Unit, x: i32, y: i32) -> i32 {
        self.stationary_unit_hp_recovery_at(plane, x, y)
    }

    pub(in crate::sim) fn aircraft_regen_turns(&self, plane: &Unit, x: i32, y: i32) -> i32 {
        let lost = plane.max_hit_points() - plane.hp;
        if lost <= 0 {
            return 0;
        }
        let gain = self.aircraft_repair_gain(plane, x, y);
        if gain <= 0 { i32::MAX } else { 1 + lost / gain }
    }

    pub(in crate::sim) fn aircraft_city_needs_defender(
        &self,
        plane: &Unit,
        x: i32,
        y: i32,
        current: bool,
    ) -> bool {
        let Some(city) = self.city_at(x, y) else {
            return false;
        };
        // daimilitary.c:grave_danger counts occupiers arriving within one
        // turn (including transports carrying occupation-capable units).
        let danger = self.city_grave_danger(city);
        let defenders = self
            .units
            .iter()
            .filter(|u| (u.x, u.y) == (x, y) && (!current || u.id != plane.id))
            .count();
        danger > defenders * 2
    }

    pub(in crate::sim) fn aircraft_refuel_route(
        &self,
        plane: &Unit,
        bases: &[(i32, i32)],
    ) -> Option<AircraftBaseRoute> {
        let mut map = FuelPaths::new(self, plane, true)?;
        let mut best = None;
        let mut best_regen = i32::MAX;
        for (x, y, _) in map.reachable_within(self, plane.moves_left, false, true) {
            if !bases.contains(&(x, y)) {
                continue;
            }
            let turns = self.aircraft_regen_turns(plane, x, y);
            if plane.hp >= plane.max_hit_points() || turns <= 0 {
                best = Some((x, y));
                break;
            }
            if turns < best_regen {
                best_regen = turns;
                best = Some((x, y));
            }
        }
        let destination = best?;
        Some((map.path(self, destination.0, destination.1)?, destination))
    }

    /// Rebase a strike aircraft to a refueling site from which it can bombard
    /// a valuable hostile target, then use the normal bombard selector there.
    pub(in crate::sim) fn aircraft_bombard_base_route(
        &self,
        plane: &Unit,
        bases: &[(i32, i32)],
    ) -> Option<AircraftBaseRoute> {
        let mut map = FuelPaths::new(self, plane, true)?;
        let mut best: Option<(f64, i32, (i32, i32))> = None;
        for &(x, y) in bases {
            let Some(cost) = map.movement_cost(self, x, y) else {
                continue;
            };
            let carrier = self.units.iter().find(|ship| {
                (ship.x, ship.y) == (x, y) && self.carrier_refuels(ship, plane.owner, plane.kind)
            });
            let mut staged = plane.clone();
            staged.x = x;
            staged.y = y;
            staged.transport = carrier.map(|ship| ship.id);
            staged.moves_left = self.unit_move_rate(plane);
            let value = self
                .map_wrap
                .tiles_within_steps(x, y, Self::fixed_wing_bombard_range(plane.kind))
                .into_iter()
                .filter(|&(tx, ty, _)| self.can_bombard_tile(&staged, tx, ty))
                .map(|(tx, ty, _)| self.ai_bombard_tile_value(&staged, tx, ty))
                .fold(0.0_f64, f64::max);
            if value <= 0.0 {
                continue;
            }
            let score = value / (1.0 + f64::from(cost) / f64::from(self.unit_move_rate(plane)));
            if best
                .is_none_or(|(old, old_cost, _)| score > old || (score == old && cost < old_cost))
            {
                best = Some((score, cost, (x, y)));
            }
        }
        let (_, _, destination) = best?;
        Some((map.path(self, destination.0, destination.1)?, destination))
    }

    pub(in crate::sim) fn strategic_airbase(
        &self,
        plane: &Unit,
        bases: &[(i32, i32)],
    ) -> Option<AircraftBaseRoute> {
        let lost = plane.max_hit_points() - plane.hp;
        let gain = self.aircraft_repair_gain(plane, plane.x, plane.y);
        let mut minimum_regen = i32::MAX;
        if lost > 0 && gain > 0 {
            let remaining = lost - if plane.moved { 0 } else { gain };
            if remaining <= 0 {
                return None;
            }
            minimum_regen = 1 + remaining / gain;
        }
        let mut defend = self.aircraft_city_needs_defender(plane, plane.x, plane.y, true);
        if defend && (lost <= 0 || minimum_regen <= 1) {
            return None;
        }
        let mut virtual_plane = plane.clone();
        virtual_plane.id = UnitId::VIRTUAL;
        virtual_plane.moves_left = self.unit_move_rate(plane);
        let mut worth = if defend {
            0.0
        } else {
            self.aircraft_best_target(&virtual_plane)
                .map_or(0.0, |t| t.2)
        };
        let mut map = FuelPaths::new(self, plane, true)?;
        let mut best = None;
        for (x, y, _) in map.reachable_within(self, plane.moves_left, true, false) {
            if !bases.contains(&(x, y)) {
                continue;
            }
            let mut faster = false;
            if lost > 0 {
                let turns = self.aircraft_regen_turns(plane, x, y);
                if turns > minimum_regen {
                    continue;
                }
                if turns < minimum_regen {
                    minimum_regen = turns;
                    best = Some((x, y));
                    worth = 0.0;
                    faster = true;
                }
            }
            if self.aircraft_city_needs_defender(plane, x, y, false) {
                if lost <= 0 {
                    best = Some((x, y));
                    break;
                }
                if !defend {
                    best = Some((x, y));
                    defend = true;
                }
                continue;
            } else if defend {
                if faster {
                    defend = false;
                } else {
                    continue;
                }
            }
            (virtual_plane.x, virtual_plane.y) = (x, y);
            let value = self
                .aircraft_best_target(&virtual_plane)
                .map_or(0.0, |t| t.2);
            if value > worth {
                worth = value;
                best = Some((x, y));
            }
        }
        let (x, y) = best?;
        Some((map.path(self, x, y)?, (x, y)))
    }

    pub(in crate::sim) fn run_ai_strike_aircraft(&mut self, aircraft: &Unit) {
        if aircraft.kind.is_fixed_wing_aircraft() {
            self.run_ai_aircraft(aircraft);
            return;
        }
        if matches!(aircraft.order, Some(UnitOrder::AirSuperiority { .. })) {
            return;
        }
        let position = (aircraft.x, aircraft.y);
        let on_base = self.refuel_site(aircraft.owner, aircraft.kind, position.0, position.1)
            || self.aboard_refueling_transport(aircraft);
        if on_base && self.run_ai_bombard(aircraft) {
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent::new(
                    aircraft, "bombard", position,
                ));
            }
            return;
        }
        if on_base && aircraft.fuel < aircraft.kind.fuel_capacity() {
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent::new(
                    aircraft,
                    "refuel_wait",
                    position,
                ));
            }
            return;
        }
        let attack = on_base
            .then(|| self.aircraft_attack_path(aircraft))
            .flatten();
        if on_base && attack.is_none() && self.ai_assign_air_superiority(aircraft) {
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent {
                    to: Some(position),
                    ..military_observation::AirMissionEvent::new(
                        aircraft,
                        "air_superiority",
                        position,
                    )
                });
            }
            return;
        }
        let static_sites = self.ai.planning.airfields(&self.tiles, self.map_wrap);
        let mut bases: Vec<_> = self
            .cities
            .iter()
            .filter(|c| self.refuel_city_at(aircraft.owner, c.x, c.y))
            .map(|c| (c.x, c.y))
            .chain(
                static_sites
                    .iter()
                    .copied()
                    .filter(|&(x, y)| self.refuel_site(aircraft.owner, aircraft.kind, x, y)),
            )
            .filter(|&(x, y)| !self.any_unit_at(x, y, |u| aircraft.owner != u.owner))
            .collect();
        drop(static_sites);
        bases.sort_unstable_by_key(|&(x, y)| self.map_wrap.index(x, y));
        bases.dedup();
        let decks: Vec<_> = self
            .units
            .iter()
            .filter(|ship| {
                self.carrier_refuels(ship, aircraft.owner, aircraft.kind)
                    && (aircraft.transport == Some(ship.id)
                        || self.cargo_count(ship.id) < ship.kind.transport_capacity())
            })
            .map(|ship| ((ship.x, ship.y), ship.id))
            .collect();
        for &(tile, _) in &decks {
            if !bases.contains(&tile) {
                bases.push(tile);
            }
        }
        let before = aircraft.moves_left;
        let (mission_kind, route) = if on_base {
            if let Some((path, target, _)) = attack {
                ("air_strike", Some((path, target)))
            } else if let Some(route) = self.aircraft_bombard_base_route(aircraft, &bases) {
                ("rebase_bombard", Some(route))
            } else if let Some(route) = self.strategic_airbase(aircraft, &bases) {
                ("rebase_strategic", Some(route))
            } else {
                ("idle_on_base", None)
            }
        } else {
            let old_goal = self
                .goto_orders
                .get(aircraft.id)
                .filter(|goal| *goal != position && bases.contains(goal));
            let route = old_goal
                .and_then(|goal| {
                    let mut map = FuelPaths::new(self, aircraft, true)?;
                    Some((map.path(self, goal.0, goal.1)?, goal))
                })
                .or_else(|| self.aircraft_refuel_route(aircraft, &bases));
            ("refuel_return", route)
        };
        if let Some((path, destination)) = route {
            let target_owner = (mission_kind == "air_strike")
                .then(|| {
                    self.tile_units_ordered(destination.0, destination.1)
                        .find(|u| self.at_war(aircraft.owner, u.owner))
                        .map(|u| u.owner)
                })
                .flatten();
            if bases.contains(&destination) {
                self.set_goto_order(aircraft.id, destination);
            }
            let movement = self.follow_source_ai_path(aircraft.id, path);
            if movement.at_goal {
                self.cancel_goto_order(aircraft.id);
            }
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent {
                    to: Some(destination),
                    target_owner,
                    succeeded: movement.at_goal
                        || self
                            .unit_by_id(aircraft.id)
                            .is_none_or(|live| live.moves_left != before),
                    ..military_observation::AirMissionEvent::new(aircraft, mission_kind, position)
                });
            }
            if let Some(live) = self
                .units
                .iter()
                .find(|unit| unit.id == aircraft.id)
                .cloned()
                && live.moves_left > 0
                && live.moves_left != before
            {
                self.run_ai_strike_aircraft(&live);
            }
        } else if self.trace.wants::<military_observation::AirMissionEvent>() {
            self.trace_air_mission(military_observation::AirMissionEvent {
                succeeded: false,
                ..military_observation::AirMissionEvent::new(aircraft, mission_kind, position)
            });
        }
    }

    /// Drives Civ III Conquests fixed-wing aircraft missions.
    fn run_ai_aircraft(&mut self, aircraft: &Unit) {
        let position = (aircraft.x, aircraft.y);
        let on_base = self.aircraft_on_base(aircraft);
        let at_war_any = (0..self.players.len())
            .any(|other| other != aircraft.owner && self.at_war(aircraft.owner, other));

        if !at_war_any {
            if matches!(aircraft.order, Some(UnitOrder::AirSuperiority { .. })) {
                self.cancel_unit_order(aircraft.id);
            }
            if on_base && aircraft.moves_left > 0 && aircraft.hp < aircraft.max_hit_points() {
                self.ai_rebase_aircraft(aircraft, false);
            }
            return;
        }

        if matches!(aircraft.order, Some(UnitOrder::AirSuperiority { .. })) {
            if on_base && self.ai_base_needs_cap(aircraft.owner, position) {
                return;
            }
            self.cancel_unit_order(aircraft.id);
        }

        if !on_base || aircraft.moves_left <= 0 {
            return;
        }

        // 1. Assign Air Superiority (CAP) on fighters defending threatened bases
        //    when enemies at war possess fixed-wing aircraft.
        if self.ai_assign_air_superiority(aircraft) {
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent {
                    to: Some(position),
                    ..military_observation::AirMissionEvent::new(
                        aircraft,
                        "air_superiority",
                        position,
                    )
                });
            }
            return;
        }

        // 2. Bombard / Precision Bomb the best enemy target in operational range.
        if self.run_ai_bombard(aircraft) {
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent::new(
                    aircraft, "bombard", position,
                ));
            }
            return;
        }

        // 3. Rebase (within 3 * operational_range) to a forward base that puts
        //    valuable enemy targets in range, needs CAP, or repairs faster.
        if self.ai_rebase_aircraft(aircraft, true) {
            return;
        }

        // 4. Recon unexplored or fogged enemy territory within operational range.
        if self.ai_recon_aircraft(aircraft) {
            return;
        }

        if self.trace.wants::<military_observation::AirMissionEvent>() {
            self.trace_air_mission(military_observation::AirMissionEvent {
                succeeded: false,
                ..military_observation::AirMissionEvent::new(aircraft, "idle_on_base", position)
            });
        }
    }

    fn ai_base_needs_cap(&self, owner: usize, position: (i32, i32)) -> bool {
        if self.observed_enemy_air_threat(owner) == 0 {
            return false;
        }
        let recently_bombed = self.city_at(position.0, position.1).is_some_and(|city| {
            self.ai
                .memory
                .city_bombed_turn
                .get(&city.id)
                .is_some_and(|&turn| self.turn - turn <= 10)
        });
        // Threat radius covers Bomber/Stealth Bomber operational range (10-16).
        let near_enemy_city = self.cities.iter().any(|city| {
            city.owner != owner
                && self.at_war(owner, city.owner)
                && self.tile(city.x, city.y).known_by[owner]
                && self
                    .map_wrap
                    .step_distance(position.0, position.1, city.x, city.y)
                    <= 16
        });
        let near_visible_enemy_air = self.units.iter().any(|enemy| {
            enemy.kind.is_fixed_wing_aircraft()
                && self.at_war(owner, enemy.owner)
                && self.unit_visible_to(owner, enemy)
                && self
                    .map_wrap
                    .step_distance(position.0, position.1, enemy.x, enemy.y)
                    <= enemy.kind.operational_range()
        });
        recently_bombed || near_enemy_city || near_visible_enemy_air
    }

    /// Civ III Conquests rebase mission.
    fn ai_rebase_aircraft(&mut self, aircraft: &Unit, at_war: bool) -> bool {
        let bases = self.rebaseable_bases_in_range(aircraft.unit_id());
        if bases.is_empty() {
            return false;
        }
        let current_regen = self.aircraft_regen_turns(aircraft, aircraft.x, aircraft.y);
        let damaged = aircraft.hp < aircraft.max_hit_points();
        if damaged && current_regen <= 1 {
            return false;
        }
        let is_fighter = is_air_superiority_unit(aircraft.kind);
        let current_value = if at_war {
            self.best_bombard_value_from(aircraft, aircraft.x, aircraft.y)
        } else {
            0.0
        };
        let nearest_enemy_city = |x: i32, y: i32| {
            self.cities
                .iter()
                .filter(|c| {
                    c.owner != aircraft.owner
                        && self.at_war(aircraft.owner, c.owner)
                        && self.tile(c.x, c.y).known_by[aircraft.owner]
                })
                .map(|c| self.map_wrap.step_distance(x, y, c.x, c.y))
                .min()
        };
        let current_enemy_dist = nearest_enemy_city(aircraft.x, aircraft.y);

        let mut best: Option<(f64, i32, (i32, i32))> = None;
        for (bx, by) in bases {
            let mut score = 0.0;
            if damaged {
                let turns = self.aircraft_regen_turns(aircraft, bx, by);
                if turns < current_regen {
                    score += f64::from((current_regen - turns).min(5)) * 10.0;
                }
            }
            if at_war {
                let bombard_val = self.best_bombard_value_from(aircraft, bx, by);
                if (current_value <= 0.0 && bombard_val > 0.0) || bombard_val > current_value + 0.5
                {
                    score += bombard_val;
                }
                if is_fighter && self.ai_base_needs_cap(aircraft.owner, (bx, by)) {
                    let cap_there = self
                        .tile_units_ordered(bx, by)
                        .filter(|u| {
                            u.owner == aircraft.owner
                                && matches!(u.order, Some(UnitOrder::AirSuperiority { .. }))
                        })
                        .count();
                    if cap_there == 0 {
                        score += 12.0;
                    }
                }
                if score <= 0.0
                    && current_value <= 0.0
                    && let (Some(cur_d), Some(new_d)) =
                        (current_enemy_dist, nearest_enemy_city(bx, by))
                    && new_d + 2 < cur_d
                {
                    score += f64::from(cur_d - new_d) * 0.5;
                }
            }
            if score <= 0.0 {
                continue;
            }
            let dist = self.map_wrap.step_distance(aircraft.x, aircraft.y, bx, by);
            if best.is_none_or(|(old_score, old_dist, _)| {
                score > old_score || (score == old_score && dist < old_dist)
            }) {
                best = Some((score, dist, (bx, by)));
            }
        }
        let Some((_, _, (bx, by))) = best else {
            return false;
        };
        self.rebase_aircraft(aircraft.id, bx, by)
    }

    /// Civ III Conquests recon mission.
    fn ai_recon_aircraft(&mut self, aircraft: &Unit) -> bool {
        if !self.can_begin_recon(aircraft) {
            return false;
        }
        let range = aircraft.kind.operational_range();
        let enemy_cities: Vec<(i32, i32)> = self
            .cities
            .iter()
            .filter(|c| {
                c.owner != aircraft.owner
                    && self.at_war(aircraft.owner, c.owner)
                    && self.tile(c.x, c.y).known_by[aircraft.owner]
            })
            .map(|c| (c.x, c.y))
            .collect();
        // Nothing moves while candidates are scored, so build the observer's
        // sight map once instead of scanning every unit and city per tile.
        let main_sight = self.observer_sight_layers(aircraft.owner).0;
        let mut best: Option<(i32, i32, (i32, i32))> = None;
        for (x, y, dist) in self
            .map_wrap
            .tiles_within_steps(aircraft.x, aircraft.y, range)
        {
            if dist == 0 {
                continue;
            }
            let mut score = 0_i32;
            for (tx, ty, _) in self.map_wrap.tiles_within_steps(x, y, 1) {
                let tile = self.tile(tx, ty);
                if !tile.known_by[aircraft.owner] {
                    score += 3;
                } else if !main_sight[self.map_wrap.index(tx, ty)] {
                    let enemy_owned = tile.owner.is_some_and(|owner| {
                        owner != aircraft.owner && self.at_war(aircraft.owner, owner)
                    });
                    let near_enemy_city = enemy_cities
                        .iter()
                        .any(|&(cx, cy)| self.map_wrap.step_distance(tx, ty, cx, cy) <= 3);
                    if enemy_owned || near_enemy_city {
                        score += 2;
                    }
                }
            }
            if score == 0 {
                continue;
            }
            if best.is_none_or(|(old_score, old_dist, _)| {
                score > old_score || (score == old_score && dist < old_dist)
            }) {
                best = Some((score, dist, (x, y)));
            }
        }
        let Some((_, _, (rx, ry))) = best else {
            return false;
        };
        self.recon_aircraft(aircraft.id, rx, ry)
    }

    fn ai_assign_air_superiority(&mut self, aircraft: &Unit) -> bool {
        if !self.is_ai_controlled(aircraft.owner) || !self.can_set_air_superiority(aircraft) {
            return false;
        }
        if !self.ai_base_needs_cap(aircraft.owner, (aircraft.x, aircraft.y)) {
            return false;
        }
        // Keep roughly half of fighters at a threatened base on Air Superiority
        // (at least 1), leaving others free for bombard/recon/rebase sorties.
        let total_fighters = self
            .tile_units_ordered(aircraft.x, aircraft.y)
            .filter(|u| u.owner == aircraft.owner && is_air_superiority_unit(u.kind))
            .count();
        let cap_fighters = self
            .tile_units_ordered(aircraft.x, aircraft.y)
            .filter(|u| {
                u.owner == aircraft.owner
                    && is_air_superiority_unit(u.kind)
                    && matches!(u.order, Some(UnitOrder::AirSuperiority { .. }))
            })
            .count();
        let desired_cap = total_fighters.div_ceil(2).max(1);
        cap_fighters < desired_cap && self.start_air_superiority(aircraft.id)
    }
}

impl Simulation {
    fn ai_bombard_preempted_by_priority_action(&self, actor: &Unit, x: i32, y: i32) -> bool {
        [ActionId::CaptureUnits, ActionId::CollectRansom]
            .into_iter()
            .any(|action| {
                self.tile_units_ordered(x, y).any(|target| {
                    self.unit_visible_to(actor.owner, target)
                        && self
                            .action_available_for_unit_against_unit(actor, action, target)
                            .is_ok_and(|available| available)
                })
            })
    }

    /// Freeciv's dai_unit_attack selects Bombard after capture/ransom when
    /// evaluating a reachable attack tile. Civ III bombard ranges exceed the
    /// adjacent C2C3 action range, so scan the unit's legal firing radius
    /// before its normal movement/guard task consumes the turn.
    pub(in crate::sim) fn run_ai_bombard(&mut self, unit: &Unit) -> bool {
        if !self.is_ai_controlled(unit.owner) || !self.can_begin_bombard(unit) {
            return false;
        }
        let (_, war_mask, _) = self.pact_masks(unit.owner);
        if war_mask == 0
            && !(0..self.players.len())
                .any(|other| other != unit.owner && self.at_war(unit.owner, other))
        {
            return false;
        }
        let range = Self::fixed_wing_bombard_range(unit.kind);
        let mut best: Option<(f64, i32, i32)> = None;
        for (x, y, _) in self.map_wrap.tiles_within_steps(unit.x, unit.y, range) {
            let tile_owner_war = self.tile(x, y).owner.is_some_and(|owner| {
                owner != unit.owner
                    && ((owner < 64 && ((war_mask >> owner) & 1) != 0)
                        || (owner >= 64 && self.at_war(unit.owner, owner)))
            });
            let city_war = self.city_at_cached(x, y).is_some_and(|city| {
                city.owner != unit.owner
                    && ((city.owner < 64 && ((war_mask >> city.owner) & 1) != 0)
                        || (city.owner >= 64 && self.at_war(unit.owner, city.owner)))
            });
            let unit_war = self.any_unit_at(x, y, |other| {
                other.owner != unit.owner
                    && ((other.owner < 64 && ((war_mask >> other.owner) & 1) != 0)
                        || (other.owner >= 64 && self.at_war(unit.owner, other.owner)))
            });
            if !tile_owner_war && !city_war && !unit_war {
                continue;
            }
            if !self.can_bombard_tile(unit, x, y)
                || self.ai_bombard_preempted_by_priority_action(unit, x, y)
            {
                continue;
            }
            let value = self.ai_bombard_tile_value(unit, x, y);
            if value <= 0.0 {
                continue;
            }
            let better = best.is_none_or(|(best_val, best_x, best_y)| {
                value
                    .total_cmp(&best_val)
                    .then_with(|| best_y.cmp(&y))
                    .then_with(|| best_x.cmp(&x))
                    .is_gt()
            });
            if better {
                best = Some((value, x, y));
            }
        }
        let Some((_, x, y)) = best else {
            return false;
        };
        if self.can_precision_bomb(unit)
            && self.city_at(x, y).is_some()
            && self.city_at(x, y).is_some_and(|city| {
                city.buildings
                    .iter()
                    .any(|b| b.data().genus == crate::rules::Genus::Improvement)
            })
        {
            return matches!(
                self.try_precision_bombard(unit.id, x, y),
                MoveResult::Fought
            );
        }
        matches!(self.try_ranged_bombard(unit.id, x, y), MoveResult::Fought)
    }

    /// Move conventional bombarders toward a legal firing position when no
    /// current shot is available. Re-evaluate the visible targets each turn;
    /// this deliberately does not turn an aircraft into a ground-style
    /// artillery unit.
    pub(in crate::sim) fn run_ai_bombard_approach(&mut self, unit: &Unit) -> bool {
        if !self.is_ai_controlled(unit.owner)
            || unit.kind.fuel_capacity() > 0
            || !self.can_begin_bombard(unit)
            || !(0..self.players.len())
                .any(|other| other != unit.owner && self.at_war(unit.owner, other))
        {
            return false;
        }
        let blocked_by = BOMBARD_BLOCKED_BY;
        let range = Self::fixed_wing_bombard_range(unit.kind);
        let coordinated_city = self
            .coordinated_war_objective(unit.owner)
            .and_then(|obj| self.city_by_id(obj.city))
            .filter(|city| {
                city.owner != unit.owner
                    && self.at_war(unit.owner, city.owner)
                    && self.tile(city.x, city.y).known_by[unit.owner]
            })
            .map(|city| (city.x, city.y));
        let mut target_tiles = std::collections::BTreeSet::new();
        for city in self.cities.iter().filter(|city| {
            city.owner != unit.owner
                && self.at_war(unit.owner, city.owner)
                && self.tile(city.x, city.y).known_by[unit.owner]
        }) {
            target_tiles.insert((city.x, city.y));
        }
        if let Some(pos) = coordinated_city {
            target_tiles.clear();
            target_tiles.insert(pos);
        }
        for target in self.units.iter().filter(|target| {
            target.owner != unit.owner
                && self.at_war(unit.owner, target.owner)
                && target.transport.is_none()
                && self.unit_visible_to(unit.owner, target)
        }) {
            target_tiles.insert((target.x, target.y));
        }
        for (index, _) in self.tiles.iter().enumerate().filter(|(_, tile)| {
            tile.owner
                .is_some_and(|owner| owner != unit.owner && self.at_war(unit.owner, owner))
                && tile.known_by[unit.owner]
        }) {
            let (x, y) = (
                index as i32 % self.map_wrap.width(),
                index as i32 / self.map_wrap.width(),
            );
            if !bombardable_terrain_improvements(self, x, y).is_empty() {
                target_tiles.insert((x, y));
            }
        }
        if target_tiles.is_empty() {
            return false;
        }

        // Pre-filter and score each target tile once: both target availability
        // and tile value are independent of the firing position (px, py).
        // Sorting by value descending enables exact branch-and-bound pruning.
        let connectivity = self.movement_connectivity(unit.owner);
        let mut scored_targets = Vec::with_capacity(target_tiles.len());
        for (tx, ty) in target_tiles {
            let has_reachable_firing_component = self
                .map_wrap
                .tiles_within_steps(tx, ty, range)
                .into_iter()
                .any(|(px, py, distance)| {
                    distance > 0
                        && (px, py) != (unit.x, unit.y)
                        && self.tile(px, py).known_by[unit.owner]
                        && connectivity.can_directly_reach_tile(
                            self,
                            unit.kind,
                            (unit.x, unit.y),
                            (px, py),
                            false,
                        )
                });
            if !has_reachable_firing_component {
                continue;
            }
            if !self.bombard_action_available_at_tile(unit, tx, ty) {
                continue;
            }
            let value = self.ai_bombard_tile_value(unit, tx, ty);
            if value <= 0.0 {
                continue;
            }
            let has_visible_units = self
                .tile_units_ordered(tx, ty)
                .any(|target| self.unit_visible_to(unit.owner, target));
            scored_targets.push((value, (tx, ty), has_visible_units));
        }
        if scored_targets.is_empty() {
            return false;
        }
        scored_targets.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        // Tie-break exact (score, cost) matches identically to BTreeSet + tiles_within_steps order.
        type ScoredFiringPosition = (f64, i32, (i32, i32), usize, (i32, i32));
        let mut best: Option<ScoredFiringPosition> = None;
        let mut maps = None;
        let move_rate = f64::from(self.unit_move_rate(unit));
        let mut firing_unit = unit.clone();
        for (value, (tx, ty), has_visible_units) in scored_targets {
            if let Some((best_score, _, _, _, _)) = best
                && value < best_score
            {
                break;
            }
            let max_cost = if let Some((best_score, _, _, _, _)) = best {
                let bound = ((value / best_score - 1.0) * move_rate).ceil();
                if bound < 0.0 {
                    continue;
                }
                (bound as i32).saturating_add(1)
            } else {
                i32::MAX
            };
            for (radius_idx, (px, py, distance)) in self
                .map_wrap
                .tiles_within_steps(tx, ty, range)
                .into_iter()
                .enumerate()
            {
                if distance == 0
                    || (px, py) == (unit.x, unit.y)
                    || !self.tile(px, py).known_by[unit.owner]
                    || !connectivity.can_directly_reach_tile(
                        self,
                        unit.kind,
                        (unit.x, unit.y),
                        (px, py),
                        false,
                    )
                    || self
                        .city_at(px, py)
                        .is_some_and(|city| city.owner != unit.owner)
                    || self
                        .tile_units_ordered(px, py)
                        .any(|other| other.id != unit.id && self.at_war(unit.owner, other.owner))
                {
                    continue;
                }
                // Check reachability within the current branch-and-bound cost
                // limit before running Freeciv action-enabler checks.
                let (known, routes) = maps.get_or_insert_with(|| {
                    self.trace.count_operation("bombard.shared_map_pairs", 1);
                    (
                        NormalPaths::goto_sanity_map(self, unit),
                        NormalPaths::goto_map(self, unit, GotoTask::Attack),
                    )
                });
                self.trace
                    .count_operation("bombard.candidate_route_queries", 1);
                let Some(cost) = routes.movement_cost_within(self, px, py, max_cost) else {
                    continue;
                };
                let score = value / (1.0 + f64::from(cost) / move_rate);
                if let Some((best_score, best_cost, best_target, best_radius_idx, _)) = best
                    && (score < best_score
                        || (score == best_score
                            && (cost > best_cost
                                || (cost == best_cost
                                    && ((tx, ty) > best_target
                                        || ((tx, ty) == best_target
                                            && radius_idx >= best_radius_idx))))))
                {
                    continue;
                }
                if known.movement_cost(self, px, py).is_none() {
                    continue;
                }
                if has_visible_units {
                    (firing_unit.x, firing_unit.y) = (px, py);
                    if self.bombard_blocked_by_action(&firing_unit, tx, ty, blocked_by)
                        || self.ai_bombard_preempted_by_priority_action(&firing_unit, tx, ty)
                    {
                        continue;
                    }
                }
                best = Some((score, cost, (tx, ty), radius_idx, (px, py)));
            }
        }
        let (Some((_, _, _, _, (px, py))), Some((_, mut routes))) = (best, maps) else {
            return false;
        };
        routes
            .path(self, px, py)
            .is_some_and(|(path, _)| self.follow_source_ai_path(unit.id, path).moved)
    }

    /// The bombard attack strength and shot count the AI expects `attacker`
    /// to bring against (x, y).
    pub(in crate::sim) fn ai_bombard_attack_and_rate(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
    ) -> (i32, i32) {
        let attack = self.attack_power_against_with_base_for_action(
            attacker,
            x,
            y,
            attacker.kind.bombard_strength(),
            ActionId::Bombard,
        );
        let rate = if crate::sim::combat_rules::selected().damage_reduces_bombard_rate
            && attacker.kind.bombard_rate() > 0
        {
            (attacker.kind.bombard_rate() * attacker.hp / attacker.max_hit_points()).max(1)
        } else {
            attacker.kind.bombard_rate()
        };
        (attack, rate)
    }

    pub(in crate::sim) fn ai_bombard_tile_value(&self, attacker: &Unit, x: i32, y: i32) -> f64 {
        let hostile_city = self
            .city_at(x, y)
            .filter(|city| city.owner != attacker.owner && self.at_war(attacker.owner, city.owner));
        let mut attack_and_rate = None;
        let mut land_support = None;
        let mut supported_shore_fire = || {
            !attacker.kind.is_naval()
                || *land_support.get_or_insert_with(|| {
                    let continents = self.continent_labels();
                    let continent = continents[self.map_wrap.index(x, y)];
                    continent != 0
                        && self
                            .map_wrap
                            .tiles_within_steps(x, y, 2)
                            .into_iter()
                            .filter(|&(nx, ny, _)| {
                                continents[self.map_wrap.index(nx, ny)] == continent
                            })
                            .any(|(nx, ny, _)| {
                                self.tile_units_ordered(nx, ny).any(|unit| {
                                    unit.owner == attacker.owner
                                        && unit.transport.is_none()
                                        && Self::can_join_ground_offensive(unit.kind)
                                })
                            })
                })
        };
        let mut unit_targets = 0;
        let mut value = 0.0;
        for target in self.tile_units_ordered(x, y).filter(|target| {
            target.owner != attacker.owner
                && self.at_war(attacker.owner, target.owner)
                && target.transport.is_none()
                && self.unit_visible_to(attacker.owner, target)
                && self.combat_target_reachable(attacker.kind, target.kind, x, y)
        }) {
            unit_targets += 1;
            let lethal = attacker.kind.has_lethal_bombard_against(target.kind);
            let damage_cap = (target.hp - i32::from(!lethal)).max(0);
            if damage_cap == 0 || (!target.kind.is_naval() && !lethal && !supported_shore_fire()) {
                continue;
            }
            let (attack, rate) = *attack_and_rate
                .get_or_insert_with(|| self.ai_bombard_attack_and_rate(attacker, x, y));
            let defense = self.defense_power_against(target, x, y, attacker.kind);
            if attack + defense <= 0 {
                continue;
            }
            let expected_damage = (f64::from(attack) / f64::from(attack + defense)
                * f64::from(rate))
            .min(f64::from(damage_cap));
            let lethal_bonus = if lethal && expected_damage >= f64::from(target.hp) {
                f64::from(target.kind.stats().cost) * 0.5
            } else {
                0.0
            };
            let priority_mult = if target.kind == UnitKind::Army {
                1.4
            } else {
                1.0
            };
            value += priority_mult
                * ((f64::from(target.kind.stats().cost) + 1.0) * expected_damage
                    / f64::from(target.hp.max(1))
                    + lethal_bonus);
        }
        if let Some(city) = hostile_city {
            // Conventional city fire selects a random garrison member only
            // half the time. Additional defenders dilute that draw.
            value *= 0.5 / f64::from(unit_targets.max(1));
            let improvements = city
                .buildings
                .iter()
                .filter(|building| building.data().genus == crate::rules::Genus::Improvement)
                .count();
            if supported_shore_fire() {
                // The other two city target classes have a 25% chance each.
                value +=
                    0.25 * (0.25 * f64::from((city.size - 1).max(0)) + 0.5 * improvements as f64);
            }
            if self.ai.memory.ground_targets.iter().any(|(&id, &target)| {
                target == city.id
                    && self
                        .unit_by_id(id)
                        .is_some_and(|unit| unit.owner == attacker.owner)
            }) {
                value *= 1.45;
            }
            // Walls (non-naval fire, towns only) and Coastal Fortress (naval
            // fire) are separate bombard targets that stand in front of
            // everything else in the city (AGENTS.md "Bombardment
            // defence"): while one stands, a volley can only knock it down.
            // Value the city's ordinary targets as a deferred payoff,
            // discounted by the chance this volley destroys the
            // fortification (one hit in `rate` shots at B / (B + D)).
            if let Some((_, defense)) = city_bombard_fortification(city, attacker.kind) {
                let (attack, rate) = *attack_and_rate
                    .get_or_insert_with(|| self.ai_bombard_attack_and_rate(attacker, x, y));
                let breach = if attack > 0 && rate > 0 {
                    let miss = f64::from(defense) / f64::from(attack + defense);
                    1.0 - miss.powi(rate)
                } else {
                    0.0
                };
                value *= breach;
            }
        } else if unit_targets == 0
            && supported_shore_fire()
            && self
                .tile(x, y)
                .owner
                .is_some_and(|owner| owner != attacker.owner && self.at_war(attacker.owner, owner))
        {
            value += bombardable_terrain_improvements(self, x, y).len() as f64;
        }
        // Observable AA risk awareness for fixed-wing aircraft: prefer softer
        // targets over heavily AA-defended stacks (Stealth aircraft take far
        // less SAM/AA risk than conventional bombers/fighters).
        if value > 0.0 && attacker.kind.is_fixed_wing_aircraft() {
            let plane_def = f64::from(attacker.kind.stats().defense.max(1));
            let mut visible_aa: Vec<i32> = self
                .tile_units_ordered(x, y)
                .filter(|u| {
                    u.owner != attacker.owner
                        && self.at_war(attacker.owner, u.owner)
                        && u.transport.is_none()
                        && u.kind.air_defense() > 0
                        && self.unit_visible_to(attacker.owner, u)
                })
                .map(|u| u.kind.air_defense())
                .collect();
            visible_aa.sort_unstable_by(|a, b| b.cmp(a));
            visible_aa.truncate(4);
            let mut survival = 1.0_f64;
            for aa in visible_aa {
                let aa_f = f64::from(aa);
                survival *= 1.0 - aa_f / (aa_f + 10.0 * plane_def);
            }
            if let Some(city) = hostile_city
                && city.has_building(crate::rules::Building::SAM_BATTERY)
                && self.ai.memory.city_bombed_turn.contains_key(&city.id)
            {
                let sam_factor = if attacker.kind.is_stealth_aircraft() {
                    0.95
                } else {
                    0.55
                };
                survival *= sam_factor;
            }
            if survival < 1.0 {
                let expected_loss = (1.0 - survival) * f64::from(attacker.kind.stats().cost) * 1.5;
                value = (value * survival * survival - expected_loss).max(value * 0.15);
            }
        }
        // A warship can pursue a naval mission instead of spending all its
        // movement on a speculative shot. A city whose bombardment is already
        // gated on shore support can justify a smaller marginal gain.
        if attacker.kind.is_naval() {
            let minimum = if hostile_city.is_some() {
                NAVAL_SHORE_BOMBARD_MIN_VALUE
            } else {
                NAVAL_BOMBARD_MIN_VALUE
            };
            if value < minimum {
                return 0.0;
            }
        }
        value
    }

    pub(in crate::sim) fn run_source_air_ferry(&mut self, carrier: &Unit) -> (bool, Vec<UnitId>) {
        let mut done = Vec::new();
        if carrier.moves_left <= 0 {
            return (true, done);
        }
        if carrier.hp < carrier.max_hit_points()
            && self
                .cities
                .iter()
                .any(|city| (city.x, city.y) == (carrier.x, carrier.y))
        {
            return (true, done);
        }
        self.refresh_ferry_boss(carrier.id);
        loop {
            let Some(boss) = self
                .ferry_boss(carrier.id)
                .and_then(|id| self.unit_by_id(id))
                .cloned()
            else {
                return (false, done);
            };
            if self
                .map_wrap
                .step_distance(carrier.x, carrier.y, boss.x, boss.y)
                > 1
            {
                // Native temporarily abandons a distant boss and falls back
                // to pickup/exploration if no cargo replaces it. The restored
                // reservation must not activate that remote passenger.
                return (false, done);
            }
            // Land passengers retain their ordinary founder/worker/military
            // dispatch; fueled cargo uses the same manager as a land airbase.
            if boss.kind.fuel_capacity() == 0 {
                return (false, done);
            }
            if boss.moves_left > 0 && !self.ai.memory.guard_targets.contains_key(&boss.id) {
                self.run_ai_strike_aircraft(&boss);
            }
            let Some(ship) = self
                .units
                .iter()
                .find(|unit| unit.id == carrier.id)
                .cloned()
            else {
                return (true, done);
            };
            if self
                .units
                .iter()
                .any(|unit| unit.id == boss.id && (unit.x, unit.y) == (ship.x, ship.y))
            {
                // daiferry.c: the boss remains on the boat, so hold station
                // and mark it done for the owner's remaining unit loop.
                done.push(boss.id);
                return (true, done);
            }
            if ship.moves_left <= 0 {
                return (true, done);
            }
            if self.cargo_count(ship.id) == 0 {
                return (false, done);
            }
            self.release_ai_ferry(boss.id);
            self.refresh_ferry_boss(ship.id);
        }
    }
}
