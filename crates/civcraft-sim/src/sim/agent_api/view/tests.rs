//! Live sight for agent seats, and what [`SeatView`] shows and forecasts.

use super::*;
use crate::sim::{AgentId, Command, ControlMode, HUMAN};

pub(super) const AGENT: usize = 1;
pub(super) const RIVAL: usize = 2;
pub(super) const HOME: (i32, i32) = (10, 24);

/// A grassland world nobody has explored, no units or cities, seat 1 an agent.
pub(super) fn fogged_world() -> Simulation {
    let mut sim = Simulation::flat_world(Terrain::Grassland);
    sim.observed_map = Default::default();
    sim.seat_views = Default::default();
    for tile in &mut sim.tiles {
        tile.known_by.fill(false);
        tile.owner = None;
        tile.border_city = None;
        tile.resource = None;
        tile.hut = false;
    }
    sim.players[AGENT].control = ControlMode::Agent(AgentId(1));
    sim
}

fn west_of(sim: &Simulation, (x, y): (i32, i32)) -> (i32, i32) {
    sim.map_wrap.eight_way_neighbor(x, y, 6).unwrap()
}

fn sees(sim: &Simulation, seat: usize, (x, y): (i32, i32)) -> bool {
    sim.seat_sees_at(seat, x, y)
}

#[test]
fn an_agent_seat_sees_what_its_units_see() {
    let mut sim = fogged_world();
    let near = sim.east_by(HOME, 1);
    let far = sim.east_by(HOME, 3);
    let rival_spot = sim.east_by(HOME, 12);
    sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    sim.spawn_unit(RIVAL, UnitKind::Warrior, rival_spot.0, rival_spot.1);
    sim.refresh_visibility();

    assert!(sees(&sim, AGENT, HOME) && sees(&sim, AGENT, near));
    assert!(!sees(&sim, AGENT, far));
    let view = SeatView::new(&sim, AGENT);
    assert!(view.tile(near.0, near.1).is_some_and(|tile| tile.visible));
    assert_eq!(view.tile(far.0, far.1), None);
    // A classic seat off screen still holds no live sight.
    assert!((0..sim.tiles.len()).all(|index| !sim.seat_sees(RIVAL, index)));
}

#[test]
fn its_sight_follows_its_own_move() {
    let mut sim = fogged_world();
    let warrior = sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    sim.refresh_visibility();
    let step = sim.east_by(HOME, 1);
    let ahead = sim.east_by(HOME, 2);
    let behind = west_of(&sim, HOME);
    assert!(!sees(&sim, AGENT, ahead) && sees(&sim, AGENT, behind));
    let turn = sim.turn;

    assert!(sim.apply_for(AGENT, Command::MoveByDirection(warrior, 2)));

    assert_eq!(sim.turn, turn);
    let unit = sim.unit_by_id(warrior).unwrap();
    assert_eq!((unit.x, unit.y), step);
    assert!(sees(&sim, AGENT, ahead));
    assert!(!sees(&sim, AGENT, behind));
    let view = SeatView::new(&sim, AGENT);
    assert!(view.tile(ahead.0, ahead.1).is_some_and(|tile| tile.visible));
    // Left behind: remembered, no longer in sight.
    assert!(
        view.tile(behind.0, behind.1)
            .is_some_and(|tile| !tile.visible)
    );
}

/// Sight is refreshed after every step of an agent's path, so a tile seen
/// only half way along is remembered.
#[test]
fn its_sight_follows_each_step_of_a_path() {
    use crate::sim::topology::EIGHT_WAY_DIRS;
    let mut sim = fogged_world();
    let rider = sim.spawn_unit(AGENT, UnitKind::Horseman, HOME.0, HOME.1);
    sim.refresh_visibility();
    let middle = sim.east_by(HOME, 1);
    let end = sim
        .map_wrap
        .eight_way_neighbor(middle.0, middle.1, 0)
        .unwrap();
    let only_from_middle = sim
        .map_wrap
        .eight_way_neighbor(middle.0, middle.1, 3)
        .unwrap();
    let index = sim.map_wrap.index(only_from_middle.0, only_from_middle.1);
    assert!(!sim.seat_has_seen(AGENT, index));

    assert!(sim.follow_grid_path(rider, [EIGHT_WAY_DIRS[2], EIGHT_WAY_DIRS[0]]));

    let unit = sim.unit_by_id(rider).unwrap();
    assert_eq!((unit.x, unit.y), end);
    assert!(!sees(&sim, AGENT, only_from_middle));
    assert!(sim.seat_has_seen(AGENT, index));
}

