//! Defence: each city's threat and garrison (design E7), with the E14
//! expectation of a rival's aggression as it feeds E7, and the recall rule
//! for units in a campaign.
//!
//! - **Threat.** For each own city, every seen unit that could attack it
//!   (its nation at war with us, or at peace and so able to declare war) and
//!   could reach it within `THREAT_TURNS` by the view's `travel_turns` adds
//!   its chance of beating our best defender in the city, weighted by
//!   `1 + THREAT_AGGRESSION · aggression` of its nation:
//!   `T = Σ w · P_win`.
//! - **Garrison.** `defenders_needed = max(MIN_GARRISON, ceil(T) + 1)`, the
//!   minimum being 2 for a city on a border or the coast, and one more for a
//!   city within `HOLD_DISTANCE` of a city of a neighbour expected to be
//!   aggressive (E8).
//! - **Response.** Missing defenders come from the fastest source: the plan
//!   layer moves reserve units in; a defender that cannot arrive before the
//!   enemy is bought (gold where the government allows it, keeping
//!   `RUSH_RESERVE_GOLD`; citizens under the others, in a city of at least
//!   `POP_RUSH_MIN_SIZE`), but only against a nation at war with us;
//!   otherwise the city builds one.
//! - **Front (wave 5B).** A rival *menaces* us at level 2 while at war with
//!   us or within `WARNING_TURNS` of warning it prepares war on us, and at
//!   level 1 while Annoyed or Furious with us or expected aggressive (E14).
//!   A city within `HOLD_DISTANCE` of a menacing rival's city is on its
//!   front: it keeps one more defender, two at level 2, builds City Walls
//!   (E9) and upgrades its obsolete defenders with spare gold, the cities
//!   nearest the threat first. A garrison with more defenders than the city
//!   needs counterattacks a wounded enemy next to it when E2's odds are good.

mod pressure;
pub(super) mod retirement;

use super::Actor;
use super::campaigns::{direction, should_attack, value_self};
use super::constants::{
    AGGRESSION_EXPANSIONIST, AGGRESSION_MILITARISTIC, AGGRESSION_RELIGIOUS, AGGRESSIVE_AT,
    COUNTER_KEEP, COUNTER_TRIES, FRONT_WAR_SAFE_RATIO, HOLD_DISTANCE, K_CAPITAL, K_SIZE,
    MAX_RETIRES_PER_TURN, MAX_UPGRADES_PER_TURN, MIN_GARRISON, MIN_GARRISON_EXPOSED,
    POP_RUSH_MIN_SIZE, PREPARE_SWITCH_SHIELDS, PRIOR_BASE, RECALL_MARGIN, RUSH_MAX_GAP,
    RUSH_RESERVE_GOLD, THREAT_AGGRESSION, THREAT_SEARCH_FACTOR, THREAT_TURNS, UNIT_CARRY_TURNS,
};
use super::diplomacy::warned;
use super::economy::{self, Ledger};
use super::geometry::{Grid, distance, ring};
use super::memory::{Goal, HomeGuard, Memory, PlanId, PlanKind, RivalNote, Role};
use super::naval;
use super::odds;
use super::plans::{Survey, best_defender, is_land_military};
use super::profile::Defense;
use super::rivals;
use civcraft_sim::agent_api::{
    Attitude, Building, CityId, CivTrait, Command, Departure, Government, OwnCity, OwnUnit, Pact,
    Production, Relation, SeatView, SeenUnit, Terrain, UnitId, UnitKind,
};

/// How far around a city a foreign border makes it a border city.
const BORDER_RADIUS: i32 = 3;

/// One city's threat and the defenders it needs (E7).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CityThreat {
    pub(crate) city: CityId,
    /// `T`: the weighted sum of seen enemies' chances against our best
    /// defender there.
    pub(crate) threat: f64,
    /// The soonest turn a seen enemy could attack it (1 = its next move);
    /// `None` when none is in reach.
    pub(crate) arrival: Option<i32>,
    /// The same for the units of nations at war with us (barbarians
    /// included): only they are worth gold and lost shields to answer.
    pub(crate) war_arrival: Option<i32>,
    /// `defenders_needed`.
    pub(crate) need: usize,
    /// The highest menace (0 to 2) of a rival with a city within
    /// `HOLD_DISTANCE`: the city is on that rival's front.
    pub(crate) front: u8,
    /// A calm exposed city at which the profile changed the minimum.
    pub(crate) adjusted_garrison: bool,
}

/// E7's garrison size for a threat `T` over a minimum garrison.
pub(crate) fn defenders_needed(threat: f64, minimum: usize) -> usize {
    let threat = if threat.is_finite() {
        threat.max(0.0)
    } else {
        0.0
    };
    // A sum that should be whole (0.6 + 0.4) is not rounded up past it.
    let whole = (threat - 1e-9).ceil().max(0.0) as usize;
    minimum.max(whole + 1)
}

/// E7's `T`: each enemy's chance against our best defender, weighted by its
/// nation's expected aggression (E14).
pub(crate) fn threat_sum(enemies: impl IntoIterator<Item = (f64, f64)>) -> f64 {
    enemies
        .into_iter()
        .map(|(p_win, aggression)| {
            p_win.clamp(0.0, 1.0) * (1.0 + THREAT_AGGRESSION * aggression.clamp(0.0, 1.0))
        })
        .sum()
}

/// E14's aggression prior from a civilization's verified traits.
pub(crate) fn aggression_prior(traits: &[CivTrait]) -> f64 {
    let change: f64 = traits
        .iter()
        .map(|civ_trait| match civ_trait {
            CivTrait::Militaristic => AGGRESSION_MILITARISTIC,
            CivTrait::Expansionist => AGGRESSION_EXPANSIONIST,
            CivTrait::Religious => AGGRESSION_RELIGIOUS,
            _ => 0.0,
        })
        .sum();
    (PRIOR_BASE + change).clamp(0.0, 1.0)
}

/// E14's aggression expected of `owner`: the learned expectation in memory
/// once the strategy layer keeps one, else the prior from its traits. A
/// nation we have not met (barbarians) is taken as fully aggressive.
pub(crate) fn aggression(view: &SeatView<'_>, rivals: &[RivalNote], owner: usize) -> f64 {
    let learned = rivals
        .iter()
        .find(|note| usize::from(note.seat) == owner && note.expectations != [0; 4]);
    if let Some(note) = learned {
        return f64::from(note.expectations[0]) / 255.0;
    }
    match view.civilization(owner) {
        Some(civilization) => aggression_prior(&civilization.traits),
        None => 1.0,
    }
}

/// How much `owner` menaces us (wave 5B): 2 while at war with us (a nation
/// we have no relation with counts as at war) unless we outmatch it by
/// `FRONT_WAR_SAFE_RATIO` and have lost no city to it, or within
/// `WARNING_TURNS` of warning it prepares war on us; 1 while its leader is Annoyed or Furious
/// with us, or it is expected aggressive (E14); otherwise 0. Our vassals
/// and masters never menace us.
pub(crate) fn menace(
    view: &SeatView<'_>,
    memory: &Memory,
    relations: &[Relation],
    owner: usize,
) -> u8 {
    let seat = view.seat();
    if !could_attack(seat, relations, owner) {
        return 0;
    }
    let Some(relation) = relations.iter().find(|rel| rel.rival == owner) else {
        return 2;
    };
    if warned(memory, owner, view.turn()) {
        return 2;
    }
    // A war on a rival we clearly outmatch (E8), and which has taken none
    // of our cities in it, leaves the seen-enemy threat (E7) to guard the
    // border: the strike force stays free.
    if relation.pact == Pact::War {
        let lost = memory
            .diplomacy
            .book(owner)
            .is_some_and(|book| book.lost_in_war > 0);
        if lost || rivals::ratio(view, memory, owner) < FRONT_WAR_SAFE_RATIO {
            return 2;
        }
    }
    let hostile = matches!(relation.attitude, Attitude::Annoyed | Attitude::Furious);
    u8::from(hostile || aggression(view, &memory.rivals, owner) >= AGGRESSIVE_AT)
}

