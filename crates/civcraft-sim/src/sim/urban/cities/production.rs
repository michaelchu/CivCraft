//! City production selection, progress, and completion rules.

use super::{BARBARIANS, Building, City, EffectKind, Genus, Simulation, lifecycle, trace};
use crate::rules::engine_rules::UnitUpkeepOutput;
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::economy::{
    CityForecast,
    ruleset::{CityEconomySettings, GoldUpkeepStyle},
};
use crate::sim::{MapWrap, Production};

/// Shields kept when a switch changes build category: Civ III's 50% loss.
/// No definite source states the share; owner decision, 2026-12-10.
const SWITCH_PENALTY_KEEP_PERCENT: i32 = 50;

impl Simulation {
    fn resolve_city_shield_upkeep(
        &mut self,
        city_id: CityId,
        forecast: &CityForecast,
    ) -> Option<(i32, bool)> {
        let _city_index = self.city_index_by_id(city_id)?;
        let shield_output = if forecast.disorder {
            0
        } else {
            forecast.shields
        };
        let mut surplus = shield_output - forecast.support.shields;
        if surplus >= 0 {
            return Some((surplus, false));
        }

        let mut mutated = false;
        // city_distribute_surplus_shields() first offers each unit with a
        // positive per-unit cost after free upkeep the selected ruleset's
        // ordered auto actions. Removing a unit refreshes every remaining
        // unit's free-upkeep allocation before the deficit check continues.
        for row in &forecast.support.per_unit {
            if surplus >= 0 {
                break;
            }
            let city_index = self.city_index_by_id(city_id)?;
            let current_upkeep = self.city_unit_upkeep(&self.cities[city_index]);
            let Some(current_row) = current_upkeep
                .per_unit
                .iter()
                .find(|candidate| candidate.unit_id == row.unit_id)
            else {
                continue;
            };
            let net = current_row.costs;
            if net.shields <= 0 || self.unit_by_id(row.unit_id).is_none() {
                continue;
            }
            if self.resolve_missing_unit_upkeep(row.unit_id, UnitUpkeepOutput::Shield) {
                mutated = true;
                let index = self.city_index_by_id(city_id)?;
                surplus = shield_output - self.city_unit_upkeep(&self.cities[index]).shields;
            }
        }

        let index = self.city_index_by_id(city_id)?;
        let remaining = self.city_unit_upkeep(&self.cities[index]);
        let mut protected_population_losses = 0;
        for row in remaining.per_unit {
            if surplus >= 0 {
                break;
            }
            let net = row.costs;
            if net.shields > 0 && self.unit_by_id(row.unit_id).is_some() {
                // C2C3 has shield_wipe=FALSE. Units that survive their listed
                // actions are waived for this turn and each costs one citizen.
                surplus += net.shields;
                protected_population_losses += 1;
            }
        }

        if protected_population_losses > 0 {
            mutated = true;
            let index = self.city_index_by_id(city_id)?;
            let city = &self.cities[index];
            if city.size <= protected_population_losses {
                let owner = city.owner;
                let name = city.name.clone();
                self.remove_city_after_upkeep_population_loss(city_id);
                if self.is_viewer(owner) {
                    self.add_event(format!("Failure to support units destroyed {name}."));
                }
                return None;
            }
            for _ in 0..protected_population_losses {
                let index = self.city_index_by_id(city_id)?;
                self.reduce_city_population(index);
            }
            if let Some(index) = self.city_index_by_id(city_id)
                && self.is_viewer(self.cities[index].owner)
            {
                self.add_event(format!(
                    "Citizens in {} perished because the city could not support its units.",
                    self.cities[index].name
                ));
            }
        }
        Some((surplus, mutated))
    }

    fn first_food_upkeep_unit(&self, city_id: CityId) -> Option<UnitId> {
        let city = self.city_by_id(city_id)?;
        self.city_unit_upkeep(city)
            .per_unit
            .into_iter()
            .find_map(|row| (row.costs.food > 0).then_some(row.unit_id))
    }

    fn city_rapture_growth_due(&self, city: &City, food_surplus: i32) -> bool {
        // `rapturedelay` is a Freeciv server setting; use its pinned engine
        // default. The selected C2C3 ruleset has no Rapture_Grow effect, but
        // resolving the effect here keeps the population/upkeep ordering
        // correct if that ruleset is intentionally adjusted later.
        let rapture = self.city_records.rapture_turns(city.id);
        if rapture <= 0 || food_surplus <= 0 {
            return false;
        }
        let government = self.players[city.owner].government;
        let celebrating = self.base_city_celebrating(city) && self.city_forecast(city).happy;
        self.city_rule_effect(
            city,
            EffectKind::RaptureGrow,
            None,
            None,
            None,
            celebrating,
            government,
            None,
        ) > 0
    }

    fn remove_city_after_upkeep_population_loss(&mut self, city_id: CityId) {
        // One removal path, so religion, culture history and home cities are
        // cleaned up the same way as every other city loss (AD-7).
        self.remove_city_because(city_id, lifecycle::CityRemoval::Upkeep, None);
    }

