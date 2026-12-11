//! Advisor scoring for city buildings and wonders.

use super::{
    Building, City, Genus, Production, Requirement, SHIELD_WEIGHT, Simulation, Tech, UnitKind,
};
use crate::sim::Government;

pub(super) struct DefenseEffectContext {
    pub(super) capital: bool,
    pub(super) ocean_city: bool,
    pub(super) coastal: bool,
    pub(super) continent_threat: bool,
    pub(super) ocean_threat: bool,
    pub(super) invasions: bool,
}

impl Simulation {
    pub(super) fn building_happiness_want(&self, city: &City, building: Building) -> f64 {
        self.building_happiness_want_with_luxury(city, building, self.city_forecast(city).luxury)
    }

    fn building_happiness_want_with_luxury(
        &self,
        city: &City,
        building: Building,
        luxury: i32,
    ) -> f64 {
        // daieffects.c evaluates each active effect separately using the
        // candidate city's happiness, with its requirement range supplying c.
        let count = self.cities_owned_by(city.owner).count() as i32;
        let government = self.players[city.owner].government;
        let owns = |wonder| self.has_active_wonder(city.owner, wonder);
        let has = |other| city.has_building(other);
        let mut effects: Vec<(i32, i32, bool, i32)> = Vec::new();
        let mut content = |amount, cities| effects.push((amount, cities, false, 1));
        match building {
            Building::TEMPLE => {
                content(1, 1);
                if government != Government::COMMUNISM && self.has_tech(city.owner, Tech::MYSTICISM)
                {
                    content(1, 1);
                }
                if owns(Building::TEMPLE_OF_ARTEMIS) {
                    content(2, 1);
                }
            }
            Building::CATHEDRAL => {
                content(3, 1);
                if government != Government::COMMUNISM && self.has_tech(city.owner, Tech::THEOLOGY)
                {
                    content(1, 1);
                }
                if owns(Building::SISTINE_CHAPEL) {
                    content(3, 1);
                }
            }
            Building::COURTHOUSE => {
                content(1, 1);
                if owns(Building::MAUSOLEUM_OF_MAUSOLOS) {
                    content(1, 1);
                }
            }
            Building::CITY_WALLS if owns(Building::MAUSOLEUM_OF_MAUSOLOS) => content(1, 1),
            Building::POLICE_STATION => content(2, 1),
            Building::HANGING_GARDENS => content(1, count),
            Building::TEMPLE_OF_ARTEMIS if has(Building::TEMPLE) => content(2, count),
            Building::SISTINE_CHAPEL if has(Building::CATHEDRAL) => content(3, count),
            Building::MAUSOLEUM_OF_MAUSOLOS => {
                if has(Building::CITY_WALLS) {
                    content(1, count);
                }
                if has(Building::COURTHOUSE) {
                    content(1, count);
                }
            }
            _ => {}
        }
        if building == Building::POLICE_STATION {
            effects.push((1, 1, true, 1));
            if government == Government::DEMOCRACY && !owns(Building::UNIVERSAL_SUFFRAGE) {
                effects.push((1, 1, true, 1));
            }
        }
        if matches!(
            building,
            Building::STATUE_OF_ZEUS | Building::UNIVERSAL_SUFFRAGE
        ) {
            effects.push((1, count, true, 1));
            if building == Building::UNIVERSAL_SUFFRAGE
                && government == Government::DEMOCRACY
                && has(Building::POLICE_STATION)
            {
                effects.push((1, count, true, -1));
            }
        }
        if effects.is_empty() {
            return 0.0;
        }
        let (_, final_unhappy, _) = self.city_feelings(city, luxury);
        let max_converted = final_unhappy;
        let entertainers = city.entertainers();
        let supported = self
            .units
            .iter()
            .filter(|u| u.owner == city.owner && u.home_city == Some(city.id))
            .count() as i32;
        let basis = government.empire_size();
        let mut empire_factor = 2;
        if count > basis {
            if basis > 0 {
                empire_factor += count / basis;
            }
            empire_factor += 2;
        }
        effects
            .into_iter()
            .map(|(amount, c, military, sign)| {
                let value = if military {
                    final_unhappy * amount * supported * 2 + c * (amount + 2).max(1)
                } else {
                    amount.min(max_converted + entertainers) * 35
                        + if c > 1 { empire_factor * c * amount } else { 0 }
                };
                f64::from(sign * value)
            })
            .sum()
    }

