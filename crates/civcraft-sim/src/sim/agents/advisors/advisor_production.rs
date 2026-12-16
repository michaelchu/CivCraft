//! Advisor scoring of city production choices.

use super::super::workers::WorkMap;
use super::{
    AiBuildChoice, BARBARIANS, Building, City, DOMESTIC_WANT_MAX, FOOD_WEIGHT, Genus,
    GuardCityAssessment, MILITARY_EMERGENCY_WANT, Production, Simulation, UnitKind,
};
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{EffectKind, Unit, buildings, military_observation};

impl Simulation {
    const STABLE_ADVICE_RECALC_SPEED: i32 = 5;

    /// How much more the city's current build is worth than a `rival` it
    /// could switch to: one plus the share of its cost the switch would
    /// throw away (AGENTS.md "Switching production"), capped at double.
    pub(in crate::sim) fn switch_commitment(
        &self,
        city: &City,
        cost: i32,
        rival: Production,
    ) -> f64 {
        if cost <= 0 {
            return 1.0;
        }
        let lost = city.shields - self.shields_after_switch(city, rival);
        if lost <= 0 {
            return 1.0;
        }
        (1.0 + f64::from(lost) / f64::from(cost)).min(2.0)
    }

    pub(super) fn stable_advice_interval(&self, city_id: CityId, salt: u64) -> i32 {
        // Freeciv uses fc_rand(5) + 5. Use a separate deterministic mix so
        // scheduling does not perturb CivCraft's gameplay RNG stream.
        let mut value = self.world_seed ^ u64::from(city_id.get()) ^ salt;
        value ^= value >> 30;
        value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value ^= value >> 27;
        value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^= value >> 31;
        Self::STABLE_ADVICE_RECALC_SPEED + (value % Self::STABLE_ADVICE_RECALC_SPEED as u64) as i32
    }

    pub(in crate::sim) fn invalidate_stable_city_advice_for_owner(&mut self, owner: usize) {
        let mut invalidated = 0;
        for city in self.cities.iter().filter(|city| city.owner == owner) {
            let Some(memo) = self.ai.memory.city_advice.get_mut(city.id) else {
                continue;
            };
            let building = memo.building_choice.take().is_some();
            let settlement = memo.settlement_choice.take().is_some();
            let domestic_tech = memo.domestic_tech_wants.take().is_some();
            if building || settlement || domestic_tech {
                memo.building_next = self.turn;
                memo.settlement_next = self.turn;
                memo.domestic_tech_next = self.turn;
                invalidated += 1;
            }
        }
        self.trace
            .count_operation("advisor.stable_invalidations", invalidated);
    }

