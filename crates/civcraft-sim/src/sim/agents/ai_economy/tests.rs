//! The rates Civ III's computers choose (LAT-25).

use super::*;
use crate::sim::{Building, Government, Pact, UnitKind};

mod helpers;

/// A peaceful nation of six cities with something to pay for.
fn peaceful() -> Situation {
    Situation {
        cap: 100,
        science_floor: 40,
        reserve: 192,
        treasury: 250,
        nothing_to_pay: false,
        everything_known: false,
        luxury_target: 0,
    }
}

/// Income that starts at `base` with no science or luxury, and loses `step`
/// with every notch of either.
fn income(base: i32, step: i32) -> impl Fn([i32; 3]) -> Outlook {
    move |rates| Outlook {
        income: base - step * (rates[Science] + rates[Lux]) / STEP,
        slow_research: true,
    }
}

#[test]
fn a_nation_with_gold_to_spare_raises_science_one_notch_a_turn() {
    // Worked example A: 250 gold, six cities, 12 gold a turn.
    let choose = |situation: &Situation| choose_rates([50, 50, 0], situation, income(62, 10));
    assert_eq!(choose(&peaceful()), [60, 40, 0]);
    // At the reserve itself it saves, and it earns enough to change nothing.
    assert_eq!(
        choose(&Situation {
            treasury: 192,
            ..peaceful()
        }),
        [50, 50, 0]
    );
    // An advance that cannot come any faster is not paid more for.
    let fast = |rates| Outlook {
        slow_research: false,
        ..income(62, 10)(rates)
    };
    assert_eq!(choose_rates([50, 50, 0], &peaceful(), fast), [50, 50, 0]);
}

#[test]
fn a_nation_losing_gold_saves_on_science_until_it_breaks_even() {
    // Worked example B: a Republic with five cities and two wars it is tired
    // of, 90 gold, losing 7 a turn; every notch is worth 6.
    let tired = Situation {
        science_floor: 20,
        reserve: 160,
        treasury: 90,
        luxury_target: 10,
        ..peaceful()
    };
    assert_eq!(
        choose_rates([60, 40, 0], &tired, income(29, 6)),
        [30, 60, 10]
    );
    // It never goes below the floor, however large the loss.
    let poor = Situation {
        treasury: 0,
        ..peaceful()
    };
    assert_eq!(
        choose_rates([60, 40, 0], &poor, income(-99, 6)),
        [40, 60, 0]
    );
    // While it has more than its reserve it keeps running the loss.
    assert_eq!(
        choose_rates([60, 40, 0], &peaceful(), income(29, 6)),
        [60, 40, 0]
    );
}

#[test]
fn science_is_raised_to_its_floor_whatever_it_costs() {
    let poor = Situation {
        treasury: 0,
        ..peaceful()
    };
    // Luxury pays first, then gold.
    assert_eq!(
        choose_rates([0, 70, 30], &poor, income(-99, 6)),
        [40, 60, 0]
    );
}

#[test]
fn a_nation_with_nothing_to_pay_spends_all_its_commerce() {
    let free = Situation {
        nothing_to_pay: true,
        ..peaceful()
    };
    assert_eq!(choose_rates([50, 50, 0], &free, income(0, 0)), [100, 0, 0]);
    let capped = Situation { cap: 70, ..free };
    assert_eq!(
        choose_rates([50, 50, 0], &capped, income(0, 0)),
        [70, 30, 0]
    );
}

#[test]
fn luxury_moves_one_notch_a_turn_towards_what_war_weariness_asks() {
    let tired = |target| Situation {
        luxury_target: target,
        ..peaceful()
    };
    // Out of gold while it has some to spare.
    assert_eq!(
        choose_rates([50, 50, 0], &tired(20), |_| Outlook {
            income: 5,
            slow_research: false
        }),
        [50, 40, 10]
    );
    // Back into science once the war is over.
    assert_eq!(
        choose_rates([50, 20, 30], &tired(0), |_| Outlook {
            income: 0,
            slow_research: true
        }),
        [60, 20, 20]
    );
    let by_points = |class| [30, 31, 61, 121].map(|points| luxury_for(points, class));
    assert_eq!(by_points(0), [0, 0, 0, 0]);
    assert_eq!(by_points(1), [0, 0, 10, 20]);
    assert_eq!(by_points(2), [0, 10, 20, 30]);
}