/// A battle the agent wins shows it the ground it took, at once.
#[test]
fn a_won_battle_updates_the_agents_sight() {
    let mut sim = fogged_world();
    sim.create_city(AGENT, HOME.0, HOME.1);
    sim.create_city(RIVAL, 40, 4);
    let from = sim.east_by(HOME, 10);
    let post = sim.east_by(HOME, 11);
    let beyond = sim.east_by(HOME, 12);
    let tank = sim.spawn_unit(AGENT, UnitKind::Tank, from.0, from.1);
    sim.spawn_unit(RIVAL, UnitKind::Warrior, post.0, post.1);
    sim.sign_pact(AGENT, RIVAL, crate::sim::Pact::War);
    sim.refresh_visibility();
    assert!(!sees(&sim, AGENT, beyond));
    assert!(sim.apply_for(AGENT, Command::MoveByDirection(tank, 2)));
    let unit = sim.unit_by_id(tank).unwrap();
    assert_eq!((unit.x, unit.y), post);
    assert!(sees(&sim, AGENT, beyond));
}

/// A recon flight shows the agent the patch it flew over at once.
#[test]
fn a_recon_flight_shows_the_agent_its_patch() {
    let mut sim = fogged_world();
    sim.create_city(AGENT, HOME.0, HOME.1);
    let fighter = sim.spawn_unit(AGENT, UnitKind::Fighter, HOME.0, HOME.1);
    sim.refresh_visibility();
    let target = sim.east_by(HOME, 5);
    assert!(!sees(&sim, AGENT, target));
    assert!(sim.apply_for(AGENT, Command::Recon(fighter, target.0, target.1)));
    for (x, y, _) in sim.map_wrap.tiles_within_steps(target.0, target.1, 1) {
        assert!(sees(&sim, AGENT, (x, y)));
    }
    assert!(!sees(&sim, HUMAN, target));
}

#[test]
fn agent_sight_leaves_the_viewers_sight_unchanged() {
    let mut classic = Simulation::new(crate::test_support::seeded_map());
    let mut agent = classic.clone();
    agent.players[AGENT].control = ControlMode::Agent(AgentId(1));
    classic.refresh_visibility();
    agent.refresh_visibility();

    let tiles = classic.tiles.len();
    assert!((0..tiles).all(|index| !classic.seat_sees(AGENT, index)));
    assert!((0..tiles).any(|index| agent.seat_sees(AGENT, index)));
    for index in 0..tiles {
        let (x, y) = classic.map_wrap.position(index);
        assert_eq!(
            classic.seat_sees(HUMAN, index),
            agent.seat_sees(HUMAN, index)
        );
        assert_eq!(
            classic.seat_detects_stealth_at(HUMAN, x, y),
            agent.seat_detects_stealth_at(HUMAN, x, y)
        );
        assert_eq!(
            classic.seat_last_seen_owner_at(HUMAN, x, y),
            agent.seat_last_seen_owner_at(HUMAN, x, y)
        );
        assert_eq!(classic.tiles[index].known_by, agent.tiles[index].known_by);
    }
    // Each agent tile in sight is known to it and has its owner remembered.
    for index in (0..tiles).filter(|&index| agent.seat_sees(AGENT, index)) {
        let (x, y) = agent.map_wrap.position(index);
        assert!(agent.tiles[index].known_by[AGENT]);
        assert_eq!(
            agent.seat_last_seen_owner_at(AGENT, x, y),
            agent.tiles[index].owner
        );
    }
}

/// Ids of the agent's things in [`scouted_world`].
struct Scouted {
    city: CityId,
    warrior: UnitId,
    worker: UnitId,
}

/// The agent's city at [`HOME`] with a warrior and a worker. The rival
/// always has a city far away, so it is alive in every variant; `extra`
/// adds its warrior and a second city out of the agent's sight.
fn scouted_world(extra: bool) -> (Simulation, Scouted) {
    let mut sim = fogged_world();
    let far = sim.east_by(HOME, 20);
    sim.create_city(RIVAL, far.0, far.1);
    let city = sim.create_city(AGENT, HOME.0, HOME.1);
    let warrior = sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    let field = sim.east_by(HOME, 1);
    let worker = sim.spawn_unit(AGENT, UnitKind::Worker, field.0, field.1);
    if extra {
        let camp = sim.east_by(HOME, 7);
        sim.spawn_unit(RIVAL, UnitKind::Warrior, camp.0, camp.1);
        let site = sim.east_by(HOME, 10);
        sim.create_city(RIVAL, site.0, site.1);
    }
    sim.refresh_visibility();
    let ids = Scouted {
        city,
        warrior,
        worker,
    };
    (sim, ids)
}