    /// Writes the city's settlement-advice cache; scenarios reach it through
    /// [`Drive`](crate::sim::drive::Drive), since it mutates campaign state.
    pub(in crate::sim) fn cached_settlement_choice(
        &mut self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> Option<AiBuildChoice> {
        let cached = self.city_advice(city.id).and_then(|memo| {
            (self.turn < memo.settlement_next)
                .then_some(memo.settlement_choice)
                .flatten()
        });
        if let Some((production, want)) = cached
            && self.can_change_production(city, production)
        {
            self.trace.count_operation("advisor.settlement_hits", 1);
            return self.price_settlement_expansion(city, AiBuildChoice { production, want });
        }
        self.trace
            .count_operation("advisor.settlement_recalculations", 1);
        let choice = self.settlement_production_choice(city).map(|(kind, want)| {
            let want = want * f64::from(super::super::ai_traits::fixed_default("expansionist"))
                / f64::from(
                    crate::rules::engine_rules::SettlementAiSettings::campaign()
                        .expansionist_trait_baseline,
                );
            let want = if wonder_city == Some(city.id) {
                let settings = crate::rules::engine_rules::SettlementAiSettings::campaign();
                want / f64::from(if kind.stats().pop_cost > 0 {
                    settings.wonder_city_pop_founder_divisor
                } else {
                    settings.wonder_city_other_founder_divisor
                })
            } else {
                want
            };
            AiBuildChoice {
                production: Production::Unit(kind),
                want,
            }
        });
        let interval = self.stable_advice_interval(city.id, 0x5345_5454_4c45);
        let turn = self.turn;
        self.update_city_advice(city.id, |memo| {
            memo.settlement_choice = choice.map(|value| (value.production, value.want));
            memo.settlement_next = turn + interval;
        });
        choice.and_then(|choice| self.price_settlement_expansion(city, choice))
    }

    pub fn price_settlement_expansion(
        &self,
        city: &City,
        mut choice: AiBuildChoice,
    ) -> Option<AiBuildChoice> {
        let Production::Unit(kind) = choice.production else {
            return Some(choice);
        };
        let founders = self
            .units
            .iter()
            .filter(|unit| unit.owner == city.owner && unit.kind.stats().can_found)
            .count();
        // A ferry can put founders already paid for to use. Don't strand
        // that backlog by charging the price of another founder to its boat.
        if !kind.stats().can_found && founders > 0 {
            return Some(choice);
        }
        let settings = crate::rules::engine_rules::SettlementAiSettings::campaign();
        let cities = self
            .cities
            .iter()
            .filter(|other| other.owner == city.owner)
            .count();
        let queued = self
            .cities
            .iter()
            .filter(|other| {
                other.owner == city.owner
                    && other.id != city.id
                    && matches!(other.production, Production::Unit(unit) if unit.stats().can_found)
            })
            .count();
        let land = self
            .tiles
            .iter()
            .filter(|tile| !tile.terrain.is_water() && tile.terrain.allows_city())
            .count();
        let space = land as f64
            / (self.civilization_count.max(1) as f64
                * f64::from(settings.preferred_land_tiles_per_city));
        let administration = self
            .city_rule_effect(
                city,
                EffectKind::EmpireSizeBase,
                None,
                None,
                None,
                false,
                self.players[city.owner].government,
                None,
            )
            .max(1);
        let sustainable = space.min(f64::from(administration)).max(1.0);
        let committed = (cities + founders + queued) as f64;
        // Preserve the initial foothold, including small island starts where
        // a map-area estimate alone would suppress the very first ferry.
        let foothold = f64::from(settings.free_expansion_cities);
        // CivCraft balance extension to Freeciv's daidomestic founder want:
        // include the empire's land/admin capacity and expansion already
        // funded. This is a price, not a founding or city-count limit: a
        // sufficiently valuable frontier can still justify further growth.
        // Apply it AFTER the raw site cache on every pass, so new founders,
        // queues and government changes never leave stale expansion wants.
        let cost = f64::from(settings.expansion_cost_priority)
            * ((committed - foothold).max(0.0) / (sustainable - foothold).max(1.0)).powi(2);
        choice.want -= cost;
        (choice.want > 0.0).then_some(choice)
    }

    fn cached_building_choice(
        &mut self,
        city: &City,
        wonder_city: Option<CityId>,
        coordinated_space_race: bool,
    ) -> Option<AiBuildChoice> {
        let available_to_domestic_advisor = |production| {
            !coordinated_space_race
                || !matches!(production, Production::Building(building)
                if building == Building::APOLLO_PROGRAM || buildings::spaceship_part(building).is_some())
        };
        let cached = self.city_advice(city.id).and_then(|memo| {
            (self.turn < memo.building_next)
                .then_some(memo.building_choice)
                .flatten()
        });
        if let Some((production, want)) = cached
            && available_to_domestic_advisor(production)
            // An interrupted wonder may have a cached continuation bonus.
            && !matches!(production, Production::Building(b)
                if b.data().genus == Genus::GreatWonder && production != city.production)
            && self.can_change_production(city, production)
        {
            self.trace.count_operation("advisor.building_hits", 1);
            return Some(AiBuildChoice { production, want });
        }
        self.trace
            .count_operation("advisor.building_recalculations", 1);
        let mut best = self.wonder_build_choice_with_wonder_city(city, wonder_city);
        let mut consider = |candidate: Option<AiBuildChoice>| {
            if let Some(candidate) = candidate
                && candidate.want > 0.0
                && best.is_none_or(|old| candidate.want > old.want)
            {
                best = Some(candidate);
            }
        };
        consider(
            self.domestic_build_choice_with_wonder_city(city, wonder_city)
                .filter(|choice| available_to_domestic_advisor(choice.production)),
        );
        let parts = crate::sim::spaceship::SPACE_PART_PROJECTS.map(|(building, _)| building);
        for building in parts.into_iter().filter(|_| !coordinated_space_race) {
            if self.building_blocker(city, building).is_none() {
                consider(Some(AiBuildChoice {
                    production: Production::Building(building),
                    want: self.space_production_want_with_wonder_city(city, building, wonder_city),
                }));
                break;
            }
        }
        let interval = self.stable_advice_interval(city.id, 0x4255_494c_4449_4e47);
        let turn = self.turn;
        self.update_city_advice(city.id, |memo| {
            memo.building_choice = best.map(|value| (value.production, value.want));
            memo.building_next = turn + interval;
        });
        best
    }

    /// Freeciv's `contemplate_terrain_improvements` values the best task a
    /// virtual worker could perform, then scales that want by upkeep,
    /// population cost, and the owner's worker-to-city ratio.
    fn worker_production_choice_in_place(
        &mut self,
        city: &City,
        worker_cache: &mut WorkMap,
    ) -> Option<(UnitKind, f64)> {
        // `dai_role_utype_for_terrain_class(..., UTYF_WORKERS, TC_LAND)` walks
        // role units backwards and returns the first buildable type. CivCraft
        // maps the source worker flag from the Civ III catalog and uses its
        // source roster order for that walk, which selects the dedicated Worker.
        let kind = UnitKind::all()
            .rev()
            .find(|&kind| kind.is_worker() && self.unit_buildable(city, kind))?;
        if kind.stats().pop_cost >= city.size {
            // daicity.c::contemplate_terrain_improvements avoids valuing a
            // worker type that would consume the city.
            return None;
        }

        let food_upkeep = self.worker_food_upkeep(city, kind)?;
        let forecast = self.city_forecast(city);
        if forecast.food_surplus(city) <= food_upkeep {
            // domestic_advisor_choose_build requires surplus strictly greater
            // than this role unit's food upkeep.
            return None;
        }

        // The worker planner already evaluates city tiles, work activities,
        // path delay, and the worker-factor normalization used by the native
        // autoworker advisor. A virtual unit starts at this city, like the
        // unit created by contemplate_terrain_improvements.
        let worker = self.make_unit(UnitId::VIRTUAL, city.owner, kind, city.x, city.y);
        let raw_want = self.worker_improvement_want_with_cache(&worker, worker_cache) as i32;
        if raw_want <= 0 {
            return None;
        }

        let foodbox_cost = self.worker_foodbox_cost(city, kind);
        // daicity.c stores the raw worker want in an int and uses integer
        // arithmetic for all three scaling steps.
        let mut want = (raw_want - food_upkeep * FOOD_WEIGHT / 2) * 100 / (40 + foodbox_cost);

        // Freeciv groups worker and city counts by continent. Campaign cities
        // are land cities, so CivCraft's connected-land labels provide that
        // grouping. The Civ III unit catalog determines which units have the
        // worker role; Settlers remain founders only.
        let (labels, counts) = worker_cache.worker_demographics.get_or_insert_with(|| {
            let labels = self.advisor_continent_labels();
            let mut counts = std::collections::BTreeMap::new();
            for city in &self.cities {
                let place = labels[self.map_wrap.index(city.x, city.y)];
                counts.entry((city.owner, place)).or_insert((0, 0)).1 += 1;
            }
            for worker in self.units.iter().filter(|u| u.kind.is_worker()) {
                let place = labels[self.map_wrap.index(worker.x, worker.y)];
                counts.entry((worker.owner, place)).or_insert((0, 0)).0 += 1;
            }
            (labels, counts)
        });
        let place = labels[self.map_wrap.index(city.x, city.y)];
        let (workers, cities) = counts
            .get(&(city.owner, place))
            .copied()
            .unwrap_or_default();
        want /= (workers / (cities + 1)).max(1);
        want = (want - workers).max(0);
        (want > 0).then_some((kind, f64::from(want)))
    }

    #[cfg(test)]
    pub(super) fn worker_production_choice(&self, city: &City) -> Option<(UnitKind, f64)> {
        // Whole-world clone on purpose: a test-only preview. The runtime path is
        // `worker_production_choice_in_place` (step 5, SIM_SPLIT_PLAN.md).
        let mut preview = self.clone();
        preview.worker_production_choice_in_place(city, &mut Default::default())
    }

    /// Return the selected ruleset's raw food upkeep for a prospective worker.
    /// The native advisor calls `unit_food_upkeep` on a virtual unit, so use
    /// CivCraft's shared unit-economics evaluator with a temporary home-city
    /// binding and read its pre-free-upkeep cost.
    fn worker_food_upkeep(&self, city: &City, kind: UnitKind) -> Option<i32> {
        let mut worker = self.make_unit(UnitId::VIRTUAL_MAX, city.owner, kind, city.x, city.y);
        worker.home_city = Some(city.id);
        self.virtual_unit_raw_food_upkeep(city, &worker)
    }

    /// Freeciv's `unit_foodbox_cost` charges the production-time food lost
    /// when the selected worker role unit consumes population. Civ III
    /// Workers have zero population cost, but retain the generic calculation
    /// for ruleset-driven future catalog mappings.
    fn worker_foodbox_cost(&self, city: &City, kind: UnitKind) -> i32 {
        let population_cost = kind.stats().pop_cost;
        if population_cost <= 0 {
            return 0;
        }
        (0..population_cost)
            .map(|offset| self.food_box(city.owner, city.size - offset))
            .sum()
    }

    pub(in crate::sim) fn city_attacker_odds(
        &self,
        city: &City,
        enemy: &Unit,
        defender: &Unit,
        building: Option<Building>,
    ) -> f64 {
        self.fight_if(enemy, defender, city.x, city.y, building, None, None)
            .forecast()
            .win
    }

    pub(super) fn city_martial_law_want(&self, city: &City) -> f64 {
        // daimilitary.c: martial law is wanted while the tile holds fewer
        // units than the government's limit. Civ III martial law is one
        // content citizen per unit up to BIQ GOVT `militaryPoliceLimit`, so
        // both the per-unit amount and the cap come from the government table.
        const CITIZENS_PER_POLICE_UNIT: i32 = 1;
        let limit = self.players[city.owner].government.military_police_limit();
        if limit <= 0
            || city.has_building(Building::SHAKESPEARES_THEATER)
            || self.tile_units_ordered(city.x, city.y).count() >= limit as usize
        {
            return 0.0;
        }
        let amount = CITIZENS_PER_POLICE_UNIT;
        // FEELING_FINAL is the sole happiness step used by the military
        // advisor. An entertainer also justifies a police unit even when the
        // present assignment has already removed the city's unhappiness.
        let (_, unhappy, _) = self.city_feelings(city, self.city_forecast(city).luxury);
        f64::from(amount.min(unhappy + city.entertainers()) * 35)
    }

    pub(super) fn native_city_defense_danger(assessment: GuardCityAssessment, surplus: i32) -> i32 {
        // Literal source positive feedback: assess_danger has squared each
        // attack rating already, and military_advisor squares its sum again.
        // Wider intermediates avoid undefined native signed overflow.
        let qdanger = i64::from(assessment.danger).pow(2);
        let defense = i64::from(assessment.defense);
        if qdanger == 0 || surplus <= 0 && defense != 0 {
            return 0;
        }
        if qdanger >= defense {
            if assessment.urgency == 0 {
                100
            } else if defense == 0 {
                200 + assessment.urgency
            } else {
                (200.min(100 * qdanger / defense)) as i32 + assessment.urgency
            }
        } else {
            (100 * qdanger / defense) as i32
        }
    }

    /// The Defend_Bonus providers in effect-table order: `city_walls_0`,
    /// `civil_defense`, `coastal_defense`. The SAM Battery has no row
    /// (AGENTS.md aircraft exception) and comes last.
    const DEFENSE_BUILDINGS: [Building; 4] = [
        Building::CITY_WALLS,
        Building::CIVIL_DEFENSE,
        Building::COASTAL_DEFENSE,
        Building::SAM_BATTERY,
    ];

    fn defense_building_order(building: Building) -> usize {
        Self::DEFENSE_BUILDINGS
            .iter()
            .position(|&known| known == building)
            .unwrap_or(usize::MAX)
    }

    pub(super) fn defense_building_provider(
        &self,
        city: &City,
        attacker: Option<UnitKind>,
    ) -> Option<Building> {
        // dai_find_source_building walks the Defend_Bonus effects in ruleset
        // order and keeps the buildable source of the greatest value
        // (`peffect->value > greatest_value`, so a tie stays with the earlier
        // row). A NULL type deliberately skips class requirements, matching
        // the native advisor's FIXME; every row is +50, so that is the first
        // buildable provider. For a known attacker, the effect table decides
        // what the building would add to the city's DefendBonus against it
        // (so Walls add nothing where the Great Wall
        // already acts as Walls), instead of a private copy of each
        // building's unit classes. Walls and Civil Defense answer every
        // attacker, only the better one counting, so in a town Walls come
        // first; against aircraft the SAM Battery's shot is worth more.
        let Some(kind) = attacker else {
            return Self::DEFENSE_BUILDINGS
                .into_iter()
                .find(|&building| self.building_blocker(city, building).is_none());
        };
        let current = self.defend_bonus_against(city.owner, kind, city.x, city.y, None);
        let mut best: Option<(Building, i32)> = None;
        for building in Self::DEFENSE_BUILDINGS {
            if self.building_blocker(city, building).is_some() {
                continue;
            }
            // The SAM Battery raises no DefendBonus (AGENTS.md aircraft
            // exception); it helps against the attackers its anti-air shot
            // fires at, the fixed-wing aircraft of `try_anti_aircraft_defense`,
            // as much as the Defend_Bonus its domestic want stands for.
            let value = if building == Building::SAM_BATTERY {
                if kind.is_fixed_wing_aircraft() {
                    Self::sam_battery_defend_equivalent()
                } else {
                    0
                }
            } else {
                self.defend_bonus_against(city.owner, kind, city.x, city.y, Some(building))
                    - current
            };
            if value > best.map_or(0, |(_, greatest)| greatest) {
                best = Some((building, value));
            }
        }
        best.map(|(building, _)| building)
    }

    /// Freeciv assess_danger's `danger_reduced[]`: for each enemy, the
    /// Defend_Bonus building that would help most against its type
    /// (`dai_find_source_building(.., utype)`) collects its vulnerability,
    /// squared and discounted by arrival time. Only buildings the city can
    /// still build appear, with a positive amount.
    pub(in crate::sim) fn defense_building_danger_reduced(
        &self,
        city: &City,
    ) -> Vec<(Building, i64)> {
        let mut reduced: Vec<(Building, i64)> = Vec::new();
        let mut city_defender_types = None;
        let mut providers: Vec<Option<Option<Building>>> = vec![None; UnitKind::count()];
        for (enemy, _, turns) in self.city_threat_arrivals(city) {
            let Some(building) = *providers[enemy.kind.index()]
                .get_or_insert_with(|| self.defense_building_provider(city, Some(enemy.kind)))
            else {
                continue;
            };
            let defenders =
                *city_defender_types.get_or_insert_with(|| self.city_threat_defender_types(city));
            let vulnerability = i64::from(
                self.advisor_threat_vulnerability_with_defender_types(city, enemy, defenders),
            );
            // Native danger_reduced discounts the already time-discounted
            // vulnerability once more, independently of total danger.
            let amount = vulnerability * vulnerability / i64::from(turns.max(1)).pow(2);
            match reduced.iter_mut().find(|(known, _)| *known == building) {
                Some((_, total)) => *total += amount,
                None => reduced.push((building, amount)),
            }
        }
        reduced.retain(|&(_, amount)| amount > 0);
        reduced
    }

    /// Freeciv `dai_reevaluate_building`: raise a defense building's want
    /// (`value`, its building_want) for the danger it would reduce.
    pub(super) fn reevaluate_defense_building(
        value: f32,
        reduced: i64,
        assessment: GuardCityAssessment,
    ) -> f32 {
        if value == 0.0 || reduced <= 0 {
            return value;
        }
        let mut want = value.max((100 + assessment.urgency) as f32);
        if assessment.urgency > 0 && reduced > i64::from(assessment.defense_igwall) * 2 {
            want += 100.0;
        } else if assessment.defense_igwall != 0 && reduced > i64::from(assessment.defense_igwall) {
            want = want.max((reduced * 100 / i64::from(assessment.defense_igwall)) as f32);
        }
        want
    }

    pub(super) fn native_defense_building_want(
        &self,
        city: &City,
        building: Building,
        reduced: i64,
        assessment: GuardCityAssessment,
    ) -> f64 {
        let initial = self.domestic_improvement_want(city, building) as f32;
        if initial == 0.0 {
            return 0.0;
        }
        f64::from(Self::reevaluate_defense_building(
            initial, reduced, assessment,
        ))
    }

    /// The domestic side of assess_danger for the SAM Battery: its
    /// building_want as `dai_reevaluate_building` raised it this turn, seen
    /// by the improvement advisor (wonder-city division, Builder trait and
    /// the domestic cap applied as in `domestic_build_choice`). Freeciv
    /// rewrites these wants on every assess_danger, so this is evaluated each
    /// turn rather than kept with the cached building choice.
    ///
    /// Freeciv reevaluates City Walls and Coastal Defense the same way. Here
    /// those two still reach production only through the military advisor's
    /// wall candidate (`native_city_defense_choice`): porting their domestic
    /// side too is a separate change to land and sea defence that, tried with
    /// this one, built 30 City Walls and delayed the contender's space
    /// victory by 20 turns in space-industrial-loss at seed 42.
    pub(in crate::sim) fn danger_defense_building_choice(
        &self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> Option<AiBuildChoice> {
        let assessment = self.advisor_guard_city_assessment(city);
        if assessment.danger == 0 {
            return None;
        }
        let divisor = if wonder_city == Some(city.id) {
            5.0
        } else {
            1.0
        };
        self.defense_building_danger_reduced(city)
            .into_iter()
            .filter(|&(building, _)| building == Building::SAM_BATTERY)
            .filter_map(|(building, reduced)| {
                let value = self.domestic_improvement_want(city, building) as f32 / divisor;
                let want = Self::reevaluate_defense_building(value, reduced, assessment)
                    * super::super::ai_traits::builder_building_want_factor();
                (want > 0.0).then_some(AiBuildChoice {
                    production: Production::Building(building),
                    want: f64::from(want).min(DOMESTIC_WANT_MAX),
                })
            })
            .max_by(|a, b| a.want.total_cmp(&b.want))
    }

    pub(in crate::sim) fn native_city_defense_choice(
        &self,
        city: &City,
    ) -> (Option<AiBuildChoice>, f64) {
        let assessment = self.advisor_guard_city_assessment(city);
        let martial = self.city_martial_law_want(city);
        if assessment.danger == 0 && martial <= 0.0 {
            return (None, martial);
        }
        let danger =
            Self::native_city_defense_danger(assessment, self.city_forecast(city).shield_surplus());
        let count = self.tile_units_ordered(city.x, city.y).count() as i32;
        let Some(kind) = self.production_city_defender_with_assessment(city, danger, assessment)
        else {
            return (None, martial);
        };
        if assessment.defense == 0 && danger > 0 {
            return (
                Some(AiBuildChoice {
                    production: Production::Unit(kind),
                    want: f64::from((1000 + danger) as f32),
                }),
                martial,
            );
        }
        let mut choice = None;
        // military_advisor_choose_build asks dai_find_source_building with a
        // NULL unit type, which skips every class requirement and so offers
        // City Walls against ships or aircraft, and past size 6 where Walls
        // give nothing (Civilopedia BLDG_Walls; `city_walls_0`). Offer
        // instead the first provider, in the same ruleset order, that would
        // reduce the danger some current enemy poses: assess_danger's
        // danger_reduced, which asks the effect table per attacker type.
        // Civil Defense (+50 against land attackers, any size) therefore
        // takes the land danger Walls no longer answer past size 6.
        if assessment.danger > 0
            && assessment.defense != 0
            && let Some((building, reduced)) = self
                .defense_building_danger_reduced(city)
                .into_iter()
                .min_by_key(|&(building, _)| Self::defense_building_order(building))
        {
            // This is the pure impr_buy_gold_cost quote, not the action's
            // founded-this-turn/disorder/bought-production legality gate.
            let production = Production::Building(building);
            let progress = city.progress_on(production);
            let price = 2
                * (self.trait_production_cost(city.owner, production) - progress).max(0)
                * if progress == 0 { 2 } else { 1 };
            let affordable = self.players[city.owner].gold > price;
            let want = self.native_defense_building_want(city, building, reduced, assessment);
            if want > 0.0 && (danger < 101 || count > 1 || assessment.grave == 0 && affordable) {
                let builder_factor = super::super::ai_traits::builder_building_want_factor();
                let want = f64::from(want as f32 * builder_factor);
                choice = Some(AiBuildChoice {
                    production: Production::Building(building),
                    want: if assessment.urgency == 0 {
                        want.min(1000.0)
                    } else {
                        want
                    },
                });
            }
        }
        if danger > 0 && count <= assessment.urgency || martial > 0.0 {
            let want = if assessment.urgency == 0 && kind.stats().defense == 1 {
                // get_city_bonus(HP_Regen) has NULL type, so class-specific
                // Barracks/Port/Airport effects do not satisfy CERTAIN.
                danger.min(25)
            } else {
                danger
            };
            let candidate = AiBuildChoice {
                production: Production::Unit(kind),
                want: f64::from(want as f32 + martial as f32),
            };
            if choice.is_none_or(|old| candidate.want > old.want) {
                choice = Some(candidate);
            }
        }
        (choice, martial)
    }

    #[cfg(test)]
    pub(in crate::sim) fn city_defense_production(&self, city: &City) -> Option<Production> {
        self.native_city_defense_choice(city)
            .0
            .map(|choice| choice.production)
    }

    /// dai_choose_bodyguard: choose the strongest currently buildable unit
    /// with the requested C2C3 role before checking whether it can guard an
    /// eligible charge. Keep the type selector separate from charge scoring
    /// so the ordering remains explicit and testable.
    pub(in crate::sim) fn preferred_bodyguard_type(
        &self,
        city: &City,
        sea: bool,
    ) -> Option<UnitKind> {
        // daimilitary.c:dai_choose_bodyguard deliberately chooses the best
        // defensive type BEFORE checking whether it can serve any charge.
        // The source computes allow_gold from tax and ACTUAL homed upkeep,
        // then queries utype_upkeep_cost(type,NULL,player,Gold). With no unit
        // context HasHomeCity is MAYBE, so every provided Gold Upkeep_Pct
        // row fails CERTAIN and all candidate type gold costs are zero.
        let mut best = None;
        let mut best_desire = 0.0_f32;
        for kind in UnitKind::simple_military() {
            if !Self::guard_defender_role(kind)
                || kind.is_civilian()
                || kind.is_naval() != sea
                || !self.unit_buildable(city, kind)
            {
                continue;
            }
            let stats = kind.stats();
            // Bodyguards use full type firepower; city defense separately
            // applies the bad-city-defender adjustment before this shared score.
            let desire = Self::base_defender_desire(kind, stats.firepower);
            let tied = (f64::from(desire - best_desire)).abs()
                < 0.001 * (f64::from(desire.abs()) + f64::from(best_desire.abs()));
            if desire > best_desire
                || (tied && best.is_none_or(|old: UnitKind| stats.cost <= old.stats().cost))
            {
                best = Some(kind);
                best_desire = desire;
            }
        }
        best
    }

    pub(in crate::sim) fn bodyguard_production_choice(
        &self,
        city: &City,
        sea: bool,
    ) -> Option<(UnitKind, f64)> {
        let kind = self.preferred_bodyguard_type(city, sea)?;
        let mut virtual_unit = self.make_unit(UnitId::VIRTUAL, city.owner, kind, city.x, city.y);
        virtual_unit.set_experience_rank(self.trained_rank(city, kind));
        virtual_unit.hp = virtual_unit.max_hit_points();
        virtual_unit.home_city = Some(city.id);
        self.look_for_ai_charge(&virtual_unit)
            .and_then(|(_, want)| (want > 0.0).then_some((kind, f64::from(want))))
    }

    pub(in crate::sim) fn consider_bodyguard_production(
        &self,
        city: &City,
        sea: bool,
        choice: &mut Option<AiBuildChoice>,
    ) -> bool {
        // dai_unit_consider_bodyguard never overrides a military emergency.
        if choice.is_some_and(|old| old.want >= MILITARY_EMERGENCY_WANT) {
            return false;
        }
        if let Some((kind, want)) = self.bodyguard_production_choice(city, sea)
            && choice.is_none_or(|old| want > old.want)
        {
            *choice = Some(AiBuildChoice {
                production: Production::Unit(kind),
                want,
            });
            true
        } else {
            false
        }
    }

    pub(super) fn military_training_building(
        &self,
        city: &City,
        kind: UnitKind,
    ) -> Option<Building> {
        // dai_find_source_building(EFT_VETERAN_BUILD): effects are examined
        // in ruleset order; only buildable ordinary improvements qualify.
        // All supported provider effects have value1. Wonders/governments
        // are not infrastructure providers, though existing bonuses train.
        let candidates: &[Building] = if kind.is_aircraft() || kind.is_missile() {
            &[Building::AIRPORT]
        } else if kind.is_naval() {
            &[Building::HARBOR]
        } else {
            &[Building::BARRACKS]
        };
        candidates.iter().copied().find(|&building| {
            building.data().genus == Genus::Improvement
                && self.building_blocker(city, building).is_none()
        })
    }

    pub(in crate::sim) fn adjust_military_training_choice(
        &self,
        city: &City,
        choice: &mut AiBuildChoice,
    ) {
        let Production::Unit(kind) = choice.production else {
            return;
        };
        // Civ III's default rank is Regular (rank 1). Training buildings
        // should still replace routine unit advice when they would promote
        // that unit to Veteran; only an existing rank above the default
        // means the city already grants the training effect.
        let default_rank = crate::sim::unit_rules::default_experience_rank();
        if kind.is_civilian() || kind.no_veteran() || self.trained_rank(city, kind) > default_rank {
            return;
        }
        if let Some(building) = self.military_training_building(city, kind) {
            choice.production = Production::Building(building);
            // All six civilizations use the default Builder50. Native int divisions
            // 50/TRAIT_DEFAULT_VALUE(50)/2 yield0, before adding double0.5.
            let builder_factor = super::super::ai_traits::builder_building_want_factor();
            choice.want = f64::from(choice.want as f32 * builder_factor);
        }
    }

    fn routine_military_advice_allowed_with_wonder_city(
        &self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> bool {
        let forecast = self.city_forecast(city);
        let (_, final_unhappy, _) = self.city_feelings(city, forecast.luxury);
        let (_, effect_unhappy, _) = self.city_feelings_after_effects(city, forecast.luxury);
        forecast.shield_surplus() > 0
            && final_unhappy <= effect_unhappy
            && wonder_city != Some(city.id)
    }

    fn pre_offensive_military_advice_with_stage(
        &self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> (Option<AiBuildChoice>, Option<&'static str>, bool, bool) {
        let (mut military, martial) = self.native_city_defense_choice(city);
        let mut stage = military.map(|_| "defense");
        // Source returns its life-saving defense advice before all routine
        // candidates and training when production/happiness/wonder gates fail.
        if !self.routine_military_advice_allowed_with_wonder_city(city, wonder_city) {
            return (military, stage, true, false);
        }
        let mut defensive = military.is_some();
        if self.consider_bodyguard_production(city, false, &mut military) {
            defensive = true;
            stage = Some("bodyguard");
        }
        // Strict wants preserve source ordering among eligible unit choices.
        let consider_unit = |choice: &mut Option<AiBuildChoice>,
                             candidate: Option<(UnitKind, f64)>| {
            if let Some((kind, want)) = candidate
                && want > 0.0
                && choice.is_none_or(|old| want > old.want)
            {
                *choice = Some(AiBuildChoice {
                    production: Production::Unit(kind),
                    want,
                });
                true
            } else {
                false
            }
        };
        let mut severe = military.is_some_and(|old| old.want - martial >= MILITARY_EMERGENCY_WANT)
            && self.city_has_grave_danger(city);
        if !severe {
            if let Some(counter_air) = self.air_defense_production_choice(city)
                && military.is_none_or(|old| counter_air.want > old.want)
            {
                military = Some(counter_air);
                defensive = true;
                stage = Some("defense");
            }
            if self.consider_bodyguard_production(city, true, &mut military) {
                defensive = true;
                stage = Some("bodyguard");
            }
            if !(defensive && military.is_some_and(|old| old.want >= MILITARY_EMERGENCY_WANT))
                && consider_unit(&mut military, self.aircraft_production_choice(city))
            {
                stage = Some("aircraft");
            }
            // daimilitary.c skips attackers in severe danger. A city taking
            // air raids it cannot answer is in that state for counter-air:
            // offensive advice and the training-building swap must not
            // replace its SAM Battery, AA unit or CAP fighter.
            severe = military.is_some_and(|choice| {
                Self::is_counter_air_production(choice.production)
                    && choice.want > DOMESTIC_WANT_MAX
            }) && self.city_under_unanswered_air_attack(city);
        }
        (military, stage, false, severe)
    }

    /// Shared native stages preceding the sea/land offensive callbacks.
    /// Returns (current choice, immediate return, severe-defense return).
    pub(in crate::sim) fn pre_offensive_military_advice_with_wonder_city(
        &self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> (Option<AiBuildChoice>, bool, bool) {
        let (military, _, early, severe) =
            self.pre_offensive_military_advice_with_stage(city, wonder_city);
        (military, early, severe)
    }

    #[cfg(test)]
    pub(in crate::sim) fn military_build_advice(
        &self,
        city: &City,
    ) -> (Option<AiBuildChoice>, Option<AiBuildChoice>) {
        let (before, after, _, _) =
            self.military_build_advice_with_wonder_city(city, self.ai_wonder_city(city.owner));
        (before, after)
    }

    fn military_build_advice_with_wonder_city(
        &self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> (
        Option<AiBuildChoice>,
        Option<AiBuildChoice>,
        bool,
        Option<&'static str>,
    ) {
        let (mut military, mut stage, early, severe) =
            self.pre_offensive_military_advice_with_stage(city, wonder_city);
        let pre_offensive_emergency =
            military.is_some_and(|choice| choice.want >= MILITARY_EMERGENCY_WANT);
        if early {
            return (military, military, pre_offensive_emergency, stage);
        }
        if !severe {
            // kill_something_with performs its comparison BEFORE a ferry
            // replacement truncates want. Accept its final choice directly.
            let before_offense = military.map(|c| (c.production, c.want.to_bits()));
            military = self.cached_offensive_advice(city, military).0;
            if military.map(|c| (c.production, c.want.to_bits())) != before_offense {
                stage = Some("offensive");
            }
            if let Some((kind, want)) = self.hunter_production_choice(city)
                && want > 0.0
                && military.is_none_or(|old| want > old.want)
            {
                military = Some(AiBuildChoice {
                    production: Production::Unit(kind),
                    want,
                });
                stage = Some("hunter");
            }
            if let Some(objective) = self.coordinated_war_objective(city.owner)
                && {
                    let regions = self.continent_labels();
                    let muster_region = self
                        .city_by_id(objective.muster_city)
                        .map(|home| regions[self.map_wrap.index(home.x, home.y)]);
                    objective.muster_city == city.id
                        || (self.war_muster_has_garrison(city)
                            && muster_region == Some(regions[self.map_wrap.index(city.x, city.y)]))
                }
                && !self.city_has_grave_danger(city)
                && !self.war_force_ready(city.owner, objective)
                && {
                    let strategy = self.strategic_priorities(city.owner);
                    !strategy.economic_crisis
                        && (strategy
                            .can_start_optional_war(self.game_rules.aggression.extra_wars())
                            || self.city_by_id(objective.city).is_some_and(|target| {
                                self.ai_war_plan_is_obligated(city.owner, target.owner)
                                    || (!strategy.space_program
                                        && self.at_war(city.owner, target.owner))
                            }))
                }
            {
                let kind = if !self.war_muster_has_garrison(city) {
                    self.production_city_defender_with_assessment(
                        city,
                        0,
                        self.advisor_guard_city_assessment(city),
                    )
                } else if objective.kind == crate::sim::diplomacy::WarObjectiveKind::Naval {
                    let transport_kind = self.buildable_naval_transport_kind(city);
                    let total_capacity: usize = self
                        .units_owned_by(city.owner)
                        .filter(|unit| Self::is_naval_assault_transport(unit.kind))
                        .map(|unit| unit.kind.transport_capacity())
                        .sum();
                    let free_slots: usize = self
                        .units_owned_by(city.owner)
                        .filter(|unit| Self::is_naval_assault_transport(unit.kind))
                        .map(|unit| {
                            unit.kind
                                .transport_capacity()
                                .saturating_sub(self.cargo_count(unit.id))
                        })
                        .sum();
                    let need_transport = total_capacity < 2 || free_slots == 0;
                    if need_transport && let Some(boat_kind) = transport_kind {
                        Some(boat_kind)
                    } else {
                        let carrier = self
                            .city_by_id(objective.muster_city)
                            .and_then(|home| self.available_naval_transport_kind(city.owner, home));
                        let owned_offensive = self
                            .units_owned_by(city.owner)
                            .filter(|unit| Self::can_join_ground_offensive(unit.kind))
                            .count();
                        let owned_bombard = self
                            .units_owned_by(city.owner)
                            .filter(|unit| Self::can_join_bombard_support(unit.kind))
                            .count();
                        let want_bombard = owned_offensive >= 2 && owned_bombard == 0;
                        let bombard_kind = want_bombard
                            .then(|| {
                                UnitKind::all()
                                    .filter(|&kind| {
                                        Self::can_join_bombard_support(kind)
                                            && self.unit_buildable(city, kind)
                                            && carrier.is_none_or(|boat| boat.can_carry(kind))
                                    })
                                    .max_by_key(|kind| {
                                        (
                                            kind.bombard_strength() * kind.bombard_rate(),
                                            std::cmp::Reverse(kind.stats().cost),
                                        )
                                    })
                            })
                            .flatten();
                        bombard_kind.or_else(|| {
                            UnitKind::all()
                                .filter(|&kind| {
                                    Self::can_join_ground_offensive(kind)
                                        && self.unit_buildable(city, kind)
                                        && carrier.is_none_or(|boat| boat.can_carry(kind))
                                })
                                .max_by_key(|kind| {
                                    let stats = kind.stats();
                                    stats.attack * stats.attack * 100 / stats.cost.max(1)
                                })
                        })
                    }
                } else {
                    let owned_offensive = self
                        .units_owned_by(city.owner)
                        .filter(|unit| Self::can_join_ground_offensive(unit.kind))
                        .count();
                    let owned_bombard = self
                        .units_owned_by(city.owner)
                        .filter(|unit| Self::can_join_bombard_support(unit.kind))
                        .count();
                    let want_bombard = owned_offensive >= 2 && owned_bombard == 0;
                    let bombard_kind = want_bombard
                        .then(|| {
                            UnitKind::all()
                                .filter(|&kind| {
                                    Self::can_join_bombard_support(kind)
                                        && self.unit_buildable(city, kind)
                                })
                                .max_by_key(|kind| {
                                    (
                                        kind.bombard_strength() * kind.bombard_rate(),
                                        std::cmp::Reverse(kind.stats().cost),
                                    )
                                })
                        })
                        .flatten();
                    bombard_kind.or_else(|| {
                        UnitKind::all()
                            .filter(|&kind| {
                                Self::can_join_ground_offensive(kind)
                                    && self.unit_buildable(city, kind)
                            })
                            .max_by_key(|kind| {
                                let stats = kind.stats();
                                stats.attack * stats.attack * 100 / stats.cost.max(1)
                            })
                    })
                };
                if let Some(kind) = kind {
                    return (
                        military,
                        Some(AiBuildChoice {
                            production: Production::Unit(kind),
                            want: DOMESTIC_WANT_MAX,
                        }),
                        pre_offensive_emergency,
                        Some("coordinated_muster"),
                    );
                }
            }
            let at_war = (0..self.players.len()).any(|other| {
                other != city.owner
                    && other != BARBARIANS
                    && self.player_alive(other)
                    && self.diplomatic_at_war(city.owner, other)
            });
            if at_war && !self.city_has_grave_danger(city) && !pre_offensive_emergency {
                let offensive_count = self
                    .units_owned_by(city.owner)
                    .filter(|unit| Self::can_join_ground_offensive(unit.kind))
                    .count();
                let bombard_count = self
                    .units_owned_by(city.owner)
                    .filter(|unit| Self::can_join_bombard_support(unit.kind))
                    .count();
                if offensive_count >= 2
                    && bombard_count == 0
                    && let Some(kind) = UnitKind::all()
                        .filter(|&kind| {
                            Self::can_join_bombard_support(kind) && self.unit_buildable(city, kind)
                        })
                        .max_by_key(|kind| {
                            (
                                kind.bombard_strength() * kind.bombard_rate(),
                                std::cmp::Reverse(kind.stats().cost),
                            )
                        })
                {
                    military = Some(AiBuildChoice {
                        production: Production::Unit(kind),
                        want: DOMESTIC_WANT_MAX,
                    });
                    stage = Some("bombard_support");
                }
            }
        }
        let before = military;
        if !severe && let Some(choice) = military.as_mut() {
            let before_prod = choice.production;
            self.adjust_military_training_choice(city, choice);
            if choice.production != before_prod {
                stage = Some("training_building");
            }
        }
        (before, military, pre_offensive_emergency, stage)
    }

    pub(super) fn ai_build_choice_in_place(
        &mut self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> Option<AiBuildChoice> {
        let space_plan = self.space_production_plan(city.owner);
        let upkeep_constrained = self.ai_unit_upkeep_constrained(city.owner);
        self.ai_build_choice_with_worker_cache(
            city,
            wonder_city,
            &mut Default::default(),
            space_plan.as_ref(),
            upkeep_constrained,
        )
    }

    /// True when the civilization is already paying excess-unit gold upkeep and
    /// either faces an economic crisis, sits near its upkeep cash floor, or
    /// already fields a large military relative to its city count.
    pub(in crate::sim) fn ai_unit_upkeep_constrained(&self, owner: usize) -> bool {
        let player = &self.players[owner];
        let unit_cost = Self::excess_unit_cost(player.government);
        if unit_cost <= 0 {
            return false;
        }
        let paid = self.national_unit_gold_upkeep(owner).paid;
        if paid.is_empty() {
            return false;
        }
        let strategy = self.strategic_priorities(owner);
        if strategy.economic_crisis {
            return true;
        }
        let buffer = self.strategic_upkeep_buffer(owner);
        if player.gold < buffer && strategy.projected_income <= unit_cost * 2 {
            return true;
        }
        let city_count = self.cities_owned_by(owner).count();
        let military_count = self
            .units
            .iter()
            .filter(|unit| unit.owner == owner && unit.kind.is_military())
            .count();
        city_count > 0 && military_count >= city_count.saturating_mul(4).saturating_add(4)
    }

    fn ai_build_choice_with_worker_cache(
        &mut self,
        city: &City,
        wonder_city: Option<CityId>,
        worker_cache: &mut WorkMap,
        space_plan: Option<&std::collections::BTreeMap<CityId, Building>>,
        upkeep_constrained: bool,
    ) -> Option<AiBuildChoice> {
        let want_trace = self
            .trace
            .wants::<military_observation::MilitaryProductionDecisionEvent>();
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("advisor.build.military");
        let (_, mut military, pre_offensive_emergency, military_stage) =
            self.military_build_advice_with_wonder_city(city, wonder_city);
        drop(_profile);
        let initial_military = military;
        let mut suppressed_reason: Option<&'static str> = None;
        let mut defensive_emergency = false;
        let selected = 'choose: {
            if pre_offensive_emergency {
                let assessment = self.advisor_guard_city_assessment(city);
                defensive_emergency = assessment.urgency != 0
                    && (!upkeep_constrained
                        || assessment.defense == 0
                        || (assessment.grave > 0
                            && self
                                .tile_units_ordered(city.x, city.y)
                                .filter(|u| {
                                    u.owner == city.owner
                                        && u.kind.is_military()
                                        && !u.kind.is_naval()
                                })
                                .count()
                                < 2));
                if defensive_emergency {
                    break 'choose military;
                }
            }
            if let Some(&building) = space_plan.and_then(|plan| plan.get(&city.id)) {
                if military.is_some() {
                    suppressed_reason = Some("space_plan");
                }
                break 'choose Some(AiBuildChoice {
                    production: Production::Building(building),
                    want: DOMESTIC_WANT_MAX,
                });
            }
            if let Some(AiBuildChoice {
                production: Production::Unit(kind),
                ..
            }) = military
                && Self::is_ai_ferry(kind)
            {
                let city_count = self.player_cities_ordered(city.owner).count();
                let ferry_count = self
                    .units_owned_by(city.owner)
                    .filter(|unit| Self::is_ai_ferry(unit.kind))
                    .count();
                let ferry_cap = if upkeep_constrained {
                    (city_count / 2).max(2)
                } else {
                    city_count.max(4)
                };
                if ferry_count >= ferry_cap {
                    military = None;
                    suppressed_reason = Some("ferry_cap");
                }
            }
            if upkeep_constrained
                && matches!(
                    military,
                    Some(AiBuildChoice {
                        production: Production::Unit(kind),
                        ..
                    }) if kind.conquests_rule().require_support != 0 && !Self::is_ai_ferry(kind)
                )
            {
                military = None;
                suppressed_reason = Some("upkeep_constrained");
            }
            let wartime_demand = !upkeep_constrained
                && military.is_some_and(|choice| choice.want > 0.0)
                && self.ai_on_war_footing(city.owner);
            if wartime_demand && wonder_city != Some(city.id) {
                break 'choose military;
            }
            if wartime_demand && wonder_city == Some(city.id) {
                suppressed_reason = Some("wonder_city");
            }

            // Weight the current order by the shields a cheaper rival would waste.
            let current = city.production;
            let current_cost = self.production_cost(city.owner, current);
            let score = |sim: &Self, production: Production, want: f64, rival: Production| {
                if production == current && rival != current {
                    want * sim.switch_commitment(city, current_cost, rival)
                } else {
                    want
                }
            };
            let mut best = military;
            let mut consider = |sim: &Self, production: Production, want: f64| {
                let want = want.min(DOMESTIC_WANT_MAX);
                if want > 0.0
                    && best.is_none_or(|choice| {
                        score(sim, production, want, choice.production)
                            > score(sim, choice.production, choice.want, production)
                    })
                {
                    best = Some(AiBuildChoice { production, want });
                }
            };
            // The building advisor returns only one candidate. Keep the
            // current legal project in contention even when it loses that
            // shortlist, or a cached score predates the start of construction.
            // Scale a routine 100-point bid by the commitment above parity.
            if wonder_city == Some(city.id)
                && let Production::Building(wonder) = current
                && wonder.data().genus == Genus::GreatWonder
                && self.can_produce(city, current)
            {
                consider(
                    self,
                    current,
                    100.0 * (self.wonder_commitment(city, wonder) - 1.0),
                );
            }
            if !wartime_demand {
                let _profile = profiler.scope("advisor.build.worker");
                if !upkeep_constrained
                    && let Some((kind, want)) =
                        self.worker_production_choice_in_place(city, worker_cache)
                {
                    consider(self, Production::Unit(kind), want);
                }
                drop(_profile);
                let _profile = profiler.scope("advisor.build.settlement");
                if !upkeep_constrained
                    && let Some(choice) = self.cached_settlement_choice(city, wonder_city)
                {
                    consider(self, choice.production, choice.want);
                }
                drop(_profile);
            }
            let _profile = profiler.scope("advisor.build.stable");
            if let Some(choice) =
                self.cached_building_choice(city, wonder_city, space_plan.is_some())
            {
                consider(self, choice.production, choice.want);
            }
            if let Some(choice) = self.danger_defense_building_choice(city, wonder_city) {
                consider(self, choice.production, choice.want);
            }
            drop(_profile);
            if best.is_none()
                && upkeep_constrained
                && !self.city_forecast(city).disorder
                && self.can_change_production(city, Production::Building(Building::COINAGE))
            {
                break 'choose Some(AiBuildChoice {
                    production: Production::Building(Building::COINAGE),
                    want: 1.0,
                });
            }
            if suppressed_reason.is_none()
                && let (Some(mil), Some(chosen)) = (military, best)
                && chosen.production != mil.production
            {
                suppressed_reason = Some("domestic_outbid");
            }
            best
        };
        if want_trace && let Some(chosen) = selected {
            let changed = city.production != chosen.production;
            if changed || suppressed_reason.is_some() {
                let at_war = (0..self.players.len()).any(|other| {
                    other != city.owner
                        && other != BARBARIANS
                        && self.player_alive(other)
                        && self.diplomatic_at_war(city.owner, other)
                });
                let on_war_footing = self.ai_on_war_footing(city.owner);
                let grave_danger = self.city_grave_danger(city);
                self.trace_military_production_decision(
                    military_observation::MilitaryProductionDecisionEvent {
                        owner: city.owner,
                        city_id: city.id,
                        at_war,
                        on_war_footing,
                        upkeep_constrained,
                        grave_danger,
                        emergency: defensive_emergency,
                        selected: chosen.production.name().to_owned(),
                        selected_role: military_observation::production_role(chosen.production),
                        changed,
                        military_candidate: initial_military
                            .map(|c| c.production.name().to_owned()),
                        military_candidate_role: initial_military
                            .map(|c| military_observation::production_role(c.production)),
                        military_stage,
                        military_want: initial_military.map(|c| (c.want * 100.0).round() / 100.0),
                        suppressed_reason,
                    },
                );
            }
        }
        selected
    }

    #[cfg(test)]
    pub(in crate::sim) fn ai_build_choice(&self, city: &City) -> Option<AiBuildChoice> {
        // Whole-world clone on purpose: a test-only preview. The runtime path is
        // `ai_build_choice_mut`, which evaluates in place and restores the city's
        // advice slots and the trace (step 5, SIM_SPLIT_PLAN.md).
        let mut preview = self.clone();
        // City-turn production completion can request advice outside the
        // owner's normal last-activities pass. Give that isolated preview the
        // same read-only spatial indexes used by the regular advisor pass.
        preview.begin_ai_advisor_cache();
        preview
            .ai
            .advisor_cache
            .memos()
            .remember_strategic_priorities_for_preview();
        let wonder_city = preview.ai_wonder_city(city.owner);
        let choice = preview.ai_build_choice_in_place(city, wonder_city);
        preview.end_ai_advisor_cache();
        choice
    }

    /// Mutable fast path for callers that already own `&mut Simulation`: runs
    /// the isolated advisor preview in place with a temporary silent trace
    /// collector and restores the city's cached stable-advice slots instead of
    /// cloning the full `Simulation`.
    pub(in crate::sim) fn ai_build_choice_mut(&mut self, city: &City) -> Option<AiBuildChoice> {
        let already_active = self.ai.advisor_cache.active();
        let saved_trace = std::mem::take(&mut self.trace);
        let saved_city_advice = self.city_advice(city.id).map(|memo| {
            (
                memo.settlement_choice,
                memo.settlement_next,
                memo.building_choice,
                memo.building_next,
            )
        });
        if !already_active {
            self.begin_ai_advisor_cache();
            self.ai
                .advisor_cache
                .memos()
                .remember_strategic_priorities_for_preview();
        }
        let wonder_city = self.ai_wonder_city(city.owner);
        let choice = self.ai_build_choice_in_place(city, wonder_city);
        if !already_active {
            self.end_ai_advisor_cache();
        }
        if let Some((settle_choice, settle_next, build_choice, build_next)) = saved_city_advice {
            self.update_city_advice(city.id, |memo| {
                memo.settlement_choice = settle_choice;
                memo.settlement_next = settle_next;
                memo.building_choice = build_choice;
                memo.building_next = build_next;
            });
        }
        self.trace = saved_trace;
        choice
    }

    pub(in crate::sim) fn prepare_ai_city_defenses(
        &mut self,
        owner: usize,
    ) -> std::collections::BTreeMap<CityId, AiBuildChoice> {
        let profiler = self.trace.profiler();
        let mut choices = std::collections::BTreeMap::new();
        let ids: Vec<_> = self
            .player_cities_ordered(owner)
            .map(|city| city.id)
            .collect();
        let wonder_city = self.ai_wonder_city(owner);
        let space_plan = self.space_production_plan(owner);
        let upkeep_constrained = self.ai_unit_upkeep_constrained(owner);
        // Freeciv daicity.c:dai_manage_cities initializes infracache once
        // before contemplate_terrain_improvements visits the owner's cities.
        // This pass changes production targets, not the tiles, assignments,
        // technology, rates, government or units used by worker evaluation.
        // Share infrastructure values and compatible terrain projections;
        // worker_plan still builds routes and computes arrival per actor.
        // Keep the cache local: spending, city processing and unit movement
        // after this pass can invalidate it, including within the same turn.
        let mut worker_cache = WorkMap::default();
        for id in ids {
            let Some(city) = self.city_by_id(id).cloned() else {
                continue;
            };
            let _profile = profiler.scope("advisor.build.military_tech_wants");
            self.record_ai_military_tech_wants_for_wonder_city(&city, wonder_city);
            drop(_profile);
            if let Some(choice) = self.ai_build_choice_with_worker_cache(
                &city,
                wonder_city,
                &mut worker_cache,
                space_plan.as_ref(),
                upkeep_constrained,
            ) {
                choices.insert(id, choice);
                if city.production != choice.production {
                    self.change_production(id, choice.production);
                }
            }
        }
        choices
    }
}
