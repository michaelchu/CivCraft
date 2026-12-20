//! Civ III's worked examples for bombardment, the defensive shot and air
//! missions, and that a forecast is what then happens.

use super::*;
use crate::sim::diplomacy::record::Deed;
use crate::sim::mobility::aviation::anti_air_odds;
use crate::sim::{Base, Command, HUMAN, MoveResult, Pact, Terrain, UnitId, UnitOrder, UnitState};
use crate::world::topology::TilePos;

const GUN: (i32, i32) = (10, 20);

/// A flat world at war, our firing tile at [`GUN`], and a target tile beside.
fn front(terrain: Terrain) -> (Simulation, (i32, i32)) {
    let mut game = Simulation::flat_world(terrain);
    game.sign_pact(HUMAN, 1, Pact::War);
    let there = game.map_wrap.eight_way_neighbor(GUN.0, GUN.1, 2).unwrap();
    (game, there)
}

fn enemy_city(game: &mut Simulation, (x, y): (i32, i32), size: i32, buildings: &[Building]) {
    game.create_city(1, x, y);
    let city = game.cities.last_mut().unwrap();
    city.size = size;
    city.buildings = buildings.to_vec();
}

fn fortified(game: &mut Simulation, owner: usize, kind: UnitKind, (x, y): (i32, i32)) -> UnitId {
    let id = game.spawn_unit(owner, kind, x, y);
    let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
    unit.state = UnitState::Fortified;
    id
}

fn virtual_gun(game: &Simulation, kind: UnitKind) -> Unit {
    game.make_unit(UnitId::VIRTUAL, HUMAN, kind, GUN.0, GUN.1)
}

#[track_caller]
fn near(actual: f64, percent: f64) {
    assert!(
        (actual * 100.0 - percent).abs() < 0.06,
        "{:.2}% is not {percent}%",
        actual * 100.0
    );
}

/// A Cannon at a walled size 10 city: its two Musketmen first, then a coin
/// flip between a citizen and a building.
#[test]
fn a_cannon_wears_the_garrison_down_before_it_touches_the_city() {
    let (mut game, there) = front(Terrain::Grassland);
    let buildings = [
        Building::CITY_WALLS,
        Building::BARRACKS,
        Building::TEMPLE,
        Building::LIBRARY,
        Building::MARKETPLACE,
    ];
    enemy_city(&mut game, there, 10, &buildings);
    let garrison: Vec<UnitId> = (0..2)
        .map(|_| fortified(&mut game, 1, UnitKind::Musketman, there))
        .collect();
    game.refresh_visibility();
    let cannon = virtual_gun(&game, UnitKind::Cannon);
    let forecast = game.bombard_forecast(&cannon, there.0, there.1, None, None);
    // Walls stand in front of a town only.
    assert!(forecast.fortification.is_none());
    let (_, chance, shots) = forecast.unit.unwrap();
    assert_eq!(
        (chance, shots),
        (
            1.0,
            Shots {
                count: 1,
                miss: 492
            }
        )
    );
    near(shots.hit_chance(), 52.0);
    assert_eq!((forecast.citizen, forecast.building), (0.0, 0.0));

    for id in garrison {
        game.units.iter_mut().find(|u| u.id == id).unwrap().hp = 1;
    }
    let forecast = game.bombard_forecast(&cannon, there.0, there.1, None, None);
    assert!(forecast.unit.is_none());
    let defense = game.object_defense(16, UnitKind::Cannon, there.0, there.1, None);
    assert_eq!(defense, 25);
    near(forecast.citizen, 12.2);
    near(forecast.building, 12.2);
}

