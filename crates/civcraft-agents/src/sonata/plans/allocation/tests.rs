use super::*;
use crate::sonata::builds::CityState;
use crate::sonata::defense::CityThreat;
use crate::sonata::memory::{Goal, PlanKind, Role};
use civcraft_sim::agent_api::{OwnUnit, Turn, UnitId, UnitSupport};

fn city(id: u32, production: Production) -> OwnCity {
    OwnCity {
        id: CityId::new(id),
        x: id as i32 * 5,
        y: 2,
        production,
        size: 6,
        build_choices: vec![
            Production::Unit(UnitKind::Spearman),
            Production::Unit(UnitKind::Bowman),
            Production::Unit(UnitKind::Worker),
            Production::Building(Building::LIBRARY),
            Production::Building(Building::BARRACKS),
            Production::Building(Building::COINAGE),
        ],
    }
}

fn state(food: i32, shields: i32, trade: i32) -> CityState {
    let mut state = CityState::default();
    state.upkeep = vec![1; Building::all().count()];
    state.upkeep[Building::COINAGE.0] = 0;
    state.shield_surplus = shields;
    state.food_surplus = food;
    state.trade = trade;
    state.size = 6;
    state
}

fn guard(town: &OwnCity, kind: UnitKind) -> OwnUnit {
    OwnUnit {
        id: UnitId::new(town.id.get()),
        kind,
        x: town.x,
        y: town.y,
        hp: 3,
        moves_left: 1,
        busy: false,
        uses_support: true,
        can_attack: true,
    }
}

fn example() -> (Memory, Survey) {
    let mut memory = Memory {
        posture: Posture::Build,
        ..Memory::default()
    };
    memory.director.enabled = true;
    memory.director.priorities.science = 85;
    memory.director.priorities.industry = 65;
    memory.director.support_room = 4;
    let cities: Vec<_> = (1..=3)
        .map(|id| city(id, Production::Building(Building::COINAGE)))
        .collect();
    let mut survey = Survey {
        states: vec![
            (cities[0].id, state(2, 8, 24)),
            (cities[1].id, state(5, 4, 3)),
            (cities[2].id, state(1, 13, 6)),
        ],
        units: cities
            .iter()
            .map(|c| guard(c, UnitKind::Spearman))
            .collect(),
        cities,
        rates: [60, 40, 0],
        spare_gold: 4,
        support: Some(UnitSupport {
            free: Some(3),
            eligible: 3,
            price: 1,
        }),
        ..Survey::default()
    };
    survey.investment.floor = 4;
    survey.allocate(&memory);
    (memory, survey)
}

fn alert(city: CityId) -> CityThreat {
    CityThreat {
        city,
        threat: 2.0,
        arrival: Some(1),
        war_arrival: Some(1),
        need: 2,
        front: 2,
        adjusted_garrison: false,
    }
}

#[test]
fn strongest_centres_are_distinct_and_change_with_the_war() {
    let (mut m, mut s) = example();
    let lab = s.cities[0].id;
    let farms = s.cities[1].id;
    let works = s.cities[2].id;
    assert_eq!(s.specialty(lab), Specialty::Research);
    assert_eq!(s.specialty(works), Specialty::Industry);
    m.posture = Posture::Expand;
    m.director.priorities.expansion = 90;
    s.allocate(&m);
    assert_eq!(s.specialty(farms), Specialty::Settlers);
    m.posture = Posture::War;
    m.director.priorities.offense = 80;
    s.threats.push(alert(lab));
    s.allocate(&m);
    assert_eq!(s.specialty(lab), Specialty::Frontier);
    assert_eq!(s.specialty(works), Specialty::Arsenal);
    s.states.reverse();
    s.cities.reverse();
    s.allocate(&m);
    assert_eq!(s.specialty(works), Specialty::Arsenal);
    assert!(s.allocation_report().len() <= 512);
}

