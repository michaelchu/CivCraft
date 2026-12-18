use super::units::{Best, unit_quality};
use crate::rules::Building;
use crate::rules::city_build::Effect;
use crate::rules::game_rules::Difficulty;
use crate::sim::Brain;
use crate::sim::agents::classic_brain::ClassicBrain;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{
    CityId, Government, HUMAN, Pact, Production, Resource, Simulation, Tech, Terrain, UnitKind,
};

const SEAT: usize = 1;

/// Seat 1's capital on open grassland, at peace, with one Spearman, and two
/// more towns.
fn realm() -> (Simulation, CityId) {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    // Use the standard Spearman line regardless of the generated civilization.
    game.use_output_neutral_civilization(SEAT);
    game.units.clear();
    game.cities.clear();
    for at in [(12, 24), (20, 24), (12, 34)] {
        game.create_city(SEAT, at.0, at.1);
    }
    game.turn += 1;
    game.players[SEAT].government = Government::MONARCHY;
    game.players[SEAT].known = vec![
        Tech::BRONZE_WORKING,
        Tech::WARRIOR_CODE,
        Tech::CEREMONIAL_BURIAL,
        Tech::ALPHABET,
        Tech::MASONRY,
        Tech::POTTERY,
    ];
    game.spawn_unit(SEAT, UnitKind::Spearman, 12, 24);
    let capital = game.cities[0].id;
    (game, capital)
}

fn garrison(game: &mut Simulation, city: CityId, defenders: usize) {
    let city = game.city_by_id(city).unwrap();
    let at = (city.x, city.y);
    for _ in 0..defenders {
        game.spawn_unit(SEAT, UnitKind::Spearman, at.0, at.1);
    }
}

#[test]
fn a_unit_is_measured_against_the_best_the_city_can_build() {
    let (game, capital) = realm();
    let facts = game.city_facts(game.city_by_id(capital).unwrap());
    let kinds = [UnitKind::Warrior, UnitKind::Spearman, UnitKind::Archer];
    let best = Best::among(&kinds);
    let quality = |kind, role| unit_quality(kind, role, &best, &facts);
    // Archer: 3 * 1/2 + 7 * 2/2 + 1 move + 5. Warrior: 1 + 3 + 1 + 5.
    assert_eq!(quality(UnitKind::Archer, Role::Offense), 14);
    assert_eq!(quality(UnitKind::Warrior, Role::Offense), 10);
    // Spearman: 7 * 2/2 + 3 * 1/2 + 1 move + 6.
    assert_eq!(quality(UnitKind::Spearman, Role::Defense), 15);
}

#[test]
fn a_capital_with_one_spearman_wants_four_more_defenders() {
    let (mut game, capital) = realm();
    game.cities[0].size = 4;
    let city = game.city_by_id(capital).unwrap().clone();
    let facts = game.city_facts(&city);
    assert_eq!((facts.desired, facts.missing, facts.defenders()), (3, 2, 1));
    // The two missing and the two up to three, against the field's fewer.
    let wants = game.unit_wants(&city, &facts);
    assert_eq!(wants[Role::Defense], 4);
}

#[test]
fn an_empty_city_trains_its_best_defender_and_no_building() {
    let (mut game, capital) = realm();
    game.units.clear();
    for _ in 0..8 {
        assert_eq!(
            game.choose_city_order(capital),
            Some(Production::Unit(UnitKind::Spearman))
        );
    }
}