#[test]
fn an_enemy_out_of_sight_is_absent_from_every_view_method() {
    let (mut with, ids) = scouted_world(true);
    let (without, _) = scouted_world(false);
    let rival_unit = with
        .units
        .iter()
        .find(|unit| unit.owner == RIVAL)
        .map(|unit| unit.id)
        .unwrap();
    let rival_city = with.cities.last().unwrap().id;
    {
        let (a, b) = (SeatView::new(&with, AGENT), SeatView::new(&without, AGENT));
        assert_eq!(a.seat(), b.seat());
        assert_eq!(a.turn(), b.turn());
        assert_eq!(a.treasury(), b.treasury());
        assert_eq!(a.government(), b.government());
        assert_eq!(a.available_governments(), b.available_governments());
        assert_eq!(a.researching(), b.researching());
        assert_eq!(a.research_choices(), b.research_choices());
        let costs = |view: &SeatView<'_>| {
            Tech::all()
                .map(|tech| view.tech_cost(tech))
                .collect::<Vec<_>>()
        };
        assert_eq!(costs(&a), costs(&b));
        assert_eq!(a.cities(), b.cities());
        assert!(a.cities().iter().any(|city| city.id == ids.city));
        assert_eq!(a.units(), b.units());
        assert_eq!(a.seen_units(), b.seen_units());
        assert!(a.seen_units().iter().all(|unit| unit.id != rival_unit));
        assert_eq!(a.known_cities(), b.known_cities());
        assert!(a.known_cities().iter().all(|city| city.id != rival_city));
        for index in 0..with.tiles.len() {
            let (x, y) = with.map_wrap.position(index);
            assert_eq!(a.tile(x, y), b.tile(x, y), "tile ({x}, {y})");
            assert_eq!(
                a.can_found_at(x, y),
                b.can_found_at(x, y),
                "site ({x}, {y})"
            );
        }
        for target in [7, 10, 12].map(|tiles| with.east_by(HOME, tiles)) {
            assert_eq!(
                a.move_path(ids.warrior, target.0, target.1),
                b.move_path(ids.warrior, target.0, target.1)
            );
        }
        assert_eq!(a.worker_jobs(ids.worker), b.worker_jobs(ids.worker));
        assert!(!a.worker_jobs(ids.worker).is_empty());
        assert_eq!(a.pending(), b.pending());
    }

    // Brought into sight, the rival's warrior appears.
    let beside = west_of(&with, HOME);
    let unit = with
        .units
        .iter_mut()
        .find(|unit| unit.id == rival_unit)
        .unwrap();
    (unit.x, unit.y) = beside;
    with.refresh_visibility();
    let view = SeatView::new(&with, AGENT);
    assert!(
        view.seen_units()
            .iter()
            .any(|unit| unit.id == rival_unit && (unit.x, unit.y) == beside && unit.owner == RIVAL)
    );

    // So does its city once the agent's warrior stands next to it.
    let site = with.east_by(HOME, 9);
    let scout = with
        .units
        .iter_mut()
        .find(|unit| unit.id == ids.warrior)
        .unwrap();
    (scout.x, scout.y) = site;
    with.refresh_visibility();
    let view = SeatView::new(&with, AGENT);
    let city = with.city(rival_city).unwrap();
    assert!(
        view.known_cities()
            .iter()
            .any(|seen| seen.id == rival_city && seen.owner == RIVAL && seen.in_sight)
    );
    assert!(view.tile(city.x, city.y).is_some_and(|tile| tile.visible));
    assert!(!view.can_found_at(site.0, site.1));
}

/// The agent's warrior and worker at [`HOME`], seeing one tile around. The
/// rival keeps a city far away; `hidden` adds one two tiles beyond the edge
/// of the agent's sight.
fn frontier_world(hidden: bool) -> (Simulation, UnitId, UnitId) {
    let mut sim = fogged_world();
    let far = sim.east_by(HOME, 20);
    sim.create_city(RIVAL, far.0, far.1);
    let warrior = sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    let worker = sim.spawn_unit(AGENT, UnitKind::Worker, HOME.0, HOME.1);
    if hidden {
        let site = sim.east_by(HOME, 3);
        sim.create_city(RIVAL, site.0, site.1);
    }
    sim.refresh_visibility();
    (sim, warrior, worker)
}