/// Strength against defense for things that are no unit, each raised as a
/// defender there would be.
#[test]
fn objects_defend_on_the_same_scale_as_units() {
    let (mut game, there) = front(Terrain::Grassland);
    // A road outside: 16 raised by Grassland.
    game.tile_mut(there.0, there.1).road = true;
    let shots = game.bombard_building_shots(UnitKind::Cannon, there.0, there.1, None);
    near(shots.hit_chance(), 32.0);
    // A river adds nothing: no bombardment crosses it.
    game.tile_mut(there.0, there.1).river = true;
    let river = game.bombard_building_shots(UnitKind::Cannon, there.0, there.1, None);
    assert_eq!(river, shots);
    game.tile_mut(there.0, there.1).river = false;

    // The Walls of a town raise their own defense of 8.
    enemy_city(&mut game, there, 4, &[Building::CITY_WALLS]);
    let city = game.city_at(there.0, there.1).unwrap();
    let (building, shots) = game
        .bombard_fortification_shots(city, UnitKind::Cannon, None)
        .unwrap();
    assert_eq!(building, Building::CITY_WALLS);
    near(shots.hit_chance(), 40.0);
    // Ships, aircraft and missiles pass them.
    for kind in [UnitKind::Frigate, UnitKind::Bomber, UnitKind::CruiseMissile] {
        assert!(bombard_fortification(city, kind).is_none(), "{kind:?}");
    }

    // A Coastal Fortress meets ships in a city of any size, and only them.
    for size in [4, 8, 13] {
        let city = game.cities.last_mut().unwrap();
        city.size = size;
        city.buildings = vec![Building::COASTAL_DEFENSE];
        let city = game.city_at(there.0, there.1).unwrap();
        assert_eq!(
            bombard_fortification(city, UnitKind::Frigate),
            Some((Building::COASTAL_DEFENSE, 8))
        );
        assert!(bombard_fortification(city, UnitKind::Cannon).is_none());
    }
    game.cities.last_mut().unwrap().size = 4;
    let city = game.city_at(there.0, there.1).unwrap();
    let (_, shots) = game
        .bombard_fortification_shots(city, UnitKind::Frigate, None)
        .unwrap();
    near(shots.hit_chance(), 27.3);

    // Civil Defense in a city of 7 to 12.
    let city = game.cities.last_mut().unwrap();
    city.size = 10;
    city.buildings = vec![Building::CIVIL_DEFENSE];
    let shots = game.bombard_citizen_shots(UnitKind::Cannon, there.0, there.1, None);
    near(shots.hit_chance(), 19.5);
}

/// Aircraft roll for a citizen, a building or a unit before anything else,
/// and a garrison of more than four or eight draws more of the bombs.
#[test]
fn a_bomber_may_hit_the_city_past_its_garrison() {
    let (mut game, there) = front(Terrain::Grassland);
    enemy_city(&mut game, there, 6, &[Building::TEMPLE]);
    let bomber = virtual_gun(&game, UnitKind::Bomber);
    for (garrison, unit, citizen) in [
        (0, 0.0, 0.5),
        (1, 0.5, 0.25),
        (4, 0.5, 0.25),
        (5, 0.6, 0.2),
        (9, 2.0 / 3.0, 1.0 / 6.0),
    ] {
        while game.tile_units_ordered(there.0, there.1).count() < garrison {
            game.spawn_unit(1, UnitKind::Warrior, there.0, there.1);
        }
        let shares = game.bombard_city_shares(&bomber, there.0, there.1, None);
        assert!((shares.unit() - unit).abs() < 1e-12, "{garrison}");
        assert!((shares.citizens() - citizen).abs() < 1e-12, "{garrison}");
    }
}

/// A Bomber over a fortified Musketman in the open: 12 against 5.4.
#[test]
fn a_bomber_hits_a_musketman_with_seven_bombs_in_ten() {
    let (mut game, there) = front(Terrain::Grassland);
    fortified(&mut game, 1, UnitKind::Musketman, there);
    game.spawn_unit(HUMAN, UnitKind::Scout, GUN.0, GUN.1);
    game.refresh_visibility();
    let bomber = virtual_gun(&game, UnitKind::Bomber);
    let (_, _, shots) = game
        .bombard_forecast(&bomber, there.0, there.1, None, None)
        .unit
        .unwrap();
    assert_eq!(shots.count, 3);
    near(shots.hit_chance(), 69.0);
    assert!((shots.expected_hits(3) - 2.07).abs() < 0.005);
}