    pub(super) fn defense_effect_context(&self, city: &City) -> DefenseEffectContext {
        // advdata.c labels land AND ocean components, then records hostile
        // cities on continents and offensive sea-capable units on oceans.
        let continents = self.advisor_continent_labels();
        let oceans = self.ocean_labels();
        let city_index = self.map_wrap.index(city.x, city.y);
        let continent = continents[city_index];
        let ocean = oceans[city_index];
        let mut threatened_oceans = std::collections::BTreeSet::new();
        let continent_threat = continent > 0
            && self.cities.iter().any(|other| {
                self.advisor_player_dangerous(city.owner, other.owner)
                    && continents[self.map_wrap.index(other.x, other.y)] == continent
            });
        let mut invasions = false;
        for unit in self
            .units
            .iter()
            .filter(|unit| self.advisor_player_dangerous(city.owner, unit.owner))
        {
            // advruleset derives move domains from native terrain. Air,
            // Helicopter and Missile are native on both land and ocean.
            if !unit.kind.is_naval() && !unit.kind.is_aircraft() {
                continue;
            }
            if unit.kind.can_occupy_city()
                || unit.kind.can_carry(UnitKind::Warrior)
                || unit.kind.can_carry(UnitKind::Guerilla)
            {
                invasions = true;
            }
            if unit.kind.stats().attack > 1 {
                let label = oceans[self.map_wrap.index(unit.x, unit.y)];
                if label > 0 {
                    threatened_oceans.insert(label);
                } else {
                    for (x, y) in self.map_wrap.eight_way_neighbors(unit.x, unit.y) {
                        let label = oceans[self.map_wrap.index(x, y)];
                        if label > 0 {
                            threatened_oceans.insert(label);
                        }
                    }
                }
            }
        }
        let coastal = self
            .map_wrap
            .eight_way_neighbors(city.x, city.y)
            .any(|(x, y)| oceans[self.map_wrap.index(x, y)] > 0);
        let ocean_threat = if ocean > 0 {
            threatened_oceans.contains(&ocean)
        } else {
            self.map_wrap
                .eight_way_neighbors(city.x, city.y)
                .any(|(x, y)| {
                    let label = oceans[self.map_wrap.index(x, y)];
                    label > 0 && threatened_oceans.contains(&label)
                })
        };
        DefenseEffectContext {
            capital: city.has_building(Building::PALACE)
                || city.has_building(Building::FORBIDDEN_PALACE),
            ocean_city: ocean > 0,
            coastal,
            continent_threat,
            ocean_threat,
            invasions,
        }
    }

    /// daieffects.c `dai_effect_value` for one `Defend_Bonus` row of
    /// `amount` percent, whose unit-class requirements admit land-capable
    /// (`land`) and/or sea-capable (`sea`) classes.
    pub(super) fn native_defense_effect_value(
        context: &DefenseEffectContext,
        amount: i32,
        land: bool,
        sea: bool,
    ) -> f32 {
        // Each row supplies its own amount and city range c1. Keep integer
        // divisions before each adv_want (float) addition.
        let mut value = 0.0_f32;
        if sea {
            if context.ocean_city {
                value += if context.ocean_threat {
                    amount / 6
                } else {
                    amount / 25
                } as f32;
            } else if context.ocean_threat {
                value += (amount / 6) as f32;
            }
        }
        value += (amount / 25 + i32::from(context.invasions) - 1) as f32;
        if (context.capital || land)
            && (context.continent_threat || context.capital || context.invasions && context.coastal)
        {
            value += if context.continent_threat {
                amount * 4 / 5
            } else {
                amount / (18 - i32::from(context.capital) * 6)
            } as f32;
        }
        // advruleset.c's igwall is false for every supported type: each
        // fails at least one mutually exclusive positive class-defense row.
        value
    }