#[test]
fn a_guarded_town_without_culture_builds_for_it() {
    let (mut game, capital) = realm();
    // No nation's preferences.
    game.players[SEAT].civilization_id = None;
    garrison(&mut game, capital, 3);
    let town = game.cities[1].id;
    garrison(&mut game, town, 3);
    game.cities[1].size = 3;
    let city = game.city_by_id(town).unwrap().clone();
    let facts = game.city_facts(&city);
    let score = |game: &mut Simulation, building: Building| {
        let record = crate::rules::city_build::build_record(building);
        game.building_score(&city, &facts, record)
    };
    // 4 a point of culture, doubled in safety, at peace and with two
    // defenders, and 64 for the first; luck adds 1 to 17.
    let temple = score(&mut game, Building::TEMPLE);
    let delay = game.order_delay(
        &city,
        facts.forecast.shield_surplus(),
        Production::Building(Building::TEMPLE),
    );
    let base = 2 * 4 * 2 * 2 * 2 + 64 - delay;
    assert!((base + 1..=base + 17).contains(&temple), "{temple} {base}");
    assert!(temple > score(&mut game, Building::BARRACKS));
}

#[test]
fn a_full_town_builds_the_aqueduct() {
    let (mut game, _) = realm();
    let town = game.cities[1].id;
    garrison(&mut game, town, 4);
    game.players[SEAT].known.push(Tech::CONSTRUCTION);
    game.cities[1].size = 6;
    game.cities[1].buildings.push(Building::TEMPLE);
    let city = game.city_by_id(town).unwrap().clone();
    if game.building_blocker(&city, Building::AQUEDUCT).is_some() {
        panic!("the town needs an Aqueduct to grow");
    }
    let facts = game.city_facts(&city);
    assert!(facts.needs_room);
    assert_eq!(game.effect_value(&city, &facts, Effect::CityLevel2), 128);
    // A Granary is no help to a city that cannot grow.
    assert_eq!(game.effect_value(&city, &facts, Effect::Granary), 0);
    let score = |game: &mut Simulation, building: Building| {
        let record = crate::rules::city_build::build_record(building);
        game.building_score(&city, &facts, record)
    };
    let aqueduct = score(&mut game, Building::AQUEDUCT);
    for other in [Building::BARRACKS, Building::CITY_WALLS] {
        assert!(aqueduct > score(&mut game, other), "{other:?}");
    }
}

#[test]
fn a_lone_city_builds_nothing_but_units_until_it_has_a_settler() {
    let (mut game, capital) = realm();
    game.cities.truncate(1);
    garrison(&mut game, capital, 2);
    game.cities[0].size = 3;
    for _ in 0..8 {
        let order = game.choose_city_order(capital);
        assert!(
            matches!(order, Some(Production::Unit(_)))
                || order == Some(Production::Building(Building::GRANARY)),
            "{order:?}"
        );
    }
}

#[test]
fn an_enemy_in_sight_turns_the_city_to_defenders() {
    let (mut game, capital) = realm();
    game.make_diplomatic_contact(SEAT, HUMAN);
    game.sign_pact(SEAT, HUMAN, Pact::War);
    game.cities[0].production = Production::Building(Building::TEMPLE);
    game.manage_city_order(capital);
    assert_eq!(
        game.cities[0].production,
        Production::Building(Building::TEMPLE),
        "nobody is near"
    );
    let (x, y) = game.east_by((12, 24), 3);
    game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
    game.manage_city_order(capital);
    assert_eq!(
        game.cities[0].production,
        Production::Unit(UnitKind::Spearman)
    );
}

#[test]
fn an_order_that_takes_too_long_is_hurried_at_the_reasons_price() {
    let (mut game, _) = realm();
    let town = game.cities[1].id;
    garrison(&mut game, town, 3);
    game.game_rules.difficulty = Difficulty::Emperor;
    game.players[SEAT].gold = 1000;
    game.cities[1].production = Production::Building(Building::TEMPLE);
    game.manage_city_order(town);
    assert!(!game.cities[1].bought_production, "nothing is stored yet");
    game.cities[1].shields = 1;
    let price = game.rush_cost(&game.cities[1]).unwrap();
    game.manage_city_order(town);
    assert!(game.cities[1].bought_production);
    assert_eq!(game.players[SEAT].gold, 1000 - price);
}