/// The forecast of a bombardment is what a thousand of them do.
#[test]
fn bombardments_do_what_the_forecast_says() {
    let (mut game, there) = front(Terrain::Grassland);
    game.create_city(HUMAN, GUN.0, GUN.1);
    enemy_city(&mut game, there, 5, &[Building::TEMPLE]);
    let spearman = fortified(&mut game, 1, UnitKind::Spearman, there);
    let bomber = game.spawn_unit(HUMAN, UnitKind::Bomber, GUN.0, GUN.1);
    game.refresh_visibility();
    let plane = game.unit_by_id(bomber).unwrap().clone();
    let forecast = game.bombard_forecast(&plane, there.0, there.1, None, None);
    let (target, chance, shots) = forecast.unit.unwrap();
    let hp = target.hp;
    let lethal = plane.kind.has_lethal_bombard_against(target.kind);
    let wounds = chance * shots.expected_hits(hp - i32::from(!lethal));
    let (mut lost, mut citizens, mut buildings) = (0, 0, 0);
    let runs = 2000;
    for seed in 1..=runs {
        let mut probe = game.clone();
        probe.set_random_seed(seed);
        assert!(probe.apply(Command::Bombard(bomber, TilePos::new(there.0, there.1))));
        lost += hp - probe.unit_by_id(spearman).map_or(0, |unit| unit.hp);
        let city = probe.city_at(there.0, there.1).unwrap();
        citizens += 5 - city.size;
        buildings += i32::from(!city.has_building(Building::TEMPLE));
    }
    for (seen, expected) in [
        (lost, wounds),
        (citizens, forecast.citizen),
        (buildings, forecast.building),
    ] {
        let seen = f64::from(seen) / f64::from(runs);
        assert!((seen - expected).abs() < 0.05, "{seen} is not {expected}");
    }
}

/// A ship in port is missed half as often, but not by a missile.
#[test]
fn a_ship_in_port_is_an_easy_target() {
    let (mut game, there) = front(Terrain::Grassland);
    enemy_city(&mut game, there, 4, &[]);
    let ship = game.spawn_unit(1, UnitKind::Frigate, there.0, there.1);
    let ship = game.unit_by_id(ship).unwrap();
    for (kind, halved) in [
        (UnitKind::Battleship, true),
        (UnitKind::Bomber, true),
        (UnitKind::CruiseMissile, false),
    ] {
        let gun = virtual_gun(&game, kind);
        let (attack, defense) = game.bombard_strengths(&gun, ship, there.0, there.1, None);
        let miss = round_odds(attack, defense);
        let shots = game.bombard_unit_shots(&gun, ship, there.0, there.1, None);
        let expected = if halved { (miss + 1) / 2 } else { miss };
        assert_eq!(shots.miss, expected, "{kind:?}");
    }
}

/// A Cruise Missile's three shots against fortified Infantry in a
/// metropolis, and against a defense of 4 in a town without and with Walls.
#[test]
fn a_cruise_missile_meets_the_citys_bonuses_but_not_its_walls_first() {
    let (mut game, there) = front(Terrain::Grassland);
    enemy_city(&mut game, there, 14, &[]);
    let missile = virtual_gun(&game, UnitKind::CruiseMissile);
    let infantry = fortified(&mut game, 1, UnitKind::Infantry, there);
    let shots = |game: &Simulation, id| {
        let unit = game.unit_by_id(id).unwrap();
        game.bombard_unit_shots(&missile, unit, there.0, there.1, None)
    };
    let at_infantry = shots(&game, infantry);
    assert_eq!(
        at_infantry,
        Shots {
            count: 3,
            miss: 609
        }
    );
    near(at_infantry.hit_chance(), 40.5);
    assert!((at_infantry.expected_hits(4) - 1.22).abs() < 0.005);

    game.units.clear();
    game.cities.last_mut().unwrap().size = 4;
    let musketman = fortified(&mut game, 1, UnitKind::Musketman, there);
    near(shots(&game, musketman).hit_chance(), 74.8);
    game.cities.last_mut().unwrap().buildings = vec![Building::CITY_WALLS];
    near(shots(&game, musketman).hit_chance(), 68.5);
    let forecast = game.bombard_forecast(&missile, there.0, there.1, None, None);
    assert!(forecast.fortification.is_none() && forecast.unit.is_some());
}