    /// The `Defend_Bonus` rows of the selected ruleset that `building` turns
    /// on (or, for a negated requirement, off) in `city`, each as
    /// `(amount, land, sea, present)`.
    ///
    /// daicity.c `adjust_improvement_wants_by_effects` values every effect
    /// that names the building, skipping one whose other requirements are not
    /// active (`is_req_active(.., RPT_POSSIBLE)`) and cannot be met by
    /// research; a row the building switches off (`present == false`)
    /// counts against it. The city context carries no unit type, so unit
    /// requirements stay possible there; they only decide, as in
    /// daieffects.c, whether the row reaches land- or sea-capable classes.
    ///
    /// Reading the rows instead of a fixed per-building tuple keeps the want
    /// on what the building does here: City Walls add +50% only for a Town
    /// (Conquests Civilopedia BLDG_Walls; conquests.biq BLDG "Walls"
    /// defence_bonus 50, `city_walls_0`), so a size 7+ city, or a town the
    /// Great Wall already covers, gains nothing; Coastal Defense adds +50%
    /// against ships (conquests.biq BLDG "Coastal Fortress"
    /// naval_defence_bonus 50), not civ2civ3's +100%.
    fn defend_bonus_rows(&self, city: &City, building: Building) -> Vec<(i32, bool, bool, bool)> {
        use crate::rules::engine_rules::{
            RequirementContext, RequirementKind, RequirementRange, RulesetData,
        };
        use crate::sim::unit_catalog::UnitClass;
        let unit_scoped = |requirement: &crate::rules::engine_rules::Requirement| {
            requirement.range == RequirementRange::Local
                && matches!(
                    requirement.kind,
                    RequirementKind::UnitClass
                        | RequirementKind::UnitClassFlag
                        | RequirementKind::UnitType
                        | RequirementKind::UnitTypeFlag
                )
        };
        let names_building = |requirement: &crate::rules::engine_rules::Requirement| {
            requirement.kind == RequirementKind::Building
                && requirement.range == RequirementRange::City
                && Self::ai_requirement_names_building(requirement, building)
        };
        let city_context = crate::sim::action_rules::SimulationRequirementContext::for_city_at(
            self,
            city,
            Some((city.x, city.y)),
        );
        let mut rows = Vec::new();
        for effect in RulesetData::campaign_default()
            .effects
            .of_kind(crate::sim::EffectKind::DefendBonus)
        {
            let Some(source) = effect.requirements.iter().find(|req| names_building(req)) else {
                continue;
            };
            let active = effect
                .requirements
                .iter()
                .filter(|req| !names_building(req) && !unit_scoped(req))
                .all(|req| {
                    city_context
                        .is_present(req)
                        .is_ok_and(|present| present == req.present)
                });
            if !active {
                continue;
            }
            // daieffects.c: a row affects sea-capable units when a class
            // with sea moves meets it, and land-capable units likewise.
            // Air, Helicopter and Missile move over both land and ocean.
            let (mut land, mut sea) = (false, false);
            for &kind in UnitKind::all_slice() {
                let class = kind.unit_class();
                let class_sea = matches!(
                    class,
                    UnitClass::Sea
                        | UnitClass::Trireme
                        | UnitClass::Air
                        | UnitClass::Helicopter
                        | UnitClass::Missile
                );
                let class_land = !matches!(class, UnitClass::Sea | UnitClass::Trireme);
                if (land || !class_land) && (sea || !class_sea) {
                    continue;
                }
                let unit = crate::sim::Unit::new(
                    crate::sim::UnitId::VIRTUAL,
                    city.owner,
                    kind,
                    city.x,
                    city.y,
                );
                let unit_context = city_context.with_unit_preserving_owner(&unit);
                let fits = effect
                    .requirements
                    .iter()
                    .filter(|req| unit_scoped(req))
                    .all(|req| {
                        unit_context
                            .is_present(req)
                            .is_ok_and(|present| present == req.present)
                    });
                if fits {
                    land |= class_land;
                    sea |= class_sea;
                }
            }
            let amount = i32::try_from(effect.value).expect("Defend_Bonus amount fits in i32");
            rows.push((amount, land, sea, source.present));
        }
        rows
    }