/// The garrison a front city keeps beyond its minimum (wave 5B).
pub(crate) fn front_extra(front: u8, policy: &Defense) -> usize {
    match front {
        0 => 0,
        1 => policy.front_menaced_extra,
        _ => policy.front_menaced_extra + policy.front_warned_extra,
    }
}

/// Whether `owner`'s units could attack us: its nation is at war with us, or
/// at peace and so able to declare war. Our own vassals cannot; a nation we
/// have no relation with counts as at war (the game's rule).
fn could_attack(seat: usize, relations: &[Relation], owner: usize) -> bool {
    if owner == seat {
        return false;
    }
    match relations.iter().find(|rel| rel.rival == owner) {
        Some(relation) => relation.master != Some(seat),
        None => true,
    }
}

/// A seen unit that could take a city: a land military unit with attack.
/// Ships and aircraft are left out (aircraft cannot attack land units
/// directly; E14's sea power for coastal cities is not modelled yet).
fn attacker(unit: &SeenUnit) -> bool {
    is_land_military(unit.kind) && unit.kind.stats().attack > 0
}

/// A unit that can defend a city.
pub(super) fn city_defender(kind: UnitKind) -> bool {
    is_land_military(kind) && kind.stats().defense > 0
}

/// A military job is exclusive, including before a voyage boards. A local
/// reserve can hold the town until it actually receives a different order.
pub(super) fn holds_city(
    memory: &Memory,
    unit: &OwnUnit,
    city: &OwnCity,
    garrison: Option<PlanId>,
) -> bool {
    let place = (city.x, city.y);
    if !city_defender(unit.kind)
        || naval::reserved(memory, unit.id)
        || memory
            .director
            .fronts
            .post(unit.id)
            .is_some_and(|p| p != place)
    {
        return false;
    }
    match memory.assignment(unit.id) {
        Some(job) if job.role == Role::Garrison => garrison.is_some() && job.plan == garrison,
        Some(job) if job.role != Role::Reserve => false,
        _ => (unit.x, unit.y) == place,
    }
}

/// E7's minimum garrison: `MIN_GARRISON`, or `MIN_GARRISON_EXPOSED` on the
/// coast or a border.
pub(crate) fn exposed_minimum(view: &SeatView<'_>, city: &OwnCity) -> usize {
    let centre = (city.x, city.y);
    let coastal = ring(centre, 1).any(|(x, y)| {
        view.tile(x, y).is_some_and(|tile| {
            matches!(tile.terrain, Terrain::Coast | Terrain::Sea | Terrain::Ocean)
        })
    });
    let border = (1..=BORDER_RADIUS)
        .flat_map(|radius| ring(centre, radius))
        .any(|(x, y)| {
            view.tile(x, y)
                .is_some_and(|tile| tile.owner.is_some_and(|owner| owner != view.seat()))
        });
    if coastal || border {
        MIN_GARRISON_EXPOSED
    } else {
        MIN_GARRISON
    }
}

/// Only adjust quiet border and coastal cities. A threatened city or a
/// menaced front keeps its usual protection.
fn garrison_minimum(usual: usize, front: u8, arrival: Option<i32>, policy: &Defense) -> usize {
    if usual == MIN_GARRISON_EXPOSED && front == 0 && arrival.is_none() {
        policy.calm_exposed_garrison
    } else {
        usual
    }
}

/// Steps between two tiles, across the seam where the map wraps
/// (`geometry::distance` does not wrap).
fn wrapped_distance(view: &SeatView<'_>, a: (i32, i32), b: (i32, i32)) -> i32 {
    let size = view.map_size();
    let direct = distance(a, b);
    if !size.wraps_horizontally || size.width <= 0 {
        return direct;
    }
    direct
        .min(distance(a, (b.0 + size.width, b.1)))
        .min(distance(a, (b.0 - size.width, b.1)))
}

/// Reads each own city's threat and the defenders it needs.
pub(crate) fn assess(view: &SeatView<'_>, memory: &Memory, cities: &[OwnCity]) -> Vec<CityThreat> {
    let rivals = &memory.rivals;
    let seat = view.seat();
    let units = view.units();
    let mut aggression_of: Vec<(usize, f64)> = Vec::new();
    let mut aggression_cached = |owner: usize| {
        if let Some(&(_, value)) = aggression_of.iter().find(|(seen, _)| *seen == owner) {
            return value;
        }
        let value = aggression(view, rivals, owner);
        aggression_of.push((owner, value));
        value
    };
    let relations = view.relations();
    let seen = view.seen_units();
    let hostile: Vec<_> = seen
        .iter()
        .filter(|unit| attacker(unit) && could_attack(seat, &relations, unit.owner))
        .collect();
    let at_war = |owner: usize| {
        relations
            .iter()
            .find(|rel| rel.rival == owner)
            .is_none_or(|rel| rel.pact == Pact::War)
    };
    let wartime = memory.profile.planning.wartime;
    let guns: Vec<_> = seen
        .iter()
        .filter(|u| {
            wartime
                && u.owner != seat
                && u.kind.stats().bombard > 0
                && u.kind.stats().bombard_range > 0
                && at_war(u.owner)
        })
        .collect();
    // Cities of neighbours that menace us (E8, wave 5B), with the menace:
    // a nation at war with us, or one that warned it prepares war, at 2.
    let mut menace_of: Vec<(usize, u8)> = Vec::new();
    let menacing_cities: Vec<((i32, i32), u8)> = view
        .known_cities()
        .into_iter()
        .filter(|city| city.owner != seat)
        .filter_map(|city| {
            let level = match menace_of.iter().find(|(owner, _)| *owner == city.owner) {
                Some(&(_, level)) => level,
                None => {
                    let level = menace(view, memory, &relations, city.owner);
                    menace_of.push((city.owner, level));
                    level
                }
            };
            (level > 0).then_some(((city.x, city.y), level))
        })
        .collect();
    let mut threats: Vec<(CityThreat, usize, usize)> = cities
        .iter()
        .map(|city| {
            let place = (city.x, city.y);
            let defenders: Vec<&OwnUnit> = units
                .iter()
                .filter(|unit| (unit.x, unit.y) == place && city_defender(unit.kind))
                .filter(|unit| {
                    !memory.director.enabled
                        || (!naval::reserved(memory, unit.id)
                            && view.transport_of(unit.id).is_none())
                })
                .collect();
            // With nobody in the city, the best defender it could field.
            let stand_in = best_defender(city);
            let mut arrival: Option<i32> = None;
            let mut war_arrival: Option<i32> = None;
            let mut enemies = Vec::new();
            let mut wave = Vec::new();
            for &enemy in &hostile {
                let moves = enemy.kind.stats().moves.max(1);
                let steps = wrapped_distance(view, (enemy.x, enemy.y), place);
                if steps > THREAT_TURNS * moves * THREAT_SEARCH_FACTOR {
                    continue;
                }
                // A nation at peace with us cannot enter our cities, so the
                // route search would refuse it; it could declare, so its
                // reach is taken from the straight distance.
                let turns = if at_war(enemy.owner) {
                    view.travel_turns(enemy.id, city.x, city.y)
                } else {
                    Some((steps + moves - 1) / moves)
                };
                let Some(turns) = turns.filter(|&turns| turns <= THREAT_TURNS) else {
                    continue;
                };
                arrival = Some(arrival.map_or(turns, |soonest| soonest.min(turns)));
                if at_war(enemy.owner) {
                    war_arrival = Some(war_arrival.map_or(turns, |soonest| soonest.min(turns)));
                }
                let chance = chance_against(view, enemy, &defenders, stand_in);
                if wartime
                    && turns <= 1
                    && at_war(enemy.owner)
                    && relations.iter().any(|r| r.rival == enemy.owner)
                {
                    wave.push((enemy, chance));
                }
                enemies.push((chance, aggression_cached(enemy.owner)));
            }
            let threat =
                threat_sum(enemies) + pressure::adjustment(view, city, &defenders, wave, &guns);
            let front = menacing_cities
                .iter()
                .filter(|&&(theirs, _)| wrapped_distance(view, theirs, place) <= HOLD_DISTANCE)
                .map(|&(_, level)| level)
                .max()
                .unwrap_or(0);
            // A repeatedly targeted port can lack an enemy city in range.
            // Remember it as a precautionary front while the warning lasts.
            // Level one still shares the treasury's normal garrison cap.
            let front = front.max(u8::from(
                memory.director.enabled && memory.director.fronts.alerted(place),
            ));
            let usual = exposed_minimum(view, city);
            let minimum = garrison_minimum(usual, front, arrival, &memory.profile.defense);
            let extra = front_extra(front, &memory.profile.defense);
            (
                CityThreat {
                    city: city.id,
                    threat,
                    arrival,
                    war_arrival,
                    need: defenders_needed(threat, minimum),
                    adjusted_garrison: minimum != usual
                        || extra != front_extra(front, &Defense::default()),
                    front,
                },
                minimum,
                extra,
            )
        })
        .collect();
    // Wave 6B: the extra defenders on the front of a rival that is only
    // hostile or expected aggressive (menace 1) are a precaution that can
    // last all game, kept only while the treasury carries them (E9's spare
    // gold over the free support): an army the tax cannot pay for starved
    // research to nothing in the evidence. A war or a warned war (menace 2),
    // the seen threat (E7) and the minimum are always kept.
    let budget = economy::unit_capacity(view, memory).map(|capacity| {
        let others = units
            .iter()
            .filter(|unit| {
                !city_defender(unit.kind)
                    || naval::reserved(memory, unit.id)
                    || memory
                        .assignment(unit.id)
                        .is_some_and(|job| !matches!(job.role, Role::Garrison | Role::Reserve))
            })
            .count();
        capacity.max(0) as usize - others.min(capacity.max(0) as usize)
    });
    share_front_extras(&mut threats, budget);
    threats.into_iter().map(|(threat, ..)| threat).collect()
}

