//! E16: research by what each advance unlocks.
//!
//! ```text
//! r(t) = ( Σ_unlocked posture_weight(category) · value(item) + goal_bonus(t) ) / tech_cost(t)
//! ```
//!
//! An advance's items are the buildings and wonders whose catalog
//! requirements name it, valued as E9 values them in each of our cities (a
//! wonder in its best city), and the governments it allows, valued (wave
//! 8A) by the gain in E10's `V` the view estimates for each, times
//! `GOVERNMENT_TECH_FACTOR`. Units are not valued one by one: in the War
//! posture the advances of the military ladder are worth
//! `MILITARY_TECH_VALUE` instead. In peace, while the strike force's
//! target outmatches our best attacker (wave 4A) and no better government
//! is left to research, the next advance up the [`attack_ladder`] (read
//! from the unit rules) that unlocks a stronger attacker is worth
//! `STRIKE_TECH_VALUE`. Wave 6A adds the same lean for siege units: while
//! a campaign or strike target exists and no better government is left to
//! research, the next advance up the [`siege_ladder`] past our best siege
//! unit (Mathematics for the Catapult first) is worth `SIEGE_TECH_VALUE`.
//! Wave 7A lifts the government gate from both leans, which then rarely
//! applied: they work under any government, at `LEAN_GOVERNMENT_SHARE` of
//! their value while a better government is still to research, and the
//! attack lean also applies while any campaign or strike target exists.
//!
//! Wave 5B adds two terms of its own. The next advance up the stand-in
//! [`defence_ladder`] that unlocks a better city defender than our best is
//! worth `DEFENCE_TECH_VALUE`, and Masonry (City Walls) `WALLS_TECH_VALUE`,
//! while a rival menaces us (E7's `menace`), a `DEFENCE_TECH_CALM_SHARE` of
//! that otherwise. And an advance the met rivals know is worth
//! `CATCH_UP_VALUE` times the share of them that know it, read from the
//! trade tables (what each could hand us), so Sonata keeps up with its
//! neighbours: the classic AI fears a nation for each advance it leads by.
//!
//! At each review the strategy layer picks a goal: the advance within
//! `GOAL_DEPTH` unknown advances whose value per research cost of its whole
//! path is highest. Each missing prerequisite on its path gets
//! `goal value / path length`.

use super::builds::{self, CityState, EmpireState, Genus, posture_weight};
use super::campaigns;
use super::constants::{
    CATCH_UP_VALUE, DEFENCE_TECH_CALM_SHARE, DEFENCE_TECH_VALUE, DESPOTISM_EXIT_TECH_VALUE,
    GOAL_DEPTH, GOVERNMENT_GOAL_DEPTH, GOVERNMENT_TECH_FACTOR, LEAN_GOVERNMENT_SHARE,
    MILITARY_TECH_VALUE, OUTCLASSED_TECH_FACTOR, SIEGE_TECH_VALUE, STRIKE_TECH_VALUE,
    WALLS_TECH_VALUE,
};
mod routes;
use super::defense;
use super::economy::{capital, spare_gold};
use super::geometry::Grid;
use super::memory::{Memory, Posture};
use super::plans::best_defender;
use super::strategy;
use civcraft_sim::agent_api::{
    Building, BuildingRequirement, Government, Pact, SeatView, Tech, UnitKind,
};
use std::collections::BTreeMap;

/// Snapshot our own advances once for repeated unit and diplomacy checks.
/// Research choices omit locked eras as well as completed technologies.
pub(crate) struct Knowledge {
    known: Vec<bool>,
}

impl Knowledge {
    pub(crate) fn new(view: &SeatView<'_>) -> Self {
        let mut known = vec![false; Tech::storage_len()];
        for tech in Tech::all() {
            known[tech.0] = view.knows_advance(tech);
        }
        Self { known }
    }

    pub(crate) fn knows(&self, tech: Tech) -> bool {
        self.known.get(tech.0).copied().unwrap_or(false)
    }
}

