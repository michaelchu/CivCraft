//! City production selection, progress, and completion rules.

use super::growth::Growth;
use super::{BARBARIANS, Building, City, EffectKind, Genus, Simulation, lifecycle, trace};
use crate::rules::engine_rules::UnitUpkeepOutput;
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::economy::CityForecast;
use crate::sim::{MapWrap, Production};

impl Simulation {
    /// A queued order wins even when Wealth or a unit would otherwise repeat.
    fn advance_after_completion(&mut self, index: usize, target: Production) {
        if self.advance_city_worklist(index) {
            return;
        }

        let city = &self.cities[index];
        let (city_id, owner) = (city.id, city.owner);
        let repeat = match target {
            Production::Building(building) => {
                // Classic computer players reconsider Wealth every turn.
                building.data().genus == Genus::Convert && !self.is_classic(owner)
            }
            Production::Unit(kind) => {
                self.human_build_preferences.repeat_units
                    && self.is_interactive_viewer(owner)
                    && city.size > kind.stats().pop_cost
            }
        };
        let can_continue =
            (repeat || !self.is_computer_controlled(owner)) && self.can_produce(city, target);
        if repeat && can_continue {
            return;
        }
        if let Some(next) = self.take_governor_choice(city_id) {
            self.set_production(index, next);
            return;
        }

        // Keep a valid fallback in production while the advisor awaits a choice.
        if !can_continue {
            // 0x4c0740, 0x4c0d32 and 0x4c1026 enable the cheap garrison
            // shortcut only after the queue has had first refusal.
            let next = if self.is_classic(owner)
                && let Some(kind) = self.cheap_garrison_unit(&self.cities[index])
            {
                Production::Unit(kind)
            } else {
                self.replacement_production(owner, city_id)
            };
            self.set_production(index, next);
        }
        if let Production::Building(building) = target
            && self.is_viewer(owner)
        {
            self.built_improvements_for_human
                .push(crate::sim::BuiltImprovement {
                    city: city_id,
                    building: building.data().name,
                });
        }
    }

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

