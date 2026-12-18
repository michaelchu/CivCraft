//! Conquests `0x44ab10`: what an advance is worth, to trade (and in a village)
//! and to a computer nation choosing its research.
use crate::rules::civilizations::build_often;
use crate::rules::native::CivTrait;
use crate::sim::{Building, Production, Simulation, Tech, unit_catalog::UnitAiStrategy};
mod stock;

struct Profile {
    tech: Tech,
    base: i32,
    // Added to the base when choosing research.
    research: i32,
    // Governor categories, matched with the nation's "build often" list.
    categories: u32,
    double: bool,
    optional: bool,
    parts: i32,
    // Runtime building ID, and its trade and research points if unbuilt.
    wonders: &'static [(usize, i32, i32)],
    // PRTO availability mask, relevant AI roles, whether it needs no resource.
    units: &'static [(u32, u32, bool)],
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
        let (points, discount) = self.advance_points(owner, profile, false);
        let (cost, knowers) = self.advance_cost(owner, tech, 10);
        finish(
            points,
            cost,
            knowers,
            stored,
            self.advance_multiplier(profile),
            discount,
        )
    }

    /// The advance a computer nation researches next (`0x44b450`): the best
    /// score among those it can research now, the first in the BIQ's order on
    /// a tie. It looks at no later goal, and keeps the project until learned.
    pub(in crate::sim) fn best_research(&mut self, owner: usize) -> Tech {
        self.rank_research(owner, |_| true)
    }

    /// Preserve BIQ order and draw only for candidates in this decision.
    pub(super) fn rank_research(&mut self, owner: usize, allowed: impl Fn(Tech) -> bool) -> Tech {
        let science = self
            .cities_owned_by(owner)
            .map(|city| self.city_forecast(city).science)
            .sum();
        let science = self.with_age_of_science(owner, science);
        let mut best = (Tech::FUTURE, 0);
        for profile in stock::PROFILES {
            if allowed(profile.tech) && self.tech_available(owner, profile.tech) {
                let luck = self.rand_below(32) + self.rand_below(32);
                let score = self.research_score(owner, profile, science, luck);
                if score > best.1 {
                    best = (profile.tech, score);
                }
            }
        }
        best.0
    }

    /// `0x44ab10` in its research mode. `luck` is the two rolls below 32.
    fn research_score(&self, owner: usize, profile: &Profile, science: i32, luck: i32) -> i32 {
        let (points, discount) = self.advance_points(owner, profile, true);
        let soon = self
            .research_turns_left(owner, profile.tech, science)
            .map_or(0, |turns| 256 / turns);
        let often = self.players[owner]
            .civilization_id
            .as_deref()
            .map_or(0, build_often);
        let rivals = (0..self.civilization_count)
            .filter(|&other| {
                self.player_alive(other)
                    && self.has_contact(owner, other)
                    && self.players[other].researching == profile.tech
            })
            .count() as i32;
        let mut value = (points + soon + luck) * self.advance_multiplier(profile);
        if often & profile.categories != 0 {
            value = value * 3 / 2;
        }
        settle(value / rivals.clamp(1, 4), discount)
    }

    /// Twice for a government, conscription or mobilization, and twice for a
    /// spaceship part while the Space Race is on.
    fn advance_multiplier(&self, profile: &Profile) -> i32 {
        let space = profile.parts > 0 && self.game_rules.victories.space_race;
        (if profile.double { 2 } else { 1 }) * (if space { 2 } else { 1 })
    }

    /// The points for what an advance brings, and whether its value is cut
    /// because no era needs it. Research rates some of them higher.
    fn advance_points(&self, owner: usize, profile: &Profile, research: bool) -> (i32, bool) {
        let mut points = profile.base + if research { profile.research } else { 0 };
        let mut discount = profile.optional;
        let civilization = self.ai_civilization(owner);
        let race = civilization
            .and_then(|c| stock::NATIONS.iter().position(|&noun| noun == c.noun))
            .map_or(0, |slot| 1u32 << slot);
        let free_fighter = match civilization {
            _ if !research => 4,
            Some(c) if c.has_trait(CivTrait::Militaristic) => 128,
            _ => 64,
        };
        for &(mask, roles, free) in profile.units {
            if mask & race == 0 {
                continue;
            }
            points += 2;
            if roles & 3 != 0 {
                points += 4 + if free { free_fighter } else { 0 };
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
                points += if research { 64 } else { 4 };
            }
            if roles & 0x400 != 0 && !has(UnitAiStrategy::NavalTransport) {
                points += if research { 32 } else { 4 };
            }
        }
        for &(id, trade, study) in profile.wonders {
            if self.great_wonder_available(Building(id)) {
                points += if research { study } else { trade };
            }
        }
        if self.game_rules.victories.space_race {
            points += profile.parts;
        }
        (points, discount)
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
    settle(2 * value / 3, discount)
}

