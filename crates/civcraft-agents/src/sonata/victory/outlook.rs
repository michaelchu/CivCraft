//! Bounded choices from the public standings, never rival private forecasts.

use super::super::{civilization::Strategy, rivals};
use super::{
    Actor, Building, CityId, Goal, Memory, Plan, REVIEW_TURNS, SeatView, Tech, VictoryProgress,
};
use civcraft_sim::agent_api::{
    Attitude, Pact, Production, Resource,
    view::{Election, VictoryRaces},
};
use serde::{Deserialize, Serialize};

/// Progress per thousand of each threshold at the last full review. A
/// city's previous rate is discarded when a different city takes the lead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Trend {
    turn: u32,
    city_id: Option<CityId>,
    city: u16,
    empire: u16,
    domination: u16,
}

fn fraction(current: i64, target: i64) -> u16 {
    (current.saturating_mul(1000) / target.max(1)).clamp(0, 1000) as u16
}

impl Trend {
    fn read(screen: &VictoryRaces, turn: u32) -> Self {
        Self {
            turn,
            city_id: screen.cities.and_then(|c| c.city),
            city: screen.cities.map_or(0, |c| fraction(c.ours, c.target)),
            empire: screen.progress.culture.map_or(0, |(ours, rival, target)| {
                fraction(ours, target.max(rival.saturating_mul(2)))
            }),
            domination: screen
                .progress
                .domination
                .map_or(0, |(land, people, target)| {
                    fraction(land.min(people), target)
                }),
        }
    }
}

/// A near win matters now. A less advanced race needs recent gains on the
/// *binding* requirement that could close its gap within the planning horizon.
fn viable(now: u16, old: u16, elapsed: u32, left: u32, affinity: bool) -> bool {
    let horizon = left.min(100);
    let needed = if affinity { 700 } else { 750 };
    now >= needed
        || (now >= 550
            && elapsed > 0
            && old > 0
            && u32::from(now.saturating_sub(old)) * horizon
                >= u32::from(1000 - now).saturating_mul(elapsed))
}

/// Share of the living electorate visibly well disposed to us. Neutral or
/// unknown seats are counted against us. A tied election wins nothing.
pub(super) fn majority(backers: usize, rivals: usize) -> bool {
    rivals >= 2 && (1 + backers) * 2 > rivals + 1
}

pub(super) fn support(view: &SeatView<'_>, memory: &Memory) -> usize {
    view.relations()
        .iter()
        .filter(|r| {
            r.pact == Pact::Peace
                && r.attitude == Attitude::Gracious
                && !memory.director.foreign.unreliable(r.rival)
        })
        .count()
}

#[derive(Clone, Copy, Default)]
struct Chances {
    traits: Strategy,
    last_rival: bool,
    space: bool,
    diplomatic: bool,
}

fn fits(left: u32, research: u32, project: u32, output: i64, components: i64) -> bool {
    let available = left.saturating_sub(research.saturating_add(project));
    available > 0 && i64::from(available - 1) * output >= components
}

/// An optimistic feasibility bound, not a promise. Allow existing component
/// work, a single best city for the enabling wonder, and parallel builders
/// only *after* that wonder. Local allocation still applies each city's
/// own legal choices, cash reserve, time and defence constraints.
fn feasible(
    view: &SeatView<'_>,
    building: Building,
    left: u32,
    research: u32,
    components: i64,
) -> bool {
    let cost = view.building_shields(building);
    let mut build_turns = u32::MAX;
    let mut shields = 0_i64;
    let mut committed = 0_i64;
    for city in view.cities() {
        let Some(details) = view.city_details(city.id) else {
            continue;
        };
        let output = (details.shield_surplus + details.engineer_output).max(0);
        shields += i64::from(output);
        let stored = details.shields_stored + details.engineer_shields;
        if let Production::Building(b) = city.production
            && super::component(b)
        {
            committed += i64::from(stored);
        }
        if details.buildings.contains(&building) {
            build_turns = 0;
        } else if output > 0 {
            let progress = if city.production == Production::Building(building) {
                stored
            } else {
                0
            };
            let turns = (cost - progress).max(1) as u32;
            build_turns = build_turns.min(turns.div_ceil(output as u32));
        }
    }
    fits(left, research, build_turns, shields, components - committed)
}