#[test]
fn a_declared_war_makes_every_city_choose_again_but_keeps_wonders() {
    let (mut game, _) = realm();
    game.make_diplomatic_contact(SEAT, HUMAN);
    game.sign_pact(SEAT, HUMAN, Pact::Peace);
    game.cities[0].production = Production::Building(Building::PYRAMIDS);
    game.cities[1].production = Production::Building(Building::COINAGE);
    game.sign_pact(SEAT, HUMAN, Pact::War);
    assert_eq!(
        game.cities[0].production,
        Production::Building(Building::PYRAMIDS)
    );
    assert_eq!(
        game.cities[1].production,
        Production::Unit(UnitKind::Spearman)
    );
}

#[test]
fn a_city_that_loses_its_wonder_takes_one_from_a_city_with_less() {
    let (mut game, _) = realm();
    let pyramids = Production::Building(Building::PYRAMIDS);
    let oracle = Production::Building(Building::ORACLE);
    game.players[SEAT].known.push(Tech::MYSTICISM);
    game.cities[0].production = pyramids;
    game.cities[0].shields = 120;
    game.cities[1].production = oracle;
    game.cities[1].shields = 20;
    game.completed_wonders.push(Building::PYRAMIDS);
    let first = game.cities[0].id;
    game.replace_lost_wonder(first);
    assert_eq!(game.cities[0].production, oracle);
    assert_eq!(game.cities[0].shields, 120);
}

#[test]
fn a_city_at_peace_keeps_the_wonder_it_has_begun() {
    let (mut game, capital) = realm();
    garrison(&mut game, capital, 3);
    // Someone to play against, or the game would be won at once.
    game.create_city(HUMAN, 30, 30);
    let wonder = Production::Building(Building::COLOSSUS);
    game.players[SEAT]
        .known
        .extend([Tech::IRON_WORKING, Tech::MONARCHY]);
    let (x, y) = (game.cities[0].x, game.cities[0].y);
    for (_, _, x, y) in Simulation::city_radius_at(x, y) {
        game.tile_mut(x, y).terrain = Terrain::Plains;
    }
    game.tile_mut(x + 1, y + 1).terrain = Terrain::Coast;
    game.cities[0].size = 4;
    game.reconcile_city_workers();
    game.cities[0].production = wonder;
    assert!(game.can_produce(&game.cities[0], wonder));
    game.enable_all_civilizations_as_ai();
    let mut stored = 0;
    for _ in 0..6 {
        game.simulate_turn();
        let city = game.city_by_id(capital).unwrap();
        assert_eq!(city.production, wonder);
        assert!(city.shields > stored);
        stored = city.shields;
    }
}

/// A capital that can upgrade Spearmen, with an enemy two tiles away.
fn threatened_realm() -> (Simulation, CityId) {
    let (mut game, capital) = realm();
    game.game_rules.difficulty = Difficulty::Emperor;
    game.players[SEAT]
        .known
        .extend([Tech::IRON_WORKING, Tech::FEUDALISM]);
    game.cities[0].buildings.push(Building::BARRACKS);
    let town = game.tile_mut(12, 24);
    (town.terrain, town.resource) = (Terrain::Hills, Some(Resource::Iron));
    garrison(&mut game, capital, 2);
    game.make_diplomatic_contact(SEAT, HUMAN);
    game.sign_pact(SEAT, HUMAN, Pact::War);
    let (x, y) = game.east_by((12, 24), 2);
    game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
    (game, capital)
}

fn pikemen(game: &Simulation) -> usize {
    game.units
        .iter()
        .filter(|unit| unit.owner == SEAT && unit.kind == UnitKind::Pikeman)
        .count()
}

/// On Emperor a Spearman costs 16 and a Pikeman 24: (24 - 16) * 3 / 6 = 4 gold.
#[test]
fn a_threatened_city_upgrades_fighters_until_the_gold_runs_out() {
    let (mut game, capital) = threatened_realm();
    game.players[SEAT].gold = 10;
    game.manage_city_order(capital);
    assert_eq!(pikemen(&game), 2);
    assert_eq!(game.players[SEAT].gold, 2);
}

