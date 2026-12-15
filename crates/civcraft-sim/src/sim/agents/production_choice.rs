//! Production choice for AI cities and for cities that lost their target.
//!
//! City processing calls `choose_ai_production_mut` when a build completes
//! with nothing queued or a city changes hands. It lived in
//! `urban/cities/production.rs` and reached the advisors through
//! `agents::turn::build_advice`; it moved here so city production does not
//! name the AI folder (B5 follow-up 5).

use crate::sim::{Building, City, CityId, Production, Simulation, UnitKind};

impl Simulation {
    #[cfg(test)]
    pub(crate) fn choose_ai_production(&self, owner: usize, city_id: CityId) -> Production {
        let Some(city) = self.city_by_id(city_id) else {
            return Production::Unit(UnitKind::Warrior);
        };
        if self.is_classic(owner) {
            if let Some(choice) = self.ai_build_choice(city)
                && self.can_produce(city, choice.production)
            {
                return choice.production;
            }
        } else {
            for (wanted, building) in [
                (city.size >= 4, Building::TEMPLE),
                (city.size >= 4, Building::GRANARY),
                (city.size >= 2, Building::LIBRARY),
                (city.size >= 3, Building::MARKETPLACE),
                (city.size >= self.city_size_limit(city), Building::AQUEDUCT),
            ] {
                if wanted && self.building_blocker(city, building).is_none() {
                    return Production::Building(building);
                }
            }
        }
        self.ai_fallback_production(city)
    }

    pub(in crate::sim) fn choose_ai_production_mut(
        &mut self,
        owner: usize,
        city_id: CityId,
    ) -> Production {
        let Some(city) = self.city_by_id(city_id).cloned() else {
            return Production::Unit(UnitKind::Warrior);
        };
        if self.is_classic(owner) {
            // A replacement must be legal for this civilization and city.
            // Otherwise use the same fallback as an empty recommendation.
            if let Some(choice) = self.ai_build_choice_mut(&city)
                && self.can_produce(&city, choice.production)
            {
                return choice.production;
            }
        } else {
            for (wanted, building) in [
                (city.size >= 4, Building::TEMPLE),
                (city.size >= 4, Building::GRANARY),
                (city.size >= 2, Building::LIBRARY),
                (city.size >= 3, Building::MARKETPLACE),
                (city.size >= self.city_size_limit(&city), Building::AQUEDUCT),
            ] {
                if wanted && self.building_blocker(&city, building).is_none() {
                    return Production::Building(building);
                }
            }
        }
        self.ai_fallback_production(&city)
    }

    /// Default AI target when the advisors want nothing: the (possibly
    /// upgraded) Warrior, or Coinage when the civilization can build neither
    /// units nor buildings so shields are not stranded on an impossible item.
    pub(in crate::sim) fn ai_fallback_production(&self, city: &City) -> Production {
        let warrior = self.worklist_replacement(city, Production::Unit(UnitKind::Warrior));
        if self.can_produce(city, warrior) {
            warrior
        } else {
            Production::Building(Building::COINAGE)
        }
    }
}