impl Chances {
    fn read(view: &SeatView<'_>, memory: &Memory, screen: &VictoryRaces, left: u32) -> Self {
        let traits = Strategy::read(view);
        let relations = view.relations();
        // Count independent opponents only when everyone alive has been
        // met. One visible neighbour does not imply a two-player world.
        let mut independent = relations.iter().filter(|r| r.master.is_none());
        let last_rival = screen.conquest
            && left > REVIEW_TURNS
            && relations.len() == screen.rivals_alive
            && independent.next().is_some_and(|r| {
                independent.next().is_none()
                    && !r.allied
                    && view.known_cities().iter().any(|c| c.owner == r.rival)
                    && rivals::ratio(view, memory, r.rival) > 1.25
            });
        // Do not assume that an available tech means an affordable project.
        // Only look ahead a few advances at current science output.
        let eta = |tech: Tech| {
            if view.knows_advance(tech) {
                return Some(0);
            }
            let path = view.research_path(tech);
            if path.is_empty() || path.len() > 3 {
                return None;
            }
            let output = view.budget_at_rates(view.rates()).map_or(0, |b| b.science);
            let turns = path
                .iter()
                .map(|&step| view.research_turns_left(step, output).unwrap_or(100).max(1) as u32)
                .sum::<u32>();
            (output > 0 && turns < left.min(40)).then_some(turns)
        };
        let diplomatic = match screen.election {
            Some(Election::Ours) => majority(support(view, memory), screen.rivals_alive),
            Some(Election::Unbuilt) => {
                left > REVIEW_TURNS
                    && majority(support(view, memory), screen.rivals_alive)
                    && eta(Tech::FISSION)
                        .is_some_and(|wait| feasible(view, Building::UNITED_NATIONS, left, wait, 0))
            }
            _ => false,
        };
        let space = screen.space.is_some_and(|(own, _, _)| {
            let Some(wait) = eta(Tech::SPACE_FLIGHT) else {
                return false;
            };
            // A revealed deposit needing a worker or a legal trade offer
            // may justify the project. Never assume an undiscovered source.
            let input = own > 0
                || view.has_resource(Resource::Aluminum)
                || view.known_tiles().any(|(_, _, tile)| {
                    tile.owner == Some(view.seat()) && tile.resource == Some(Resource::Aluminum)
                })
                || relations
                    .iter()
                    .filter(|r| r.pact == Pact::Peace)
                    .any(|r| view.resource_imports(r.rival).contains(&Resource::Aluminum));
            input
                && feasible(
                    view,
                    Building::APOLLO_PROGRAM,
                    left,
                    wait,
                    screen.component_shields,
                )
        });
        Self {
            traits,
            last_rival,
            space,
            diplomatic,
        }
    }
}

/// Anonymous maxima justify urgency only. The leaders of the two
/// domination columns need not even be the same nation.
fn pressure(screen: &VictoryRaces) -> bool {
    screen
        .space
        .is_some_and(|(_, theirs, target)| fraction(theirs, target) >= 700)
        || screen
            .cities
            .is_some_and(|c| fraction(c.theirs, c.target) >= 800)
        || screen
            .progress
            .culture
            .is_some_and(|(ours, theirs, target)| {
                fraction(theirs, target.max(ours.saturating_mul(2))) >= 800
            })
        || screen
            .rival_shares
            .zip(screen.progress.domination)
            .is_some_and(|((land, people), (_, _, target))| {
                fraction(land.min(people), target) >= 850
            })
}

/// Avoid branding a leader during opening fluctuations. A large lead
/// must be over both us and the next rival. A public city close to winning
/// can be an even greater threat than the nation leading in score.
fn runaway(screen: &VictoryRaces, turn: u32, left: u32) -> Option<usize> {
    if let Some(city) = screen.cities
        && fraction(city.theirs, city.target) >= 800
        && city.rival.is_some()
    {
        return city.rival;
    }
    let (ours, theirs) = screen.progress.scores;
    let margin = if turn >= 2 * left { 115 } else { 130 };
    (turn >= 12 * REVIEW_TURNS && theirs * 100 > margin * ours.max(screen.next_score).max(1))
        .then_some(screen.score_leader)
        .flatten()
}