#[test]
fn fighters_are_not_upgraded_without_a_threat_movement_or_iron() {
    let (mut game, capital) = threatened_realm();
    game.units.retain(|unit| unit.owner == SEAT);
    game.manage_city_order(capital);
    assert_eq!(pikemen(&game), 0, "no enemy");

    let (mut game, capital) = threatened_realm();
    for unit in game.units.iter_mut().filter(|unit| unit.owner == SEAT) {
        unit.moves_left = 0;
    }
    game.manage_city_order(capital);
    assert_eq!(pikemen(&game), 0, "no movement left");

    let (mut game, capital) = threatened_realm();
    game.tile_mut(12, 24).resource = None;
    game.manage_city_order(capital);
    assert_eq!(pikemen(&game), 0, "no iron");
}

/// A nation at peace whose capital can upgrade Spearmen and Catapults.
fn upgrading_realm() -> Simulation {
    let (mut game, _) = threatened_realm();
    game.units.retain(|unit| unit.owner == SEAT);
    game.players[SEAT].known.push(Tech::ENGINEERING);
    game.spawn_unit(SEAT, UnitKind::Catapult, 12, 24);
    game
}

fn trebuchets(game: &Simulation) -> usize {
    game.units
        .iter()
        .filter(|unit| unit.kind == UnitKind::Trebuchet)
        .count()
}

/// Three cities leave 48 gold alone for anything but fighters and ships.
#[test]
fn upgrades_need_no_enemy_and_only_the_rest_wait_for_spare_gold() {
    let mut game = upgrading_realm();
    game.players[SEAT].gold = 48 + 3 * 4;
    game.upgrade_ai_units(SEAT);
    assert_eq!((pikemen(&game), trebuchets(&game)), (3, 0));
    assert_eq!(game.players[SEAT].gold, 48);

    let mut game = upgrading_realm();
    game.players[SEAT].gold = 49 + 3 * 4;
    game.upgrade_ai_units(SEAT);
    assert_eq!((pikemen(&game), trebuchets(&game)), (3, 1));

    let mut game = upgrading_realm();
    game.players[SEAT].gold = 5;
    game.upgrade_ai_units(SEAT);
    assert_eq!(pikemen(&game), 1, "nothing is held back for fighters");
}

#[test]
fn units_upgraded_as_the_turn_opens_can_still_act() {
    let mut game = upgrading_realm();
    game.players[SEAT].gold = 12;
    ClassicBrain.open_turn(&mut game, SEAT);
    game.progress_unit_activities(SEAT, true);
    assert_eq!(pikemen(&game), 3);
    assert!(
        game.units
            .iter()
            .filter(|unit| unit.kind == UnitKind::Pikeman)
            .all(|unit| unit.moves_left > 0)
    );
}

#[test]
fn strict_wonder_candidates_respect_own_orders_and_queues_only() {
    let (mut game, _) = realm();
    game.create_city(HUMAN, 30, 30);
    let order = Production::Building(Building::PYRAMIDS);
    let considers = |game: &Simulation| game.city_may_consider(&game.cities[0], Building::PYRAMIDS);
    game.cities[3].production = order;
    assert!(considers(&game));
    game.cities[1].production = order;
    assert!(!considers(&game));
    game.cities[1].production = Production::Unit(UnitKind::Spearman);
    game.cities[1].worklist.push(order);
    assert!(!considers(&game));
    game.cities[1].worklist.clear();
    assert!(considers(&game));
}