    /// `city_id`'s disease, then its growth or famine. Returns what the city
    /// makes afterwards, or `None` once famine has destroyed it.
    fn resolve_city_growth(&mut self, city_id: CityId) -> Option<CityForecast> {
        let index = self.city_index_by_id(city_id)?;
        self.check_city_disease(index);
        let city = self.cities[index].clone();
        let forecast = self.city_forecast(&city);
        // 0x4c60f8 decides celebration before growth and this turn's waste.
        let changed = self.city_records.is_celebrating(city_id) != forecast.happy;
        self.record_celebration(index, forecast.happy);
        self.cities[index].was_happy = forecast.happy;
        let forecast = if changed {
            self.city_forecast(&self.cities[index])
        } else {
            forecast
        };
        let surplus = forecast.food_surplus(&city);
        let rapture_growth = self.city_rapture_growth_due(&city, surplus);
        let rules = self.growth_rules(&city);
        let food_upkeep_unit = (!rapture_growth && city.food + surplus < 0)
            .then(|| self.first_food_upkeep_unit(city_id))
            .flatten();
        if let Some(unit_id) = food_upkeep_unit {
            self.resolve_missing_unit_upkeep(unit_id, UnitUpkeepOutput::Food);
        }
        // A full food box at the size cap is held back by sanitation:
        // Civ III's POPULATION_LIMIT names the building that lifts it.
        if self.is_viewer(city.owner)
            && !rapture_growth
            && city.size >= rules.size_limit
            && city.food + surplus >= rules.food_box(city.size)
            && let Some(building) = population_cap_building(rules.size_limit)
        {
            self.population_limits_for_human
                .push(crate::sim::PopulationLimit {
                    city: city_id,
                    building,
                });
        }
        let growth = self.cities[index].resolve_growth(
            self.map_wrap,
            surplus,
            rules,
            food_upkeep_unit.is_some(),
            rapture_growth,
        );
        self.trace.emit(
            self.turn,
            || {
                vec![
                    trace::Entity::City(city_id),
                    trace::Entity::Civilization(city.owner),
                ]
            },
            || crate::sim::cities::observations::GrowthApplied {
                food_before: city.food,
                food_after: self.cities[index].food,
                population_before: city.size,
                population_after: self.cities[index].size,
                applied_surplus: surplus,
                size_limit: rules.size_limit,
                outcome: match growth {
                    Growth::Starved => "starved",
                    Growth::Destroyed => "destroyed",
                    Growth::Grew => "grew",
                    Growth::Unchanged => "unchanged",
                },
            },
        );
        match growth {
            Growth::Unchanged if food_upkeep_unit.is_none() => return Some(forecast),
            Growth::Unchanged => {}
            Growth::Grew => {
                if self.is_viewer(city.owner) {
                    let size = self.cities[index].size;
                    self.add_event(format!("{} grew to size {size}.", city.name));
                }
            }
            Growth::Starved => {
                let nation = self.remove_citizen_nationalities(index, 1);
                self.diplomacy.remember_dead_of(nation, city.owner);
                if self.is_viewer(city.owner) {
                    self.add_event(format!("{} lost population to famine.", city.name));
                    self.in_script_words("STARVE", &[("$CITY0", city.name.clone())]);
                    self.caption_last_notice_at(city.x, city.y);
                }
            }
            Growth::Destroyed => {
                self.remove_city_because(city_id, lifecycle::CityRemoval::Famine, None);
                if self.is_viewer(city.owner) {
                    self.add_event(format!("Famine destroyed {} entirely.", city.name));
                    self.in_script_words("STARVE", &[("$CITY0", city.name.clone())]);
                    self.caption_last_notice_at(city.x, city.y);
                }
                return None;
            }
        }
        if growth != Growth::Unchanged {
            self.rebuild_city_ownership_for_city_event(city_id);
        }
        let index = self.city_index_by_id(city_id)?;
        Some(self.city_forecast(&self.cities[index]))
    }