    /// The SAM Battery has no DefendBonus row (AGENTS.md aircraft
    /// exception, Civ III); its one effect is the anti-air shot in
    /// `try_anti_aircraft_defense`, which Freeciv's AI has no effect type
    /// for. Value it as daieffects.c would value the Defend_Bonus that
    /// stops as many fixed-wing raids: the battery fires at (and so aborts)
    /// SAM_BATTERY_FIRE_PERCENT of runs, while a bonus of B percent leaves
    /// an attacker about 100 / (100 + B) of its odds, so the equivalent B is
    /// 100 * p / (100 - p), +100 for the 50% fire chance. That is one row,
    /// for the Air class only: the shot never touches Helicopters or
    /// missiles. Air units move over land and sea, so it reaches both.
    pub(super) fn sam_battery_defend_equivalent() -> i32 {
        use crate::sim::mobility::aviation::SAM_BATTERY_FIRE_PERCENT as FIRE;
        100 * FIRE / (100 - FIRE)
    }

    pub(in crate::sim) fn defensive_building_effect_want(
        &self,
        city: &City,
        building: Building,
    ) -> f64 {
        // Civil Defense's one row (`civil_defense`, +50, conquests.biq BLDG
        // "Civil Defense" defence_bonus 50; Civilopedia BLDG_Civil_Defense)
        // names no unit class and no city size, so it reaches land- and
        // sea-capable attackers alike, in a city of any size.
        if !matches!(
            building,
            Building::CITY_WALLS
                | Building::CIVIL_DEFENSE
                | Building::COASTAL_DEFENSE
                | Building::SAM_BATTERY
        ) {
            return 0.0;
        }
        // Freeciv only weighs improvements the city can build at some point
        // (can_city_build_improvement_later); its AI never changes terrain,
        // so a missing coast or river (dai_cant_help_req) rules a building
        // out for good. Coastal Defense is worth nothing to an inland city.
        if building
            .data()
            .requirements
            .iter()
            .any(|&(requirement, present)| {
                present
                    && matches!(
                        requirement,
                        Requirement::River
                            | Requirement::Lake
                            | Requirement::Sea
                            | Requirement::Water
                    )
                    && !self.building_requirement_met(city, requirement, present, None)
            })
        {
            return 0.0;
        }
        let context = self.defense_effect_context(city);
        let mut value = 0.0_f32;
        if building == Building::SAM_BATTERY {
            value += Self::native_defense_effect_value(
                &context,
                Self::sam_battery_defend_equivalent(),
                true,
                true,
            );
        }
        for (amount, land, sea, present) in self.defend_bonus_rows(city, building) {
            let row = Self::native_defense_effect_value(&context, amount, land, sea);
            // A building that removes an effect is worth its negative value.
            value += if present { row } else { -row };
        }
        f64::from(value)
    }

    pub(in crate::sim) fn domestic_improvement_want(&self, city: &City, building: Building) -> f64 {
        let forecast = self.city_forecast(city);
        let base_output = self.advisor_city_output_from_forecast(city, &forecast);
        self.domestic_improvement_want_with_forecast(city, building, &forecast, base_output)
    }

