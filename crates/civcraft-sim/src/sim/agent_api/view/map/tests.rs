//! Map size, known tiles, tile yields and travel times, from the seat's
//! knowledge only.

use super::super::tests::{AGENT, HOME, RIVAL, fogged_world};
use super::super::{Departure, SeatView, TilePos, TurnDuration};
use crate::sim::{Government, Simulation, Terrain, UnitId, UnitKind, WorkKind};

/// The agent's warrior at [`HOME`] and a rival warrior beside it. A scout
/// saw a tile three steps west, then left; `changed` irrigates that tile
/// and builds a rival city five tiles east, both after the seat looked.
fn known_world(changed: bool) -> (Simulation, UnitId, UnitId, (i32, i32)) {
    let mut sim = fogged_world();
    let mut west = HOME;
    for _ in 0..3 {
        west = sim.map_wrap.eight_way_neighbor(west.0, west.1, 6).unwrap();
    }
    sim.create_city(RIVAL, 40, 4);
    let warrior = sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    let beside = sim.east_by(HOME, 1);
    let rival = sim.spawn_unit(RIVAL, UnitKind::Warrior, beside.0, beside.1);
    let scout = sim.spawn_unit(AGENT, UnitKind::Warrior, west.0, west.1);
    sim.refresh_visibility();
    sim.units.retain(|unit| unit.id != scout);
    if changed {
        sim.tile_mut(west.0, west.1).irrigation = true;
        let site = sim.east_by(HOME, 5);
        sim.create_city(RIVAL, site.0, site.1);
    }
    sim.refresh_visibility();
    (sim, warrior, rival, west)
}

#[test]
fn the_map_size_and_known_tiles_match_the_seats_record() {
    let (with, _, _, west) = known_world(true);
    let (without, _, _, _) = known_world(false);
    let (a, b) = (SeatView::new(&with, AGENT), SeatView::new(&without, AGENT));
    let size = a.map_size();
    assert_eq!(
        (size.width, size.height),
        (with.map_wrap.width(), with.map_wrap.height())
    );
    assert!(size.wraps_horizontally);
    let known: Vec<_> = a.known_tiles().collect();
    assert_eq!(known, b.known_tiles().collect::<Vec<_>>());
    let expected = (0..with.tiles.len())
        .map(|index| with.map_wrap.position(index))
        .filter(|&(x, y)| a.tile(x, y).is_some())
        .count();
    assert_eq!(known.len(), expected);
    assert!(
        known
            .iter()
            .any(|&(x, y, ref tile)| (x, y) == west && !tile.visible)
    );
    assert!(known.iter().any(|&(x, y, _)| (x, y) == HOME));
}

#[test]
fn tile_yields_read_the_remembered_tile() {
    let (with, _, _, west) = known_world(true);
    let (without, _, _, _) = known_world(false);
    let (a, b) = (SeatView::new(&with, AGENT), SeatView::new(&without, AGENT));
    for index in 0..with.tiles.len() {
        let (x, y) = with.map_wrap.position(index);
        assert_eq!(a.tile_yield(x, y), b.tile_yield(x, y), "tile ({x}, {y})");
    }
    let remembered = a.tile_yield(west.0, west.1).unwrap();
    // Irrigation is still offered: the seat has not seen it built.
    assert!(
        remembered
            .improvements
            .iter()
            .any(|improvement| improvement.kind == WorkKind::Irrigation
                && improvement.allowed.is_none())
    );
    let far = with.east_by(HOME, 12);
    assert_eq!(a.tile_yield(far.0, far.1), None);
}

#[test]
fn tile_yields_count_the_despotism_penalty() {
    let (mut sim, _, _, _) = known_world(false);
    let field = sim.east_by(HOME, 1);
    sim.tile_mut(field.0, field.1).terrain = Terrain::Grassland;
    sim.refresh_visibility();
    let irrigated = |sim: &Simulation| {
        let tile = SeatView::new(sim, AGENT)
            .tile_yield(field.0, field.1)
            .unwrap();
        let irrigation = tile
            .improvements
            .iter()
            .find(|improvement| improvement.kind == WorkKind::Irrigation)
            .copied()
            .unwrap();
        (tile.now, irrigation)
    };
    sim.players[AGENT].government = Government::DESPOTISM;
    let (now, irrigation) = irrigated(&sim);
    assert_eq!(now.0, 2);
    assert_eq!(
        irrigation.yields.0, 2,
        "Despotism takes back the third food"
    );
    sim.players[AGENT].government = Government::MONARCHY;
    let (now, irrigation) = irrigated(&sim);
    assert_eq!(now.0, 2);
    assert_eq!(irrigation.yields.0, 3);
}

