//! A nation that loses a city out of sight remembers it as it was lost: the
//! taker's if it was kept, gone if it was burned.
use super::{Checks, Scenario};
use crate::scenarios::{Control, ScenarioKind};
use crate::sim::drive::Drive;
use crate::sim::{HUMAN, Pact, Simulation, UnitKind, fixtures::WorldBuilder};

const RIVAL: usize = 1;
const KEPT: (i32, i32) = (10, 44);
const BURNED: (i32, i32) = (18, 44);
const SMALL: (i32, i32) = (26, 44);

pub(super) const SCENARIO: Scenario = Scenario::new(
    "lost-cities",
    1,
    ScenarioKind::Actions {
        control: Control::AllAi,
        execute,
    },
)
.turns(1);

fn execute(game: &mut Simulation, checks: &mut Checks) {
    let mut world = WorldBuilder::new(game);
    world.grassland_campaign(true);
    // The rival's capital is far off, so it burns a small foreign town.
    world.founding_city(RIVAL, (10, 4));
    world.founding_city(HUMAN, (26, 10));
    let [kept, burned, small] = [(KEPT, 8), (BURNED, 3), (SMALL, 1)].map(|(at, size)| {
        let id = world.founding_city(HUMAN, at);
        world.city_population(id, size, None);
        id
    });
    world.finish();
    game.reconcile_city_workers();
    let sites = [KEPT, BURNED, SMALL];
    let ours = sites
        .iter()
        .all(|&at| remembered_owner(game, at) == Some(HUMAN));
    checks.push((
        "cities_start_as_ours",
        ours,
        "We know all three cities as ours before the war".into(),
    ));

    game.sign_pact(HUMAN, RIVAL, Pact::War);
    for at in sites {
        march_into(game, at);
    }
    let unseen = sites
        .iter()
        .all(|&(x, y)| !game.has_main_sight_at(HUMAN, x, y));
    let [kept_as, burned_as, small_as] = sites.map(|at| remembered_owner(game, at));
    checks.extend([
        (
            "losses_are_out_of_sight",
            unseen,
            "Losing each city took away our sight of it".into(),
        ),
        (
            "captured_city_is_the_takers",
            game.city(kept).is_some_and(|city| city.owner == RIVAL) && kept_as == Some(RIVAL),
            format!("The captured city is remembered as owned by {kept_as:?}"),
        ),
        (
            "razed_city_is_gone",
            game.city(burned).is_none() && burned_as.is_none(),
            format!("The razed city is remembered as owned by {burned_as:?}"),
        ),
        (
            "destroyed_city_is_gone",
            game.city(small).is_none() && small_as.is_none(),
            format!("The size-one city is remembered as owned by {small_as:?}"),
        ),
    ]);
}

fn remembered_owner(game: &Simulation, (x, y): (i32, i32)) -> Option<usize> {
    game.observed_city_owner(HUMAN, x, y)
}

/// Walks a rival Warrior from the next tile into the empty city at `(x, y)`.
fn march_into(game: &mut Simulation, (x, y): (i32, i32)) {
    let map = game.map_wrap();
    let from = map.eight_way_neighbors(x, y).next().unwrap();
    let direction = map
        .eight_way_neighbors(from.0, from.1)
        .position(|to| to == (x, y))
        .unwrap();
    let warrior = WorldBuilder::new(game).unit(RIVAL, UnitKind::Warrior, from);
    game.try_move_unit(warrior, direction);
}
