//! Read-only goto presentation from the same observed-map search as GoTo.
//! Native client/goto.c::goto_tile_state uses zero-based arrival turns and
//! marks exhausted movement on intermediate path tiles and at the destination.
use crate::sim::Simulation;
use crate::sim::UnitId;
use crate::sim::movement::MoveFragments;
use crate::world::topology::TilePos;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GotoPoint {
    pub x: i32,
    pub y: i32,
    /// Zero is reachable with the current movement allowance.
    pub turn: i32,
    pub moves_left: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GotoPreview {
    /// Includes the starting tile, followed by every actual planned step.
    pub points: Vec<GotoPoint>,
}

impl Simulation {
    pub(crate) fn preview_goto(&self, unit_id: UnitId, tx: i32, ty: i32) -> Option<GotoPreview> {
        if !(0..self.map_wrap.height()).contains(&ty) {
            return None;
        }
        let unit = self
            .units
            .iter()
            .find(|unit| unit.id == unit_id && self.is_viewer(unit.owner))?;
        let viewer = self.viewer();
        let (path, _) = self.search_route_graph(unit, TilePos::new(tx, ty), Some(viewer), None)?;
        let allowance = self.movement_allowance(unit).max(MoveFragments::new(1));
        let profile = self.step_movement_profile(unit.kind);
        let mut actor = unit.clone();
        let mut turn = 0;
        let mut remaining = MoveFragments::new(unit.moves_left.max(0));
        let mut points = vec![GotoPoint {
            x: actor.x,
            y: actor.y,
            turn,
            moves_left: remaining.get(),
        }];
        for (dx, dy) in path {
            if remaining == MoveFragments::new(0) {
                turn += 1;
                remaining = allowance;
            }
            actor.moves_left = remaining.get();
            let Some((x, y)) = self.map_wrap.eight_way_offset(actor.x, actor.y, dx, dy) else {
                continue;
            };
            let remembered = self.observed_route_tile(viewer, x, y);
            // Match the route graph's sole non-native destination exception:
            // boarding a visible allied transport on the final tile.
            let cost = self
                .observed_move_cost_with_profile(viewer, &actor, x, y, remembered, &profile)
                .or_else(|| {
                    ((x, y) == (tx.rem_euclid(self.map_wrap.width()), ty)
                        && self.seat_sees_at(viewer, x, y))
                    .then(|| self.terminal_boarding_cost(unit, &actor, x, y, &profile))
                    .flatten()
                })?;
            remaining = remaining.spend_step(MoveFragments::new(cost));
            (actor.x, actor.y) = (x, y);
            actor.moves_left = remaining.get();
            points.push(GotoPoint {
                x,
                y,
                turn,
                moves_left: remaining.get(),
            });
        }
        Some(GotoPreview { points })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Base, Command, MAP_H, Terrain, UnitKind, WorkKind, offset_native_by_map};
    use crate::sim::{HUMAN, UnitId};

    fn fixture(kind: UnitKind) -> (Simulation, UnitId) {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.river = false;
            tile.road = false;
            tile.railroad = false;
            tile.base = None;
            tile.owner = None;
        }
        sim.set_viewer_view_everywhere(true, true);
        sim.clear_viewer_last_seen_owners();
        let id = sim.spawn_unit(HUMAN, kind, 10, 24);
        sim.remember_visible_viewer_tiles();
        (sim, id)
    }

    #[test]
    fn preview_uses_the_command_path_and_exact_movement_boundaries() {
        let (mut sim, id) = fixture(UnitKind::Warrior);
        let target = offset_native_by_map(10, 24, 3, 0);
        let unit = sim.units[0].clone();
        let path = sim.plan_route(&unit, target.0, target.1, Some(sim.viewer()));
        let preview = sim.preview_goto(id, target.0, target.1).unwrap();
        assert_eq!(preview.points.len(), path.len() + 1);
        assert_eq!(
            preview.points.iter().map(|p| p.turn).collect::<Vec<_>>(),
            [0, 0, 1, 2]
        );
        assert!(preview.points[1..].iter().all(|p| p.moves_left == 0));
        assert!(sim.player_goto(id, target.0, target.1));
        assert_eq!(
            (sim.units[0].x, sim.units[0].y),
            (preview.points[1].x, preview.points[1].y)
        );
    }

    #[test]
    fn depleted_units_start_next_turn_and_roads_use_fragment_costs() {
        let (mut sim, id) = fixture(UnitKind::Warrior);
        for tile in &mut sim.tiles {
            tile.road = true;
        }
        sim.units[0].moves_left = 0;
        let target = offset_native_by_map(10, 24, 4, 0);
        let preview = sim.preview_goto(id, target.0, target.1).unwrap();
        assert_eq!(
            preview.points.iter().map(|p| p.turn).collect::<Vec<_>>(),
            [0, 1, 1, 1, 2]
        );
        assert_eq!(
            preview
                .points
                .iter()
                .map(|p| p.moves_left)
                .collect::<Vec<_>>(),
            [0, 4, 2, 0, 4]
        );
    }

    #[test]
    fn preview_is_read_only_and_does_not_reveal_unobserved_changes() {
        let (mut sim, id) = fixture(UnitKind::Warrior);
        let target = offset_native_by_map(10, 24, 2, 0);
        let original = sim.preview_goto(id, target.0, target.1);
        let rng = sim.random.legacy;
        let native = sim.random.native.clone();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Sea;
            tile.road = true;
            tile.railroad = true;
        }
        for index in 0..sim.tiles.len() {
            sim.set_viewer_visible(index, false);
        }
        // The actor's tile is observed in actual games; preserve it here too.
        sim.tile_mut(10, 24).terrain = Terrain::Grassland;
        assert_eq!(sim.preview_goto(id, target.0, target.1), original);
        assert_eq!(sim.random.legacy, rng);
        assert_eq!(sim.random.native, native);
    }

    #[test]
    fn known_impassable_destinations_and_invalid_owners_have_no_preview() {
        let (mut sim, id) = fixture(UnitKind::Warrior);
        let target = offset_native_by_map(10, 24, 1, 0);
        sim.tile_mut(target.0, target.1).terrain = Terrain::Sea;
        assert!(sim.preview_goto(id, target.0, target.1).is_none());
        assert!(sim.preview_goto(id, 0, MAP_H).is_none());
        sim.units[0].owner = 1;
        assert!(sim.preview_goto(id, 10, 24).is_none());
    }

    #[test]
    fn unreachable_goto_preserves_active_work_and_valid_goto_can_queue_with_no_moves() {
        let (mut sim, id) = fixture(UnitKind::Worker);
        let (x, y) = offset_native_by_map(10, 24, 1, 0);
        sim.tile_mut(x, y).terrain = Terrain::Ocean;
        assert!(sim.apply(Command::Work(id, WorkKind::Road)));
        let progress = sim.units[0].work_left;
        assert!(progress > 0);
        assert!(sim.preview_goto(id, x, y).is_none());

        assert!(!sim.apply(Command::GoTo(id, x, y)));
        assert_eq!(sim.units[0].work_kind, Some(WorkKind::Road));
        assert_eq!(sim.units[0].work_left, progress);
        assert!(!sim.goto_orders.has(id));

        sim.tile_mut(x, y).terrain = Terrain::Grassland;
        sim.units[0].moves_left = 0;
        assert!(sim.apply(Command::GoTo(id, x, y)));
        assert_eq!(sim.goto_orders.get(id), Some((x, y)));
        assert_eq!(sim.units[0].work_kind, None);
    }

    #[test]
    fn river_road_and_rail_previews_match_actual_goto_movement() {
        for (river, road, rail, expected_turn, remaining) in [
            (true, false, false, 2, 0),
            (false, true, false, 0, 0),
            (false, true, true, 0, 6),
        ] {
            let (mut sim, id) = fixture(UnitKind::Warrior);
            for tile in &mut sim.tiles {
                tile.river = river;
                tile.road = road;
                tile.railroad = rail;
            }
            let target = offset_native_by_map(10, 24, 3, 0);
            let preview = sim.preview_goto(id, target.0, target.1).unwrap();
            let last = preview.points.last().unwrap();
            assert_eq!((last.turn, last.moves_left), (expected_turn, remaining));
            let turn0_end = preview.points.iter().rfind(|p| p.turn == 0).unwrap_or(last);
            assert!(sim.apply(Command::GoTo(id, target.0, target.1)));
            let unit = sim.unit_by_id(id).unwrap();
            assert_eq!(
                (unit.x, unit.y, unit.moves_left),
                (turn0_end.x, turn0_end.y, turn0_end.moves_left)
            );
        }
    }

    #[test]
    fn hostile_infrastructure_has_no_route_discount_in_preview_or_execution() {
        let (mut sim, id) = fixture(UnitKind::Warrior);
        for tile in &mut sim.tiles {
            tile.river = true;
            tile.road = true;
            tile.railroad = true;
            tile.owner = Some(1);
        }
        let target = offset_native_by_map(10, 24, 3, 0);
        let preview = sim.preview_goto(id, target.0, target.1).unwrap();
        assert_eq!(preview.points.last().unwrap().turn, 2);
        let first = &preview.points[1];
        assert_eq!(first.moves_left, 0);
        assert!(sim.apply(Command::GoTo(id, target.0, target.1)));
        let unit = sim.unit_by_id(id).unwrap();
        assert_eq!(
            (unit.x, unit.y, unit.moves_left),
            (first.x, first.y, first.moves_left)
        );
    }

    #[test]
    fn wheeled_routes_need_a_road_on_both_tiles_of_rough_ground() {
        for terrain in [Terrain::Mountains, Terrain::Jungle, Terrain::Marsh] {
            let (mut sim, id) = fixture(UnitKind::Chariot);
            let target = offset_native_by_map(10, 24, 1, 0);
            sim.tile_mut(target.0, target.1).terrain = terrain;
            assert!(sim.preview_goto(id, target.0, target.1).is_none());
            {
                let mut refused = sim.clone();
                refused.tile_mut(target.0, target.1).base = Some(Base::Fortress);
                assert!(refused.preview_goto(id, target.0, target.1).is_none());
            }
            let mut one_road = sim.clone();
            one_road.tile_mut(target.0, target.1).road = true;
            assert!(one_road.preview_goto(id, target.0, target.1).is_none());
            for (road, rail) in [(true, false), (false, true)] {
                let mut allowed = sim.clone();
                for (x, y) in [(10, 24), target] {
                    let tile = allowed.tile_mut(x, y);
                    tile.road = road;
                    tile.railroad = rail;
                }
                let preview = allowed.preview_goto(id, target.0, target.1).unwrap();
                let last = preview.points.last().unwrap();
                assert!(allowed.apply(Command::GoTo(id, target.0, target.1)));
                let unit = allowed.unit_by_id(id).unwrap();
                assert_eq!(
                    (unit.x, unit.y, unit.moves_left),
                    (last.x, last.y, last.moves_left)
                );
            }
        }
    }

    #[test]
    fn hidden_owner_and_base_mutations_do_not_change_observed_route_costs() {
        for kind in [UnitKind::Warrior, UnitKind::Chariot] {
            let (mut sim, id) = fixture(kind);
            let target = offset_native_by_map(10, 24, 2, 0);
            for tile in &mut sim.tiles {
                tile.terrain = Terrain::Mountains;
                tile.base = Some(Base::Fortress);
                tile.river = true;
                tile.road = true;
                tile.railroad = true;
            }
            sim.remember_visible_viewer_tiles();
            sim.remember_render_map(&[vec![true; sim.tiles.len()]]);
            let before = sim.preview_goto(id, target.0, target.1).unwrap();
            for tile in &mut sim.tiles {
                tile.base = None;
                tile.owner = Some(1);
                tile.road = false;
                tile.railroad = false;
            }
            for index in 0..sim.tiles.len() {
                sim.set_viewer_visible(index, false);
            }
            // The actor remains visible: hidden mutations affect only the
            // upcoming path, not the actor's current movement allowance.
            sim.set_viewer_visible_at(10, 24, true);
            let tile = sim.tile_mut(10, 24);
            tile.base = Some(Base::Fortress);
            tile.owner = None;
            tile.road = true;
            tile.railroad = true;
            tile.river = true;
            assert_eq!(sim.preview_goto(id, target.0, target.1), Some(before));
        }
    }

    #[test]
    fn boarding_preview_uses_the_same_nonnative_cost_as_actual_embarkation() {
        for kind in [UnitKind::Explorer, UnitKind::Warrior] {
            let (mut sim, id) = fixture(kind);
            let target = offset_native_by_map(10, 24, 1, 0);
            sim.tile_mut(target.0, target.1).terrain = Terrain::Sea;
            let carrier = sim.spawn_unit(HUMAN, UnitKind::Transport, target.0, target.1);
            let preview = sim.preview_goto(id, target.0, target.1).unwrap();
            let last = preview.points.last().unwrap();
            assert!(sim.apply(Command::GoTo(id, target.0, target.1)));
            let unit = sim.unit_by_id(id).unwrap();
            assert_eq!(unit.transport, Some(carrier));
            assert_eq!(
                (unit.x, unit.y, unit.moves_left),
                (last.x, last.y, last.moves_left)
            );
        }
    }

    #[test]
    fn remembered_road_fixture_is_independent_of_generated_rivers_and_old_ownership() {
        for seed in [42, 7, 777] {
            let mut sim = Simulation::new(crate::mapgen::generate(seed));
            // These are deliberately conflicting preconditions: neither
            // river discounts nor hostile road restrictions belong in the
            // fixture's three-step remembered-road versus two-step land test.
            for tile in &mut sim.tiles {
                tile.river = true;
                tile.owner = Some(1);
                tile.base = Some(Base::Fortress);
            }
            for index in 0..sim.tiles.len() {
                sim.set_seat_last_seen_owner(HUMAN, index, Some(1));
            }
            sim.remembered_route_test();
        }
    }
}