fn select(screen: &VictoryRaces, chances: Chances, old: Trend, turn: u32, left: u32) -> Plan {
    let now = Trend::read(screen, turn);
    let elapsed = turn.saturating_sub(old.turn);
    let urgent = pressure(screen);
    let culture_city = now.city_id.filter(|_| {
        viable(
            now.city,
            if old.city_id == now.city_id {
                old.city
            } else {
                0
            },
            elapsed,
            left,
            chances.traits.religious,
        )
    });
    let empire = viable(
        now.empire,
        old.empire,
        elapsed,
        left,
        chances.traits.religious,
    );
    let domination = viable(
        now.domination,
        old.domination,
        elapsed,
        left,
        chances.traits.agricultural || chances.traits.expansionist,
    );
    let scores = VictoryProgress {
        scores: screen.progress.scores,
        ..Default::default()
    };
    let baseline = super::choose(scores, turn, left).goal;
    // Investment races compete on progress. A ship with all but a few
    // components finished is a stronger commitment than a speculative one.
    let mut goal = if baseline == Goal::Protect && urgent {
        Goal::Chase
    } else {
        baseline
    };
    let mut best = 0;
    let mut candidate = |offered, rank| {
        if rank > best {
            best = rank;
            goal = offered;
        }
    };
    if screen.conquest
        && chances.last_rival
        && (baseline != Goal::Protect || left > 4 * REVIEW_TURNS)
    {
        candidate(Goal::Conquest, 540);
    }
    if domination {
        candidate(Goal::Domination, now.domination);
    }
    if empire {
        candidate(Goal::Culture, now.empire);
    }
    if culture_city.is_some() {
        candidate(Goal::Culture, now.city);
    }
    if chances.space
        && let Some((our, _, target)) = screen.space
    {
        candidate(Goal::Space, fraction(our, target).max(570));
    }
    if chances.diplomatic {
        match screen.election {
            Some(Election::Unbuilt) => candidate(Goal::Diplomacy, 600),
            Some(Election::Ours) => candidate(Goal::Diplomacy, 1_001),
            _ => {}
        }
    }
    Plan {
        goal,
        left,
        directed: true,
        urgent,
        culture_city: culture_city
            .filter(|_| goal == Goal::Culture && (!empire || now.city >= now.empire)),
    }
}