#[test]
fn travel_turns_plan_over_the_known_map() {
    let (with, warrior, rival, _) = known_world(true);
    let (without, _, _, _) = known_world(false);
    let (a, b) = (SeatView::new(&with, AGENT), SeatView::new(&without, AGENT));
    for tiles in [0, 1, 3, 5, 7] {
        let target = with.east_by(HOME, tiles);
        for unit in [warrior, rival] {
            assert_eq!(
                a.travel_turns(unit, target.0, target.1),
                b.travel_turns(unit, target.0, target.1),
                "{tiles} tiles east"
            );
        }
    }
    assert_eq!(a.travel_turns(warrior, HOME.0, HOME.1), Some(0));
    // A unit out of sight has no answer.
    let hidden = {
        let mut sim = with.clone();
        let far = sim.east_by(HOME, 12);
        let id = sim.spawn_unit(RIVAL, UnitKind::Warrior, far.0, far.1);
        sim.refresh_visibility();
        SeatView::new(&sim, AGENT).travel_turns(id, HOME.0, HOME.1)
    };
    assert_eq!(hidden, None);
}

#[test]
fn travel_turns_count_turns_of_movement() {
    let mut sim = fogged_world();
    sim.create_city(AGENT, HOME.0, HOME.1);
    let warrior = sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    let west = sim.map_wrap.eight_way_neighbor(HOME.0, HOME.1, 6).unwrap();
    let start = sim.map_wrap.eight_way_neighbor(west.0, west.1, 6).unwrap();
    let rival = sim.spawn_unit(RIVAL, UnitKind::Warrior, start.0, start.1);
    sim.refresh_visibility();
    let view = SeatView::new(&sim, AGENT);
    let east = sim.east_by(HOME, 1);
    let two = sim.east_by(HOME, 2);
    assert_eq!(
        sim.unit_by_id(warrior).unwrap().moves_left,
        sim.unit_move_rate(sim.unit_by_id(warrior).unwrap())
    );
    assert_eq!(view.travel_turns(warrior, east.0, east.1), Some(1));
    assert_eq!(view.travel_turns(warrior, two.0, two.1), Some(2));
    assert_eq!(view.minimum_city_distance(), 3);
    // With no moves left, a step takes the next turn too.
    let mut tired = sim.clone();
    tired
        .units
        .iter_mut()
        .find(|unit| unit.id == warrior)
        .unwrap()
        .moves_left = 0;
    assert_eq!(
        SeatView::new(&tired, AGENT).travel_turns_next_turn(warrior, east.0, east.1),
        Some(1)
    );
    assert_eq!(
        SeatView::new(&tired, AGENT).travel_turns(warrior, east.0, east.1),
        Some(2)
    );
    // A seen rival moves with its full moves on its next turn, over our
    // border in peace as in war.
    assert!(view.seen_units().iter().any(|unit| unit.id == rival));
    assert_eq!(view.travel_turns(rival, west.0, west.1), Some(1));
    let mut war = sim.clone();
    war.sign_pact(AGENT, RIVAL, crate::sim::Pact::War);
    assert_eq!(
        SeatView::new(&war, AGENT).travel_turns(rival, west.0, west.1),
        Some(1)
    );
}

#[test]
fn typed_travel_time_respects_departure_bounds_and_wrap() {
    let mut sim = fogged_world();
    let id = sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    sim.refresh_visibility();
    let east = sim.east_by(HOME, 1);
    sim.units
        .iter_mut()
        .find(|u| u.id == id)
        .unwrap()
        .moves_left = 0;
    let view = SeatView::new(&sim, AGENT);
    let size = view.map_size();
    let dest = TilePos::new(east.0 - size.width, east.1);
    for (when, turns) in [(Departure::CurrentTurn, 2), (Departure::NextTurn, 1)] {
        assert_eq!(
            view.travel_time(id, dest, when),
            Some(TurnDuration::new(turns))
        );
        assert_eq!(
            view.travel_time(id, TilePos::new(HOME.0 + size.width, HOME.1), when),
            Some(TurnDuration::new(0))
        );
        assert_eq!(
            view.travel_time(id, TilePos::new(0, size.height), when),
            None
        );
        assert_eq!(view.travel_time(id, TilePos::new(0, -1), when), None);
    }
}