fn settle(mut value: i32, discount: bool) -> i32 {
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
    use crate::sim::HUMAN;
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
    fn score(sim: &Simulation, tech: Tech, science: i32, luck: i32) -> i32 {
        let profile = stock::PROFILES.iter().find(|p| p.tech == tech).unwrap();
        sim.research_score(1, profile, science, luck)
    }

    /// One computer nation with `known` advances and no units, cities or
    /// contacts.
    fn nation(civilization: &str, known: &[Tech]) -> Simulation {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        sim.diplomacy.relations.clear();
        for player in &mut sim.players {
            player.known.clear();
            player.researching = Tech::UNSET;
        }
        sim.players[1].civilization_id = Some(civilization.into());
        sim.players[1].known = known.to_vec();
        sim
    }

    #[test]
    fn restricted_ranking_rolls_only_for_eligible_choices() {
        let mut sim = nation("rome", &[Tech::WARRIOR_CODE, Tech::ALPHABET]);
        sim.random.native = Some(crate::sim::GameRng::new(7));
        let mut expected = sim.clone();
        assert_eq!(sim.rank_research(1, |_| false), Tech::FUTURE);
        assert_eq!(sim.random_snapshot(), expected.random_snapshot());
        assert_eq!(
            sim.rank_research(1, |tech| tech == Tech::WRITING),
            Tech::WRITING
        );
        expected.rand_below(32);
        expected.rand_below(32);
        assert_eq!(sim.random_snapshot(), expected.random_snapshot());
    }

    /// Worked through `0x44ab10` by hand: Rome on its first turn, with a
    /// Warrior and no defender, at one beaker a turn.
    #[test]
    fn rome_opens_with_bronze_working_whatever_the_rolls() {
        let mut sim = nation("rome", &[Tech::WARRIOR_CODE, Tech::ALPHABET]);
        sim.spawn_unit(1, crate::sim::UnitKind::Warrior, 10, 24);
        assert_eq!(score(&sim, Tech::BRONZE_WORKING, 1, 0), 488);
        assert_eq!(score(&sim, Tech::BRONZE_WORKING, 1, 31), 549);
        assert_eq!(score(&sim, Tech::BRONZE_WORKING, 1, 62), 609);
        assert_eq!(score(&sim, Tech::WRITING, 1, 62), 249);
        for seed in 0..20 {
            sim.random.native = Some(crate::sim::GameRng::new(seed));
            assert_eq!(sim.best_research(1), Tech::BRONZE_WORKING);
        }
    }

    /// Worked through `0x44ab10` by hand: Egypt turns from The Republic to
    /// Literature because two nations it knows already research the former.
    #[test]
    fn rivals_on_an_advance_make_another_one_better() {
        let mut sim = nation("egypt", &[]);
        let literature = Tech::from_name("Literature").unwrap();
        let in_turns =
            |sim: &Simulation, tech, turns| (sim.target_cost(1, tech) + turns - 1) / turns;
        let republic = in_turns(&sim, Tech::THE_REPUBLIC, 35);
        let writing = in_turns(&sim, literature, 12);
        assert_eq!(score(&sim, Tech::THE_REPUBLIC, republic, 30), 202);
        for rival in [HUMAN, 2] {
            sim.players[rival].researching = Tech::THE_REPUBLIC;
        }
        assert_eq!(
            score(&sim, Tech::THE_REPUBLIC, republic, 30),
            202,
            "nations it has not met count for nothing"
        );
        sim.create_city(1, 50, 24);
        for rival in [HUMAN, 2] {
            sim.create_city(rival, 10 + 10 * rival as i32, 24);
            sim.make_diplomatic_contact(1, rival);
        }
        assert_eq!(score(&sim, Tech::THE_REPUBLIC, republic, 30), 101);
        assert_eq!(score(&sim, literature, writing, 30), 128);
    }

    #[test]
    fn a_nation_without_science_scores_no_speed() {
        let sim = nation("egypt", &[]);
        assert_eq!(
            score(&sim, Tech::POTTERY, 0, 0),
            settle(
                44 * if build_often("egypt") & 0x98 != 0 {
                    3
                } else {
                    2
                } / 2,
                false
            )
        );
    }

    /// The project stays until it is learned, however much better another
    /// advance has become.
    #[test]
    fn a_computer_nation_keeps_its_project() {
        let mut sim = nation("rome", &[Tech::WARRIOR_CODE, Tech::ALPHABET]);
        sim.create_city(1, 10, 24);
        sim.players[1].researching = Tech::POTTERY;
        sim.players[1].research = 1;
        sim.players[1].research_turns = 1;
        assert_eq!(sim.best_research(1), Tech::BRONZE_WORKING);
        crate::sim::agents::turn::review_government(&mut sim, 1);
        crate::sim::agents::turn::prepare_commerce(&mut sim, 1);
        sim.resolve_research_turn(1, 1);
        assert_eq!(sim.players[1].researching, Tech::POTTERY);
        assert_eq!(sim.players[1].research, 2);
    }

    #[test]
    fn profiles_cover_the_roster_and_only_reference_great_wonders() {
        for tech in Tech::all().filter(|t| t.is_researchable_advance()) {
            assert_eq!(Simulation::biq_advances().filter(|&t| t == tech).count(), 1);
        }
        for p in stock::PROFILES {
            for &(id, _, _) in p.wonders {
                assert_eq!(Building(id).data().genus, crate::rules::Genus::GreatWonder);
            }
        }
        for civ in &crate::rules::native::civilizations().civilizations {
            assert!(stock::NATIONS.contains(&civ.noun.as_str()), "{}", civ.noun);
        }
    }
}