#[test]
fn human_nuclear_maxima_include_current_orders_but_exclude_queues_and_self() {
    let (mut game, _) = realm();
    game.create_city(HUMAN, 30, 30);
    game.players[SEAT].control = crate::sim::ControlMode::Human;
    game.spawn_unit(HUMAN, UnitKind::TacticalNuke, 30, 30);
    game.cities[3].production = Production::Unit(UnitKind::TacticalNuke);
    game.cities[3]
        .worklist
        .push(Production::Unit(UnitKind::TacticalNuke));
    game.cities[0].production = Production::Unit(UnitKind::TacticalNuke);
    game.cities[1].production = Production::Unit(UnitKind::ICBM);
    game.spawn_unit(SEAT, UnitKind::ICBM, 12, 24);
    assert_eq!(game.largest_human_arsenal(2, Role::TacticalNuke), 2);
    assert_eq!(game.largest_human_arsenal(2, Role::Icbm), 2);
    assert_eq!(game.largest_human_arsenal(SEAT, Role::Icbm), 0);
    assert_eq!(game.largest_human_arsenal(HUMAN, Role::TacticalNuke), 1);
}

#[test]
fn financial_veto_uses_full_cost_and_exhausted_support_even_when_paying_upkeep() {
    let (mut game, capital) = realm();
    game.players[SEAT].researching = Tech::WRITING;
    let slots = game.free_unit_support(SEAT, Government::MONARCHY).unwrap();
    let cost = game.target_cost(SEAT, Tech::WRITING);
    assert!(cost > 4 && slots > 1);
    game.players[SEAT].research = cost - 1;
    garrison(&mut game, capital, slots as usize - 2);
    assert!(!game.unit_budget_constrained(SEAT, 1));
    garrison(&mut game, capital, 1);
    assert!(game.unit_budget_constrained(SEAT, (cost - 1) / 4));
    assert!(!game.unit_budget_constrained(SEAT, (cost + 3) / 4));
    garrison(&mut game, capital, 1);
    assert!(game.national_unit_gold(SEAT) > 0);
    assert!(game.unit_budget_constrained(SEAT, 1));
    game.players[SEAT].researching = Tech::FUTURE;
    assert!(!game.unit_budget_constrained(SEAT, 0));
}

#[test]
fn warships_need_twice_the_base_in_conflict_and_only_unescorted_ships_count_twice() {
    use crate::sim::agents::guards::GuardTarget;
    let mut game = Simulation::flat_world(Terrain::Coast);
    game.tile_mut(12, 24).terrain = Terrain::Grassland;
    game.create_city(SEAT, 12, 24);
    let ship = game.spawn_unit(SEAT, UnitKind::Transport, 13, 25);
    let guard = game.spawn_unit(SEAT, UnitKind::Destroyer, 15, 25);
    let facts = game.city_facts(&game.cities[0]);
    assert_eq!(facts.afloat[Role::NavalTransport], 1);
    game.ai
        .memory
        .guard_targets
        .insert(guard, GuardTarget::Unit(ship));
    let mut facts = game.city_facts(&game.cities[0]);
    assert_eq!(facts.afloat[Role::NavalTransport], 0);
    assert_eq!(facts.sea[Role::NavalTransport], 1);
    facts.cities = 12;
    facts.sea_tiles = 75;
    facts.sea_foreign = 1;
    facts.trains_ships = true;
    let demand = |facts: &super::Facts| {
        let mut want = super::facts::Roles::default();
        game.want_field_units(&game.cities[0], facts, &mut want);
        want[Role::NavalPower]
    };
    facts.enemies = 0;
    let peace = demand(&facts);
    facts.enemies = 1;
    assert_eq!(demand(&facts) - peace, 6);
}

#[test]
fn alternate_production_strategies_follow_all_primary_records() {
    let kinds = [
        UnitKind::Rifleman,
        UnitKind::Infantry,
        UnitKind::NuclearSubmarine,
    ];
    assert_eq!(
        super::units::production_records(&kinds).collect::<Vec<_>>(),
        [
            (UnitKind::Rifleman, Role::Offense),
            (UnitKind::Infantry, Role::Offense),
            (UnitKind::NuclearSubmarine, Role::NavalPower),
            (UnitKind::Rifleman, Role::Defense),
            (UnitKind::Infantry, Role::Defense),
            (UnitKind::NuclearSubmarine, Role::NavalMissileTransport),
        ]
    );
}