/// Advances that matter for war (the War posture's military ladder): the
/// interface does not say which advance a unit needs.
pub(crate) fn military_ladder() -> Vec<Tech> {
    [
        Some(Tech::BRONZE_WORKING),
        Some(Tech::WARRIOR_CODE),
        Some(Tech::IRON_WORKING),
        Some(Tech::HORSEBACK_RIDING),
        Some(Tech::MATHEMATICS),
        Some(Tech::FEUDALISM),
        Tech::from_name("Chivalry"),
        Tech::from_name("Gunpowder"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Wave 4A: the advance that unlocks each attacker any civilization may
/// build (a strike force's kind of unit), lowest assault capability first, read from
/// the unit rules (`UnitKind::required_tech`).
pub(crate) fn attack_ladder() -> Vec<(Tech, UnitKind)> {
    let mut ladder: Vec<(Tech, UnitKind)> = UnitKind::all()
        .filter(|&kind| kind.is_common() && campaigns::is_strike_kind(kind))
        .filter_map(|kind| Some((kind.required_tech()?, kind)))
        .collect();
    ladder.sort_by_key(|&(tech, kind)| (campaigns::strike_value(kind), tech.0, kind.index()));
    ladder
}

/// Wave 6A: the advance that unlocks each siege unit any civilization may
/// build ([`campaigns::is_siege`]), weakest bombard run first, read from the
/// unit rules like [`attack_ladder`].
pub(crate) fn siege_ladder() -> Vec<(Tech, UnitKind)> {
    let mut ladder: Vec<(Tech, UnitKind)> = UnitKind::all()
        .filter(|&kind| kind.is_common() && campaigns::is_siege(kind))
        .filter_map(|kind| Some((kind.required_tech()?, kind)))
        .collect();
    ladder.sort_by_key(|&(tech, kind)| (siege_power(kind), tech.0, kind.index()));
    ladder
}

/// A siege unit's bombard per run.
fn siege_power(kind: UnitKind) -> i32 {
    let stats = kind.stats();
    stats.bombard * stats.rate_of_fire
}

/// Wave 5B: the advances that unlock each better city defender, a stand-in
/// table like [`attack_ladder`] (the pairs are those of
/// `data/rulesets/civcraft/content/units.toml`).
pub(crate) fn defence_ladder() -> Vec<(Tech, UnitKind)> {
    [
        ("Bronze Working", UnitKind::Spearman),
        ("Feudalism", UnitKind::Pikeman),
        ("Gunpowder", UnitKind::Musketman),
        ("Nationalism", UnitKind::Rifleman),
        ("Replaceable Parts", UnitKind::Infantry),
        ("Computers", UnitKind::MechInfantry),
    ]
    .into_iter()
    .filter_map(|(name, kind)| Some((Tech::from_name(name)?, kind)))
    .collect()
}

/// Wave 5B: E16's defensive values, by advance: the next step up the
/// defence ladder past our best city defender, and Masonry while unknown;
/// in full while a rival menaces us, a share otherwise.
fn defence_values(
    view: &SeatView<'_>,
    memory: &Memory,
    knowledge: &Knowledge,
    menaced: bool,
) -> Vec<(Tech, f64)> {
    let share = if !menaced {
        DEFENCE_TECH_CALM_SHARE
    } else if defense::outclassed(view, memory).is_some() {
        OUTCLASSED_TECH_FACTOR
    } else {
        1.0
    };
    let best = view
        .cities()
        .iter()
        .filter_map(best_defender)
        .map(|kind| kind.stats().defense)
        .max()
        .unwrap_or(0);
    let mut values: Vec<(Tech, f64)> = defence_ladder()
        .into_iter()
        .filter(|(_, kind)| kind.stats().defense > best)
        .map(|(tech, _)| tech)
        .find(|&tech| !knowledge.knows(tech))
        .map(|tech| (tech, share * DEFENCE_TECH_VALUE))
        .into_iter()
        .collect();
    if !knowledge.knows(Tech::MASONRY) {
        values.push((Tech::MASONRY, share * WALLS_TECH_VALUE));
    }
    values
}

/// Whether we are at war or a rival menaces us (E7's `menace`).
fn menaced(view: &SeatView<'_>, memory: &Memory) -> bool {
    let relations = view.relations();
    memory.posture == Posture::War
        || relations.iter().any(|relation| relation.pact == Pact::War)
        || view
            .rivals_met()
            .into_iter()
            .any(|rival| defense::menace(view, memory, &relations, rival) > 0)
}

/// Wave 5B: for each advance the met rivals could hand us (their trade
/// tables), `CATCH_UP_VALUE` times the share of the rivals met that know it.
fn catch_up_values(view: &SeatView<'_>) -> BTreeMap<usize, f64> {
    let rivals = view.rivals_met();
    let mut values: BTreeMap<usize, f64> = BTreeMap::new();
    if rivals.is_empty() {
        return values;
    }
    let share = CATCH_UP_VALUE / rivals.len() as f64;
    for rival in rivals {
        let Some(table) = view.trade_table(rival) else {
            continue;
        };
        for tech in table.theirs {
            *values.entry(tech.0).or_insert(0.0) += share;
        }
    }
    values
}

/// Catalog order, deduplicating repeated requirements without formatting
/// the entire building catalog once per technology and per review.
fn unlocks_by_advance() -> BTreeMap<usize, Vec<Building>> {
    let mut unlocks = BTreeMap::<usize, Vec<Building>>::new();
    for building in Building::all() {
        for &(requirement, present) in building.data().requirements.iter() {
            if let (BuildingRequirement::Tech(index), true) = (requirement, present) {
                let list = unlocks.entry(index).or_default();
                if list.last() != Some(&building) {
                    list.push(building);
                }
            }
        }
    }
    unlocks
}

/// E16's valuation, built once per decision.
pub(crate) struct Research {
    route: Option<routes::Policy>,
    era_steps: Vec<Tech>,
    signature: Option<(Tech, f64)>,
    posture: Posture,
    /// Value of each building (by catalog index) to the empire: summed over
    /// our cities, a wonder at its best city.
    building_values: Vec<f64>,
    /// Buildings each advance unlocks.
    unlocks: BTreeMap<usize, Vec<Building>>,
    /// Wave 8A: E10's gain in `V` of each other government
    /// ([`strategy::government_gains`]).
    government_gains: Vec<(Government, f64)>,
    /// Wave 14: whether we are in Despotism (`DESPOTISM_EXIT_TECH_VALUE`).
    despotism: bool,
    military: Vec<Tech>,
    /// Wave 4A: the next unknown advance up the attack ladder unlocking an
    /// attacker stronger than our best, worth `STRIKE_TECH_VALUE` while the
    /// strike note says outmatched.
    stronger_attacker: Option<(Tech, f64)>,
    /// Wave 6A: the next unknown advance up the siege ladder unlocking a
    /// siege unit better than our best, worth `SIEGE_TECH_VALUE` while a
    /// campaign or strike target exists.
    stronger_siege: Vec<Tech>,
    /// Wave 7A: the share of the attack and siege leans kept
    /// (`LEAN_GOVERNMENT_SHARE` while a better government is still to
    /// research).
    lean_share: f64,
    /// Wave 5B: the defensive advances' values ([`defence_values`]).
    defence: Vec<(Tech, f64)>,
    /// Wave 5B: keeping up with the neighbours ([`catch_up_values`]).
    catch_up: BTreeMap<usize, f64>,
}

impl Research {
    pub(crate) fn new(view: &SeatView<'_>, memory: &Memory) -> Self {
        let grid = Grid::new(view);
        let capital = capital(view);
        let empire = EmpireState {
            investment: Default::default(),
            victory: memory.victory,
            posture: memory.posture,
            rates: view.rates(),
            spare_gold: spare_gold(view, memory).max(1),
            wonder_allowed: true,
            exposed: false,
            front: 0,
            outclassed: false,
        };
        let states: Vec<CityState> = view
            .cities()
            .iter()
            .filter_map(|city| {
                CityState::read(
                    view,
                    grid,
                    city,
                    capital,
                    memory.profile.planning.corruption_weight,
                )
            })
            .collect();
        let traits = super::civilization::Strategy::read(view);
        let safe = !matches!(memory.posture, Posture::War | Posture::Recover);
        let building_values = Building::all()
            .map(|building| {
                let worth = |state: &CityState| {
                    if state.buildings.contains(&building) {
                        return 0.0;
                    }
                    builds::value(building, state, &empire).map_or(0.0, |(category, value)| {
                        memory.director.research_weight(category)
                            * traits.unlock(category, safe, state.coastal)
                            * memory.victory.weight(category)
                            * posture_weight(memory.posture, category)
                            * value
                    })
                };
                if builds::genus(building) == Genus::Great {
                    states.iter().map(worth).fold(0.0, f64::max)
                } else {
                    states.iter().map(worth).sum()
                }
            })
            .collect();
        let unlocks = unlocks_by_advance();
        // A target to take: a running campaign, a campaign's demand or a
        // strike force's plan.
        let target = !memory.campaigns.notes.is_empty()
            || memory.campaigns.demand.is_some()
            || memory.strike.is_some();
        let outmatched =
            memory.posture != Posture::War && memory.strike.is_some_and(|note| note.outmatched);
        let best_capability = view
            .cities()
            .iter()
            .filter_map(|c| campaigns::attacker_for(c, memory.director.enabled))
            .map(campaigns::strike_value)
            .max()
            .unwrap_or(0);
        // Only the next step up each ladder, so that the leans stay modest.
        // Wave 7A: they work under any government; while a better one is
        // still to research they keep `LEAN_GOVERNMENT_SHARE` of their
        // value, so the government stays first.
        let government_gains = strategy::government_gains(view, memory);
        let knowledge = Knowledge::new(view);
        let government_ahead = government_gains.iter().any(|&(government, gain)| {
            gain > 0.0
                && government
                    .requirement()
                    .is_some_and(|tech| !knowledge.knows(tech))
        });
        let lean_share = if government_ahead {
            LEAN_GOVERNMENT_SHARE
        } else {
            1.0
        };
        // Wave 7A: a target to take leans towards the next attacker too, not
        // only an outmatched strike force (wave 4A).
        let stronger_attacker = (outmatched || target)
            .then(|| {
                attack_ladder()
                    .into_iter()
                    .find(|&(tech, kind)| {
                        campaigns::strike_value(kind) > best_capability && !knowledge.knows(tech)
                    })
                    .map(|(tech, kind)| {
                        // Missing inputs reduce immediate value. Keep the option to
                        // obtain them later, especially if they are not revealed yet.
                        let missing = view
                            .unit_inputs(kind)
                            .into_iter()
                            .filter(|&r| {
                                r.visibility_tech().is_none_or(|t| knowledge.knows(t))
                                    && !view.has_resource(r)
                            })
                            .count();
                        (tech, 1.0 / (1 + missing) as f64)
                    })
            })
            .flatten();
        // Wave 6A: a target to take leans towards the next siege unit.
        let best_siege = view
            .cities()
            .iter()
            .filter_map(campaigns::best_siege)
            .map(siege_power)
            .max()
            .unwrap_or(0);
        let stronger_siege = if target {
            siege_ladder()
                .into_iter()
                .filter(|&(_, kind)| siege_power(kind) > best_siege)
                .map(|(tech, _)| tech)
                .find(|&tech| !knowledge.knows(tech))
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        let era_steps = traits.era_steps(
            &Tech::all()
                .filter(|&t| !knowledge.knows(t))
                .collect::<Vec<_>>(),
            safe,
        );
        let signature = if memory.director.enabled {
            memory.director.signature_research(view)
        } else {
            view.signature_unit().and_then(|(kind, base, golden)| {
                let tech = kind.required_tech()?;
                if knowledge.knows(tech) || (kind.is_naval() && !states.iter().any(|c| c.coastal)) {
                    return None;
                }
                let inputs = view.unit_inputs(kind);
                if inputs.iter().any(|&r| {
                    r.visibility_tech().is_none_or(|t| knowledge.knows(t)) && !view.has_resource(r)
                }) {
                    return None;
                }
                let a = kind.stats();
                let b = base.stats();
                // Compare with the unit it actually replaces. Avoid diverting
                // a long research path on the strength of a future Golden Age.
                let edge = (a.attack - b.attack).max(0)
                    + (a.defense - b.defense).max(0)
                    + (a.moves - b.moves).max(0)
                    + (a.bombard - b.bombard).max(0);
                let weight = if safe { 0.5 } else { 1.0 };
                let opportunity = f64::from(edge.min(3)) + if golden { 1.0 } else { 0.0 };
                Some((tech, weight * opportunity * STRIKE_TECH_VALUE / 4.0))
            })
        };
        let defence = defence_values(view, memory, &knowledge, menaced(view, memory));
        Self {
            route: memory
                .director
                .enabled
                .then(|| routes::Policy::from_memory(memory)),
            posture: memory.posture,
            building_values,
            unlocks,
            government_gains,
            despotism: view.government() == Government::DESPOTISM,
            military: military_ladder(),
            era_steps,
            signature,
            stronger_attacker,
            stronger_siege,
            lean_share,
            defence,
            catch_up: catch_up_values(view),
        }
    }

    pub(super) fn specialization(&self, view: &SeatView<'_>) -> String {
        let traits = view
            .civilization(view.seat())
            .map(|c| {
                c.traits
                    .iter()
                    .map(|t| t.name())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let (unit, golden, available) =
            view.signature_unit()
                .map_or((None, false, false), |(kind, _, age)| {
                    let available = view.cities().iter().any(|c| {
                        c.build_choices
                            .contains(&civcraft_sim::agent_api::Production::Unit(kind))
                    });
                    (Some(kind.index()), age, available)
                });
        format!(
            "traits={traits} posture={:?} era_steps={} unique={unit:?} buildable={available} golden_available={golden} unlock_weight={:.2}",
            self.posture,
            self.era_steps.len(),
            self.signature.map_or(0., |(_, v)| v)
        )
    }

    /// Σ posture_weight · value over what `tech` unlocks.
    pub(crate) fn unlocked_value(&self, tech: Tech) -> f64 {
        let buildings: f64 = self.unlocks.get(&tech.0).map_or(0.0, |buildings| {
            buildings
                .iter()
                .filter_map(|building| self.building_values.get(building.0))
                .sum()
        });
        let governments = self.government_value(tech);
        let military = if self.posture == Posture::War && self.military.contains(&tech) {
            MILITARY_TECH_VALUE
        } else {
            0.0
        };
        let attacker = self
            .stronger_attacker
            .filter(|&(unlock, _)| unlock == tech)
            .map_or(0.0, |(_, share)| {
                share * self.lean_share * STRIKE_TECH_VALUE
            });
        let siege = if self.stronger_siege.contains(&tech) {
            self.lean_share * SIEGE_TECH_VALUE
        } else {
            0.0
        };
        let defence: f64 = self
            .defence
            .iter()
            .filter(|(own, _)| *own == tech)
            .map(|(_, value)| value)
            .sum();
        let catch_up = self.catch_up.get(&tech.0).copied().unwrap_or(0.0);
        let special = self
            .signature
            .filter(|(t, _)| *t == tech)
            .map_or(0., |(_, value)| value);
        let era = if self.era_steps.contains(&tech) {
            CATCH_UP_VALUE / self.era_steps.len() as f64
        } else {
            0.
        };
        let arms = military + attacker + siege;
        if let Some(policy) = self.route {
            return buildings
                + governments
                + special
                + era
                + policy.value(tech, arms, defence, catch_up);
        }
        buildings + governments + military + attacker + siege + defence + catch_up + special + era
    }

    /// E16's value of the best government `tech` allows: its gain in E10's
    /// `V` over ours, times `GOVERNMENT_TECH_FACTOR` (wave 8A); in
    /// Despotism at least `DESPOTISM_EXIT_TECH_VALUE` for a government with
    /// any gain (wave 14: seeds 13 and 99 never researched Monarchy, whose
    /// gain of 0 to 4 in `V` weighed less than the military leans).
    fn government_value(&self, tech: Tech) -> f64 {
        self.government_gains
            .iter()
            .filter(|(government, _)| government.requirement() == Some(tech))
            .map(|&(_, gain)| {
                let value = gain.max(0.0) * GOVERNMENT_TECH_FACTOR;
                if self.despotism && gain > 0.0 {
                    value.max(DESPOTISM_EXIT_TECH_VALUE)
                } else {
                    value
                }
            })
            .fold(0.0, f64::max)
    }

    /// Whether `tech` allows a government better than ours (wave 8A: such
    /// a goal may replace a goal held from an earlier review).
    pub(crate) fn unlocks_better_government(&self, tech: Tech) -> bool {
        self.government_value(tech) > 0.0
    }

    /// E16's goal: the best value per forecast turn within `GOAL_DEPTH`
    /// unknown advances, or `GOVERNMENT_GOAL_DEPTH` for an advance that
    /// allows a better government (wave 8A: The Republic lies five advances
    /// from the start, out of `GOAL_DEPTH`'s reach until Alphabet is known).
    pub(crate) fn goal(&self, view: &SeatView<'_>) -> Option<Tech> {
        let knowledge = Knowledge::new(view);
        // Keep the current output fixed across alternatives. With no science,
        // fall back to cost until productive cities return.
        let science = view.budget_at_rates(view.rates()).map_or(0, |b| b.science);
        let unknown: Vec<Tech> = Tech::all().filter(|&tech| !knowledge.knows(tech)).collect();
        unknown
            .into_iter()
            .filter_map(|tech| {
                let government = self.unlocks_better_government(tech);
                let path = view.research_path(tech);
                let depth = if government {
                    GOVERNMENT_GOAL_DEPTH
                } else {
                    GOAL_DEPTH
                };
                if path.is_empty() || path.len() > depth {
                    return None;
                }
                let value = self.unlocked_value(tech);
                let cost: i32 = path
                    .iter()
                    .map(|&step| {
                        view.research_turns_left(step, science)
                            .unwrap_or_else(|| view.tech_cost(step).max(1))
                    })
                    .sum();
                (value > 0.0).then(|| (value / f64::from(cost.max(1)), tech))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.0.cmp(&a.1.0)))
            .map(|(_, tech)| tech)
    }

    /// E16's `r(t)` for each choice, with the goal's bonus on its path; the
    /// best, the cheaper on a tie.
    pub(crate) fn best(
        &self,
        view: &SeatView<'_>,
        goal: Option<Tech>,
        choices: &[Tech],
    ) -> Option<Tech> {
        let path = goal
            .map(|tech| view.research_path(tech))
            .unwrap_or_default();
        let bonus = goal
            .filter(|_| !path.is_empty())
            .map_or(0.0, |tech| self.unlocked_value(tech) / path.len() as f64);
        choices
            .iter()
            .map(|&tech| {
                let goal_bonus = if path.contains(&tech) { bonus } else { 0.0 };
                let cost = f64::from(view.tech_cost(tech).max(1));
                ((self.unlocked_value(tech) + goal_bonus) / cost, tech)
            })
            .max_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| view.tech_cost(b.1).cmp(&view.tech_cost(a.1)))
                    .then(b.1.0.cmp(&a.1.0))
            })
            .map(|(_, tech)| tech)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requirements_are_read_from_the_catalog() {
        let temple = Building::TEMPLE;
        let catalog = unlocks_by_advance();
        let requires = |b, t: Tech| catalog.get(&t.0).is_some_and(|list| list.contains(&b));
        let named: Vec<Tech> = Tech::all().filter(|&tech| requires(temple, tech)).collect();
        assert_eq!(named, vec![Tech::CEREMONIAL_BURIAL]);
        assert!(Tech::all().any(|tech| requires(Building::LIBRARY, tech)));
    }

    #[test]
    fn the_attack_ladder_names_real_advances_and_attackers() {
        let ladder = attack_ladder();
        assert!(ladder.iter().all(|(tech, kind)| {
            tech.is_researchable_advance() && campaigns::is_strike_kind(*kind) && kind.is_common()
        }));
        // The pairs the earlier hand-written table named are all there.
        for (name, kind) in [
            ("Warrior Code", UnitKind::Archer),
            ("Iron Working", UnitKind::Swordsman),
            ("Horseback Riding", UnitKind::Horseman),
            ("Feudalism", UnitKind::MedievalInfantry),
            ("Invention", UnitKind::Longbowman),
            ("Chivalry", UnitKind::Knight),
            ("Military Tradition", UnitKind::Cavalry),
            ("Motorized Transportation", UnitKind::Tank),
            ("Synthetic Fibers", UnitKind::ModernArmor),
        ] {
            let tech = Tech::from_name(name).unwrap();
            assert!(ladder.contains(&(tech, kind)), "{name} {kind:?}");
        }
        // Weakest first; unique units are not on it.
        assert!(ladder.windows(2).all(|pair| {
            campaigns::strike_value(pair[0].1) <= campaigns::strike_value(pair[1].1)
        }));
        assert!(!ladder.iter().any(|&(_, kind)| kind == UnitKind::Immortals));
    }

    #[test]
    fn the_siege_ladder_starts_with_the_catapult_at_mathematics() {
        let ladder = siege_ladder();
        assert_eq!(
            ladder.first(),
            Some(&(Tech::MATHEMATICS, UnitKind::Catapult)),
            "{ladder:?}"
        );
        assert!(ladder.iter().any(|&(_, kind)| kind == UnitKind::Cannon));
        assert!(
            ladder
                .windows(2)
                .all(|pair| siege_power(pair[0].1) <= siege_power(pair[1].1))
        );
    }

    #[test]
    fn the_defence_ladder_climbs_in_defence() {
        let ladder = defence_ladder();
        assert_eq!(ladder.len(), 6);
        assert!(
            ladder
                .iter()
                .all(|(tech, _)| tech.is_researchable_advance())
        );
        assert!(
            ladder
                .windows(2)
                .all(|pair| pair[0].1.stats().defense < pair[1].1.stats().defense)
        );
    }

    #[test]
    fn the_military_ladder_names_real_advances() {
        let ladder = military_ladder();
        assert!(ladder.len() >= 6);
        assert!(ladder.iter().all(|tech| tech.is_researchable_advance()));
    }
}