/// Wave 6B: grants each city its front extra (the `usize` pair is its
/// minimum garrison and the extra), one defender at a time: always on the
/// front of a war or a warned war (menace 2), otherwise while the
/// garrisons' total need stays within `budget`; the most menaced cities,
/// then the most threatened, first. With no budget every extra is granted.
fn share_front_extras(threats: &mut [(CityThreat, usize, usize)], budget: Option<usize>) {
    let mut total: usize = threats.iter().map(|(threat, ..)| threat.need).sum();
    let mut order: Vec<usize> = (0..threats.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&threats[a].0, &threats[b].0);
        b.front
            .cmp(&a.front)
            .then(b.threat.total_cmp(&a.threat))
            .then(a.city.cmp(&b.city))
    });
    for index in order {
        let (threat, minimum, extra) = &mut threats[index];
        for _ in 0..*extra {
            let need = defenders_needed(threat.threat, *minimum + 1);
            let added = need - threat.need;
            // A war, or a warned one, comes whatever the treasury says.
            if threat.front < 2 && budget.is_some_and(|budget| total + added > budget) {
                break;
            }
            total += added;
            *minimum += 1;
            threat.need = need;
        }
    }
}

/// Wave 6B: whether `kind` is outdated as a city defender next to `best`,
/// the best defender we can build: `best` defends at least twice as well
/// and attacks at least as well (a Warrior next to a Spearman, a Spearman
/// next to a Musketman; not a Spearman next to a Pikeman, which still
/// holds most of its worth).
pub(crate) fn outdated(kind: UnitKind, best: Option<UnitKind>) -> bool {
    best.is_some_and(|best| {
        let (old, new) = (kind.stats(), best.stats());
        new.defense >= 2 * old.defense.max(1) && new.attack >= old.attack
    })
}

/// Wave 6B: the strongest attack among the land attackers a menacing rival
/// (E7's `menace`) is seen with or could field by the advances it could
/// trade us (an attacker's advance it knows that we lack), against the
/// defence of the best defender we can build: `Some(attack)` when it beats
/// it, so our defenders are outclassed.
pub(crate) fn outclassed(view: &SeatView<'_>, memory: &Memory) -> Option<i32> {
    let relations = view.relations();
    let best = view
        .cities()
        .iter()
        .filter_map(best_defender)
        .map(|kind| kind.stats().defense)
        .max()?;
    let menacing: Vec<usize> = view
        .rivals_met()
        .into_iter()
        .filter(|&rival| menace(view, memory, &relations, rival) > 0)
        .collect();
    if menacing.is_empty() {
        return None;
    }
    let seen = view
        .seen_units()
        .into_iter()
        .filter(|unit| attacker(unit) && menacing.contains(&unit.owner))
        .map(|unit| unit.kind.stats().attack)
        .max()
        .unwrap_or(0);
    let ladder = super::research::attack_ladder();
    let fieldable = menacing
        .iter()
        .filter_map(|&rival| view.trade_table(rival))
        .flat_map(|table| table.theirs)
        .filter_map(|tech| {
            ladder
                .iter()
                .filter(|(needed, _)| *needed == tech)
                .map(|(_, kind)| kind.stats().attack)
                .max()
        })
        .max()
        .unwrap_or(0);
    let strongest = seen.max(fieldable);
    (strongest > best).then_some(strongest)
}

/// The chance `enemy` beats our best defender of the city: the lowest of its
/// chances against each defender there, by the game's combat forecast, or by
/// E1 from unit stats where the forecast is not given. With nobody in the
/// city, against the best defender it could build; with none, certain.
fn chance_against(
    view: &SeatView<'_>,
    enemy: &SeenUnit,
    defenders: &[&OwnUnit],
    stand_in: Option<UnitKind>,
) -> f64 {
    let attack = f64::from(enemy.kind.stats().attack);
    if defenders.is_empty() {
        return stand_in.map_or(1.0, |kind| {
            let stats = kind.stats();
            odds::p_win(attack, f64::from(stats.defense), enemy.hp, stats.hp)
        });
    }
    defenders
        .iter()
        .map(|defender| {
            view.combat_odds(enemy.id, defender.id).map_or_else(
                || {
                    let defence = f64::from(defender.kind.stats().defense);
                    odds::p_win(attack, defence, enemy.hp, defender.hp)
                },
                |forecast| forecast.attacker_wins,
            )
        })
        .fold(1.0, f64::min)
}

/// E4 for one of our own cities: `K_SIZE · size`, and `K_CAPITAL` for the
/// Palace.
pub(crate) fn own_city_value(view: &SeatView<'_>, city: &OwnCity) -> f64 {
    let capital = view
        .city_details(city.id)
        .is_some_and(|details| details.buildings.contains(&Building::PALACE));
    K_SIZE * f64::from(city.size) + if capital { K_CAPITAL } else { 0.0 }
}

/// E7's recall rule: units in a campaign come back to a city only when its
/// threat exceeds its defenders by `RECALL_MARGIN` and the city is worth
/// more than the campaign's target.
pub(crate) fn should_recall(
    threat: f64,
    defenders: usize,
    city_value: f64,
    target_value: f64,
) -> bool {
    threat > defenders as f64 + RECALL_MARGIN && city_value > target_value
}

/// Applies the recall rule: for each threatened city, campaign units (the
/// nearest first) join its garrison until the rule no longer holds. A
/// campaign's target is valued by E4 from what the seat has seen of it.
pub(crate) fn recall_campaigns(view: &SeatView<'_>, memory: &mut Memory, survey: &Survey) {
    let known = view.known_cities();
    for threat in &survey.threats {
        let Some(city) = survey.cities.iter().find(|city| city.id == threat.city) else {
            continue;
        };
        let Some(garrison) = memory
            .plans
            .iter()
            .find(|plan| plan.kind == PlanKind::Garrison && plan.goal == Goal::City(city.id))
            .map(|plan| plan.id)
        else {
            continue;
        };
        let value = own_city_value(view, city);
        let place = (city.x, city.y);
        let mut defenders = survey
            .units
            .iter()
            .filter(|unit| (unit.x, unit.y) == place && city_defender(unit.kind))
            .filter(|unit| {
                !memory.director.enabled
                    || (holds_city(memory, unit, city, Some(garrison))
                        && view.transport_of(unit.id).is_none())
            })
            .count();
        let mut members: Vec<(i32, &OwnUnit, f64)> = survey
            .units
            .iter()
            .filter(|unit| city_defender(unit.kind))
            // Wave 10: a unit aboard a ship at sea cannot walk home.
            .filter(|unit| {
                !naval::reserved(memory, unit.id) && view.transport_of(unit.id).is_none()
            })
            .filter_map(|unit| {
                let job = memory.assignment(unit.id)?;
                if job.role != Role::Campaign {
                    return None;
                }
                let target = match memory.plan(job.plan?)?.goal {
                    Goal::City(target) => known
                        .iter()
                        .find(|seen| seen.id == target)
                        .map_or(0.0, |seen| K_SIZE * f64::from(seen.size)),
                    _ => 0.0,
                };
                Some((survey.grid.distance((unit.x, unit.y), place), unit, target))
            })
            .collect();
        members.sort_by_key(|&(steps, unit, _)| (steps, unit.id));
        for (_, unit, target) in members {
            if !should_recall(threat.threat, defenders, value, target) {
                continue;
            }
            memory.assign(unit.id, Role::Garrison, Some(garrison));
            defenders += 1;
        }
    }
}