    pub(super) fn domestic_improvement_want_with_forecast(
        &self,
        city: &City,
        building: Building,
        forecast: &crate::sim::economy::CityForecast,
        base_output: f64,
    ) -> f64 {
        let mut improved = city.clone();
        improved.buildings.push(building);
        // daicity.c: base_want measures weighted output with the building added.
        // Happiness is valued separately, rather than valuing all disorder losses.
        let mut want = self.advisor_city_output_exact(&improved, None) - base_output
            + f64::from(self.building_growth_value(
                city,
                &improved,
                forecast.food - city.size * Self::citizen_food_cost() - forecast.support.food,
            ))
            + self.building_happiness_want_with_luxury(city, building, forecast.luxury)
            + if building == Building::SAM_BATTERY
                && !self
                    .units
                    .iter()
                    .any(|u| u.owner != city.owner && u.kind.is_aircraft() && city.owner != u.owner)
            {
                0.0
            } else {
                self.defensive_building_effect_want(city, building)
            };
        // daieffects.c values veteran construction as (3*c + affected)
        // and full healing as (5*c + affected), once per class effect.
        want += f64::from(match building {
            Building::BARRACKS => {
                let land = self
                    .units_owned_by(city.owner)
                    .filter(|unit| !unit.kind.is_naval() && !unit.kind.is_aircraft())
                    .count() as i32;
                8 + 2 * land
            }
            // Sea and Trireme each have distinct veteran/healing effects.
            Building::HARBOR => {
                let naval = self
                    .units_owned_by(city.owner)
                    .filter(|unit| unit.kind.is_naval())
                    .count() as i32;
                16 + 2 * naval
            }
            // Air, Helicopter, Missile veteran; Air/Helicopter healing; airlift.
            Building::AIRPORT => {
                let mut land = 0;
                let mut aircraft = 0;
                let mut missiles = 0;
                for unit in self.units_owned_by(city.owner) {
                    land += i32::from(!unit.kind.is_naval() && !unit.kind.is_aircraft());
                    aircraft += i32::from(unit.kind.is_aircraft());
                    missiles += i32::from(matches!(
                        unit.kind,
                        UnitKind::CruiseMissile | UnitKind::TacticalNuke | UnitKind::ICBM
                    ));
                }
                19 + 2 * aircraft - missiles + 1 + land.min(13)
            }
            _ => 0,
        });
        self.adjust_building_want_with_surplus(city, building, want, forecast.shield_surplus())
    }

    pub(super) fn adjust_building_want(&self, city: &City, building: Building, want: f64) -> f64 {
        // daicity.c: cost, switching loss, and impending obsolescence.
        let surplus = self.city_forecast(city).shield_surplus();
        self.adjust_building_want_with_surplus(city, building, want, surplus)
    }

    fn adjust_building_want_with_surplus(
        &self,
        city: &City,
        building: Building,
        mut want: f64,
        surplus: i32,
    ) -> f64 {
        let surplus = surplus.max(0);
        let cost = self.trait_production_cost(city.owner, Production::Building(building));
        want -= f64::from(cost / (surplus * 10 + 1));
        if city.production.class() != Production::Building(building).class() {
            want -= f64::from(city.shields * SHIELD_WEIGHT) / 15.0;
        }
        for &(requirement, present) in building.data().obsolete {
            if let (Requirement::Tech(index), true) = (requirement, present) {
                let remaining = self
                    .shared_research_path(city.owner, Tech(index))
                    .len()
                    .max(1);
                want -= want / remaining as f64;
            }
        }
        want
    }

    #[cfg(test)]
    pub(super) fn projected_wonder_want(&mut self, city: &City, building: Building) -> f64 {
        let city_index = self
            .cities
            .iter()
            .position(|candidate| candidate.id == city.id)
            .unwrap();
        let owned_indices: Vec<usize> = self
            .cities
            .iter()
            .enumerate()
            .filter(|(_, owned)| owned.owner == city.owner)
            .map(|(idx, _)| idx)
            .collect();
        let baseline_outputs: Vec<f64> = owned_indices
            .iter()
            .map(|&idx| self.advisor_city_output_exact(&self.cities[idx], None))
            .collect();
        let baseline_move_rates: Vec<(usize, i32)> = self
            .units
            .iter()
            .enumerate()
            .filter(|(_, unit)| unit.owner == city.owner)
            .map(|(idx, unit)| (idx, self.unit_move_rate(unit)))
            .collect();
        self.projected_wonder_want_in_place(
            city_index,
            city,
            building,
            &owned_indices,
            &baseline_outputs,
            &baseline_move_rates,
        )
    }

