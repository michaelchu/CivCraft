//! Compare useful, concurrent projects on a 0–100 scale. These are policy
//! estimates, never extra resources. The local planner still has to find a
//! legal and affordable way to carry out a project.
use super::{Director, Strategy, forecast::Outlook};
use crate::sonata::builds::Category;
use civcraft_sim::agent_api::{Tech, view::NationalPreferences};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Objective {
    #[default]
    Defense,
    Expansion,
    Economy,
    Science,
    Culture,
    Offense,
    Maritime,
    Diplomacy,
    Industry,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Priorities {
    pub(crate) defense: u8,
    pub(crate) expansion: u8,
    pub(crate) economy: u8,
    pub(crate) science: u8,
    pub(crate) culture: u8,
    pub(crate) offense: u8,
    pub(crate) maritime: u8,
    pub(crate) diplomacy: u8,
    pub(crate) industry: u8,
}

impl Priorities {
    pub(super) fn get_mut(&mut self, goal: Objective) -> &mut u8 {
        match goal {
            Objective::Defense => &mut self.defense,
            Objective::Expansion => &mut self.expansion,
            Objective::Economy => &mut self.economy,
            Objective::Science => &mut self.science,
            Objective::Culture => &mut self.culture,
            Objective::Offense => &mut self.offense,
            Objective::Maritime => &mut self.maritime,
            Objective::Diplomacy => &mut self.diplomacy,
            Objective::Industry => &mut self.industry,
        }
    }

    pub(super) fn get(mut self, goal: Objective) -> u8 {
        *self.get_mut(goal)
    }

    pub(super) fn ranked(self) -> [(Objective, u8); 9] {
        use Objective::*;
        let mut candidates = [
            Defense, Expansion, Economy, Science, Culture, Offense, Maritime, Diplomacy, Industry,
        ]
        .map(|g| (g, self.get(g)));
        candidates.sort_by_key(|&(_, score)| std::cmp::Reverse(score));
        candidates
    }

    pub(super) fn protect(&mut self, crisis: bool, recovering: bool, o: &Outlook) {
        if o.ports == 0 {
            self.maritime = 0;
        }
        if o.contacts == 0 {
            self.diplomacy = 0;
        }
        if crisis || recovering {
            self.offense = self.offense.min(if crisis { 10 } else { 35 });
            self.expansion = self.expansion.min(if crisis { 20 } else { 48 });
            self.defense = self.defense.max(if crisis { 96 } else { 74 });
            if o.money.insolvent {
                self.economy = 100;
            }
            if crisis {
                self.culture = self.culture.min(48);
                self.science = self.science.min(58);
            }
        }
        if o.cities == 0 {
            self.expansion = 100;
        }
    }

    pub(super) fn unlock_weight(self, category: Category) -> f64 {
        let priority = match category {
            Category::Science => self.science,
            Category::Culture => self.culture,
            Category::Happiness => self.culture.max(self.economy),
            Category::Growth => self.expansion,
            Category::Gold => self.economy,
            Category::Production => self.industry,
            Category::Defence => self.defense,
            Category::Military => self.offense.max(self.defense),
            Category::Wonder => return 1.0,
        };
        // Enable marginal unlocks to change order without making an
        // unaffordable, redundant or useless building valuable.
        1. + (f64::from(priority) - 50.) / 140.
    }
}

fn score(value: i32) -> u8 {
    value.clamp(0, 100) as u8
}

pub(super) fn assess(
    t: Strategy,
    national: Option<NationalPreferences>,
    o: &Outlook,
    d: &Director,
) -> Priorities {
    // Bits in conquests.biq RACE build often. Only an enabling preference:
    // e.g. a landlocked country cannot pursue a naval plan on this basis.
    let often = |bit: u32| 5 * i32::from(national.is_some_and(|n| n.build_often & (1 << bit) != 0));
    let starting = |tech| {
        5 * i32::from(o.age <= 45 && national.is_some_and(|n| n.starting_techs.contains(&tech)))
    };
    let bonus = |active, points| if active { points } else { 0 };
    let opening = o.cities < 5 && o.age < 100;
    let room = o.frontier || opening;
    let safe = !o.exposed && !o.lost_city;
    // Value the fraction of a 100-turn investment that can still be used.
    // Lump-sum emergency defense and tactical equipment pay back at once.
    let lasting = |points: i32| points * (o.left.min(100) as i32) / 100;
    let coastal = o.ports > 0;
    let isolated = o.contacts == 0 && o.age > 12;
    let sea_threat = d.fronts.coastal_pressure() || d.fronts.lost_at_sea();
    let navy = d.signature.is_some_and(|k| k.is_naval());
    let flexible = d
        .signature
        .is_some_and(|k| k.stats().defense >= k.stats().attack);
    let window = i32::from(d.window) / 5;
    let growth = bonus(t.agricultural, if o.rivers > 0 { 19 } else { 12 });
    let threat = bonus(o.exposed, 24) + bonus(o.uncovered, 12) + bonus(o.war, 15);
    Priorities {
        defense: score(
            33 + threat
                + bonus(o.shrinking || o.depleted, 10)
                + often(1)
                + starting(Tech::BRONZE_WORKING)
                + bonus(t.militaristic, 6)
                + bonus(flexible && !navy, window / 2),
        ),
        expansion: score(
            lasting(if room { 45 } else { 20 })
                + bonus(opening, 23)
                + bonus(
                    room,
                    growth + bonus(t.expansionist, 15) + starting(Tech::POTTERY) + often(3),
                )
                + bonus(o.frontier, 12)
                - bonus(o.war, 16)
                - bonus(o.money.tight, 9),
        ),
        economy: score(
            42 + bonus(o.money.tight, 29)
                + bonus(o.money.gold10 < 0, 10)
                + bonus(t.commercial, 18)
                + often(11).max(often(12))
                + bonus(o.disorder, 12),
        ),
        science: score(
            lasting(46 + bonus(t.scientific, 22) + often(10) + starting(Tech::ALPHABET))
                + bonus(o.behind, 14)
                + bonus(safe && !o.money.tight, 8)
                - bonus(o.exposed, 12),
        ),
        culture: score(
            lasting(32 + bonus(t.religious, 22) + often(14) + starting(Tech::CEREMONIAL_BURIAL))
                + bonus(o.disorder, 22)
                + often(9)
                + bonus(!o.frontier && safe, 8),
        ),
        offense: score(
            27 + bonus(o.war, 31)
                + bonus(!navy, window)
                + bonus(t.militaristic, 14)
                + (i32::from(d.aggression) - 3) * 5
                + starting(Tech::WARRIOR_CODE)
                + often(0).max(often(2)).max(often(6))
                + bonus(o.idle_army, 7)
                - bonus(o.depleted || o.uncovered, 14)
                - 9 * i32::from(d.fronts.setbacks())
                - bonus(o.money.tight, 9),
        ),
        maritime: if coastal {
            score(
                27 + bonus(2 * o.ports >= o.cities, 12)
                    + bonus(t.seafaring, 23)
                    + bonus(isolated, 22)
                    + bonus(navy, window)
                    + often(5)
                    + bonus(t.expansionist && o.frontier, 7)
                    + bonus(sea_threat, 26),
            )
        } else {
            0
        },
        diplomacy: if o.contacts > 0 {
            score(
                39 + bonus(t.commercial, 13)
                    + bonus(t.expansionist, 9)
                    + bonus(t.seafaring && coastal, 6)
                    + bonus(o.war || d.rival.is_some(), 15)
                    + bonus(o.money.tight, 7)
                    + often(13),
            )
        } else {
            0
        },
        industry: score(
            lasting(
                41 + bonus(t.industrious, 21)
                    + starting(Tech::MASONRY)
                    + often(4).max(often(8))
                    + often(7)
                    + growth / 2,
            ) + bonus(o.stalled && safe, 13)
                + bonus(o.depleted, 9),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::Government;

    fn peaceful() -> Outlook {
        Outlook {
            age: 40,
            left: 500,
            ports: 1,
            cities: 2,
            frontier: true,
            contacts: 1,
            ..Default::default()
        }
    }

    #[test]
    fn all_eight_inclinations_are_conditional() {
        let mut o = peaceful();
        let d = Director {
            aggression: 3,
            ..Default::default()
        };
        let neutral = assess(Strategy::default(), None, &o, &d);
        for (t, goal) in [
            (
                Strategy {
                    agricultural: true,
                    ..Default::default()
                },
                Objective::Expansion,
            ),
            (
                Strategy {
                    expansionist: true,
                    ..Default::default()
                },
                Objective::Expansion,
            ),
            (
                Strategy {
                    commercial: true,
                    ..Default::default()
                },
                Objective::Economy,
            ),
            (
                Strategy {
                    industrious: true,
                    ..Default::default()
                },
                Objective::Industry,
            ),
            (
                Strategy {
                    seafaring: true,
                    ..Default::default()
                },
                Objective::Maritime,
            ),
            (
                Strategy {
                    religious: true,
                    ..Default::default()
                },
                Objective::Culture,
            ),
            (
                Strategy {
                    scientific: true,
                    ..Default::default()
                },
                Objective::Science,
            ),
            (
                Strategy {
                    militaristic: true,
                    ..Default::default()
                },
                Objective::Offense,
            ),
        ] {
            let p = assess(t, None, &o, &d);
            assert!(p.get(goal) > neutral.get(goal), "{goal:?}");
        }
        o.ports = 0;
        assert_eq!(
            assess(
                Strategy {
                    seafaring: true,
                    ..Default::default()
                },
                None,
                &o,
                &d
            )
            .maritime,
            0
        );
        o.age = 250;
        o.frontier = false;
        assert_eq!(
            assess(
                Strategy {
                    expansionist: true,
                    ..Default::default()
                },
                None,
                &o,
                &d
            )
            .expansion,
            assess(Strategy::default(), None, &o, &d).expansion
        );
    }

    #[test]
    fn preferences_do_not_override_a_loss_or_make_a_permanent_opening() {
        let mut o = peaceful();
        let mut d = Director {
            aggression: 5,
            ..Default::default()
        };
        let n = NationalPreferences {
            starting_techs: [Tech::ALPHABET, Tech::MASONRY],
            aggression: 2,
            build_often: 1,
            favorite: Government::MONARCHY,
            shunned: Government::REPUBLIC,
        };
        let plan = |o: &Outlook, d: &Director| assess(Strategy::default(), Some(n), o, d);
        let p = plan(&o, &d);
        o.age = 80;
        assert!(p.industry > plan(&o, &d).industry);
        assert!(p.offense > assess(Strategy::default(), None, &o, &d).offense);
        o.lost_city = true;
        d.respond(80, &o);
        let mut p = plan(&o, &d);
        p.protect(d.crisis, d.recovering, &o);
        assert_eq!(p.ranked()[0].0, Objective::Defense);
        o.lost_city = false;
        d.respond(81, &o);
        assert!(!d.crisis && d.recovering);
        d.respond(92, &o);
        assert!(!d.recovering);
    }
}