/// The travel API counts the departure turn. Before dispatch we can
/// still move this turn. After dispatch the enemy moves before we do.
pub(super) fn reaches_before_attack(eta: Option<i32>, arrival: i32, departure: Departure) -> bool {
    eta.is_some_and(|turns| {
        turns >= 0
            && match departure {
                Departure::CurrentTurn => turns <= arrival,
                Departure::NextTurn => turns < arrival,
            }
    })
}

/// Only a present defender or an assigned unit with a timely route
/// should be credited. The caller checks assignment for distant units.
pub(super) fn ready_defender(
    view: &SeatView<'_>,
    unit: &OwnUnit,
    city: &OwnCity,
    arrival: i32,
    departure: Departure,
) -> bool {
    if !city_defender(unit.kind) || view.transport_of(unit.id).is_some() {
        return false;
    }
    if (unit.x, unit.y) == (city.x, city.y) {
        return true;
    }
    let eta = match departure {
        Departure::CurrentTurn if arrival <= 1 && unit.moves_left <= 0 => return false,
        Departure::CurrentTurn => view.travel_turns(unit.id, city.x, city.y),
        Departure::NextTurn if arrival <= 1 => return false,
        Departure::NextTurn => view.travel_turns_next_turn(unit.id, city.x, city.y),
    };
    reaches_before_attack(eta, arrival, departure)
}

/// Once urgent dispatch is over, production and rush decisions share
/// the same count. A remote order alone does not defend a city.
pub(super) fn ready_garrison(
    view: &SeatView<'_>,
    memory: &Memory,
    units: &[OwnUnit],
    city: &OwnCity,
    arrival: i32,
) -> usize {
    let plan = super::plans::garrison_plan(memory, city.id).and_then(|id| memory.plan(id));
    units
        .iter()
        .filter(|u| !memory.director.enabled || holds_city(memory, u, city, plan.map(|p| p.id)))
        .filter(|unit| {
            ((unit.x, unit.y) == (city.x, city.y)
                || plan.is_some_and(|p| p.units.contains(&unit.id)))
                && ready_defender(view, unit, city, arrival, Departure::NextTurn)
        })
        .count()
}

/// Wave 7B: the garrison members of `city` that hold it in time: standing
/// in it, or (with a seen enemy in reach) able to get there before it.
fn garrison_in_time(
    view: &SeatView<'_>,
    memory: &Memory,
    survey: &Survey,
    city: &OwnCity,
) -> usize {
    let place = (city.x, city.y);
    let arrival = survey
        .threats
        .iter()
        .find(|threat| threat.city == city.id)
        .and_then(|threat| {
            if memory.profile.planning.timely_relief {
                threat.war_arrival.or(threat.arrival)
            } else {
                threat.arrival
            }
        });
    let Some(plan) = memory
        .plans
        .iter()
        .find(|plan| plan.kind == PlanKind::Garrison && plan.goal == Goal::City(city.id))
    else {
        return 0;
    };
    survey
        .units
        .iter()
        .filter(|unit| plan.units.contains(&unit.id) && city_defender(unit.kind))
        .filter(|unit| !naval::reserved(memory, unit.id))
        .filter(|unit| {
            if memory.profile.planning.timely_relief {
                return arrival.map_or_else(
                    || view.transport_of(unit.id).is_none(),
                    |deadline| ready_defender(view, unit, city, deadline, Departure::CurrentTurn),
                );
            }
            (unit.x, unit.y) == place
                || arrival.is_none_or(|turns| {
                    view.travel_turns(unit.id, city.x, city.y)
                        .is_some_and(|travel| travel <= turns)
                })
        })
        .count()
}

/// Wave 7B, the home guard: every city whose garrison members holding it
/// in time (`garrison_in_time`) fall short of E7's `defenders_needed`, and
/// by how many, the most urgent first (an enemy at war in reach, then the
/// front, then the threat). The campaign layer leaves that many of the free
/// units nearest each such city out of a force (`campaigns::free_force`),
/// so a garrison fills before a campaign leaves; the plan layer moves them
/// in on its next turn. In the 12-seed games a campaign that took its city
/// relaunched at once with every unit it had freed, while a front city
/// stood two defenders short for ten turns of siege and fell.
pub(crate) fn home_guard(view: &SeatView<'_>, memory: &Memory, survey: &Survey) -> Vec<HomeGuard> {
    let mut short: Vec<(&CityThreat, HomeGuard)> = survey
        .threats
        .iter()
        .filter_map(|threat| {
            let city = survey.cities.iter().find(|city| city.id == threat.city)?;
            // A city a seen enemy can reach keeps its whole need; one on the
            // front of a war (or a warned one) all but the war's extra; the
            // others are filled from the reserve by the plan layer as usual
            // and do not hold a campaign back.
            let keep = if threat.arrival.is_some() {
                threat.need
            } else if threat.front >= 2 {
                threat
                    .need
                    .saturating_sub(memory.profile.defense.front_warned_extra)
            } else {
                0
            };
            let have = garrison_in_time(view, memory, survey, city);
            let missing = keep.saturating_sub(have);
            (missing > 0).then(|| {
                (
                    threat,
                    HomeGuard {
                        tile: (city.x, city.y),
                        missing: missing.min(usize::from(u8::MAX)) as u8,
                    },
                )
            })
        })
        .collect();
    short.sort_by(|(a, _), (b, _)| {
        b.war_arrival
            .is_some()
            .cmp(&a.war_arrival.is_some())
            .then(b.front.cmp(&a.front))
            .then(b.threat.total_cmp(&a.threat))
            .then(a.city.cmp(&b.city))
    });
    short.into_iter().map(|(_, guard)| guard).collect()
}

/// Wave 7B: the units of `units` the home guard keeps out of a campaign:
/// for each guarded city in turn, its missing count of the nearest units
/// that can hold a city.
pub(crate) fn guarded_units(grid: Grid, guards: &[HomeGuard], units: &[&OwnUnit]) -> Vec<UnitId> {
    let mut held: Vec<UnitId> = Vec::new();
    for guard in guards {
        let mut near: Vec<(i32, UnitId)> = units
            .iter()
            .filter(|unit| city_defender(unit.kind) && unit.kind.can_fortify())
            .filter(|unit| !held.contains(&unit.id))
            .map(|unit| (grid.distance((unit.x, unit.y), guard.tile), unit.id))
            .collect();
        near.sort();
        held.extend(
            near.into_iter()
                .take(usize::from(guard.missing))
                .map(|(_, id)| id),
        );
    }
    held
}