/// The shot before a battle: bare bombard strength against bare defense.
#[test]
fn a_gun_behind_the_defender_fires_one_shot_at_bare_strengths() {
    for (gun, attacker, percent) in [
        (UnitKind::Cannon, UnitKind::Swordsman, 80.1),
        (UnitKind::Cannon, UnitKind::Knight, 72.8),
        (UnitKind::Archer, UnitKind::Swordsman, 33.4),
    ] {
        let (mut game, there) = front(Terrain::Hills);
        let defender = game.spawn_unit(HUMAN, UnitKind::Spearman, GUN.0, GUN.1);
        let gun = game.spawn_unit(HUMAN, gun, GUN.0, GUN.1);
        let attacker = game.spawn_unit(1, attacker, there.0, there.1);
        let hp = game.unit_by_id(attacker).unwrap().hp;
        let (one, other) = (
            game.unit_by_id(attacker).unwrap(),
            game.unit_by_id(defender).unwrap(),
        );
        assert_eq!(game.defensive_shooter(one, other).unwrap().id, gun);
        let runs = 4000;
        let hits = (1..=runs)
            .filter(|&seed| {
                let mut probe = game.clone();
                probe.set_random_seed(seed);
                probe.fire_defensive_shot(attacker, defender);
                probe.unit_by_id(attacker).unwrap().hp == hp - 1
            })
            .count();
        let seen = 100.0 * hits as f64 / f64::from(runs);
        assert!((seen - percent).abs() < 2.5, "{seen}% is not {percent}%");
        // The last hit point is never taken.
        let unit = game.units.iter_mut().find(|u| u.id == attacker).unwrap();
        unit.hp = 1;
        let (one, other) = (
            game.unit_by_id(attacker).unwrap(),
            game.unit_by_id(defender).unwrap(),
        );
        assert!(game.defensive_shooter(one, other).is_none());
    }
}

/// Flak and Mobile SAMs against a Bomber of each experience.
#[test]
fn experience_saves_a_bomber_from_anti_air_fire() {
    let (game, _) = front(Terrain::Grassland);
    let mut bomber = virtual_gun(&game, UnitKind::Bomber);
    for (rank, flak, mobile) in [(1, 9.1, 16.7), (2, 6.3, 11.8), (3, 4.8, 9.1)] {
        bomber.veteran = rank;
        for (gun, percent) in [(UnitKind::Flak, flak), (UnitKind::MobileSAM, mobile)] {
            let (hits, of) = anti_air_odds(gun.air_defense(), &bomber);
            near(f64::from(hits) / f64::from(of), percent);
        }
    }
}

/// A Bomber into the cover of one Fighter: half are caught; of those one in
/// five wins its fight, and none drops its bombs.
#[test]
fn half_the_bombers_fly_past_a_fighter_on_patrol() {
    let (mut game, there) = front(Terrain::Grassland);
    game.create_city(HUMAN, GUN.0, GUN.1);
    let base = game
        .map_wrap
        .eight_way_neighbor(there.0, there.1, 2)
        .unwrap();
    game.create_city(1, base.0, base.1);
    fortified(&mut game, 1, UnitKind::Musketman, there);
    let bomber = game.spawn_unit(HUMAN, UnitKind::Bomber, GUN.0, GUN.1);
    let fighter = game.spawn_unit(1, UnitKind::Fighter, base.0, base.1);
    let unit = game.units.iter_mut().find(|u| u.id == fighter).unwrap();
    unit.order = Some(UnitOrder::AirSuperiority {
        x: base.0,
        y: base.1,
    });
    game.refresh_visibility();
    let runs = 4000;
    let (mut bomber_lost, mut fighter_lost) = (0, 0);
    for seed in 1..=runs {
        let mut probe = game.clone();
        probe.set_random_seed(seed);
        assert!(probe.apply(Command::Bombard(bomber, TilePos::new(there.0, there.1))));
        bomber_lost += i32::from(probe.unit_by_id(bomber).is_none());
        fighter_lost += i32::from(probe.unit_by_id(fighter).is_none());
    }
    for (seen, percent) in [(bomber_lost, 39.5), (fighter_lost, 10.5)] {
        let seen = 100.0 * f64::from(seen) / f64::from(runs);
        assert!((seen - percent).abs() < 2.5, "{seen}% is not {percent}%");
    }
}

