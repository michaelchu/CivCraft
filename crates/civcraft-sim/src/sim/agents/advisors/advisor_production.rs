//! Advisor scoring of city production choices.

use super::{
    AiBuildChoice, Building, City, DOMESTIC_WANT_MAX, GuardCityAssessment, MILITARY_EMERGENCY_WANT,
    Production, Simulation, UnitKind,
};
use crate::sim::CityId;
use crate::sim::Unit;
use crate::sim::UnitId;

impl Simulation {
    const STABLE_ADVICE_RECALC_SPEED: i32 = 5;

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
            if memo.domestic_tech_wants.take().is_some() {
                memo.domestic_tech_next = self.turn;
                invalidated += 1;
            }
        }
        self.trace
            .count_operation("advisor.stable_invalidations", invalidated);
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
}