/// Wave 7B: a city an enemy at war with us can reach, short of defenders
/// that can be there in time, takes back units of a campaign still
/// mustering (not yet marching) that can get there before the enemy, the
/// nearest first, until it has what E7 asks. A force still gathering at
/// home is the nearest help a besieged city has.
pub(crate) fn recall_mustering(view: &SeatView<'_>, memory: &mut Memory, survey: &Survey) {
    for threat in &survey.threats {
        let Some(arrival) = threat.war_arrival else {
            continue;
        };
        let Some(city) = survey.cities.iter().find(|city| city.id == threat.city) else {
            continue;
        };
        let Some(garrison) = memory
            .plans
            .iter()
            .find(|plan| plan.kind == PlanKind::Garrison && plan.goal == Goal::City(city.id))
            .map(|plan| plan.id)
        else {
            continue;
        };
        let place = (city.x, city.y);
        let have = garrison_in_time(view, memory, survey, city);
        if have >= threat.need {
            continue;
        }
        let mut members: Vec<(i32, i32, UnitId)> = survey
            .units
            .iter()
            .filter(|unit| city_defender(unit.kind) && unit.kind.can_fortify())
            .filter(|unit| !naval::reserved(memory, unit.id))
            .filter(|unit| {
                memory.assignment(unit.id).is_some_and(|job| {
                    job.role == Role::Campaign
                        && job
                            .plan
                            .and_then(|id| memory.plan(id))
                            .is_some_and(|plan| plan.phase == super::campaigns::MUSTER)
                })
            })
            .filter_map(|unit| {
                if memory.profile.planning.timely_relief && view.transport_of(unit.id).is_some() {
                    return None;
                }
                let travel = if (unit.x, unit.y) == place {
                    0
                } else {
                    view.travel_turns(unit.id, city.x, city.y)?
                };
                reaches_before_attack(Some(travel), arrival, Departure::CurrentTurn)
                    .then(|| (travel, -unit.kind.stats().defense, unit.id))
            })
            .collect();
        members.sort();
        for (_, _, unit) in members.into_iter().take(threat.need - have) {
            memory.assign(unit, Role::Garrison, Some(garrison));
        }
    }
}

/// Whether the government lets gold hurry production (Civ III: Monarchy,
/// Republic and Democracy; the others hurry with citizens, Anarchy not at
/// all).
fn gold_rush(government: Government) -> bool {
    [
        Government::MONARCHY,
        Government::REPUBLIC,
        Government::DEMOCRACY,
    ]
    .contains(&government)
}

fn pop_rush(government: Government) -> bool {
    [
        Government::DESPOTISM,
        Government::COMMUNISM,
        Government::FASCISM,
        Government::FEUDALISM,
    ]
    .contains(&government)
}

/// Whether one more unit's gold upkeep fits in E9's spare gold, or the
/// treasury can pay it for `UNIT_CARRY_TURNS` beyond the rush reserve. A
/// unit within the government's free support costs nothing.
fn can_carry_unit(view: &SeatView<'_>, memory: &Memory) -> bool {
    let slots = economy::support(view);
    let added = slots.gold_with(1) - slots.gold_with(0);
    added <= 0
        || economy::spare_gold(view, memory) >= added
        || view.treasury() >= RUSH_RESERVE_GOLD + added * UNIT_CARRY_TURNS
}

/// E7's response for each city threatened by a nation at war with us and
/// short of defenders that can be there before the enemy: the reserve units
/// the plan layer sent count when they arrive in time; the rest are bought
/// (the city switches to its best defender first), and failing that built.
/// A threat only from nations at peace is answered by the plan layer's
/// garrison and the next build, without spending gold or shields on a
/// switch: they must declare war first.
pub(crate) fn respond(actor: &mut Actor<'_, '_>, memory: &Memory, survey: &Survey) {
    let mut threats: Vec<&CityThreat> = survey
        .threats
        .iter()
        .filter(|threat| threat.war_arrival.is_some())
        .collect();
    threats.sort_by(|a, b| b.threat.total_cmp(&a.threat).then(a.city.cmp(&b.city)));
    for threat in threats {
        let Some(arrival) = threat.war_arrival else {
            continue;
        };
        let view = actor.view();
        let Some(city) = view
            .cities()
            .into_iter()
            .find(|city| city.id == threat.city)
        else {
            continue;
        };
        let units = view.units();
        let in_time = if memory.profile.planning.timely_relief {
            ready_garrison(&view, memory, &units, &city, arrival)
        } else {
            let garrison =
                super::plans::garrison_plan(memory, city.id).and_then(|id| memory.plan(id));
            units
                .iter()
                .filter(|unit| city_defender(unit.kind))
                .filter(|u| {
                    !memory.director.enabled
                        || (holds_city(memory, u, &city, garrison.map(|p| p.id))
                            && view.transport_of(u.id).is_none())
                })
                .filter(|unit| {
                    (unit.x, unit.y) == (city.x, city.y)
                        || garrison.is_some_and(|plan| plan.units.contains(&unit.id))
                            && view
                                .travel_turns(unit.id, city.x, city.y)
                                .is_some_and(|turns| turns <= arrival)
                })
                .count()
        };
        if in_time >= threat.need {
            continue;
        }
        let Some(defender) =
            super::campaigns::defender_for(&city, memory.director.enabled, true, 1)
        else {
            continue;
        };
        // Beyond the minimum garrison, a new defender must be one the
        // treasury can carry: its gold upkeep (if the government's free
        // support is used up) has to fit in E9's spare gold. Otherwise the
        // city keeps what it has, and the forced upkeep losses that a
        // treasury carrying too many units suffers are avoided. An attack
        // due next turn still gets one defender above the minimum: a lost
        // city costs more than a sold building.
        let imminent = arrival <= 1 && in_time <= MIN_GARRISON;
        if in_time >= MIN_GARRISON && !imminent && !can_carry_unit(&view, memory) {
            actor.turn.trace(
                "defence_unaffordable",
                &format!(
                    "city {} need {} in time {} (gold {})",
                    city.id.get(),
                    threat.need,
                    in_time,
                    view.treasury()
                ),
            );
            continue;
        }
        let producing_defender =
            matches!(city.production, Production::Unit(kind) if city_defender(kind));
        let government = view.government();
        let treasury = view.treasury();
        let size = city.size;
        let stored = view
            .city_details(city.id)
            .map_or(0, |details| details.shields_stored);
        if !producing_defender
            && !actor.apply(Command::Produce(city.id, Production::Unit(defender)))
        {
            continue;
        }
        let kind = if producing_defender {
            match city.production {
                Production::Unit(kind) => kind,
                Production::Building(_) => defender,
            }
        } else {
            defender
        };
        // A cheaper order can reduce the stock. Read it again.
        let stored = if producing_defender {
            stored
        } else {
            actor
                .view()
                .city_details(city.id)
                .map_or(0, |details| details.shields_stored)
        };
        // A bought unit can turn the fight only where few are missing; a
        // city short of more falls anyway, and the gold is kept.
        // Wave 6B: an empty city always buys its first defender: any enemy
        // walks into it, and one defender makes it a fight.
        let empty = in_time == 0;
        let hopeless = !empty && threat.need - in_time > RUSH_MAX_GAP;
        // Wave 7B: a citizen is cheaper than the city. Under a government
        // that hurries with citizens, a city the enemy can attack on its
        // next move hurries its defender down to size 1, however many it
        // lacks: the gold piled up under Despotism buys nothing, and in the
        // 12-seed games size-2 and size-3 cities fell with a defender half
        // built.
        let buy = if gold_rush(government) {
            !hopeless
                && actor
                    .view()
                    .hurry_gold(city.id)
                    .is_some_and(|price| treasury - price >= RUSH_RESERVE_GOLD)
        } else {
            pop_rush(government)
                && ((!hopeless && size >= POP_RUSH_MIN_SIZE)
                    || (size >= 2 && (empty || arrival <= 1)))
        };
        let bought = buy && actor.apply(Command::RushProduction(city.id));
        actor.turn.trace(
            "defence_short",
            &format!(
                "city {} T {:.2} need {} in time {} arrival {} {} {} (gov {} gold {} box {} size {})",
                city.id.get(),
                threat.threat,
                threat.need,
                in_time,
                arrival,
                kind.name(),
                if bought { "bought" } else { "building" },
                government.index(),
                treasury,
                stored,
                size
            ),
        );
    }
}

/// Wave 5B: front cities by their need, the nearest threat first: the
/// menace level, then the threat.
fn front_order(survey: &Survey) -> Vec<&CityThreat> {
    let mut order: Vec<&CityThreat> = survey
        .threats
        .iter()
        .filter(|threat| threat.front > 0 || threat.war_arrival.is_some())
        .collect();
    order.sort_by(|a, b| {
        b.front
            .cmp(&a.front)
            .then(b.threat.total_cmp(&a.threat))
            .then(a.city.cmp(&b.city))
    });
    order
}