    /// What `city` builds next when its owner must choose again (a finished
    /// or impossible build, a city that changed hands): a computer seat's
    /// brain decides; a person's or an inert seat's city gets the classic
    /// pick, as before brains existed.
    pub(in crate::sim) fn replacement_production(
        &mut self,
        owner: usize,
        city: CityId,
    ) -> Production {
        let brain = self.brain(owner).unwrap_or(self.brains.classic);
        brain.choose_production(self, owner, city)
    }

    /// Freeciv's forced advisor refresh after a city finishes a build or
    /// changes owner. An agent seat keeps no classic advice for its cities;
    /// every other owner's city is refreshed as before, so a classic owner
    /// that later takes it finds the same memo.
    pub(in crate::sim) fn refresh_advice_for(&mut self, owner: usize, city: CityId) {
        if !self.is_agent(owner) {
            self.refresh_city_advice(city);
        }
    }

    pub(in crate::sim) fn change_production(
        &mut self,
        city_id: CityId,
        target: Production,
    ) -> bool {
        let Some(index) = self.city_index_by_id(city_id) else {
            return false;
        };
        if !self.can_change_production(&self.cities[index], target) {
            return false;
        }
        let shields = Self::shields_after_switch(&self.cities[index], target);
        let city = &mut self.cities[index];
        // The turn's first switch remembers what was being built and the
        // shields it had, so switching back restores them.
        if city.production_before_switch.is_none() {
            city.production_before_switch = Some((city.production, city.shields));
        }
        city.shields = shields;
        city.production = target;
        true
    }

    /// Civ III's three build categories: units, improvements, wonders
    /// (Great and Small). Wealth belongs to none.
    fn switch_category(production: Production) -> Option<u8> {
        match production {
            Production::Unit(_) => Some(0),
            Production::Building(building) => match building.data().genus {
                Genus::Improvement => Some(1),
                Genus::GreatWonder | Genus::SmallWonder => Some(2),
                _ => None,
            },
        }
    }

    /// The shields left after switching `city` to `target` this turn: half
    /// of them are lost when the category changes (owner decision, AGENTS.md
    /// "Switching production"), except shields that came from disbanded
    /// units or were carried over from the last completed item. Measured
    /// against what the city was building when the turn began, so switching
    /// back costs nothing.
    pub(crate) fn shields_after_switch(city: &City, target: Production) -> i32 {
        let (original, shields) = city
            .production_before_switch
            .unwrap_or((city.production, city.shields));
        let (Some(from), Some(to)) = (
            Self::switch_category(original),
            Self::switch_category(target),
        ) else {
            return shields;
        };
        if from == to {
            return shields;
        }
        let protected = city.protected_shields.clamp(0, shields);
        protected + (shields - protected) * SWITCH_PENALTY_KEEP_PERCENT / 100
    }

    #[cfg(test)]
    pub(in crate::sim) fn process_cities(&mut self) {
        for owner in 0..self.players.len() {
            // Match end_turn: unused civilization slots have no active
            // research target and must not receive national activities.
            if !self.player_alive(owner) || (owner < BARBARIANS && owner >= self.civilization_count)
            {
                continue;
            }
            let income = self.process_player_cities(owner);
            self.finish_player_national_activities(owner, income);
        }
    }