#[test]
fn founding_forecast_ignores_unseen_cities() {
    let (with, warrior, worker) = frontier_world(true);
    let (without, _, _) = frontier_world(false);
    let candidate = with.east_by(HOME, 1);
    assert!(sees(&with, AGENT, candidate));
    // The hidden city does change the real rule here.
    assert!(!with.can_found_at(candidate.0, candidate.1));
    assert!(without.can_found_at(candidate.0, candidate.1));

    let (a, b) = (SeatView::new(&with, AGENT), SeatView::new(&without, AGENT));
    assert!(a.can_found_at(candidate.0, candidate.1));
    for index in 0..with.tiles.len() {
        let (x, y) = with.map_wrap.position(index);
        assert_eq!(
            a.can_found_at(x, y),
            b.can_found_at(x, y),
            "site ({x}, {y})"
        );
    }
    for target in [2, 3, 5].map(|tiles| with.east_by(HOME, tiles)) {
        let path = a.move_path(warrior, target.0, target.1);
        assert!(path.is_some());
        assert_eq!(path, b.move_path(warrior, target.0, target.1));
    }
    assert!(!a.worker_jobs(worker).is_empty());
    assert_eq!(a.worker_jobs(worker), b.worker_jobs(worker));
}

/// The agent's city at [`HOME`] and its worker on the plains tile east of
/// it; a scout saw a second plains tile two steps west, then left. `oil`
/// puts Oil, which the agent cannot see yet, under both.
fn oil_world(oil: bool) -> (Simulation, UnitId, (i32, i32), (i32, i32)) {
    let mut sim = fogged_world();
    let field = sim.east_by(HOME, 1);
    let remembered = west_of(&sim, west_of(&sim, west_of(&sim, HOME)));
    for (x, y) in [field, remembered] {
        let tile = sim.tile_mut(x, y);
        tile.terrain = Terrain::Plains;
        tile.resource = oil.then_some(Resource::Oil);
    }
    sim.create_city(AGENT, HOME.0, HOME.1);
    let worker = sim.spawn_unit(AGENT, UnitKind::Worker, field.0, field.1);
    let scout = sim.spawn_unit(AGENT, UnitKind::Warrior, remembered.0, remembered.1);
    sim.refresh_visibility();
    sim.units.retain(|unit| unit.id != scout);
    sim.refresh_visibility();
    (sim, worker, field, remembered)
}

#[test]
fn a_resource_the_seat_cannot_see_stays_hidden() {
    let (with, worker, field, remembered) = oil_world(true);
    let (without, _, _, _) = oil_world(false);
    assert!(!with.resource_visible_to(AGENT, Resource::Oil));
    assert!(sees(&with, AGENT, field) && !sees(&with, AGENT, remembered));

    let (a, b) = (SeatView::new(&with, AGENT), SeatView::new(&without, AGENT));
    for (x, y) in [field, remembered] {
        let tile = a.tile(x, y).unwrap();
        assert_eq!(tile.resource, None);
        assert_eq!(Some(tile), b.tile(x, y));
        assert_eq!(a.can_found_at(x, y), b.can_found_at(x, y));
    }
    assert!(!a.tile(remembered.0, remembered.1).unwrap().visible);
    assert!(!a.worker_jobs(worker).is_empty());
    assert_eq!(a.worker_jobs(worker), b.worker_jobs(worker));
}

#[test]
fn worker_jobs_offer_what_the_worker_can_start_and_what_follows() {
    let (sim, ids) = scouted_world(false);
    let view = SeatView::new(&sim, AGENT);
    let jobs = view.worker_jobs(ids.worker);
    let road = jobs
        .iter()
        .find(|job| job.kind == WorkKind::Road)
        .expect("a worker on bare grassland can build a road");
    let worker = sim.unit_by_id(ids.worker).unwrap();
    let base = sim.work_activity_time_fail_closed(WorkKind::Road, Terrain::Grassland);
    let rate = sim.activity_rate(worker);
    assert_eq!(road.turns, (base * ACTIVITY_FACTOR + rate - 1) / rate);
    // Nothing the tile already has, and no job for a unit that is not a worker.
    assert!(
        jobs.iter()
            .all(|job| job.kind != WorkKind::Clean(Contamination::Pollution))
    );
    assert!(view.worker_jobs(ids.warrior).is_empty());
    // Another seat's unit gets no answers.
    let theirs = SeatView::new(&sim, RIVAL);
    assert!(theirs.worker_jobs(ids.worker).is_empty());
    assert_eq!(theirs.move_path(ids.warrior, HOME.0, HOME.1), None);
}