/// Keep the larger of the emergency and revolution reserves, plus cash
/// already committed to the current advance.
pub(super) fn purchase_floor(view: &SeatView<'_>, memory: &Memory) -> i32 {
    let emergency = RUSH_RESERVE_GOLD
        + memory.profile.defense.upgrade_reserve_turns
            * Ledger::new(view).upkeep(memory.economy.gold_residual);
    let earmarked = emergency
        .max(super::strategy::revolution_fund(view, memory))
        .saturating_add(economy::research_commitment(view, memory));
    if memory.director.enabled {
        earmarked.max(memory.director.reserve)
    } else {
        earmarked
    }
}

/// Wave 5B: a front city warned of a war (menace 2) that is building City
/// Walls buys them where the government lets gold hurry production, keeping
/// `WALLS_RUSH_KEEP` beyond the purchase floor.
pub(crate) fn hurry_walls(actor: &mut Actor<'_, '_>, memory: &Memory, survey: &Survey) {
    for threat in front_order(survey) {
        if threat.front < 2 {
            continue;
        }
        let view = actor.view();
        if !gold_rush(view.government()) {
            return;
        }
        let Some(city) = survey.cities.iter().find(|city| city.id == threat.city) else {
            continue;
        };
        let live = view.cities().into_iter().find(|own| own.id == city.id);
        if live.is_none_or(|own| own.production != Production::Building(Building::CITY_WALLS)) {
            continue;
        }
        let Some(price) = view.hurry_gold(city.id) else {
            continue;
        };
        let treasury = view.treasury();
        if treasury - price < purchase_floor(&view, memory) + memory.profile.defense.walls_rush_keep
        {
            continue;
        }
        if actor.apply(Command::RushProduction(city.id)) {
            actor.turn.trace(
                "defence_walls_bought",
                &format!("city {} for {price} (gold {treasury})", city.id.get()),
            );
        }
    }
}

/// Wave 5B: a city on the front of a rival at war with us or preparing war
/// (menace 2) changes a build in progress for the defender or City Walls
/// the plan layer would choose next, when the change loses little: the
/// box holds at most `PREPARE_SWITCH_SHIELDS`, or the build is already a
/// unit (no category is crossed). Coinage always changes.
pub(crate) fn prepare_front(actor: &mut Actor<'_, '_>, memory: &Memory, survey: &Survey) {
    for threat in front_order(survey) {
        if threat.front < 2 {
            continue;
        }
        let view = actor.view();
        let Some(city) = view.cities().into_iter().find(|own| own.id == threat.city) else {
            continue;
        };
        let (wanted, role, _) = super::plans::production_request(&view, memory, survey, &city);
        // The survey predates this turn's campaign review. Preparation
        // cannot reintroduce a stale military order just because its unit
        // could defend. The reserve branch reprices current queues.
        if memory.director.enabled
            && !matches!(role, "walls" | "emergency" | "garrison" | "reserve")
        {
            continue;
        }
        let defensive = match wanted {
            Production::Unit(kind) => city_defender(kind),
            Production::Building(building) => building == Building::CITY_WALLS,
        };
        if !defensive || wanted == city.production {
            continue;
        }
        let stored = view
            .city_details(city.id)
            .map_or(0, |details| details.shields_stored);
        let cheap = match city.production {
            Production::Building(Building::COINAGE) => true,
            Production::Unit(kind) => {
                (matches!(wanted, Production::Unit(_)) && !kind.stats().can_found)
                    || stored <= PREPARE_SWITCH_SHIELDS
            }
            Production::Building(_) => stored <= PREPARE_SWITCH_SHIELDS,
        };
        if cheap && actor.apply(Command::Produce(city.id, wanted)) {
            actor.turn.trace(
                "defence_front_build",
                &format!("city {} front {} {:?}", city.id.get(), threat.front, wanted),
            );
        }
    }
}

/// Wave 5B: upgrades the defenders of front cities (and cities a nation at
/// war with us can reach) whose upgrade defends better, the nearest threat
/// first, at most `MAX_UPGRADES_PER_TURN` a turn, each leaving the purchase
/// floor in the treasury. An upgrade keeps the unit's upkeep. Units on a
/// campaign or escort are left to their plans.
pub(crate) fn upgrade_defenders(actor: &mut Actor<'_, '_>, memory: &Memory, survey: &Survey) {
    let mut done = 0;
    for threat in front_order(survey) {
        let Some(city) = survey.cities.iter().find(|city| city.id == threat.city) else {
            continue;
        };
        let place = (city.x, city.y);
        let mut units: Vec<&OwnUnit> = survey
            .units
            .iter()
            .filter(|unit| {
                (unit.x, unit.y) == place
                    && city_defender(unit.kind)
                    && !naval::reserved(memory, unit.id)
                    && memory
                        .assignment(unit.id)
                        .is_none_or(|job| matches!(job.role, Role::Garrison | Role::Reserve))
            })
            .collect();
        units.sort_by_key(|unit| (unit.kind.stats().defense, unit.id));
        for unit in units {
            if done >= MAX_UPGRADES_PER_TURN {
                return;
            }
            let view = actor.view();
            let Some((target, price)) = view.upgrade_quote(unit.id) else {
                continue;
            };
            if target.stats().defense <= unit.kind.stats().defense {
                continue;
            }
            let treasury = view.treasury();
            if treasury - price < purchase_floor(&view, memory) {
                return;
            }
            if actor.apply(Command::UpgradeUnit {
                unit_id: unit.id,
                target,
                price,
            }) {
                done += 1;
                actor.turn.trace(
                    "defence_upgraded",
                    &format!(
                        "city {} {} to {} for {price} (gold {treasury}, front {})",
                        city.id.get(),
                        unit.kind.name(),
                        target.name(),
                        threat.front
                    ),
                );
            }
        }
    }
}

/// Wave 6B: reserve units outdated as defenders (a Warrior once Spearmen can
/// be built) that stand in one of our cities are upgraded where the
/// treasury keeps its purchase floor, else disbanded there, adding to the
/// city's build. The Director requires verified savings and stronger
/// defenders already at home. An obsolete attacker also needs a spare
/// replacement. At most `MAX_RETIRES_PER_TURN` a turn.
pub(crate) fn retire_outdated(actor: &mut Actor<'_, '_>, memory: &Memory, survey: &Survey) {
    let mut done = 0;
    let directed = memory.director.enabled;
    let (units, cities) = {
        let view = actor.view();
        (view.units(), view.cities())
    };
    for unit in &units {
        if done >= MAX_RETIRES_PER_TURN {
            return;
        }
        let strike = super::campaigns::is_strike_kind(unit.kind);
        if !city_defender(unit.kind)
            || (directed && retirement::protected(memory, unit))
            || (!directed && strike)
            || memory
                .assignment(unit.id)
                .is_none_or(|job| job.role != Role::Reserve)
        {
            continue;
        }
        let Some(city) = cities
            .iter()
            .find(|city| (city.x, city.y) == (unit.x, unit.y))
        else {
            continue;
        };
        if !outdated(unit.kind, best_defender(city)) {
            continue;
        }
        let view = actor.view();
        if directed && view.transport_of(unit.id).is_some() {
            continue;
        }
        let upgrade = view.upgrade_quote(unit.id).filter(|&(target, price)| {
            target.stats().defense > unit.kind.stats().defense
                && view.treasury() - price >= purchase_floor(&view, memory)
        });
        // Field modernization belongs to the campaigns planner. A viable
        // upgrade also rules out disbandment of this reserve.
        if strike && upgrade.is_some() {
            continue;
        }
        let saving = if directed && upgrade.is_none() {
            if super::strategy::war_footing(&view, memory) {
                continue;
            }
            // A previous retirement this turn may already have reached
            // free support or removed a defender. Re-read both here.
            let mut local = view.units();
            local.retain(|u| (u.x, u.y) == (city.x, city.y) && view.transport_of(u.id).is_none());
            let Some(gold) =
                retirement::saving(memory, survey, unit, city, &local, economy::support(&view))
            else {
                continue;
            };
            gold
        } else {
            0
        };
        let (done_it, how) = match upgrade {
            Some((target, price)) => (
                actor.apply(Command::UpgradeUnit {
                    unit_id: unit.id,
                    target,
                    price,
                }),
                "upgraded",
            ),
            // A local reserve may be the reinforcement that just arrived.
            // Keep it during a warning, even when the requested garrison
            // shrank after this turn's moves. An upgrade can still go ahead.
            None if memory.profile.planning.timely_relief
                && survey
                    .threats
                    .iter()
                    .any(|threat| threat.city == city.id && threat.war_arrival.is_some()) =>
            {
                continue;
            }
            None => (
                actor.apply(Command::Disband {
                    unit_id: unit.id,
                    city_id: Some(city.id),
                }),
                "disbanded",
            ),
        };
        if done_it {
            done += 1;
            actor.turn.trace(
                "defence_retired",
                &format!("city {} {} {how}", city.id.get(), unit.kind.name()),
            );
            if saving > 0 {
                actor.turn.trace(
                    "support_saved",
                    &format!("city={} unit={} gpt={saving}", city.id.get(), unit.id.get()),
                );
            }
        }
    }
}

