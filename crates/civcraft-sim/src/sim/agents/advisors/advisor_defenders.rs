//! Advisor evaluation of city defense needs and defender production.

use super::GuardCityAssessment;
use super::{City, Simulation, UnitKind};
use crate::sim::Unit;
use crate::sim::combat_rules::unit_rating;
use crate::sim::unit_catalog;
use crate::sim::{Production, UnitId};

impl Simulation {
    pub(in crate::sim) fn defender_versus(&self, city: &City, attacker: &Unit) -> Option<Unit> {
        let mut best = None;
        let mut highest = None;
        // Only units that can answer aircraft and missiles counter them;
        // a ground defender is never the answer to an air attacker.
        let versus_air = attacker.kind.is_air_type();
        let candidates = self.buildable_units(
            city,
            UnitKind::simple_military().into_iter().filter(|kind| {
                if versus_air {
                    kind.can_counter_air()
                } else {
                    kind.conquests_rule().unit_type == 0 && kind.stats().defense > 0
                }
            }),
        );
        // Never counter with a unit from an earlier era than the city's newest
        // dedicated defender (Spearman, Pikeman, Musketman, ...), however cheap
        // it is per shield. Newer offensive units do not raise the floor, so an
        // Ancient Spearman stays valid beside a Middle Ages Longbowman.
        let newest_defender_era = candidates
            .iter()
            .filter(|kind| {
                kind.has_ai_strategy(unit_catalog::UnitAiStrategy::Defense)
                    || kind.has_ai_strategy(unit_catalog::UnitAiStrategy::AirDefense)
            })
            .map(|kind| kind.era())
            .max();
        for kind in candidates
            .into_iter()
            .filter(|kind| newest_defender_era.is_none_or(|floor| kind.era() >= floor))
        {
            let mut defender = self.make_unit(UnitId::VIRTUAL, city.owner, kind, city.x, city.y);
            defender.home_city = Some(city.id);
            defender.set_experience_rank(self.trained_rank(city, kind));
            defender.hp = defender.max_hit_points();
            let strength = if versus_air {
                kind.air_defense()
                    .max(kind.stats().attack * i32::from(kind.can_attack_aircraft()))
            } else {
                self.defense_power_against(&defender, city.x, city.y, attacker.kind) * defender.hp
            };
            let score = (
                strength,
                -self.trait_production_cost(city.owner, Production::Unit(kind)),
            );
            if highest.is_none_or(|old| score > old) {
                highest = Some(score);
                best = Some(defender);
            }
        }
        best
    }

    pub(in crate::sim) fn anticipated_city_defender(
        &self,
        city: &City,
        attacker: &Unit,
        arrival: i32,
        production: bool,
    ) -> Option<Unit> {
        let mut defender = self
            .best_defender_id(attacker, city.x, city.y)
            .and_then(|id| self.unit_by_id(id))
            .cloned();
        if production && let Some(unit) = defender.as_mut() {
            unit.hp = unit.max_hit_points();
        }
        if arrival <= 1 {
            return defender;
        }
        let rating = |u: &Unit| {
            unit_rating(
                self.defense_power_against(u, city.x, city.y, attacker.kind),
                u.hp,
            )
        };
        // The reference assumes a buildable counter-unit beyond one turn;
        // it does not gate this conservative forecast on stock or treasury.
        if let Some(future) = self.defender_versus(city, attacker)
            && defender
                .as_ref()
                .is_none_or(|current| rating(&future) > rating(current))
        {
            defender = Some(future);
        }
        defender
    }

    pub(super) fn production_city_defender(&self, city: &City) -> Option<UnitKind> {
        self.production_city_defender_with_assessment(
            city,
            self.advisor_guard_city_assessment(city),
        )
    }

    pub(super) fn production_city_defender_with_assessment(
        &self,
        city: &City,
        assessment: GuardCityAssessment,
    ) -> Option<UnitKind> {
        let output = self.city_forecast(city).shield_surplus();
        let mut air_threat = None;
        UnitKind::simple_military()
            .into_iter()
            .filter(|&kind| {
                kind.conquests_rule().unit_type == 0
                    && kind.stats().defense > 0
                    && (kind.has_ai_strategy(unit_catalog::UnitAiStrategy::Defense)
                        || kind == UnitKind::Warrior
                        || (kind.has_ai_strategy(unit_catalog::UnitAiStrategy::AirDefense)
                            && *air_threat.get_or_insert_with(|| {
                                self.city_threat_arrivals(city)
                                    .any(|(u, _, _)| u.kind.is_fixed_wing_aircraft())
                            })))
                    && self.unit_buildable(city, kind)
            })
            .max_by_key(|&kind| {
                let production = Production::Unit(kind);
                let cost = self.trait_production_cost(city.owner, production);
                let remaining = (cost - city.progress_on(production)).max(0);
                let mut unit = self.make_unit(UnitId::VIRTUAL, city.owner, kind, city.x, city.y);
                unit.set_experience_rank(self.trained_rank(city, kind));
                (
                    assessment.grave > 0 && remaining <= output,
                    kind.stats().defense * unit.max_hit_points(),
                    -remaining,
                    -cost,
                )
            })
    }

    pub(in crate::sim) fn preferred_city_defender(&self, city: &City) -> UnitKind {
        self.production_city_defender(city)
            .unwrap_or(UnitKind::Warrior)
    }
}