/// An agent seat's capture made during its own turn waits in its view, not
/// in the viewer's.
#[test]
fn pending_lists_the_seats_own_capture() {
    let (mut sim, _) = scouted_world(true);
    sim.create_city(HUMAN, 40, 4);
    let far = sim.east_by(HOME, 20);
    let index = sim
        .cities
        .iter()
        .position(|city| (city.x, city.y) == far)
        .unwrap();
    sim.cities[index].size = 6;
    let id = sim.cities[index].id;
    sim.sign_pact(AGENT, RIVAL, crate::sim::Pact::War);
    let attacker = sim.spawn_unit(AGENT, UnitKind::Warrior, far.0, far.1);
    sim.agent_turn = Some(AGENT);
    sim.capture_city_if_needed(attacker, far.0, far.1);
    sim.agent_turn = None;
    assert!(sim.city_is_held_by(id, AGENT));
    assert!(
        SeatView::new(&sim, AGENT)
            .pending()
            .contains(&Pending::Capture(id))
    );
    assert!(SeatView::new(&sim, HUMAN).pending().is_empty());
    assert!(sim.capture_decision().is_none());

    assert!(sim.apply_for(AGENT, Command::AnswerCapture(false)));
    assert!(SeatView::new(&sim, AGENT).pending().is_empty());
}

#[test]
fn pending_lists_a_free_advance_with_its_choices() {
    let (mut sim, _) = scouted_world(false);
    assert!(SeatView::new(&sim, AGENT).pending().is_empty());
    let discovered = sim.players[AGENT].known[0];
    sim.players[AGENT].pending_free_advance = Some(discovered);
    let choices = sim.free_advance_choices(AGENT);
    assert!(!choices.is_empty());
    assert_eq!(
        SeatView::new(&sim, AGENT).pending(),
        vec![Pending::FreeAdvance(choices)]
    );
}

/// An agent cannot know the map's size: a query past a polar edge answers
/// "unknown", and a column past the seam names the same tile as the wrapped one.
#[test]
fn queries_off_the_map_answer_instead_of_panicking() {
    let mut sim = fogged_world();
    let warrior = sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    sim.refresh_visibility();
    let (width, height) = (sim.map_wrap.width(), sim.map_wrap.height());
    let view = SeatView::new(&sim, AGENT);
    for y in [-1, height] {
        assert_eq!(view.tile(HOME.0, y), None);
        assert!(!view.can_found_at(HOME.0, y));
        assert_eq!(view.move_path(warrior, HOME.0, y), None);
    }
    assert_eq!(view.tile(HOME.0 - width, HOME.1), view.tile(HOME.0, HOME.1));
    assert_eq!(
        view.can_found_at(HOME.0 - width, HOME.1),
        view.can_found_at(HOME.0, HOME.1)
    );
    assert_eq!(
        view.move_path(warrior, HOME.0 + width, HOME.1),
        Some(Vec::new())
    );
}

/// Wave 6A: a rival city's Walls show while it is in sight, as the map
/// draws them, and stay as last seen once it is out of sight: walls built
/// or lost unseen do not change the record.
#[test]
fn a_rival_citys_walls_are_shown_as_last_seen() {
    let mut sim = fogged_world();
    let site = sim.east_by(HOME, 1);
    let rival_city = sim.create_city(RIVAL, site.0, site.1);
    let far = sim.east_by(HOME, 20);
    sim.create_city(RIVAL, far.0, far.1);
    let warrior = sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    sim.refresh_visibility();
    let walls = |sim: &Simulation| {
        SeatView::new(sim, AGENT)
            .known_cities()
            .into_iter()
            .find(|city| city.id == rival_city)
            .map(|city| (city.in_sight, city.walls))
    };
    assert_eq!(walls(&sim), Some((true, false)));
    let city = sim.cities.iter_mut().find(|c| c.id == rival_city).unwrap();
    city.buildings.push(Building::CITY_WALLS);
    assert_eq!(walls(&sim), Some((true, true)));
    sim.refresh_visibility();

    // Out of sight, the walls are remembered; their loss is not seen.
    let away = (HOME.0 - 6, HOME.1);
    let unit = sim.units.iter_mut().find(|u| u.id == warrior).unwrap();
    (unit.x, unit.y) = away;
    sim.refresh_visibility();
    let city = sim.cities.iter_mut().find(|c| c.id == rival_city).unwrap();
    city.buildings.retain(|&b| b != Building::CITY_WALLS);
    assert_eq!(walls(&sim), Some((false, true)));

    // Seen again, the record follows the city.
    let unit = sim.units.iter_mut().find(|u| u.id == warrior).unwrap();
    (unit.x, unit.y) = HOME;
    sim.refresh_visibility();
    assert_eq!(walls(&sim), Some((true, false)));
}