/// Whether the seat is at war with `owner` (a nation it has no relation
/// with, such as the barbarians, counts as at war).
fn at_war_with(relations: &[Relation], owner: usize) -> bool {
    relations
        .iter()
        .find(|rel| rel.rival == owner)
        .is_none_or(|rel| rel.pact == Pact::War)
}

/// Even an excellent exchange can expose the city if its strongest
/// defender leaves. Keep the requested numbers *and* at least one defender
/// able to absorb as much as the soldier making the sortie.
fn safe_sortie(defenders: &[&OwnUnit], unit: &OwnUnit, keep: usize) -> bool {
    let strength = |u: &OwnUnit| u.kind.stats().defense * u.hp;
    defenders.len() > keep
        && unit.hp >= unit.kind.stats().hp
        && defenders
            .iter()
            .any(|other| other.id != unit.id && strength(other) >= strength(unit))
}

/// Wave 5B, E2 for a garrison: a unit in a city a nation at war with us can
/// reach attacks an enemy next to the city when the chance is at least
/// `COUNTER_MIN_ODDS` and the trade is worth it, as long as the city keeps
/// `COUNTER_KEEP` defenders (and its E7 need) without it. The game sends the
/// defender of the tile we fare worst against. Units that can attack and
/// defend least go first, so the best defenders stay.
pub(crate) fn counterattack(actor: &mut Actor<'_, '_>, survey: &Survey, memory: &Memory) {
    let policy = &memory.profile.defense;
    let directed = memory.director.enabled;
    let preference = super::campaigns::AssaultPolicy::launch(memory);
    let view = actor.view();
    let grid = Grid::new(&view);
    let relations = view.relations();
    let seat = view.seat();
    let cities: Vec<(i32, i32)> = view
        .known_cities()
        .iter()
        .map(|city| (city.x, city.y))
        .collect();
    let mut order: Vec<&CityThreat> = survey
        .threats
        .iter()
        .filter(|threat| threat.war_arrival == Some(1))
        .collect();
    order.sort_by(|a, b| b.threat.total_cmp(&a.threat).then(a.city.cmp(&b.city)));
    for threat in order {
        let Some(city) = survey.cities.iter().find(|city| city.id == threat.city) else {
            continue;
        };
        let place = (city.x, city.y);
        for _ in 0..COUNTER_TRIES {
            let view = actor.view();
            let units = view.units();
            let defenders: Vec<&OwnUnit> = units
                .iter()
                .filter(|unit| (unit.x, unit.y) == place && city_defender(unit.kind))
                .filter(|unit| {
                    !directed
                        || (!naval::reserved(memory, unit.id)
                            && view.transport_of(unit.id).is_none()
                            && memory
                                .director
                                .fronts
                                .post(unit.id)
                                .is_none_or(|post| post == place)
                            && memory.assignment(unit.id).is_some_and(|job| {
                                matches!(job.role, Role::Garrison | Role::Reserve)
                                    && job.status != super::memory::Status::Healing
                            }))
                })
                .collect();
            let keep = COUNTER_KEEP.max(threat.need.min(defenders.len()));
            if defenders.len() <= keep {
                break;
            }
            let seen = view.seen_units();
            // Each enemy tile next to the city with the chance of each of our
            // units against its worst defender.
            let mut best: Option<(f64, &OwnUnit, (i32, i32))> = None;
            for tile in grid.ring(place, 1) {
                if cities.contains(&tile) {
                    continue;
                }
                let here: Vec<&SeenUnit> = seen
                    .iter()
                    .filter(|enemy| (enemy.x, enemy.y) == tile)
                    .filter(|enemy| enemy.owner != seat && at_war_with(&relations, enemy.owner))
                    .collect();
                if here.is_empty() {
                    continue;
                }
                for unit in defenders.iter().copied() {
                    if directed && !safe_sortie(&defenders, unit, keep) {
                        continue;
                    }
                    if unit.moves_left <= 0 || !unit.can_attack || unit.kind.stats().attack <= 0 {
                        continue;
                    }
                    let worst = here
                        .iter()
                        .map(|enemy| {
                            let p = view
                                .combat_odds(unit.id, enemy.id)
                                .map_or(0.0, |odds| odds.attacker_wins);
                            (p, f64::from(enemy.kind.stats().cost))
                        })
                        .fold(
                            (1.0, 0.0),
                            |worst, next| {
                                if next.0 < worst.0 { next } else { worst }
                            },
                        );
                    let (p, v_target) = worst;
                    if !should_attack(
                        p,
                        v_target,
                        value_self(unit.kind, unit.hp),
                        policy.counter_min_odds,
                    ) {
                        continue;
                    }
                    let rank = |candidate: &OwnUnit, chance: f64| {
                        (
                            preference.rank(candidate.kind, chance),
                            -candidate.kind.stats().defense,
                            std::cmp::Reverse(candidate.id),
                        )
                    };
                    let better = best.is_none_or(|(best_p, best_unit, _)| {
                        rank(unit, p) > rank(best_unit, best_p)
                    });
                    if better {
                        best = Some((p, unit, tile));
                    }
                }
            }
            let Some((p, unit, tile)) = best else {
                break;
            };
            let Some(step) = direction(&view, place, tile) else {
                break;
            };
            let (id, kind) = (unit.id, unit.kind);
            if !actor.apply(Command::MoveByDirection(id, step)) {
                break;
            }
            actor.turn.trace(
                "defence_counterattack",
                &format!(
                    "city {} {} at {:?} p {:.2}",
                    city.id.get(),
                    kind.name(),
                    tile,
                    p
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn departure_turn_changes_the_last_safe_reinforcement() {
        use Departure::{CurrentTurn, NextTurn};
        assert!(reaches_before_attack(Some(1), 1, CurrentTurn));
        assert!(!reaches_before_attack(Some(1), 1, NextTurn));
        assert!(reaches_before_attack(Some(1), 2, NextTurn));
        assert!(reaches_before_attack(Some(2), 2, CurrentTurn));
        assert!(!reaches_before_attack(Some(2), 2, NextTurn));
        for departure in [CurrentTurn, NextTurn] {
            assert!(reaches_before_attack(Some(0), 1, departure));
            assert!(!reaches_before_attack(None, 2, departure));
            assert!(!reaches_before_attack(Some(3), 2, departure));
        }
    }

    #[test]
    fn calm_garrison_reduction_ends_on_a_warning_or_an_incoming_unit() {
        let lean = Defense {
            calm_exposed_garrison: 1,
            ..Defense::default()
        };
        assert_eq!(garrison_minimum(2, 0, None, &lean), 1);
        assert_eq!(garrison_minimum(2, 1, None, &lean), 2);
        assert_eq!(garrison_minimum(2, 2, None, &lean), 2);
        assert_eq!(garrison_minimum(2, 0, Some(2), &lean), 2);
        assert_eq!(garrison_minimum(1, 0, None, &Defense::default()), 1);
    }

    #[test]
    fn a_city_needs_one_more_defender_than_its_whole_threat() {
        assert_eq!(defenders_needed(0.0, 1), 1);
        assert_eq!(defenders_needed(0.0, 2), 2);
        // Any threat at all asks for two.
        assert_eq!(defenders_needed(0.05, 1), 2);
        assert_eq!(defenders_needed(1.0, 1), 2);
        assert_eq!(defenders_needed(1.01, 1), 3);
        assert_eq!(defenders_needed(2.7, 2), 4);
        // The minimum wins over a small threat.
        assert_eq!(defenders_needed(0.4, 3), 3);
        // A sum that should be whole is not pushed up by rounding.
        assert_eq!(defenders_needed(0.6 + 0.4 + 0.2 + 0.8, 1), 3);
        assert_eq!(defenders_needed(f64::NAN, 2), 2);
        assert_eq!(defenders_needed(-1.0, 1), 1);
    }

    #[test]
    fn aggression_weights_each_enemy() {
        assert_eq!(threat_sum([]), 0.0);
        // Two even fights from a nation of no expected aggression.
        assert!((threat_sum([(0.5, 0.0), (0.5, 0.0)]) - 1.0).abs() < 1e-12);
        // A fully aggressive nation counts each unit 1.5 times.
        assert!((threat_sum([(0.4, 1.0)]) - 0.6).abs() < 1e-12);
        // The prior of a Militaristic civilization, 0.55: weight 1.275.
        assert!((threat_sum([(1.0, 0.55)]) - 1.275).abs() < 1e-12);
        // Chances and expectations out of range are clamped.
        assert!((threat_sum([(2.0, 3.0)]) - 1.5).abs() < 1e-12);
    }

    #[test]
    fn the_aggression_prior_follows_the_traits() {
        assert!((aggression_prior(&[]) - 0.3).abs() < 1e-12);
        assert!((aggression_prior(&[CivTrait::Militaristic]) - 0.55).abs() < 1e-12);
        assert!(
            (aggression_prior(&[CivTrait::Militaristic, CivTrait::Expansionist]) - 0.6).abs()
                < 1e-12
        );
        assert!(
            (aggression_prior(&[CivTrait::Religious, CivTrait::Commercial]) - 0.25).abs() < 1e-12
        );
        // Only the Militaristic prior is aggressive enough to raise garrisons.
        assert!(aggression_prior(&[CivTrait::Militaristic]) >= AGGRESSIVE_AT);
        assert!(aggression_prior(&[CivTrait::Expansionist, CivTrait::Seafaring]) < AGGRESSIVE_AT);
    }

    #[test]
    fn campaign_units_come_back_only_for_a_worthier_city_in_real_danger() {
        // Threat 3.5 against 2 defenders exceeds them by more than one.
        assert!(should_recall(3.5, 2, 80.0, 40.0));
        // Not when the city is worth no more than the target.
        assert!(!should_recall(3.5, 2, 40.0, 40.0));
        // Not when the threat is within the margin.
        assert!(!should_recall(3.0, 2, 80.0, 40.0));
        assert!(!should_recall(2.5, 2, 80.0, 0.0));
        // Each recalled defender raises the bar.
        assert!(should_recall(4.2, 3, 80.0, 40.0));
        assert!(!should_recall(4.2, 4, 80.0, 40.0));
    }

    #[test]
    fn a_defender_is_outdated_next_to_one_twice_as_strong() {
        let (archer, musketman, pikeman, spearman, warrior) = (
            UnitKind::Archer,
            UnitKind::Musketman,
            UnitKind::Pikeman,
            UnitKind::Spearman,
            UnitKind::Warrior,
        );
        assert!(outdated(warrior, Some(spearman)));
        assert!(outdated(spearman, Some(musketman)));
        assert!(!outdated(spearman, Some(pikeman)));
        // An Archer attacks better than a Spearman: kept.
        assert!(!outdated(archer, Some(spearman)));
        assert!(outdated(archer, Some(musketman)));
        assert!(!outdated(spearman, Some(spearman)));
        assert!(!outdated(warrior, None));
    }

    fn city(id: u32, threat: f64, front: u8, minimum: usize) -> (CityThreat, usize, usize) {
        (
            CityThreat {
                city: CityId::new(id),
                threat,
                arrival: None,
                war_arrival: None,
                need: defenders_needed(threat, minimum),
                adjusted_garrison: false,
                front,
            },
            minimum,
            front_extra(front, &Defense::default()),
        )
    }

    #[test]
    fn front_extras_are_kept_within_the_budget_most_menaced_first() {
        let needs = |threats: &[(CityThreat, usize, usize)]| -> Vec<usize> {
            threats.iter().map(|(threat, ..)| threat.need).collect()
        };
        let start = vec![city(1, 0.0, 1, 2), city(2, 0.0, 2, 2), city(3, 0.0, 0, 1)];
        // No budget known: every extra.
        let mut all = start.clone();
        share_front_extras(&mut all, None);
        assert_eq!(needs(&all), vec![3, 4, 1]);
        // Room for two more than the minimums: the warned city takes both.
        let mut some = start.clone();
        share_front_extras(&mut some, Some(7));
        assert_eq!(needs(&some), vec![2, 4, 1]);
        // Room for three: the menaced city gets one too.
        let mut more = start.clone();
        share_front_extras(&mut more, Some(8));
        assert_eq!(needs(&more), vec![3, 4, 1]);
        // Below the minimums: they stand, with no extra but the warned
        // city's, which a war calls for whatever the treasury says.
        let mut none = start;
        share_front_extras(&mut none, Some(2));
        assert_eq!(needs(&none), vec![2, 4, 1]);
        // A seen threat already above the extra needs nothing more.
        let mut threatened = vec![city(1, 2.5, 2, 2)];
        share_front_extras(&mut threatened, Some(4));
        assert_eq!(needs(&threatened), vec![4]);
    }

    fn unit(id: u32, kind: UnitKind, at: (i32, i32)) -> OwnUnit {
        OwnUnit {
            id: UnitId::new(id),
            kind,
            x: at.0,
            y: at.1,
            hp: kind.stats().hp,
            moves_left: kind.stats().moves,
            busy: false,
            uses_support: true,
            can_attack: true,
        }
    }

    #[test]
    fn the_home_guard_keeps_the_nearest_defenders_of_each_short_city() {
        let units = [
            unit(1, UnitKind::Swordsman, (0, 0)),
            unit(2, UnitKind::Swordsman, (5, 0)),
            unit(3, UnitKind::Spearman, (6, 0)),
            unit(4, UnitKind::Catapult, (6, 0)),
            unit(5, UnitKind::Swordsman, (9, 0)),
        ];
        let free: Vec<&OwnUnit> = units.iter().collect();
        let guards = [
            HomeGuard {
                tile: (6, 0),
                missing: 2,
            },
            HomeGuard {
                tile: (7, 0),
                missing: 1,
            },
        ];
        // The first city takes the two nearest that can hold it (not the
        // Catapult); the second the nearest left.
        assert_eq!(
            guarded_units(Grid::default(), &guards, &free),
            vec![UnitId::new(3), UnitId::new(2), UnitId::new(5)]
        );
        assert!(guarded_units(Grid::default(), &[], &free).is_empty());
    }

    #[test]
    fn only_monarchy_republic_and_democracy_rush_with_gold() {
        assert!(gold_rush(Government::MONARCHY));
        assert!(gold_rush(Government::DEMOCRACY));
        assert!(!gold_rush(Government::DESPOTISM));
        assert!(pop_rush(Government::DESPOTISM));
        assert!(!gold_rush(Government::ANARCHY) && !pop_rush(Government::ANARCHY));
    }

    #[test]
    fn a_sortie_cannot_take_the_last_strong_defender_or_break_coverage() {
        let u = |id, kind: UnitKind| OwnUnit {
            id: UnitId::new(id),
            kind,
            x: 2,
            y: 2,
            hp: kind.stats().hp,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: true,
        };
        let legion = u(1, UnitKind::Legionary);
        let archer = u(2, UnitKind::Bowman);
        let guard = u(3, UnitKind::Spearman);
        let stack = [&legion, &archer, &guard];
        assert!(!safe_sortie(&stack, &legion, 2));
        assert!(!safe_sortie(&stack, &archer, 3));
        assert!(safe_sortie(&stack, &archer, 2));
    }
}
