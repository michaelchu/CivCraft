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

use super::Actor;
use super::constants::{
    AGGRESSION_EXPANSIONIST, AGGRESSION_MILITARISTIC, AGGRESSION_RELIGIOUS, AGGRESSIVE_AT,
    HOLD_DISTANCE, K_CAPITAL, K_SIZE, MIN_GARRISON, MIN_GARRISON_EXPOSED, POP_RUSH_MIN_SIZE,
    PRIOR_BASE, RECALL_MARGIN, RUSH_GOLD_PER_SHIELD, RUSH_MAX_GAP, RUSH_RESERVE_GOLD,
    THREAT_AGGRESSION, THREAT_SEARCH_FACTOR, THREAT_TURNS, UNIT_CARRY_TURNS,
};
use super::economy;
use super::geometry::{distance, ring};
use super::memory::{Goal, Memory, PlanKind, RivalNote, Role};
use super::odds;
use super::plans::{Survey, best_defender, is_land_military};
use civcraft_sim::agent_api::{
    Building, CityId, CivTrait, Command, Government, OwnCity, OwnUnit, Pact, Production, Relation,
    SeatView, SeenUnit, Terrain, UnitKind,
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
fn city_defender(kind: UnitKind) -> bool {
    is_land_military(kind) && kind.stats().defense > 0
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
pub(crate) fn assess(
    view: &SeatView<'_>,
    rivals: &[RivalNote],
    cities: &[OwnCity],
) -> Vec<CityThreat> {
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
    let hostile: Vec<SeenUnit> = view
        .seen_units()
        .into_iter()
        .filter(|unit| attacker(unit) && could_attack(seat, &relations, unit.owner))
        .collect();
    let at_war = |owner: usize| {
        relations
            .iter()
            .find(|rel| rel.rival == owner)
            .is_none_or(|rel| rel.pact == Pact::War)
    };
    // Cities of neighbours expected to be aggressive (E8). A nation at war
    // with us counts as aggressive: E14 would learn it (a war is observed
    // aggression 1) once the strategy layer keeps the expectations.
    let aggressive_cities: Vec<(i32, i32)> = view
        .known_cities()
        .into_iter()
        .filter(|city| city.owner != seat && could_attack(seat, &relations, city.owner))
        .filter(|city| at_war(city.owner) || aggression_cached(city.owner) >= AGGRESSIVE_AT)
        .map(|city| (city.x, city.y))
        .collect();
    cities
        .iter()
        .map(|city| {
            let place = (city.x, city.y);
            let defenders: Vec<&OwnUnit> = units
                .iter()
                .filter(|unit| (unit.x, unit.y) == place && city_defender(unit.kind))
                .collect();
            // With nobody in the city, the best defender it could field.
            let stand_in = best_defender(city);
            let mut arrival: Option<i32> = None;
            let mut war_arrival: Option<i32> = None;
            let mut enemies = Vec::new();
            for enemy in &hostile {
                let moves = enemy.kind.stats().moves.max(1);
                let steps = wrapped_distance(view, (enemy.x, enemy.y), place);
                if steps > THREAT_TURNS * moves * THREAT_SEARCH_FACTOR {
                    continue;
                }
                // A nation at peace with us cannot cross our borders, so the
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
                enemies.push((chance, aggression_cached(enemy.owner)));
            }
            let threat = threat_sum(enemies);
            let held = aggressive_cities
                .iter()
                .any(|&theirs| wrapped_distance(view, theirs, place) <= HOLD_DISTANCE);
            let minimum = exposed_minimum(view, city) + usize::from(held);
            CityThreat {
                city: city.id,
                threat,
                arrival,
                war_arrival,
                need: defenders_needed(threat, minimum),
            }
        })
        .collect()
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
            .count();
        let mut members: Vec<(i32, &OwnUnit, f64)> = survey
            .units
            .iter()
            .filter(|unit| city_defender(unit.kind))
            .filter_map(|unit| {
                let job = memory.assignment(unit.id)?;
                if job.role != Role::Campaign {
                    return None;
                }
                let target = match memory.plan(job.plan)?.goal {
                    Goal::City(target) => known
                        .iter()
                        .find(|seen| seen.id == target)
                        .map_or(0.0, |seen| K_SIZE * f64::from(seen.size)),
                    _ => 0.0,
                };
                Some((distance((unit.x, unit.y), place), unit, target))
            })
            .collect();
        members.sort_by_key(|&(steps, unit, _)| (steps, unit.id));
        for (_, unit, target) in members {
            if !should_recall(threat.threat, defenders, value, target) {
                continue;
            }
            memory.assign(unit.id, Role::Garrison, garrison);
            defenders += 1;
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
    let government = view.government();
    let added = economy::unit_gold_with(view, government, 1) - economy::unit_gold(view, government);
    added <= 0
        || economy::spare_gold(view, memory) >= added
        || view.treasury() >= RUSH_RESERVE_GOLD + added * UNIT_CARRY_TURNS
}

/// The gold a rush is expected to cost: `RUSH_GOLD_PER_SHIELD` per missing
/// shield, doubled for an empty box.
pub(crate) fn rush_price(cost: i32, stored: i32) -> i32 {
    let missing = (cost - stored).max(0);
    RUSH_GOLD_PER_SHIELD * missing * if stored <= 0 { 2 } else { 1 }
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
        let place = (city.x, city.y);
        let garrison = memory
            .plans
            .iter()
            .find(|plan| plan.kind == PlanKind::Garrison && plan.goal == Goal::City(city.id));
        let units = view.units();
        let in_time = units
            .iter()
            .filter(|unit| city_defender(unit.kind))
            .filter(|unit| {
                (unit.x, unit.y) == place
                    || garrison.is_some_and(|plan| {
                        plan.units.contains(&unit.id)
                            && view
                                .travel_turns(unit.id, city.x, city.y)
                                .is_some_and(|turns| turns <= arrival)
                    })
            })
            .count();
        if in_time >= threat.need {
            continue;
        }
        let Some(defender) = best_defender(&city) else {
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
        // A switch from another category halves the box; read it again.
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
        let hopeless = threat.need - in_time > RUSH_MAX_GAP;
        let buy = !hopeless
            && if gold_rush(government) {
                treasury - rush_price(kind.stats().cost, stored) >= RUSH_RESERVE_GOLD
            } else {
                pop_rush(government) && size >= POP_RUSH_MIN_SIZE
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_rush_costs_four_gold_a_shield_and_double_from_empty() {
        assert_eq!(rush_price(20, 10), 40);
        assert_eq!(rush_price(20, 0), 160);
        assert_eq!(rush_price(20, 25), 0);
    }

    #[test]
    fn only_monarchy_republic_and_democracy_rush_with_gold() {
        assert!(gold_rush(Government::MONARCHY));
        assert!(gold_rush(Government::DEMOCRACY));
        assert!(!gold_rush(Government::DESPOTISM));
        assert!(pop_rush(Government::DESPOTISM));
        assert!(!gold_rush(Government::ANARCHY) && !pop_rush(Government::ANARCHY));
    }
}