#[test]
fn wonders_and_their_happiness_buildings_value_each_other() {
    use crate::rules::city_build::build_record;
    let (mut game, _) = realm();
    let before = game.city_facts(&game.cities[0]);
    let mood =
        |building, entertainers| game.mood_score(&before, build_record(building), entertainers);
    assert_eq!(mood(Building::SISTINE_CHAPEL, false), 0);
    assert_eq!(mood(Building::TEMPLE, false), 0);
    assert_eq!(mood(Building::TEMPLE, true), 8);
    assert_eq!(mood(Building::HANGING_GARDENS, false), 8 * before.cities);
    for city in &mut game.cities {
        city.buildings.push(Building::CATHEDRAL);
    }
    game.cities[0].buildings.push(Building::TEMPLE);
    let facts = game.city_facts(&game.cities[0]);
    let value = |game: &Simulation, building, entertainers| {
        game.mood_score(&facts, build_record(building), entertainers)
    };
    assert_eq!(value(&game, Building::ORACLE, false), 8);
    assert_eq!(value(&game, Building::SISTINE_CHAPEL, false), 72);
    assert_eq!(value(&game, Building::CATHEDRAL, true), 24);
    game.cities[1].buildings.push(Building::SISTINE_CHAPEL);
    assert_eq!(value(&game, Building::CATHEDRAL, true), 48);
    assert_eq!(value(&game, Building::CATHEDRAL, false), 0);
}

#[test]
fn live_unescorted_settlers_and_exploration_orders_are_separate_from_role_totals() {
    use crate::sim::agents::guards::GuardTarget;
    let (mut game, _) = realm();
    for city in &mut game.cities {
        city.production = Production::Building(Building::TEMPLE);
    }
    game.cities[1].production = Production::Unit(UnitKind::Settler);
    let settler = game.spawn_unit(SEAT, UnitKind::Settler, 16, 24);
    game.spawn_unit(SEAT, UnitKind::Settler, 17, 24);
    let guard = game.spawn_unit(SEAT, UnitKind::Warrior, 16, 24);
    game.spawn_unit(SEAT, UnitKind::Explorer, 18, 24);
    let before = game.city_facts(&game.cities[0]);
    assert_eq!(before.unescorted_settlers, 2);
    assert!(!before.exploring);
    game.ai
        .memory
        .guard_targets
        .insert(guard, GuardTarget::Unit(settler));
    game.units.last_mut().unwrap().automated = true;
    let after = game.city_facts(&game.cities[0]);
    assert_eq!(after.landmass[Role::Settle], 3);
    assert_eq!(after.unescorted_settlers, 1);
    assert!(after.exploring);
    game.units.last_mut().unwrap().automated = false;
    game.ai.memory.explorers.insert(guard);
    assert!(game.city_facts(&game.cities[0]).exploring);
}

#[test]
fn only_one_city_per_landmass_gets_the_camp_bonus() {
    use crate::sim::environment::camps::Camp;
    let (mut game, _) = realm();
    game.camps.clear();
    for at in [(21, 24), (13, 24)] {
        game.camps.push(Camp {
            tribe: "Huns".into(),
            at,
        });
    }
    assert!(game.nearest_to_a_camp(&game.cities[0]));
    assert!(!game.nearest_to_a_camp(&game.cities[1]));
    game.camps.pop();
    assert!(game.nearest_to_a_camp(&game.cities[1]));
}

#[test]
fn tactical_nukes_count_at_sea_or_on_order_but_not_in_port() {
    let mut game = Simulation::flat_world(Terrain::Coast);
    game.tile_mut(12, 24).terrain = Terrain::Grassland;
    game.create_city(SEAT, 12, 24);
    game.spawn_unit(SEAT, UnitKind::TacticalNuke, 12, 24);
    game.spawn_unit(SEAT, UnitKind::Transport, 12, 24);
    let facts = game.city_facts(&game.cities[0]);
    assert_eq!(facts.sea[Role::NavalTransport], 1);
    assert_eq!(facts.sea[Role::TacticalNuke], 0);
    game.spawn_unit(SEAT, UnitKind::TacticalNuke, 13, 25);
    assert_eq!(game.city_facts(&game.cities[0]).sea[Role::TacticalNuke], 1);
}

