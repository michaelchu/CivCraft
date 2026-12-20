//! A computer nation's rates at war, and the cushion its trade protects.
use super::{Checks, Scenario};
use crate::scenarios::{Control, ScenarioKind};
use crate::sim::drive::Drive;
use crate::{
    rules::Tech,
    sim::{
        Government, Pact, Production, Simulation, TradeShare, UnitKind,
        fixtures::{WorldBuilder, funding_campaign_fixture},
    },
    world::topology::offset_native_by_map,
};
pub(super) const SCENARIO: Scenario = Scenario::new(
    "wartime-funding",
    3,
    ScenarioKind::Actions {
        control: Control::Human,
        execute,
    },
);

fn execute(game: &mut Simulation, checks: &mut Checks) {
    funding_campaign_fixture(game);
    let original = game.clone();
    let before = game.encode_campaign().unwrap();
    let income = game.ai_projected_income_at_rates(1, [60, 40, 0]);
    let read_only = game.encode_campaign().unwrap() == before;
    let mut peace = game.clone();
    peace.manage_ai_taxes(1);
    game.sign_pact(1, 2, Pact::War);
    game.manage_ai_taxes(1);
    let funded_war = peace.players()[1].rates[TradeShare::Science] == 100
        && game.players()[1].rates[TradeShare::Science] == 100;
    let mut upkeep = original.clone();
    let home = upkeep.cities()[0].id;
    for _ in 0..7 {
        let mut world = WorldBuilder::new(&mut upkeep);
        let id = world.unit(1, UnitKind::Warrior, (10, 24));
        world.unit_home_city(id, home);
    }
    WorldBuilder::new(&mut upkeep).treasury(1, 0);
    WorldBuilder::new(&mut upkeep).tax_rates(1, [70, 30, 0]);
    upkeep.manage_ai_taxes(1);
    let bill_funded = upkeep.ai_projected_income(1) >= 0;
    let reserve = upkeep.strategic_priorities(1).gold_reserve;
    let buffer_shared =
        reserve > upkeep.ai_gold_reserve(1) && upkeep.diplomatic_trade_reserve(1) == reserve;
    let mut emergency = original.clone();
    emergency.sign_pact(1, 2, Pact::War);
    let threat = offset_native_by_map(10, 24, 1, 0);
    for _ in 0..3 {
        WorldBuilder::new(&mut emergency).unit(2, UnitKind::Warrior, threat);
    }
    WorldBuilder::new(&mut emergency).refresh_visibility();
    let urgent_detected = emergency.ai_urgent_defense_price(1) > 0;
    let mut transition = original.clone();
    WorldBuilder::new(&mut transition).government_state(1, Government::FEUDALISM);
    WorldBuilder::new(&mut transition).known_technologies(
        1,
        &[
            Tech::ALPHABET,
            Tech::BRONZE_WORKING,
            Tech::MONARCHY,
            Tech::FEUDALISM,
            Tech::DEMOCRACY,
            Tech::ENGINEERING,
        ],
    );
    for position in [(8, 16), (12, 32), (20, 20), (28, 30)] {
        WorldBuilder::new(&mut transition).founding_city(1, position);
    }
    let home = transition.cities()[0].id;
    for _ in 0..30 {
        let mut world = WorldBuilder::new(&mut transition);
        let id = world.unit(1, UnitKind::Warrior, (10, 24));
        world.unit_home_city(id, home);
    }
    let buffer = transition.strategic_upkeep_buffer(1) + 1;
    WorldBuilder::new(&mut transition).treasury(1, buffer);
    WorldBuilder::new(&mut transition).production_stock(
        home,
        Production::Unit(UnitKind::Warrior),
        0,
    );
    let unit_count = transition.units().len();
    for government in [Government::ANARCHY, Government::DEMOCRACY] {
        WorldBuilder::new(&mut transition).government_state(1, government);
        transition.pay_unit_upkeep(1);
    }
    let transition_funded =
        transition.units().len() == unit_count && transition.players()[1].gold >= 0;
    checks.extend([
        (
            "transition_upkeep_buffer",
            transition_funded,
            "The upkeep buffer covers the new government's support bill".into(),
        ),
        (
            "funded_war_keeps_science",
            funded_war,
            "A nation with nothing to pay puts all its commerce into science, at war too".into(),
        ),
        (
            "upkeep_is_funded",
            bill_funded,
            "Proposed rates cover real unit upkeep when the treasury is empty".into(),
        ),
        (
            "shared_upkeep_buffer",
            buffer_shared,
            "Trade protects the upkeep cushion".into(),
        ),
        (
            "urgent_defense_purchase",
            urgent_detected,
            "Nearby enemies give the price of a defender to ask friends for".into(),
        ),
        (
            "read_only_forecast",
            read_only && income == original.ai_projected_income(1),
            "Budget forecasts preserve state and match current-rate accounting".into(),
        ),
    ]);
}