#[test]
fn with_every_advance_known_gold_is_spent_on_luxury() {
    let done = Situation {
        everything_known: true,
        ..peaceful()
    };
    assert_eq!(
        choose_rates([70, 30, 0], &done, income(62, 1)),
        [10, 80, 10]
    );
    // The notch of science never makes the rates add up to more than all.
    assert_eq!(
        choose_rates(
            [0, 50, 50],
            &Situation {
                treasury: 0,
                ..done
            },
            income(99, 1)
        ),
        [10, 40, 50]
    );
}

#[test]
fn enemies_and_planned_wars_lower_the_science_floor() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    let situation = game.rate_situation(1);
    assert_eq!(
        (
            situation.science_floor,
            situation.reserve,
            situation.treasury
        ),
        (40, 2 * 32, 5000)
    );
    let city = game.cities_owned_by(1).next().unwrap().id;
    let index = game.city_index_by_id(city).unwrap();
    game.cities[index].buildings.push(Building::WALL_STREET);
    assert_eq!(game.rate_situation(1).reserve, 2 * 32 + 1000);
    let mut plotting = game.clone();
    plotting.ai.memory.war_plans.insert((1, 2));
    assert_eq!(plotting.rate_situation(1).science_floor, 30);
    game.sign_pact(1, 2, Pact::War);
    assert_eq!(game.rate_situation(1).science_floor, 30);
}

#[test]
fn a_revolution_does_not_stop_the_rates() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    game.players[1].government = Government::during_revolution();
    // Nothing costs upkeep in Anarchy, so all that is taxed goes to science.
    game.manage_ai_taxes(1);
    assert_eq!(game.players[1].rates, [100, 0, 0]);
}

/// A city that pays for more units than it can support and learns slowly.
fn overspending() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.tax_phase_fixture(1, 30, [40, 60, 0], 1000);
    game.turn = 4;
    assert!(game.ai_projected_income(1) < 0);
    game
}

#[test]
fn a_nation_at_peace_gives_up_a_unit_it_cannot_support_every_fourth_turn() {
    let units_after = |change: &dyn Fn(&mut Simulation)| {
        let mut game = overspending();
        change(&mut game);
        let before = game.units.len();
        game.disband_costly_unit(1);
        before - game.units.len()
    };
    assert_eq!(units_after(&|_| {}), 1);
    assert_eq!(units_after(&|game| game.turn = 5), 0);
    // It does not wait once the treasury would run out.
    assert_eq!(
        units_after(&|game| {
            game.turn = 5;
            game.players[1].gold = 0;
        }),
        1
    );
    // It first saves on science.
    assert_eq!(units_after(&|game| game.players[1].rates = [50, 50, 0]), 0);
    assert_eq!(
        units_after(&|game| game.players[1].researching = Tech::FUTURE),
        0
    );
    assert_eq!(
        units_after(&|game| {
            game.spawn_unit(2, UnitKind::Settler, 30, 30);
            game.make_diplomatic_contact(1, 2);
            game.sign_pact(1, 2, Pact::War);
        }),
        0
    );
    assert_eq!(
        units_after(&|game| {
            let spare: Vec<_> = game.units.iter().skip(2).map(|unit| unit.id).collect();
            game.units.retain(|unit| !spare.contains(&unit.id));
        }),
        0
    );
}

#[test]
fn emergency_worker_hook_preserves_normal_assignments_but_rearranges_full_granary() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.tax_phase_fixture(1, 0, [60, 40, 0], 1000);
    game.units.clear();
    game.cities[0].worked_tiles.clear();
    game.cities[0].specialists = [1, 0, 0];
    game.cities[0].food = 0;
    assert!(!game.city_forecast(&game.cities[0]).disorder);
    game.arrange_ai_emergency_workers(1);
    assert_eq!(game.cities[0].specialists, [1, 0, 0]);
    game.cities[0].food = Simulation::growth_box(1);
    game.arrange_ai_emergency_workers(1);
    assert_eq!(game.cities[0].specialists, [0; 3]);
    assert_eq!(game.cities[0].worked_tiles.len(), 1);
}

#[test]
fn only_classic_seats_set_rates_before_commerce() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::funding_campaign_fixture(&mut game);
    for owner in [crate::sim::HUMAN, 1] {
        game.players[owner].government = Government::during_revolution();
        game.players[owner].rates = [50, 50, 0];
        crate::sim::agents::turn::prepare_commerce(&mut game, owner);
    }
    assert_eq!(game.players[1].rates, [100, 0, 0]);
    assert_eq!(game.players[crate::sim::HUMAN].rates, [50, 50, 0]);
}