    pub(super) fn projected_wonder_want_in_place(
        &mut self,
        city_index: usize,
        city: &City,
        building: Building,
        owned_indices: &[usize],
        baseline_outputs: &[f64],
        baseline_move_rates: &[(usize, i32)],
    ) -> f64 {
        // daicity.c:base_want adds the building, recomputes outputs in its
        // entire effect range, and restores it. Mutating in place avoids
        // cloning the entire Simulation while preserving exact live state.
        // The building is removed again after the closure; no completion
        // callbacks or random draws run while evaluating an option.
        let (mut want, move_bonus) = self.with_hypothetical_building(city_index, building, |sim| {
            let mut want = 0.0;
            for (&idx, &baseline) in owned_indices.iter().zip(baseline_outputs) {
                want += sim.advisor_city_output_exact(&sim.cities[idx], None) - baseline;
            }
            // Reference Move_Bonus uses the number of affected units. Compare the
            // actual rules-driven allowances instead of assigning a fixed ship bonus.
            let move_bonus = baseline_move_rates
                .iter()
                .filter(|&&(u_idx, base_rate)| sim.unit_move_rate(&sim.units[u_idx]) > base_rate)
                .count() as f64;
            (want, move_bonus)
        });
        let count = owned_indices.len() as i32;
        want += self.building_happiness_want(city, building);
        let owned_units = || self.units_owned_by(city.owner);
        let land = owned_units()
            .filter(|unit| !unit.kind.is_aircraft() && !unit.kind.is_naval())
            .count() as i32;
        want += f64::from(match building {
            Building::GREAT_LIBRARY | Building::ISAAC_NEWTONS_COLLEGE | Building::INTERNET
                if self.players[city.owner].researching != Tech::FUTURE =>
            {
                101
            }
            Building::SUN_TZUS_WAR_ACADEMY => 3 * count + land,
            Building::MANHATTAN_PROJECT if !self.manhattan_project_completed() => {
                20 + 5 * owned_units()
                    .filter(|unit| unit.kind == UnitKind::CruiseMissile)
                    .count() as i32
            }
            Building::LEONARDOS_WORKSHOP => {
                2 * owned_units()
                    .filter(|unit| self.upgrade_target(unit).is_some())
                    .count() as i32
            }
            Building::LIGHTHOUSE => {
                // Two class-specific veteran effects: Sea and Trireme.
                6 * count + owned_units().filter(|unit| unit.kind.is_naval()).count() as i32
            }
            Building::GREAT_WALL => {
                let labels = self.advisor_continent_labels();
                let continent = labels[self.map_wrap.index(city.x, city.y)];
                let threat = self.units.iter().any(|unit| {
                    unit.kind.is_military()
                        && !unit.kind.is_naval()
                        && !unit.kind.is_aircraft()
                        && self.ai_potentially_hostile(city.owner, unit.owner)
                        && labels[self.map_wrap.index(unit.x, unit.y)] == continent
                });
                // daieffects.c Defend_Bonus50: ranged base plus continental
                // threat bonus; Unit_No_Lose_Pop adds two per local unit.
                count
                    + if threat { 40 } else { 0 }
                    + 2 * owned_units()
                        .filter(|unit| (unit.x, unit.y) == (city.x, city.y))
                        .count() as i32
            }
            Building::CURE_FOR_CANCER => 5 * count,
            _ => 0,
        });
        if building == Building::APOLLO_PROGRAM {
            want += self.space_production_want(city, building);
        }
        want += move_bonus;
        want = self.adjust_building_want(city, building, want);
        if building.data().genus == Genus::GreatWonder {
            want *= 1.5; // deny competitors the great wonder
            if matches!(city.production, Production::Building(current) if current.data().genus == Genus::GreatWonder)
            {
                want *= 1.25; // prefer continuing a great-wonder project
            }
        }
        want
    }
}