    pub(in crate::sim) fn process_player_cities(
        &mut self,
        owner: usize,
    ) -> (i32, Vec<(UnitId, i32)>) {
        let mut city_ids: Vec<CityId> = self
            .player_cities_ordered(owner)
            .map(|city| city.id)
            .collect();
        // cityturn.c:update_city_activities converts citizens in stable city
        // list order before canceling routes and randomizing city activities.
        for &city_id in &city_ids {
            if let Some(index) = self.city_index_by_id(city_id) {
                self.convert_city_citizen_for_turn(index);
            }
        }
        self.reconcile_city_workers();
        if self.is_viewer(owner) {
            self.refresh_city_governors();
        }
        let mut science_income = 0;
        let mut gold_paid = Vec::new();
        while !city_ids.is_empty() {
            let selected = self.rand_below(city_ids.len() as i32) as usize;
            let city_id = city_ids.swap_remove(selected);
            let Some(index) = self.city_index_by_id(city_id) else {
                continue;
            };
            let city = &self.cities[index];
            if !city.bought_production {
                self.cities[index].production = self.worklist_replacement(city, city.production);
            }
            // A computer city whose current item became impossible (for
            // example a unit its civilization cannot build) would otherwise
            // bank shields forever; its brain chooses again.
            if self.is_computer_controlled(owner)
                && !self.can_produce(&self.cities[index], self.cities[index].production)
            {
                let replacement = self.replacement_production(owner, city_id);
                self.cities[index].production = replacement;
            }
            self.quell_resistance(index);
            let before_shield_upkeep = self.cities[index].clone();
            let before_shield_forecast = self.city_forecast(&before_shield_upkeep);
            let Some((shield_surplus, shield_upkeep_mutated)) =
                self.resolve_city_shield_upkeep(city_id, &before_shield_forecast)
            else {
                continue;
            };
            let Some(index) = self.city_index_by_id(city_id) else {
                continue;
            };
            let (snapshot, forecast, shield_refreshed) = if shield_upkeep_mutated {
                let snapshot = self.cities[index].clone();
                let forecast = self.city_forecast(&snapshot);
                let shield_refreshed = snapshot.size != before_shield_upkeep.size
                    || forecast.support.per_unit.len()
                        != before_shield_forecast.support.per_unit.len();
                (snapshot, forecast, shield_refreshed)
            } else {
                (before_shield_upkeep, before_shield_forecast, false)
            };
            let initial_gold = forecast.support.gold_upkeep();
            let can_produce = match snapshot.production {
                Production::Unit(kind) => self.unit_buildable(&snapshot, kind),
                target => self.can_produce(&snapshot, target),
            };
            let cost = self.production_cost(snapshot.owner, snapshot.production);
            let city = &mut self.cities[index];
            debug_assert_eq!(city.production, snapshot.production);
            city.production_before_switch = None;
            city.protected_shields = 0;
            city.shields += shield_surplus;
            let surplus = shield_surplus.max(0);
            let finished = if can_produce {
                city.resolve_production(self.map_wrap, cost)
            } else {
                None
            };
            if finished.is_some() {
                city.protected_shields = surplus.min(city.shields);
            }
            if let Some((target, shields)) = finished {
                // Match Freeciv's forced advisor refresh after a city finishes
                // production; the next choice must see the newly completed
                // unit/building rather than a scheduled stable want.
                let advised_city = self.cities[index].id;
                self.refresh_advice_for(snapshot.owner, advised_city);
                self.trace.emit(
                    self.turn,
                    || {
                        vec![
                            trace::Entity::City(city_id),
                            trace::Entity::Civilization(snapshot.owner),
                        ]
                    },
                    || crate::sim::cities::observations::ProductionCompleted {
                        item: target.name().into(),
                        shields_before: snapshot.shields,
                        shields_after: self.cities[index].shields,
                    },
                );
                let mut built_unit = UnitId::VIRTUAL;
                match target {
                    Production::Unit(kind) => {
                        self.nation_scores[snapshot.owner].units_built += 1;
                        let nationality =
                            self.remove_citizen_nationalities(index, kind.stats().pop_cost);
                        let rank = self.trained_rank(&snapshot, kind);
                        let id = self.spawn_unit_with_origin(
                            snapshot.owner,
                            kind,
                            snapshot.x,
                            snapshot.y,
                            lifecycle::UnitOrigin::Built { city_id },
                        );
                        built_unit = id;
                        let unit = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
                        unit.nationality = nationality;
                        unit.home_city = Some(city_id);
                        unit.home_order = id.get();
                        unit.set_experience_rank(rank);
                        unit.hp = unit.max_hit_points();
                        if kind.stats().pop_cost > 0 {
                            self.rebuild_city_ownership_for_city_event(city_id);
                        }
                    }
                    Production::Building(building) => {
                        self.finish_building(city_id, snapshot.owner, building, shields)
                    }
                }
                if self.is_viewer(snapshot.owner) {
                    self.add_event(format!("{} completed {}.", snapshot.name, target.name()));
                    self.in_script_words(
                        "CITYPRODUCE",
                        &[
                            ("$CITY0", snapshot.name.clone()),
                            ("$IMPROVEMENT_WONDER_OR_UNIT1", target.name().to_owned()),
                        ],
                    );
                    // Wealth pays out every turn, so it is not said over the map.
                    if !matches!(target, Production::Building(building)
                        if building.data().genus == Genus::Convert)
                    {
                        self.caption_last_notice_at(snapshot.x, snapshot.y);
                    }
                    match target {
                        Production::Unit(_) => {
                            self.built_units_for_human.push(crate::sim::BuiltUnit {
                                city: city_id,
                                unit: built_unit,
                            });
                        }
                        Production::Building(building)
                            if matches!(
                                building.data().genus,
                                crate::rules::Genus::GreatWonder | crate::rules::Genus::SmallWonder
                            ) =>
                        {
                            self.built_wonders_for_human.push(crate::sim::BuiltWonder {
                                city: city_id,
                                wonder: building.data().name,
                            });
                        }
                        Production::Building(_) => {}
                    }
                }
                // Whether the player still has to choose what comes next.
                let mut choice_due = false;
                if !self.advance_city_worklist(index) {
                    // The repeat preference keeps the finished unit in production; a
                    // governor would otherwise pick the next build.
                    // The preference belongs to the person at the client.
                    // Wealth (Civ III's Coinage) always carries on: it converts
                    // shields to gold every turn and never asks what is next.
                    let wealth = matches!(target, Production::Building(building)
                        if building.data().genus == Genus::Convert)
                        && self.can_produce(&self.cities[index], target);
                    let repeat = wealth
                        || (self.human_build_preferences.repeat_units
                            && self.is_interactive_viewer(snapshot.owner)
                            && matches!(target, Production::Unit(kind)
                                if self.cities[index].size > kind.stats().pop_cost)
                            && self.can_produce(&self.cities[index], target));
                    choice_due = !repeat;
                    if repeat {
                        // Nothing to change: the same unit goes on.
                    } else if let Some(next) = self.take_governor_choice(city_id) {
                        choice_due = false;
                        self.cities[index].production = next;
                    } else if self.is_computer_controlled(snapshot.owner)
                        || !self.can_produce(&self.cities[index], target)
                    {
                        self.cities[index].production =
                            self.replacement_production(snapshot.owner, city_id);
                    }
                }
                // Civ III's Domestic Advisor asks what to build after a building;
                // a unit goes on as the city's build orders say.
                if let Production::Building(building) = target
                    && choice_due
                    && self.is_viewer(snapshot.owner)
                {
                    self.built_improvements_for_human
                        .push(crate::sim::BuiltImprovement {
                            city: city_id,
                            building: building.data().name,
                        });
                }
            }
            let refresh = self.record_city_history(index);
            self.refresh_borders_for_culture(city_id, refresh);
            // Buildings and population-cost units refresh city output before growth.
            let refreshed = self.cities[index].size != snapshot.size
                || matches!(finished, Some((Production::Building(building), _))
                    if matches!(building.data().genus, Genus::Improvement | Genus::SmallWonder | Genus::GreatWonder));
            let production_forecast = refreshed.then(|| self.city_forecast(&self.cities[index]));
            let post_build_happy = production_forecast
                .as_ref()
                .map_or(forecast.happy, |updated| updated.happy);
            let initial_celebrating = self.base_city_celebrating(&snapshot) && forecast.happy;
            let current_celebrating =
                self.base_city_celebrating(&self.cities[index]) && post_build_happy;
            self.record_celebration(index, initial_celebrating || current_celebrating);
            self.cities[index].was_happy = forecast.happy || post_build_happy;
            let sickened = self.check_city_disease(index);
            let populated = self.cities[index].clone();
            let refreshed = shield_refreshed || refreshed || sickened;
            let growth_forecast = if sickened {
                Some(self.city_forecast(&populated))
            } else {
                production_forecast
            };
            let food_surplus = growth_forecast.as_ref().map_or_else(
                || forecast.food_surplus(populated.size, forecast.support.food),
                |updated| updated.food_surplus(populated.size, updated.support.food),
            );
            let rapture_growth = self.city_rapture_growth_due(&populated, food_surplus);
            let size_limit = self.city_size_limit(&populated);
            let granary = self.city_has_granary(&populated);
            let food_upkeep_unit = (!rapture_growth && self.cities[index].food + food_surplus < 0)
                .then(|| self.first_food_upkeep_unit(city_id))
                .flatten();
            let food_unit_removed = food_upkeep_unit.is_some_and(|unit_id| {
                self.resolve_missing_unit_upkeep(unit_id, UnitUpkeepOutput::Food)
            });
            // A full food box at the size cap is held back by sanitation:
            // Civ III's POPULATION_LIMIT names the building that lifts it.
            if self.is_viewer(populated.owner)
                && !rapture_growth
                && populated.size >= size_limit
                && self.cities[index].food + food_surplus >= Self::growth_box(populated.size)
                && let Some(building) = population_cap_building(size_limit)
            {
                self.population_limits_for_human
                    .push(crate::sim::PopulationLimit {
                        city: city_id,
                        building,
                    });
            }
            let city = &mut self.cities[index];
            let food_before = city.food;
            let population_before = city.size;
            let growth = city.resolve_growth(
                self.map_wrap,
                food_surplus,
                size_limit,
                granary,
                food_upkeep_unit.is_some(),
                rapture_growth,
            );
            self.trace.emit(
                self.turn,
                || {
                    vec![
                        trace::Entity::City(city_id),
                        trace::Entity::Civilization(populated.owner),
                    ]
                },
                || crate::sim::cities::observations::GrowthApplied {
                    food_before,
                    food_after: self.cities[index].food,
                    population_before,
                    population_after: self.cities[index].size,
                    applied_surplus: food_surplus,
                    size_limit,
                    outcome: match growth {
                        Growth::Starved => "starved",
                        Growth::Destroyed => "destroyed",
                        Growth::Grew => "grew",
                        Growth::Unchanged => "unchanged",
                    },
                },
            );
            if growth == Growth::Starved {
                self.remove_citizen_nationalities(index, 1);
            }
            if growth == Growth::Destroyed {
                self.remove_city_because(city_id, lifecycle::CityRemoval::Famine, None);
                if self.is_viewer(snapshot.owner) {
                    self.add_event(format!("Famine destroyed {} entirely.", snapshot.name));
                    self.in_script_words("STARVE", &[("$CITY0", snapshot.name.clone())]);
                    self.caption_last_notice_at(snapshot.x, snapshot.y);
                }
                continue;
            }
            if growth == Growth::Grew && self.is_viewer(snapshot.owner) {
                self.add_event(format!(
                    "{} grew to size {}.",
                    snapshot.name,
                    populated.size + 1
                ));
            }
            if growth == Growth::Starved && self.is_viewer(snapshot.owner) {
                self.add_event(format!("{} lost population to famine.", snapshot.name));
                self.in_script_words("STARVE", &[("$CITY0", snapshot.name.clone())]);
                self.caption_last_notice_at(snapshot.x, snapshot.y);
            }
            self.cities[index].bought_production = false;
            self.cities[index].sold_building = false;
            if growth != Growth::Unchanged {
                self.rebuild_city_ownership_for_city_event(city_id);
            }
            if snapshot.owner != BARBARIANS {
                let city = &self.cities[index];
                let income_refreshed = refreshed
                    || growth != Growth::Unchanged
                    || matches!(finished, Some((Production::Unit(_), _)));
                let income = if sickened || growth != Growth::Unchanged {
                    self.city_forecast(city)
                } else {
                    growth_forecast.unwrap_or(forecast)
                };
                science_income += income.science;
                let unit_gold = if income_refreshed || food_unit_removed {
                    // `income` can intentionally reuse a pre-completion
                    // forecast. A newly built or removed unit changes the
                    // supported-unit set, so refresh upkeep in that case.
                    self.city_gold_upkeep(city)
                } else {
                    initial_gold
                };
                self.players[snapshot.owner].gold += income.gold_surplus(0);
                gold_paid.extend(unit_gold.paid);
                if CityEconomySettings::campaign().gold_upkeep_style != GoldUpkeepStyle::Nation {
                    self.balance_building_upkeep(snapshot.owner, city_id);
                }
                let city = self.cities[index].clone();
                self.check_city_pollution(&city);
            }
            self.update_city_disorder_revolution(city_id);
            self.check_nuclear_meltdown(city_id);
            if let Some(index) = self.city_index_by_id(city_id)
                && self.cities[index].owner == owner
            {
                self.cities[index].confused_citizens =
                    self.cities[index].confused_citizens.saturating_sub(1);
            }
        }
        self.reconcile_city_workers();
        (science_income, gold_paid)
    }