#[test]
fn fund_the_lab_but_never_at_the_expense_of_an_empty_garrison() {
    let (mut m, mut s) = example();
    let choice = |m: &Memory, s: &Survey| {
        super::super::select_production(m, s, &s.cities[0], None, |_| false)
    };
    assert_eq!(choice(&m, &s).0, Production::Building(Building::LIBRARY));
    m.director.enabled = false;
    s.allocate(&m);
    assert_eq!(choice(&m, &s).1, "worker");
    m.director.enabled = true;
    s.threats.push(alert(s.cities[0].id));
    s.spare_gold = -5;
    s.allocate(&m);
    assert_eq!(choice(&m, &s).1, "emergency");
}

#[test]
fn no_double_spending_on_workers_and_no_credit_for_unfinished_buildings() {
    let (mut m, mut s) = example();
    m.director.support_room = 1;
    s.cities[1].production = Production::Building(Building::LIBRARY);
    s.allocate(&m);
    let id = s.cities[0].id;
    assert!(!s.can_train(id, UnitKind::Worker));
    s.cities[1].production = Production::Building(Building::COINAGE);
    assert!(s.can_train(id, UnitKind::Worker));
    s.cities[2].production = Production::Unit(UnitKind::Worker);
    assert!(!s.can_train(id, UnitKind::Worker));
    // The local order replaces itself.
    assert!(s.can_train(s.cities[2].id, UnitKind::Worker));
}

#[test]
fn a_dual_purpose_garrison_stays_when_a_campaign_opens() {
    let (mut m, mut s) = example();
    m.campaigns.demand = Some((CityId::new(80), 2));
    let home = &s.cities[0];
    let unit = guard(home, UnitKind::Bowman);
    let plan = m
        .open_plan(PlanKind::Garrison, Goal::City(home.id), Turn::new(50))
        .unwrap();
    m.assign(unit.id, Role::Garrison, Some(plan));
    s.units[0] = unit;
    super::super::assign_military(&mut m, &s, None);
    assert_eq!(m.assignment(s.units[0].id).unwrap().role, Role::Garrison);
    assert_eq!(super::super::defenders(&m, &s, home), 1);
    // Even a fast hybrid already assigned to a city keeps that assignment.
    s.units[0].kind = UnitKind::Samurai;
    super::super::assign_military(&mut m, &s, None);
    assert_eq!(m.assignment(s.units[0].id).unwrap().role, Role::Garrison);
    assert_eq!(super::super::defenders(&m, &s, home), 1);
    // When sent into the field it cannot be budgeted as a second guard.
    m.assign(s.units[0].id, Role::Reserve, None);
    assert_eq!(super::super::defenders(&m, &s, home), 0);
}

#[test]
fn a_sudden_threat_can_interrupt_an_early_project_only() {
    let (m, mut s) = example();
    s.cities[0].production = Production::Building(Building::LIBRARY);
    let t = s.cities[0].id;
    assert!(!s.redeploy(&m, &s.cities[0]));
    s.threats.push(alert(t));
    s.allocate(&m);
    assert!(s.redeploy(&m, &s.cities[0]));
    s.states[0].1.shields_stored = 70;
    assert!(!s.redeploy(&m, &s.cities[0]));
    s.states[0].1.shields_stored = 0;
    s.cities[0].production = Production::Building(Building::PYRAMIDS);
    assert!(!s.redeploy(&m, &s.cities[0]));
}

#[test]
fn a_timely_hybrid_can_replace_wealth_but_cannot_spend_the_last_slot_twice() {
    let (mut m, mut s) = example();
    m.director.signature = Some(UnitKind::Bowman);
    m.director.window = 85;
    m.director.golden = true;
    m.director.priorities.offense = 80;
    s.allocate(&m);
    let town = &s.cities[2];
    assert_eq!(s.specialty(town.id), Specialty::Arsenal);
    assert_eq!(s.field_reserve(&m, town), Some(UnitKind::Bowman));
    m.director.window = 0;
    assert_eq!(s.field_reserve(&m, town), None);
    m.director.window = 85;
    s.cities[0].production = Production::Unit(UnitKind::Bowman);
    assert_eq!(s.field_reserve(&m, &s.cities[2]), None);
    s.cities[0].production = Production::Building(Building::COINAGE);
    m.director.support_room = 0;
    s.allocate(&m);
    assert_eq!(s.field_reserve(&m, &s.cities[2]), None);
}