#[test]
fn seat_research_path_includes_required_earlier_eras() {
    let mut sim = fogged_world();
    sim.players[AGENT].known.clear();
    let view = SeatView::new(&sim, AGENT);
    let path = view.research_path(Tech::FEUDALISM);
    assert_eq!(path.last(), Some(&Tech::FEUDALISM));
    assert!(path.len() > 1);
    assert!(view.research_choices().contains(&path[0]));
    for tech in Tech::all().filter(|t| t.era() < Tech::FEUDALISM.era() && t.is_required_for_era()) {
        assert!(path.contains(&tech));
    }
    sim.players[AGENT]
        .known
        .extend_from_slice(&path[..path.len() - 1]);
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(&*view.research_path(Tech::FEUDALISM), &[Tech::FEUDALISM]);
    assert!(view.research_path(Tech::UNSET).is_empty());
}

#[test]
fn research_forecast_uses_only_our_progress_and_respects_the_minimum() {
    let mut sim = fogged_world();
    let tech = Tech::FEUDALISM;
    sim.players[AGENT].known.clear();
    sim.players[AGENT].researching = tech;
    sim.players[AGENT].research = 0;
    sim.players[AGENT].research_turns = 0;
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(view.research_turns_left(tech, 0), None);
    assert_eq!(view.research_turns_left(Tech::UNSET, 10), None);
    let minimum = view.research_turns_left(tech, i32::MAX).unwrap();
    assert!(minimum > 1);
    assert!(view.unit_inputs(UnitKind::Knight).contains(&Resource::Iron));
    let cost = view.tech_cost(tech);
    sim.players[AGENT].research = cost - 1;
    sim.players[AGENT].research_turns = minimum - 1;
    assert_eq!(
        SeatView::new(&sim, AGENT).research_turns_left(tech, 1),
        Some(1)
    );
    assert_eq!(
        SeatView::new(&sim, AGENT).research_turns_left(tech, 20),
        Some(1)
    );
}

#[test]
fn every_civilization_exposes_its_own_pair_and_signature_unit() {
    let mut sim = fogged_world();
    let mut pairs = std::collections::BTreeSet::new();
    let mut count = 0;
    for civ in &crate::rules::native::civilizations().civilizations {
        sim.players[AGENT].civilization_id = Some(civ.id.clone());
        sim.players[AGENT].had_golden_age = false;
        let view = SeatView::new(&sim, AGENT);
        let traits = view.civilization(AGENT).unwrap().traits;
        assert_eq!(traits.len(), 2);
        pairs.insert([traits[0].name(), traits[1].name()]);
        let (unit, base, eligible) = view.signature_unit().unwrap();
        assert!(eligible);
        assert_ne!(unit, base);
        assert_eq!(unit.conquests_rule().unique_civilization, civ.noun);
        sim.players[AGENT].had_golden_age = true;
        assert_eq!(
            SeatView::new(&sim, AGENT).signature_unit(),
            Some((unit, base, false))
        );
        count += 1;
    }
    assert_eq!((count, pairs.len()), (31, 28));
}

#[test]
fn national_preferences_are_own_catalog_data_or_absent() {
    let mut sim = fogged_world();
    sim.players[AGENT].civilization_id = None;
    assert_eq!(SeatView::new(&sim, AGENT).national_preferences(), None);
    for civ in crate::rules::civilizations::all() {
        sim.players[AGENT].civilization_id = Some(civ.id.clone());
        let profile = SeatView::new(&sim, AGENT).national_preferences().unwrap();
        assert_eq!(profile.starting_techs, civ.starting_techs);
        assert!((-2..=2).contains(&profile.aggression));
        assert!(profile.build_often < 1 << 15);
        assert_ne!(profile.favorite, profile.shunned);
        if civ.id == "rome" {
            assert_eq!(profile.aggression, 1);
            assert_eq!(profile.build_often, 387);
            assert_eq!(profile.favorite, crate::sim::Government::REPUBLIC);
            assert_eq!(profile.shunned, crate::sim::Government::COMMUNISM);
        }
    }
}