    pub(in crate::sim) fn finish_player_national_activities(
        &mut self,
        owner: usize,
        income: (i32, Vec<(UnitId, i32)>),
    ) {
        if owner != BARBARIANS {
            let style = CityEconomySettings::campaign().gold_upkeep_style;
            if style == GoldUpkeepStyle::Nation {
                self.balance_national_building_upkeep(owner);
            }
            self.record_player_history(owner);
            self.announce_new_resources(owner);
            self.announce_new_small_wonders(owner);
            self.warn_of_low_treasury(owner);
            self.announce_wonders_begun(owner);
            let paid = self.national_unit_gold_upkeep(owner).paid;
            self.players[owner].gold -= paid.iter().map(|(_, cost)| cost).sum::<i32>();
            self.balance_unit_gold_upkeep(owner, &paid);
            self.resolve_research_turn(owner, income.0);
            self.advance_golden_age(owner);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Growth {
    Unchanged,
    Grew,
    Starved,
    Destroyed,
}

impl City {
    pub(super) fn resolve_growth(
        &mut self,
        wrap: MapWrap,
        surplus: i32,
        size_limit: i32,
        granary: bool,
        starving_unit: bool,
        rapture_growth: bool,
    ) -> Growth {
        self.food += surplus;
        let capacity = Simulation::growth_box(self.size);
        // A Granary starts working once the store has reached half the box;
        // it keeps working while it stands, and an empty store resets it.
        if !granary {
            self.granary_filled = false;
        } else if self.food >= capacity / 2 {
            self.granary_filled = true;
        }
        if self.food >= capacity || rapture_growth {
            if self.size >= size_limit {
                self.food = capacity;
                return Growth::Unchanged;
            }
            let previous_food = self.food;
            let overflow = (self.food - capacity).max(0);
            let kept = Simulation::granary_retention(self.size, granary, self.granary_filled);
            self.size += 1;
            *self.entertainers_mut() += 1; // Native default specialist before growth CM.
            let new_capacity = Simulation::growth_box(self.size);
            self.food = if rapture_growth {
                // city_increase_size() retains the old food stock on rapture,
                // capped only by the new food box; a Granary guarantees its half.
                previous_food.max(kept).min(new_capacity)
            } else {
                // The overflow carries over, plus the Granary's half of the
                // box just left (none without a filled Granary).
                (overflow + kept).min(new_capacity)
            };
            return Growth::Grew;
        }
        if self.food >= 0 {
            return Growth::Unchanged;
        }
        if starving_unit {
            self.food = 0;
            self.granary_filled = false;
            return Growth::Unchanged;
        }
        if self.size == 1 {
            return Growth::Destroyed;
        }
        self.size -= 1;
        self.remove_citizen_assignments(1, wrap);
        self.food = 0;
        self.granary_filled = false;
        Growth::Starved
    }

    pub(super) fn resolve_production(
        &mut self,
        wrap: MapWrap,
        production_cost: i32,
    ) -> Option<(Production, i32)> {
        let population = match self.production {
            Production::Unit(kind) => kind.stats().pop_cost,
            Production::Building(_) => 0,
        };
        let cost = if matches!(self.production, Production::Building(building) if building.data().genus == Genus::Convert)
        {
            self.shields
        } else {
            production_cost
        };
        if self.shields < cost || (population > 0 && self.size <= population) {
            return None;
        }
        // Civ III: excess shields on completion are wasted.
        self.shields = 0;
        self.size -= population;
        if population > 0 {
            self.food = self.food.min(Simulation::growth_box(self.size));
            self.remove_citizen_assignments(population, wrap);
        }
        Some((self.production, cost))
    }
}

/// The building that lifts a city past `limit`, from the size caps in
/// `city_size_limit_from_ruleset`: Aqueduct past 6, Hospital past 12.
fn population_cap_building(limit: i32) -> Option<Building> {
    match limit {
        6 => Some(Building::AQUEDUCT),
        12 => Some(Building::HOSPITAL),
        _ => None,
    }
}

#[cfg(test)]
mod upkeep_tests {
    use super::super::{Government, Tech};
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::Terrain;
    use crate::sim::UnitKind;

    fn flat_game() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 12, 24);
        game
    }

    fn add_supported_unit(game: &mut Simulation, city_id: CityId, kind: UnitKind) -> UnitId {
        let city = game.city_by_id(city_id).unwrap();
        let id = game.spawn_unit(HUMAN, kind, city.x, city.y);
        let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
        unit.home_city = Some(city_id);
        unit.home_order = id.get();
        id
    }

    #[test]
    fn city_processing_skips_unused_player_slots_with_unset_research() {
        let mut game = flat_game();
        let inactive = game.civilization_count;
        assert_eq!(game.players[inactive].researching, Tech::UNSET);
        let before = bincode::serialize(&game.players[inactive]).unwrap();
        game.cities[0].production = Production::Unit(UnitKind::Warrior);
        game.cities[0].shields = game.cities[0].production.cost();
        let city_id = game.cities[0].id;

        game.process_cities();

        assert_eq!(bincode::serialize(&game.players[inactive]).unwrap(), before);
        assert!(game.units.iter().any(|unit| {
            unit.owner == HUMAN && unit.kind == UnitKind::Warrior && unit.home_city == Some(city_id)
        }));
    }

    #[test]
    fn native_unit_support_does_not_consume_shields_or_disband_units() {
        let mut game = flat_game();
        game.players[HUMAN].government = Government::REPUBLIC;
        let city_id = game.cities[0].id;
        let older = add_supported_unit(&mut game, city_id, UnitKind::Warrior);
        let newer = add_supported_unit(&mut game, city_id, UnitKind::Warrior);
        let mut forecast = game.city_forecast(&game.cities[0]);
        assert_eq!(forecast.support.shields, 0);
        forecast.shields = 0;
        assert_eq!(
            game.resolve_city_shield_upkeep(city_id, &forecast),
            Some((0, false))
        );
        assert!(game.unit_by_id(older).is_some());
        assert!(game.unit_by_id(newer).is_some());
    }

    #[test]
    fn newly_built_units_share_the_national_support_allowance() {
        let mut game = flat_game();
        game.players[HUMAN].government = Government::DESPOTISM;
        let city_id = game.cities[0].id;
        for _ in 0..4 {
            add_supported_unit(&mut game, city_id, UnitKind::Warrior);
        }
        assert!(game.national_unit_gold_upkeep(HUMAN).paid.is_empty());
        game.cities[0].production = Production::Unit(UnitKind::Warrior);
        game.cities[0].shields = game.cities[0].production.cost();
        game.process_player_cities(HUMAN);
        let newest = game
            .units
            .iter()
            .filter(|unit| unit.owner == HUMAN)
            .max_by_key(|unit| unit.id)
            .unwrap();
        assert_eq!(
            game.national_unit_gold_upkeep(HUMAN).paid,
            vec![(newest.id, 1)]
        );
    }

    #[test]
    fn settlers_do_not_create_food_upkeep_candidates() {
        let mut game = flat_game();
        let city_id = game.cities[0].id;
        for _ in 0..5 {
            add_supported_unit(&mut game, city_id, UnitKind::Settler);
        }
        assert_eq!(game.first_food_upkeep_unit(city_id), None);
        assert_eq!(game.city_unit_upkeep(&game.cities[0]).food, 0);
    }

    #[test]
    fn food_surplus_includes_net_supported_unit_cost() {
        let mut game = flat_game();
        let city_id = game.cities[0].id;
        for _ in 0..6 {
            add_supported_unit(&mut game, city_id, UnitKind::Settler);
        }
        let forecast = game.city_forecast(&game.cities[0]);
        assert_eq!(forecast.support.food, 0);
        let expected = forecast.food
            - game.cities[0].size * CityEconomySettings::campaign().food_cost
            - forecast.support.food;

        assert_eq!(
            forecast.food_surplus(game.cities[0].size, forecast.support.food),
            expected
        );
    }

    /// AD-7 regression: losing a city to unit upkeep runs the same cleanup as
    /// every other city removal (`remove_city_because`).
    #[test]
    fn upkeep_city_loss_clears_religion_and_keeps_culture_history() {
        let mut game = flat_game();
        let city_id = game.cities[0].id;
        game.cities[0].history = 250;
        game.religion.cities.insert(city_id, Default::default());
        let history_before = game.players[HUMAN].history;

        game.remove_city_after_upkeep_population_loss(city_id);

        assert!(game.city_by_id(city_id).is_none());
        assert!(!game.religion.cities.contains_key(&city_id));
        assert_eq!(game.players[HUMAN].history, history_before + 250);
    }

    /// AD-7 regression: a city destroyed by famine folds its culture history
    /// into the nation and leaves no religion state behind.
    #[test]
    fn famine_city_loss_clears_religion_and_keeps_culture_history() {
        let mut game = flat_game();
        let city_id = game.cities[0].id;
        game.cities[0].size = 1;
        game.cities[0].food = -100;
        game.cities[0].history = 250;
        game.religion.cities.insert(city_id, Default::default());
        let history_before = game.players[HUMAN].history;

        game.process_player_cities(HUMAN);

        assert!(game.city_by_id(city_id).is_none());
        assert!(!game.religion.cities.contains_key(&city_id));
        // The city also records this turn's culture before it starves.
        assert!(game.players[HUMAN].history >= history_before + 250);
    }

    #[test]
    fn city_turn_disbands_food_upkeep_before_famine_reduces_population() {
        let mut game = flat_game();
        let city_id = game.cities[0].id;
        game.cities[0].size = 2;
        for _ in 0..5 {
            add_supported_unit(&mut game, city_id, UnitKind::Settler);
        }
        game.cities[0].production = Production::Building(Building::GRANARY);
        game.cities[0].shields = 0;
        game.cities[0].food = -20;
        let supported_before = game
            .units
            .iter()
            .filter(|unit| unit.home_city == Some(city_id))
            .count();
        assert!(game.first_food_upkeep_unit(city_id).is_none());

        game.process_player_cities(HUMAN);

        assert_eq!(game.cities[0].size, 1);
        assert_eq!(
            game.units
                .iter()
                .filter(|unit| unit.home_city == Some(city_id))
                .count(),
            supported_before
        );
        assert!(game.cities[0].food >= 0);
    }

    #[test]
    fn the_ai_values_its_current_build_by_the_shields_a_switch_would_lose() {
        let mut game = flat_game();
        game.cities[0].production = Production::Building(Building::GRANARY);
        game.cities[0].shields = 30;
        let city = game.cities[0].clone();
        let cost = 60;
        // Improvement to improvement, or to Wealth, loses nothing.
        let same = Production::Building(Building::TEMPLE);
        assert_eq!(Simulation::switch_commitment(&city, cost, same), 1.0);
        let coinage = Production::Building(Building::COINAGE);
        assert_eq!(Simulation::switch_commitment(&city, cost, coinage), 1.0);
        // Improvement to unit loses 15 of a 60-shield build.
        let unit = Production::Unit(UnitKind::Warrior);
        assert_eq!(Simulation::switch_commitment(&city, cost, unit), 1.25);
        // Protected shields are never lost.
        let mut protected = city.clone();
        protected.protected_shields = 30;
        assert_eq!(Simulation::switch_commitment(&protected, cost, unit), 1.0);
    }

    #[test]
    fn switching_category_halves_shields_and_switching_back_restores_them() {
        let mut game = flat_game();
        game.players[HUMAN].known.push(Tech::POTTERY);
        game.players[HUMAN].known.push(Tech::CEREMONIAL_BURIAL);
        let city_id = game.cities[0].id;
        game.cities[0].production = Production::Building(Building::GRANARY);
        game.cities[0].shields = 35;

        // Improvement to improvement keeps every shield.
        assert!(game.change_production(city_id, Production::Building(Building::TEMPLE)));
        assert_eq!(game.cities[0].shields, 35);
        // Improvement to unit loses half.
        assert!(game.change_production(city_id, Production::Unit(UnitKind::Warrior)));
        assert_eq!(game.cities[0].shields, 17);
        // Back to an improvement in the same turn: nothing lost.
        assert!(game.change_production(city_id, Production::Building(Building::GRANARY)));
        assert_eq!(game.cities[0].shields, 35);

        // Shields carried over from a finished item are never lost.
        game.cities[0].production_before_switch = None;
        game.cities[0].protected_shields = 10;
        assert!(game.change_production(city_id, Production::Unit(UnitKind::Warrior)));
        assert_eq!(game.cities[0].shields, 10 + 25 / 2);
        game.cities[0].production_before_switch = None;
        game.cities[0].protected_shields = 0;

        // Completing an item with excess shields wastes the surplus (resets to 0).
        game.cities[0].production = Production::Unit(UnitKind::Warrior);
        let cost = UnitKind::Warrior.stats().cost;
        game.cities[0].shields = cost + 25;
        game.process_player_cities(HUMAN);
        assert_eq!(game.cities[0].shields, 0);
    }

    /// Finished wonders, Great and Small, reach the client's list once; an
    /// ordinary improvement does not.
    #[test]
    fn finished_wonders_are_reported_to_the_client() {
        let mut game = flat_game();
        game.players[HUMAN].known = Tech::all().collect();
        let city_id = game.cities[0].id;
        for building in [
            Building::GRANARY,
            Building::PYRAMIDS,
            Building::INTELLIGENCE_AGENCY,
        ] {
            game.cities[0].production = Production::Building(building);
            game.cities[0].shields = 10_000;
            game.process_player_cities(HUMAN);
            assert!(game.cities[0].buildings.contains(&building), "{building:?}");
        }
        let built = std::mem::take(&mut game.built_wonders_for_human);
        assert_eq!(
            built,
            [
                crate::sim::BuiltWonder {
                    city: city_id,
                    wonder: Building::PYRAMIDS.data().name,
                },
                crate::sim::BuiltWonder {
                    city: city_id,
                    wonder: Building::INTELLIGENCE_AGENCY.data().name,
                },
            ]
        );
    }

    /// A finished building asks the client for the next build, unless the
    /// worklist already says what comes next.
    #[test]
    fn finished_buildings_without_a_worklist_ask_for_the_next_build() {
        let mut game = flat_game();
        game.players[HUMAN].known = Tech::all().collect();
        let city_id = game.cities[0].id;
        game.cities[0].production = Production::Building(Building::GRANARY);
        game.cities[0].shields = 10_000;
        game.process_player_cities(HUMAN);
        game.cities[0].production = Production::Building(Building::BARRACKS);
        game.cities[0].worklist = vec![Production::Building(Building::LIBRARY)];
        game.cities[0].shields = 10_000;
        game.process_player_cities(HUMAN);
        assert!(game.cities[0].buildings.contains(&Building::BARRACKS));
        assert_eq!(
            std::mem::take(&mut game.built_improvements_for_human),
            [crate::sim::BuiltImprovement {
                city: city_id,
                building: Building::GRANARY.data().name,
            }]
        );
    }

    /// Wealth pays out every turn, which is not worth a line over the map.
    #[test]
    fn a_finished_build_is_said_over_the_map_but_wealth_is_not() {
        let mut game = flat_game();
        game.players[HUMAN].known = Tech::all().collect();
        for (building, said) in [(Building::GRANARY, 1), (Building::COINAGE, 0)] {
            game.enable_visual_events();
            game.cities[0].production = Production::Building(building);
            game.cities[0].shields = 1_000;
            let gold = game.players[HUMAN].gold;
            game.process_player_cities(HUMAN);
            if building == Building::COINAGE {
                assert!(game.players[HUMAN].gold >= gold + 1_000, "it paid out");
            }
            let events = game.take_visual_events();
            let captions = events.iter().filter(|event| {
                matches!(event, crate::sim::VisualEvent::Caption { notice, .. }
                    if game.notifications.iter().any(|line| line.id == *notice
                        && line.script.as_ref().is_some_and(|line| line.tag == "CITYPRODUCE")))
            });
            assert_eq!(captions.count(), said, "{building:?}");
        }
    }

    /// A full food box at the size cap reports the building that lifts it,
    /// and a city with that building is not reported.
    #[test]
    fn a_city_held_at_its_size_cap_names_the_building_it_needs() {
        let mut game = flat_game();
        let city_id = game.cities[0].id;
        let cap = game.city_size_limit(&game.cities[0]);
        game.cities[0].size = cap;
        game.cities[0].food = 10_000;
        game.process_player_cities(HUMAN);
        assert_eq!(game.cities[0].size, cap);
        let needed = population_cap_building(cap).expect("a capped flat city");
        assert_eq!(
            std::mem::take(&mut game.population_limits_for_human),
            [crate::sim::PopulationLimit {
                city: city_id,
                building: needed,
            }]
        );
        // Below the cap the city just grows.
        game.cities[0].size = cap - 1;
        game.cities[0].food = 10_000;
        game.process_player_cities(HUMAN);
        assert!(game.population_limits_for_human.is_empty());
    }
}