#[test]
fn ports_and_labour_follow_geography_and_unfinished_work() {
    let (mut m, mut s) = example();
    m.director.priorities.maritime = 90;
    let city = s.cities[2].id;
    s.allocate(&m);
    assert_ne!(s.specialty(city), Specialty::Port);
    let crew = s.worker_target();
    s.states[2].1.coastal = true;
    s.states[2].1.water_worked = 3;
    s.states[1].1.unroaded = 5;
    s.allocate(&m);
    assert_eq!(s.specialty(city), Specialty::Port);
    let ordinary = s.worker_target();
    assert!(ordinary > crew);
    for (_, state) in &mut s.states {
        state.strategy.industrious = true;
    }
    s.allocate(&m);
    assert!(s.worker_target() < ordinary && s.worker_target() > crew);
    s.states[1].1.unroaded = 0;
    s.allocate(&m);
    assert_eq!(s.worker_target(), crew);
}

#[test]
fn space_parts_do_not_compete_with_a_copy_in_another_queue() {
    let (mut m, mut s) = example();
    m.victory.goal = crate::sonata::victory::Goal::Space;
    s.cities[1].production = Production::Building(Building::SS_THRUSTERS);
    assert!(s.reserved_project(&m, &s.cities[0], Building::SS_THRUSTERS));
    assert!(!s.reserved_project(&m, &s.cities[1], Building::SS_THRUSTERS));
    assert!(!s.reserved_project(&m, &s.cities[0], Building::SS_ENGINE));
}

#[test]
fn a_full_menu_preserves_the_winner_and_marks_omitted_scores() {
    let (m, mut s) = example();
    let pick = Production::Building(Building::LIBRARY);
    s.cities[0].build_choices = Building::all().map(Production::Building).collect();
    let decision = super::super::decision(&m, &s, &s.cities[0], pick, "building", "unused");
    assert!(decision.len() <= civcraft_sim::agent_api::MAX_TRACE_DETAIL_BYTES);
    assert!(decision.contains("specialty=Research"));
    assert!(decision.ends_with(" more end"));
}

#[test]
fn an_off_turn_peace_ends_the_old_campaign_even_with_free_support() {
    let (mut m, mut s) = example();
    let target = CityId::new(43);
    m.posture = Posture::War;
    m.campaigns.demand = Some((target, 1));
    s.support.as_mut().unwrap().free = Some(6);
    s.assault_target = Some((10, 8));
    let pick = |m: &Memory, s: &Survey| {
        super::super::select_production(m, s, &s.cities[2], None, |_| true)
    };
    let attack = Production::Unit(UnitKind::Bowman);
    s.cities[2].build_choices = vec![attack, Production::Building(Building::COINAGE)];
    assert_eq!(pick(&m, &s), (attack, "campaign"));
    s.assault_target = None;
    // The target's owner made peace while another front is still active.
    assert_eq!(s.campaign_order(&m, &s.cities[2]), Err("target_lost"));
    s.peace_restored = true;
    assert_eq!(pick(&m, &s).1, "wealth");

    // A separate, commissioned peacetime strike force is still eligible.
    m.posture = Posture::Build;
    m.campaigns.demand = None;
    m.strike = Some(crate::sonata::memory::StrikeNote {
        rival: 1,
        target,
        staging: (5, 2),
        wanted: 1,
        afford: 1,
        outmatched: false,
    });
    s.peace_restored = false;
    m.director.support_room = 0;
    s.allocate(&m);
    assert_eq!(pick(&m, &s), (attack, "strike"));
    s.support.as_mut().unwrap().free = Some(3);
    assert_eq!(pick(&m, &s).1, "wealth");
    m.director.support_room = 1;
    s.allocate(&m);
    assert_eq!(pick(&m, &s), (attack, "strike"));
}
