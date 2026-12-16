//! Policy preferences across diplomacy, war and economic recovery.
use super::{Checks, Scenario};
use crate::scenarios::{Control, ScenarioKind};
use crate::sim::drive::Drive;
use crate::{
    rules::Building,
    sim::{
        Pact, Simulation,
        fixtures::{WorldBuilder, strategy_pair_fixture},
    },
};

pub(super) const SCENARIO: Scenario = Scenario::new(
    "shared-strategy",
    1,
    ScenarioKind::Actions {
        control: Control::Human,
        execute,
    },
);

fn execute(game: &mut Simulation, checks: &mut Checks) {
    let (city, writing) = strategy_pair_fixture(game);
    WorldBuilder::new(game).civilization_identity(1, "rome");
    let ordinary_bid = game.diplomatic_technology_value(1, 2, writing, false);
    WorldBuilder::new(game).civilization_identity(1, "korea");
    let scientific_bid = game.diplomatic_technology_value(1, 2, writing, false);
    let peaceful = game.strategic_priorities(1);
    game.sign_pact(1, 2, Pact::War);
    let wartime = game.strategic_priorities(1);
    game.sign_pact(1, 2, Pact::Peace);
    WorldBuilder::new(game).city_buildings(city, &[Building::LIBRARY; 20]);
    WorldBuilder::new(game).treasury(1, 0);
    let crisis = game.strategic_priorities(1);
    let protected = game.diplomatic_trade_reserve(1) >= crisis.gold_reserve
        && crisis.gold_reserve > game.ai_gold_reserve(1);
    let mut recovered = game.clone();
    WorldBuilder::new(&mut recovered).treasury(1, 5000);
    let recovery = recovered.strategic_priorities(1);
    // End the scenario in a normal playable state with valid research.
    WorldBuilder::new(game).city_buildings(city, &[]);
    WorldBuilder::new(game).treasury(1, 5000);
    checks.extend([
        (
            "consistent_trade_interest",
            matches!((ordinary_bid, scientific_bid), (Ok(a), Ok(b)) if b > a),
            "The science preference also raises willingness to buy Writing".into(),
        ),
        (
            "wartime_priority",
            peaceful.wars == 0 && wartime.wars == 1 && wartime.military > peaceful.military,
            "A contacted living enemy raises military priority".into(),
        ),
        (
            "solvency_reserve",
            crisis.economic_crisis && protected,
            "Projected losses raise the reserve shared with economic diplomacy".into(),
        ),
        (
            "optional_war_recovery",
            !crisis.can_start_optional_war(0) && recovery.can_start_optional_war(0),
            "An insolvent nation postpones discretionary expansion until it can afford it".into(),
        ),
    ]);
}