pub(super) fn review(actor: &mut Actor<'_, '_>, memory: &mut Memory) -> Plan {
    let view = actor.view();
    let turn = view.turn();
    let left = view.turn_limit().saturating_sub(turn);
    let old = memory.director.foreign.trend;
    if old.turn > 0 && turn.saturating_sub(old.turn) < REVIEW_TURNS && !memory.city_lost {
        memory.director.foreign.victory.left = left;
        return memory.director.foreign.plan();
    }
    let screen = view.victory_races();
    let chances = Chances::read(&view, memory, &screen, left);
    let plan = select(&screen, chances, old, turn, left);
    let rival = runaway(&screen, turn, left);
    if memory.director.rival != rival || memory.director.foreign.victory.goal != plan.goal {
        memory.review_due = true;
    }
    let trend = Trend::read(&screen, turn);
    memory.director.rival = rival;
    memory.director.foreign.victory = plan;
    memory.director.foreign.trend = trend;
    let (us, them) = screen.progress.scores;
    let space = screen.space.map_or(-1, |r| r.0);
    let leader = rival.map_or(-1, |id| id as i32);
    actor.turn.trace("victory_plan", &format!(
        "goal={:?} left={left} score={us}/{them} offensive={} runaway={leader} urgent={} culture={} city={} domination={} space={space} votes={} last={}",
        plan.goal, plan.allows_offensive(), plan.urgent, trend.empire, trend.city,
        trend.domination, chances.diplomatic, chances.last_rival,
    ));
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::view::CityRace;

    #[test]
    fn pressure_does_not_impute_anonymous_progress_to_the_score_leader() {
        let mut screen = VictoryRaces {
            score_leader: Some(9),
            progress: VictoryProgress {
                scores: (100, 102),
                ..Default::default()
            },
            space: Some((0, 8, 10)),
            ..Default::default()
        };
        assert!(pressure(&screen));
        assert_eq!(runaway(&screen, 300, 240), None);
        screen.cities = Some(CityRace {
            rival: Some(3),
            theirs: 18_000,
            target: 20_000,
            ..Default::default()
        });
        assert_eq!(runaway(&screen, 300, 240), Some(3));
        screen.cities = None;
        screen.progress.scores = (100, 165);
        assert_eq!(runaway(&screen, 25, 515), None);
        assert_eq!(runaway(&screen, 300, 240), Some(9));
        screen.next_score = 160;
        assert_eq!(runaway(&screen, 300, 240), None);
    }

    #[test]
    fn ties_and_unmet_backers_do_not_call_a_vote() {
        assert!(!majority(0, 0));
        assert!(!majority(1, 1));
        assert!(!majority(1, 3));
        assert!(majority(2, 3));
        assert!(majority(1, 2));
    }

    #[test]
    fn culture_forecast_needs_a_stable_city_and_both_empire_thresholds() {
        let mut screen = VictoryRaces {
            progress: VictoryProgress {
                culture: Some((80_000, 85_000, 100_000)),
                ..Default::default()
            },
            cities: Some(CityRace {
                city: Some(CityId::new(1)),
                ours: 12_000,
                target: 20_000,
                ..Default::default()
            }),
            ..Default::default()
        };
        let old = Trend::read(&screen, 200);
        let opportunities = Chances::default();
        screen.cities.as_mut().unwrap().ours = 12_800;
        let plan = select(&screen, opportunities, old, 208, 332);
        assert_eq!(plan.goal, Goal::Culture);
        assert_eq!(plan.culture_city(), Some(CityId::new(1)));
        screen.cities.as_mut().unwrap().city = Some(CityId::new(2));
        assert_eq!(
            select(&screen, opportunities, old, 208, 332).goal,
            Goal::Develop
        );
        screen.progress.culture = Some((82_000, 40_000, 100_000));
        let plan = select(&screen, opportunities, old, 208, 332);
        assert_eq!(plan.goal, Goal::Culture);
        assert_eq!(plan.culture_city(), None);
    }

    #[test]
    fn disabled_and_unreachable_paths_never_drive_a_project() {
        let chances = Chances {
            diplomatic: true,
            space: true,
            last_rival: true,
            ..Default::default()
        };
        let mut screen = VictoryRaces::default();
        let pick = |races: &VictoryRaces| select(races, chances, Trend::default(), 300, 240);
        assert_eq!(pick(&screen).goal, Goal::Develop);
        screen.conquest = true;
        assert_eq!(pick(&screen).goal, Goal::Conquest);
        screen.election = Some(Election::Unbuilt);
        let plan = pick(&screen);
        assert_eq!(plan.goal, Goal::Diplomacy);
        assert!(plan.project(Building::UNITED_NATIONS).is_some());
        assert!(plan.research(Tech::FISSION) > 0.);
        screen.election = Some(Election::Other);
        screen.space = Some((7, 4, 10));
        let plan = pick(&screen);
        assert_eq!(plan.goal, Goal::Space);
        assert!(plan.project(Building::SS_THRUSTERS).is_some());
        assert!(plan.research(Tech::SATELLITES) > 0.);
        assert!(plan.project(Building::BARRACKS).is_none());
        assert!(!plan.allows_offensive());
        assert_eq!(
            select(&screen, Chances::default(), Trend::default(), 538, 2).goal,
            Goal::Chase
        );
    }

    #[test]
    fn research_and_construction_both_consume_the_remaining_calendar() {
        assert!(!fits(20, 5, 15, 100, 0));
        // One turn after Apollo leaves exactly enough capacity, then
        // another turn must remain to command the actual launch.
        assert!(fits(22, 5, 15, 100, 100));
        assert!(!fits(22, 5, 15, 100, 101));
        assert!(fits(60, 5, 15, 50, 1900));
        assert!(!fits(60, 5, 15, 50, 2500));
    }

    #[test]
    fn a_competing_endgame_can_overrule_score_protection() {
        let mut screen = VictoryRaces {
            progress: VictoryProgress {
                scores: (120, 75),
                ..Default::default()
            },
            ..Default::default()
        };
        let pick =
            |races: &VictoryRaces| select(races, Chances::default(), Trend::default(), 500, 40);
        assert_eq!(pick(&screen).goal, Goal::Protect);
        screen.rival_shares = Some((65, 61));
        screen.progress.domination = Some((15, 18, 70));
        assert!(pressure(&screen));
        assert_eq!(pick(&screen).goal, Goal::Chase);
        screen.progress.domination = Some((64, 30, 70));
        assert_ne!(pick(&screen).goal, Goal::Domination);
        screen.progress.domination = Some((64, 60, 70));
        assert_eq!(pick(&screen).goal, Goal::Domination);
    }
}