    fn remove_city_after_upkeep_population_loss(&mut self, city_id: CityId) {
        // One removal path, so culture history and home cities are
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

    /// A computer city can no longer build its order.
    fn replace_impossible_order(&mut self, owner: usize, index: usize) {
        let city = &self.cities[index];
        let id = city.id;
        let wonder = matches!(city.production, Production::Building(building)
            if building.data().genus == Genus::GreatWonder
                && !self.great_wonder_available(building));
        if wonder && let Some(brain) = self.brain(owner) {
            brain.lost_wonder(self, owner, id);
        } else {
            let next = self.replacement_production(owner, id);
            self.set_production(index, next);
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
        self.set_production(index, target);
        true
    }

    /// Apply the same stock limit to orders and automatic replacements.
    pub(in crate::sim) fn set_production(&mut self, index: usize, target: Production) {
        let shields = self.shields_after_switch(&self.cities[index], target);
        let city = &mut self.cities[index];
        city.shields = shields;
        city.production = target;
    }

    /// Conquests 0x4b6a70 (ECO-59). Only the new item's price limits
    /// ordinary shields. Switching back cannot recover any excess.
    pub(crate) fn shields_after_switch(&self, city: &City, target: Production) -> i32 {
        // Wealth's catalog cost (999) is a placeholder for an ongoing order.
        let limit = if target == Production::Building(Building::COINAGE) {
            1
        } else {
            self.production_cost(city.owner, target).max(1)
        };
        city.shields.min(limit)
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
            let science = self.process_player_cities(owner);
            self.finish_player_national_activities(owner, science);
        }
    }

    pub(in crate::sim) fn process_player_cities(&mut self, owner: usize) -> i32 {
        let ids = self
            .player_cities_ordered(owner)
            .map(|city| city.id)
            .collect();
        self.process_city_batch(owner, ids, true)
    }

    // 4727C9 runs one 4C5F60. National income waits for 56C230.
    pub(in crate::sim) fn process_timed_city(&mut self, owner: usize, id: CityId) {
        self.process_city_batch(owner, vec![id], false);
    }

    fn process_city_batch(
        &mut self,
        owner: usize,
        mut city_ids: Vec<CityId>,
        post_income: bool,
    ) -> i32 {
        self.reconcile_city_workers();
        if self.is_viewer(owner) {
            self.refresh_city_governors();
        }
        let mut science_income = 0;
        while !city_ids.is_empty() {
            let selected = if post_income {
                self.rand_below(city_ids.len() as i32) as usize
            } else {
                0
            };
            let city_id = city_ids.swap_remove(selected);
            let Some(mut index) = self.city_index_by_id(city_id) else {
                continue;
            };
            // A city that goes over to another nation has no turn (`0x4c5f7b`).
            if self.city_converts(index) {
                continue;
            }
            self.assimilate_citizens(index);
            // The timers of forced labor and the draft run before the city's
            // mood and growth.
            let city = &mut self.cities[index];
            city.whip_turns = (city.whip_turns - 1).max(0);
            city.draft_turns = (city.draft_turns - 1).max(0);
            self.quell_resistance(index);
            // Growth comes before production (`0x4c5f60`), which then counts
            // the new citizens' output.
            let Some(mut before_shield_forecast) = self.resolve_city_growth(city_id) else {
                continue;
            };
            let city = &self.cities[index];
            // What is already paid for is finished as it is.
            let paid = city.bought_production
                && city.build_progress() >= self.production_cost(owner, city.production);
            if !paid {
                let replacement = self.worklist_replacement(city, city.production);
                // Only switching to Wealth caps the box.
                if replacement != city.production {
                    self.set_production(index, replacement);
                }
            }
            // A computer city whose current item became impossible (for
            // example a unit its civilization cannot build) would otherwise
            // bank shields forever; its brain chooses again.
            if self.is_computer_controlled(owner)
                && !self.can_produce(&self.cities[index], self.cities[index].production)
            {
                self.replace_impossible_order(owner, index);
            }
            if !paid && let Some(brain) = self.brain(owner) {
                let city = &self.cities[index];
                let before = (city.size, city.buildings.len());
                brain.manage_city(self, city_id);
                let Some(now) = self.city_index_by_id(city_id) else {
                    continue;
                };
                index = now;
                let city = &self.cities[index];
                if before != (city.size, city.buildings.len()) {
                    before_shield_forecast = self.city_forecast(city);
                }
            }
            let before_shield_upkeep = self.cities[index].clone();
            let Some((shield_surplus, shield_upkeep_mutated)) =
                self.resolve_city_shield_upkeep(city_id, &before_shield_forecast)
            else {
                continue;
            };
            let Some(index) = self.city_index_by_id(city_id) else {
                continue;
            };
            let (snapshot, forecast) = if shield_upkeep_mutated {
                let snapshot = self.cities[index].clone();
                let forecast = self.city_forecast(&snapshot);
                (snapshot, forecast)
            } else {
                (before_shield_upkeep, before_shield_forecast)
            };
            let can_produce = self.can_produce(&snapshot, snapshot.production);
            let cost = self.production_cost(snapshot.owner, snapshot.production);
            let city = &mut self.cities[index];
            debug_assert_eq!(city.production, snapshot.production);
            // Wealth turns this turn's output into gold (`0x4b7a70`). For other
            // items even a blocked build stops accumulating at cost (ECO-60).
            city.shields += shield_surplus;
            if city.production != Production::Building(Building::COINAGE) {
                city.shields = city.shields.min(cost.max(1));
            }
            if city.production.takes_engineers() {
                city.engineer_shields += city.engineer_output();
            }
            let finished = if can_produce {
                city.resolve_production(self.map_wrap, cost)
            } else {
                None
            };
            if finished.is_some() {
                city.bought_production = false;
            }
            if let Some(target) = finished {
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
                        self.note_built_role(city_id, id, kind);
                        let unit = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
                        unit.nationality = nationality;
                        unit.home_city = Some(city_id);
                        unit.home_order = id.get();
                        unit.set_experience_rank(rank);
                        unit.hp = unit.max_hit_points();
                        if kind.stats().pop_cost > 0 {
                            let city = &self.cities[index];
                            self.cities[index].food =
                                self.food_after_shrinking(city, snapshot.size);
                            self.rebuild_city_ownership_for_city_event(city_id);
                        }
                    }
                    Production::Building(building) => {
                        self.finish_building(city_id, snapshot.owner, building, shield_surplus)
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
                self.advance_after_completion(index, target);
            }
            let refresh = self.record_city_history(index);
            self.refresh_borders_for_culture(city_id, refresh);
            // Buildings and population-cost units refresh city output.
            let refreshed = self.cities[index].size != snapshot.size
                || matches!(finished, Some(Production::Building(building))
                    if matches!(building.data().genus, Genus::Improvement | Genus::SmallWonder | Genus::GreatWonder));
            let production_forecast = refreshed.then(|| self.city_forecast(&self.cities[index]));
            self.cities[index].sold_building = false;
            if snapshot.owner != BARBARIANS {
                let income = production_forecast.unwrap_or(forecast);
                if post_income {
                    science_income += income.science;
                    self.players[snapshot.owner].gold += income.gold;
                }
                let city = self.cities[index].clone();
                self.check_city_pollution(&city);
            }
            // ENV-03 reads the previous disorder flag before this turn updates it.
            self.check_nuclear_meltdown(city_id);
            self.update_city_disorder_revolution(city_id);
            if let Some(index) = self.city_index_by_id(city_id)
                && self.cities[index].owner == owner
            {
                let city = &mut self.cities[index];
                city.confused_citizens = city.confused_citizens.saturating_sub(1);
                city.record_citizen_ages(city.size, self.turn);
            }
        }
        if post_income {
            self.conversions.cities_had_their_turn(owner);
        }
        self.reconcile_city_workers();
        science_income
    }

    pub(in crate::sim) fn finish_player_national_activities(&mut self, owner: usize, science: i32) {
        if owner != BARBARIANS {
            self.pay_upkeep(owner);
            self.record_player_history(owner);
            self.announce_new_resources(owner);
            self.announce_new_small_wonders(owner);
            self.warn_of_low_treasury(owner);
            self.announce_wonders_begun(owner);
            self.resolve_research_turn(owner, self.with_age_of_science(owner, science));
            self.advance_golden_age(owner);
            self.advance_age_of_science(owner);
        }
    }
}

impl City {
    pub(super) fn resolve_production(
        &mut self,
        wrap: MapWrap,
        production_cost: i32,
    ) -> Option<Production> {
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
        if self.build_progress() < cost || (population > 0 && self.size <= population) {
            return None;
        }
        // Civ III: excess shields on completion are wasted.
        self.shields = 0;
        // Wealth leaves the Civil Engineers' store alone (`0x4c0fb0`); any other
        // completed item, even a unit, empties it.
        if self.production.takes_engineers() || matches!(self.production, Production::Unit(_)) {
            self.engineer_shields = 0;
        }
        if population > 0 {
            self.shrink_and_unassign(population, wrap);
        }
        Some(self.production)
    }
}

/// The building that lifts a city past `limit`, from the size caps in
/// `Simulation::city_size_limit`: Aqueduct past 6, Hospital past 12.
pub(in crate::sim) fn population_cap_building(limit: i32) -> Option<Building> {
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
    use crate::sim::economy::ruleset::CityEconomySettings;

    fn flat_game() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 12, 24);
        game
    }

    #[test]
    fn classic_completion_uses_the_cheap_garrison_only_after_the_queue() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(1, 12, 24);
        game.units.clear();
        game.players[1].known = vec![Tech::BRONZE_WORKING];
        let finished = Production::Building(Building::BARRACKS);
        let spear = Production::Unit(UnitKind::Spearman);
        game.cities[0].worklist.push(spear);
        game.advance_after_completion(0, finished);
        assert_eq!(game.cities[0].production, spear);
        game.advance_after_completion(0, finished);
        assert_eq!(
            game.cities[0].production,
            Production::Unit(UnitKind::Warrior)
        );
    }

    #[test]
    fn wealth_repeats_without_a_prompt_until_a_worklist_order_takes_over() {
        let mut game = flat_game();
        let wealth = Production::Building(Building::COINAGE);
        game.cities[0].production = wealth;
        game.advance_after_completion(0, wealth);
        assert_eq!(game.cities[0].production, wealth);
        assert!(game.built_improvements_for_human.is_empty());

        let warrior = Production::Unit(UnitKind::Warrior);
        game.cities[0].worklist.push(warrior);
        game.advance_after_completion(0, wealth);
        assert_eq!(game.cities[0].production, warrior);
        assert!(game.cities[0].worklist.is_empty());
        assert!(game.built_improvements_for_human.is_empty());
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

        assert_eq!(forecast.food_surplus(&game.cities[0]), expected);
    }

    /// AD-7 regression: losing a city to unit upkeep runs the same cleanup as
    /// every other city removal (`remove_city_because`).
    #[test]
    fn upkeep_city_loss_keeps_culture_history() {
        let mut game = flat_game();
        let city_id = game.cities[0].id;
        game.cities[0].history = 250;
        let history_before = game.players[HUMAN].history;

        game.remove_city_after_upkeep_population_loss(city_id);

        assert!(game.city_by_id(city_id).is_none());
        assert_eq!(game.players[HUMAN].history, history_before + 250);
    }

    /// AD-7 regression: a city destroyed by famine folds its culture history
    /// into the nation and leaves nothing else behind.
    #[test]
    fn famine_city_loss_keeps_culture_history() {
        let mut game = flat_game();
        let city_id = game.cities[0].id;
        game.cities[0].size = 1;
        game.cities[0].food = -100;
        game.cities[0].history = 250;
        let history_before = game.players[HUMAN].history;

        game.process_player_cities(HUMAN);

        assert!(game.city_by_id(city_id).is_none());
        // Famine comes before the city's culture for the turn.
        assert_eq!(game.players[HUMAN].history, history_before + 250);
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
    fn switching_caps_stock_at_the_new_price_and_never_restores_it() {
        let mut game = flat_game();
        let pyramids = Production::Building(Building::PYRAMIDS);
        game.cities[0].production = pyramids;
        game.cities[0].shields = 90;
        let cathedral = Production::Building(Building::CATHEDRAL);
        game.players[HUMAN].civilization_id = Some("india".to_owned());
        assert_eq!(game.shields_after_switch(&game.cities[0], cathedral), 80);
        game.players[HUMAN].civilization_id = Some("rome".to_owned());
        game.set_production(0, cathedral);
        assert_eq!(game.cities[0].shields, 90);
        game.set_production(0, Production::Unit(UnitKind::Settler));
        assert_eq!(game.cities[0].shields, 30);
        game.set_production(0, pyramids);
        assert_eq!(game.cities[0].shields, 30);
        game.set_production(0, Production::Building(Building::COINAGE));
        assert_eq!(game.cities[0].shields, 1);
        game.cities[0].shields = -2;
        game.set_production(0, pyramids);
        assert_eq!(game.cities[0].shields, -2);
    }

    #[test]
    fn blocked_population_cost_caps_stock_and_completion_empties_it() {
        let mut game = flat_game();
        game.cities[0].size = 1;
        game.cities[0].production = Production::Unit(UnitKind::Settler);
        game.cities[0].shields = 30;
        game.process_player_cities(HUMAN);
        assert_eq!(game.cities[0].shields, 30);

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
            game.process_player_cities(HUMAN);
            assert_eq!(game.cities[0].shields, 0, "the box is emptied");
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
