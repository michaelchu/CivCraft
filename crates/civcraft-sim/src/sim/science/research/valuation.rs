//! Conquests 0x44ab10 with both mode flags clear, used by trades and villages.
use crate::sim::{Building, Production, Simulation, Tech, unit_catalog::UnitAiStrategy};
mod stock;

struct Profile {
    tech: Tech,
    base: i32,
    double: bool,
    optional: bool,
    parts: i32,
    // Runtime building ID, contribution if unbuilt.
    wonders: &'static [(usize, i32)],
    // PRTO availability mask, relevant AI roles, unconditional contribution.
    units: &'static [(u32, u32, i32)],
}

impl Simulation {
    pub(in crate::sim) fn biq_advances() -> impl Iterator<Item = Tech> {
        stock::PROFILES.iter().map(|entry| entry.tech)
    }

    pub(in crate::sim) fn advance_value(&self, owner: usize, tech: Tech) -> i32 {
        let stored = if self.players[owner].researching == tech {
            self.players[owner].research
        } else {
            0
        };
        self.advance_value_with_progress(owner, tech, stored)
    }

    pub(in crate::sim) fn advance_value_with_progress(
        &self,
        owner: usize,
        tech: Tech,
        stored: i32,
    ) -> i32 {
        let Some(profile) = stock::PROFILES.iter().find(|p| p.tech == tech) else {
            return 0;
        };
        let mut points = profile.base;
        let mut discount = profile.optional;
        let race = self
            .ai_civilization(owner)
            .and_then(|c| stock::NATIONS.iter().position(|&noun| noun == c.noun))
            .map_or(0, |slot| 1u32 << slot);
        for &(mask, roles, bonus) in profile.units {
            if mask & race == 0 {
                continue;
            }
            points += bonus;
            if roles & 3 != 0 {
                discount = false;
            }
            let has = |role| {
                self.units
                    .iter()
                    .any(|u| u.owner == owner && u.kind.has_ai_strategy(role))
            };
            if roles & 2 != 0
                && !has(UnitAiStrategy::Defense)
                && !self.cities_owned_by(owner).any(|city| {
                    matches!(city.production,
                    Production::Unit(kind) if kind.has_ai_strategy(UnitAiStrategy::Defense))
                })
            {
                points += 4;
            }
            if roles & 0x400 != 0 && !has(UnitAiStrategy::NavalTransport) {
                points += 4;
            }
        }
        for &(id, value) in profile.wonders {
            if self.great_wonder_available(Building(id)) {
                points += value;
            }
        }
        let space = profile.parts > 0 && self.game_rules.victories.space_race;
        if space {
            points += profile.parts;
        }
        let (cost, knowers) = self.advance_cost(owner, tech, 10);
        let multiplier = (if profile.double { 2 } else { 1 }) * (if space { 2 } else { 1 });
        finish(points, cost, knowers, stored, multiplier, discount)
    }
}

fn finish(
    points: i32,
    cost: i32,
    knowers: i32,
    stored: i32,
    multiplier: i32,
    discount: bool,
) -> i32 {
    let mut value = (points + cost) * multiplier;
    if knowers < 2 {
        value *= 2;
    }
    value = (i64::from(value) * i64::from((cost - stored).max(0)) / i64::from(cost)) as i32;
    value = 2 * value / 3;
    // All stock flavour masks are empty. The neutral multiplier is 1.3.
    value = 13 * value / 10;
    if discount {
        value = 2 * value / 3;
    }
    value.max(10)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pottery_and_contact_count_follow_the_original_truncations() {
        let pottery = &stock::PROFILES[3];
        assert_eq!(pottery.tech, Tech::POTTERY);
        assert_eq!(pottery.base, 44);
        assert_eq!(finish(pottery.base, 43, 1, 0, 1, false), 150);
        assert_eq!(finish(pottery.base, 43, 1, 20, 1, false), 80);
        assert_eq!(finish(41, 100, 1, 0, 1, false), 244);
        assert_eq!(finish(41, 100, 2, 0, 1, false), 122);
        assert_eq!(finish(41, 100, 2, 100, 1, false), 10);
    }
    #[test]
    fn profiles_cover_the_roster_and_only_reference_great_wonders() {
        for tech in Tech::all().filter(|t| t.is_researchable_advance()) {
            assert_eq!(Simulation::biq_advances().filter(|&t| t == tech).count(), 1);
        }
        for p in stock::PROFILES {
            for &(id, _) in p.wonders {
                assert_eq!(Building(id).data().genus, crate::rules::Genus::GreatWonder);
            }
        }
        for civ in &crate::rules::native::civilizations().civilizations {
            assert!(stock::NATIONS.contains(&civ.noun.as_str()), "{}", civ.noun);
        }
    }
}