#[test]
fn settler_space_is_outside_every_work_area_regardless_of_territory() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(SEAT, 12, 24);
    assert_eq!(game.free_land_near(&game.cities[0]), 56);
    game.tile_mut(15, 24).owner = Some(HUMAN);
    assert_eq!(game.free_land_near(&game.cities[0]), 56);
    game.create_city(HUMAN, 16, 24);
    let reduced = game.free_land_near(&game.cities[0]);
    assert!(reduced < 56);
    game.tile_mut(15, 24).owner = None;
    assert_eq!(game.free_land_near(&game.cities[0]), reduced);
}

#[test]
fn only_an_automatic_plant_prompts_a_sale_even_on_a_tie() {
    let (mut game, _) = realm();
    let solar = crate::rules::city_build::build_record(Building::SOLAR_PLANT);
    game.cities[0]
        .buildings
        .extend([Building::POWER_PLANT, Building::SOLAR_PLANT]);
    assert!(game.outdone_plants(&game.cities[0]).is_empty());
    game.cities[1].buildings.push(Building::HOOVER_DAM);
    assert_eq!(
        game.outdone_plants(&game.cities[0]),
        [Building::POWER_PLANT, Building::SOLAR_PLANT]
    );
    assert!(!game.best_power_plant_yet(&game.cities[2], solar));
    game.cities[0].buildings.push(Building::HYDRO_PLANT);
    assert!(game.outdone_plants(&game.cities[0]).is_empty());
}

#[test]
fn science_buildings_use_net_commerce_and_research_speed() {
    use crate::sim::TradeShare;
    let (mut game, _) = realm();
    let city = &game.cities[0];
    let mut facts = game.city_facts(city);
    facts.net_commerce = 11;
    game.players[SEAT].rates[TradeShare::Science] = 0;
    assert_eq!(game.effect_value(city, &facts, Effect::Research), 0);
    game.players[SEAT].rates[TradeShare::Science] = 60;
    facts.slow_research = false;
    assert_eq!(game.effect_value(city, &facts, Effect::Research), 5);
    facts.slow_research = true;
    assert_eq!(game.effect_value(city, &facts, Effect::Research), 22);
}

#[test]
fn order_delay_credits_shields_across_production_types() {
    let (game, _) = realm();
    let mut city = game.cities[0].clone();
    let order = Production::Building(Building::GRANARY);
    city.production = Production::Unit(UnitKind::Warrior);
    city.shields = 0;
    let empty = game.order_delay(&city, 2, order);
    city.shields = 12;
    assert_eq!(game.order_delay(&city, 2, order), empty - 3);
    city.production = Production::Building(Building::TEMPLE);
    assert_eq!(game.order_delay(&city, 2, order), empty - 3);
}

#[test]
fn training_and_pollution_buildings_respond_to_local_need() {
    let (game, _) = realm();
    let mut city = game.cities[0].clone();
    let mut facts = game.city_facts(&city);
    facts.missing = 0;
    let ready = game.effect_value(&city, &facts, Effect::VeteranUnits);
    facts.missing = 1;
    assert_eq!(
        game.effect_value(&city, &facts, Effect::VeteranUnits),
        ready + city.size + 8
    );
    assert!(!game.building_is_obsolete(&city, Building::BARRACKS, Some(Tech::GUNPOWDER)));
    assert_eq!(
        game.effect_value(&city, &facts, Effect::BuildingPollution),
        0
    );
    city.buildings.push(Building::FACTORY);
    assert_eq!(
        game.effect_value(&city, &facts, Effect::BuildingPollution),
        2
    );
    city.size = 16;
    assert_eq!(
        game.effect_value(&city, &facts, Effect::PopulationPollution),
        4
    );
}
