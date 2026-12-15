//! Reports for the harness (wave 11): the evidence the `seats` analyzer
//! reads for three of the design's "Full games" checks
//! (`docs/superpowers/specs/2026-12-12-sonata-ai-design.md`, Evaluation).
//! Each is an `agent.trace`, read only from the seat's own view and memory:
//!
//! - `expansion`, at every strategy review: the posture E8 chose, whether
//!   E3 finds a site good enough to expand to (`sites 1`), the Settlers
//!   alive and in production, and the cities able to build one now
//!   (`able`, E9's citizen rule) (`keeps_founding_cities`).
//! - `city_threat`, every turn, for each own city a seen unit of a nation at
//!   war with us can reach within `THREAT_TURNS` (E7's `war_arrival`): its
//!   defenders standing, those on their way, what it builds, and whether
//!   any of it is an attempt to defend it (`no_city_lost_undefended`).
//! - the campaign end traces carry `survivors N`, the members alive when
//!   the campaign closed ([`survivors`]), and `campaign_released` (`plan N
//!   unit N`) names a member given another job while its campaign ran
//!   (E7's recall, the home guard; [`released`]); `campaign_losses` (`plan N
//!   lost N`) the members a campaign lost since its last turn:
//!   `campaigns_end_orderly`.
//!
//! The field names are the analyzer's contract; change both together.

use super::Actor;
use super::defense::city_defender;
use super::memory::{Goal, Memory, PlanId, PlanKind, Posture, Role};
use super::plans::{Survey, is_land_military, is_settler, settler_options};
use super::sites::good_site_remains;
use civcraft_sim::agent_api::{Building, Production, SeatView};

/// Members of campaign `plan` still alive in the seat's view.
pub(crate) fn survivors(view: &SeatView<'_>, memory: &Memory, plan: PlanId) -> usize {
    let Some(plan) = memory.plan(plan) else {
        return 0;
    };
    let units = view.units();
    plan.units
        .iter()
        .filter(|id| units.iter().any(|unit| unit.id == **id))
        .count()
}

/// The `expansion` trace of a review that chose `posture`, with E3's site
/// test (`good_site_remains`, as E8 runs it), so the report shows sites
/// left during a war too.
pub(crate) fn expansion(actor: &mut Actor<'_, '_>, memory: &Memory, posture: Posture, radius: i32) {
    let detail = {
        let view = actor.view();
        // Build means E8 found none; otherwise E3's test is run again, as
        // E8 may have chosen War, Recover or the opening's Expand before
        // reaching it.
        let sites = posture != Posture::Build
            && !view.cities().is_empty()
            && good_site_remains(
                &view,
                memory,
                radius,
                memory.profile.expansion.site_min_score,
            );
        let settlers = view
            .units()
            .iter()
            .filter(|unit| is_settler(unit.kind))
            .count();
        let building = view
            .cities()
            .iter()
            .filter(|city| matches!(city.production, Production::Unit(kind) if is_settler(kind)))
            .count();
        let cities = view.cities().len();
        let options = settler_options(memory, &Survey::new(&view, memory));
        format!(
            "posture {posture:?} sites {} settlers {settlers} building {building} able {} cities {cities} switchable {} on_wonders {}",
            u8::from(sites),
            options.able,
            options.switchable,
            options.on_wonders
        )
    };
    actor.turn.trace("expansion", &detail);
}

// At the end of our turn an enemy one turn away can attack before we act again.
fn finishes_before_attack(cost: i32, stored: i32, surplus: i32, arrival: i32) -> bool {
    arrival > 1 && stored.saturating_add(surplus.max(0).saturating_mul(arrival - 1)) >= cost
}

/// The `city_threat` traces of this turn, read once the turn's defence
/// moves are made.
pub(crate) fn threats(actor: &mut Actor<'_, '_>, memory: &Memory, survey: &Survey) {
    let view = actor.view();
    let mut lines = Vec::new();
    for threat in &survey.threats {
        let Some(arrival) = threat.war_arrival else {
            continue;
        };
        let Some(city) = survey.cities.iter().find(|city| city.id == threat.city) else {
            continue;
        };
        let standing = survey
            .units
            .iter()
            .filter(|unit| is_land_military(unit.kind) && (unit.x, unit.y) == (city.x, city.y))
            .count();
        let garrison = memory
            .plans
            .iter()
            .find(|plan| plan.kind == PlanKind::Garrison && plan.goal == Goal::City(city.id))
            .map(|plan| plan.id);
        let capable = survey
            .units
            .iter()
            .filter(|unit| {
                (unit.x, unit.y) == (city.x, city.y)
                    && city_defender(unit.kind)
                    && view.transport_of(unit.id).is_none()
            })
            .count();
        let mut timely = 0;
        let coming = survey
            .units
            .iter()
            .filter(|unit| is_land_military(unit.kind) && (unit.x, unit.y) != (city.x, city.y))
            .filter(|unit| {
                garrison.is_some_and(|plan| {
                    memory
                        .assignment(unit.id)
                        .is_some_and(|job| job.role == Role::Garrison && job.plan == Some(plan))
                })
            })
            .inspect(|unit| {
                if arrival > 1
                    && city_defender(unit.kind)
                    && view.transport_of(unit.id).is_none()
                    && view
                        .travel_turns_next_turn(unit.id, city.x, city.y)
                        .is_some_and(|eta| eta < arrival)
                {
                    timely += 1;
                }
            })
            .count();
        let (building, cost) = match city.production {
            Production::Unit(kind) if is_land_military(kind) && kind.stats().defense > 0 => {
                ("defender", Some(kind.stats().cost))
            }
            Production::Building(Building::CITY_WALLS) => {
                ("walls", Some(Building::CITY_WALLS.data().cost))
            }
            _ => ("other", None),
        };
        let production = match cost {
            None => 0,
            Some(cost) => view.city_details(city.id).map_or(-1, |details| {
                i32::from(
                    !details.mood.disorder
                        && finishes_before_attack(
                            cost,
                            details.shields_stored,
                            details.shield_surplus,
                            arrival,
                        ),
                )
            }),
        };
        let defended = standing > 0 || coming > 0 || building != "other";
        lines.push(format!(
            "city {} arrival {arrival} need {} standing {standing} coming {coming} building {building} defended {} capable {capable} timely {timely} production_in_time {production}",
            city.id.get(),
            threat.need,
            u8::from(defended)
        ));
    }
    for line in lines {
        actor.turn.trace("city_threat", &line);
    }
}

/// The `campaign_losses` and `campaign_released` traces of this turn.
pub(crate) fn released(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    for (plan, lost) in std::mem::take(&mut memory.campaign_losses) {
        actor
            .turn
            .trace("campaign_losses", &format!("plan {plan} lost {lost}"));
    }
    for (plan, unit) in std::mem::take(&mut memory.released) {
        actor.turn.trace(
            "campaign_released",
            &format!("plan {plan} unit {}", unit.get()),
        );
    }
}

#[test]
fn production_must_finish_before_the_enemy_can_act() {
    assert!(!finishes_before_attack(20, 0, 5, 1));
    assert!(!finishes_before_attack(20, 0, 5, 4));
    assert!(finishes_before_attack(20, 0, 5, 5));
    assert!(finishes_before_attack(20, 15, 5, 2));
    assert!(!finishes_before_attack(20, 15, 0, 2));
}