/// A Stealth Bomber's precision strike on a building of a size 10 city.
#[test]
fn a_precision_strike_meets_the_citys_size() {
    let (mut game, there) = front(Terrain::Grassland);
    enemy_city(&mut game, there, 10, &[Building::TEMPLE]);
    let shots = game.bombard_building_shots(UnitKind::StealthBomber, there.0, there.1, None);
    near(shots.hit_chance(), 41.9);
}

/// Bombardment ends the turn's attacking like a battle does, costs one move,
/// and spares what it cannot reach.
#[test]
fn a_bombardment_costs_one_move_and_the_turns_attack() {
    let (mut game, there) = front(Terrain::Coast);
    let ship = game.spawn_unit(HUMAN, UnitKind::Battleship, GUN.0, GUN.1);
    game.tile_mut(there.0, there.1).terrain = Terrain::Grassland;
    game.tile_mut(there.0, there.1).owner = Some(1);
    game.tile_mut(there.0, there.1).road = true;
    game.refresh_visibility();
    let before = game.unit_by_id(ship).unwrap().moves_left;
    assert!(game.apply(Command::Bombard(ship, TilePos::new(there.0, there.1))));
    let unit = game.unit_by_id(ship).unwrap();
    assert_eq!(unit.moves_left, before - crate::sim::MOVE_FRAGMENTS);
    assert!(unit.attacked && unit.moves_left > 0);
    game.tile_mut(there.0, there.1).road = true;
    assert!(!game.apply(Command::Bombard(ship, TilePos::new(there.0, there.1))));
}

/// One hit clears a tile's road and works together, and a Fortress raises
/// their defense.
#[test]
fn a_fortress_shelters_the_improvements_on_its_tile() {
    let (mut game, there) = front(Terrain::Grassland);
    let open = game.object_defense(16, UnitKind::Cannon, there.0, there.1, None);
    game.tile_mut(there.0, there.1).base = Some(Base::Fortress);
    let sheltered = game.object_defense(16, UnitKind::Cannon, there.0, there.1, None);
    assert_eq!((open, sheltered), (17, 25));
}

/// LAT-10: at peace a lone Privateer may be shelled. Beside an ordinary ship
/// its nation is known, and that takes a war.
#[test]
fn a_lone_privateer_may_be_bombarded_in_peace() {
    for (ships, expected) in [
        (&[UnitKind::Frigate][..], false),
        (&[UnitKind::Privateer], true),
        (&[UnitKind::Privateer, UnitKind::Frigate], false),
    ] {
        let (mut game, there) = front(Terrain::Sea);
        game.sign_pact(HUMAN, 1, Pact::Peace);
        game.players[HUMAN].control = crate::sim::ControlMode::Human;
        let id = game.spawn_unit(HUMAN, UnitKind::Frigate, GUN.0, GUN.1);
        for &kind in ships {
            game.spawn_unit(1, kind, there.0, there.1);
        }
        game.refresh_visibility();
        let fired = game.try_ranged_bombard(id, there.0, there.1) != MoveResult::Blocked;
        assert_eq!(fired, expected, "{ships:?}");
        assert!(!game.at_war(HUMAN, 1));
        assert!(
            game.diplomacy.record(HUMAN, 1)[Deed::Damage]
                + game.diplomacy.record(1, HUMAN)[Deed::Damage]
                == 0
        );
    }
}

/// Shelling the land of a nation at peace would be war.
#[test]
fn improvements_on_peaceful_land_are_spared() {
    let (mut game, there) = front(Terrain::Grassland);
    let tile = game.tile_mut(there.0, there.1);
    tile.owner = Some(1);
    tile.road = true;
    let gun = game.spawn_unit(HUMAN, UnitKind::Cannon, GUN.0, GUN.1);
    game.refresh_visibility();
    game.tile_mut(there.0, there.1).owner = Some(1);
    assert!(game.bombardable_targets_in_range(gun).contains(&there));
    game.sign_pact(HUMAN, 1, Pact::Peace);
    assert!(!game.bombardable_targets_in_range(gun).contains(&there));
}
