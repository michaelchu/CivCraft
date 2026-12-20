//! Civ III map visibility shading, shared by world and city tile views.
use super::{Assets, Game, Mesh, Vec2, Vertex, WHITE, draw_mesh, mesh_is_full};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::client) enum Knowledge {
    Unknown,
    Remembered,
    Visible,
}

#[derive(Clone, Debug)]
pub(in crate::client) struct FogSnapshot {
    revision: u64,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) tiles: Vec<Knowledge>,
}

/// Batches `source_fog` intersection quads into a single Macroquad `Mesh` draw
/// call per frame instead of issuing one `draw_texture_ex` per visible tile.
pub(in crate::client) struct FogBatch {
    mesh: Mesh,
    tex_w: f32,
    tex_h: f32,
}

impl FogBatch {
    pub(in crate::client) fn new(assets: &Assets, capacity_quads: usize) -> Self {
        let texture = assets.source_fog.clone();
        let tex_w = texture.width().max(1.0);
        let tex_h = texture.height().max(1.0);
        Self {
            mesh: Mesh {
                vertices: Vec::with_capacity(capacity_quads * 4),
                indices: Vec::with_capacity(capacity_quads * 6),
                texture: Some(texture),
            },
            tex_w,
            tex_h,
        }
    }

    pub(in crate::client) fn push_cell(
        &mut self,
        center: Vec2,
        w: f32,
        h: f32,
        (row, col): (usize, usize),
    ) {
        if (row, col) == (8, 8) {
            return;
        }
        if mesh_is_full(&self.mesh) {
            self.flush_in_place();
        }
        let x0 = center.x - w * 0.5;
        let y0 = center.y - h;
        let x1 = x0 + w;
        let y1 = y0 + h;
        let u0 = col as f32 * 128.0 / self.tex_w;
        let v0 = row as f32 * 64.0 / self.tex_h;
        let u1 = (col as f32 * 128.0 + 128.0 * 0.999) / self.tex_w;
        let v1 = (row as f32 * 64.0 + 64.0 * 0.999) / self.tex_h;
        let base = self.mesh.vertices.len() as u16;
        self.mesh.vertices.extend_from_slice(&[
            Vertex::new(x0, y0, 0.0, u0, v0, WHITE),
            Vertex::new(x1, y0, 0.0, u1, v0, WHITE),
            Vertex::new(x1, y1, 0.0, u1, v1, WHITE),
            Vertex::new(x0, y1, 0.0, u0, v1, WHITE),
        ]);
        self.mesh
            .indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn flush_in_place(&mut self) {
        if !self.mesh.indices.is_empty() {
            draw_mesh(&self.mesh);
            self.mesh.vertices.clear();
            self.mesh.indices.clear();
        }
    }

    pub(in crate::client) fn flush(&mut self) {
        self.flush_in_place();
    }
}

impl Game {
    pub(in crate::client) fn refresh_fog_snapshot(&mut self) {
        if self.turn_busy()
            || !self.presentation.playback.is_idle()
            || self.presentation.playback.holding()
        {
            return;
        }
        let wrap = self.sim.map_wrap();
        let width = wrap.width();
        let height = wrap.height();
        let revision = self.sim.visibility_revision();
        if self
            .presentation
            .fog_snapshot
            .as_ref()
            .is_some_and(|s| s.revision == revision && s.width == width && s.height == height)
        {
            return;
        }
        let mut tiles = self
            .presentation
            .fog_snapshot
            .take()
            .map(|snapshot| snapshot.tiles)
            .unwrap_or_default();
        tiles.clear();
        tiles.reserve((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let (seen, visible) = self.sim.fog_state(x, y);
                tiles.push(if !seen {
                    Knowledge::Unknown
                } else if visible {
                    Knowledge::Visible
                } else {
                    Knowledge::Remembered
                });
            }
        }
        self.presentation.fog_snapshot = Some(FogSnapshot {
            revision,
            width,
            height,
            tiles,
        });
    }

    pub(in crate::client) fn fog_knowledge(&self, x: i32, y: i32) -> Knowledge {
        let wrap = self.sim.map_wrap();
        let Some((x, y)) = wrap.normalize(x, y) else {
            return Knowledge::Remembered;
        };
        if (self.turn_busy()
            || !self.presentation.playback.is_idle()
            || self.presentation.playback.holding())
            && let Some(snapshot) = &self.presentation.fog_snapshot
            && snapshot.width == wrap.width()
            && snapshot.height == wrap.height()
        {
            return snapshot.tiles[(y * snapshot.width + x) as usize];
        }
        self.live_fog_knowledge(x, y)
    }

    pub(in crate::client) fn live_fog_knowledge(&self, x: i32, y: i32) -> Knowledge {
        let tile = self.sim.render_tile_view(x, y);
        if !tile.seen {
            Knowledge::Unknown
        } else if tile.visible {
            Knowledge::Visible
        } else {
            Knowledge::Remembered
        }
    }
}

pub(in crate::client) fn intersection(
    wrap: crate::world::topology::MapWrap,
    tile: (i32, i32),
    at: impl Fn(i32, i32) -> Knowledge,
) -> (usize, usize) {
    let neighbor = |direction| neighbor_knowledge(wrap, tile, direction, &at);
    source_fog_cell(neighbor(0), fog_status(tile, &at), neighbor(1), neighbor(7))
}

fn neighbor_knowledge(
    wrap: crate::world::topology::MapWrap,
    tile: (i32, i32),
    direction: usize,
    at: &impl Fn(i32, i32) -> Knowledge,
) -> Knowledge {
    wrap.eight_way_neighbor(tile.0, tile.1, direction)
        .map_or_else(
            || {
                // When a polar step lands off-map, clamp y to the boundary row
                // while still stepping horizontally for NE/NW/SE/SW so fog fades
                // cleanly along the left/right edges of explored polar ice.
                let odd = tile.1.rem_euclid(2);
                let dx = match direction {
                    1 | 3 => odd,
                    7 | 5 => odd - 1,
                    _ => 0,
                };
                let boundary_y = if matches!(direction, 7 | 0 | 1) {
                    0
                } else if matches!(direction, 3..=5) {
                    wrap.height() - 1
                } else {
                    tile.1
                };
                let nx = (tile.0 + dx).rem_euclid(wrap.width());
                fog_status((nx, boundary_y), at)
            },
            |coord| fog_status(coord, at),
        )
}

fn fog_status(coord: (i32, i32), at: &impl Fn(i32, i32) -> Knowledge) -> Knowledge {
    if coord.0 < 0 || coord.1 < 0 {
        return Knowledge::Unknown;
    }
    at(coord.0, coord.1)
}

/// Match OpenCiv3's 9x9 FogOfWar atlas indexing. `north` and `west` select
/// the column; `east` and `south` select the row. Each state contributes 0
/// when unknown, 1 when remembered, and 2 when currently visible, with the
/// west/south state in the high trit.
pub(in crate::client) fn source_fog_cell(
    north: Knowledge,
    south: Knowledge,
    east: Knowledge,
    west: Knowledge,
) -> (usize, usize) {
    let active = |state| match state {
        Knowledge::Unknown => 0,
        Knowledge::Remembered => 1,
        Knowledge::Visible => 2,
    };
    let column = active(north) + active(west) * 3;
    let row = active(east) + active(south) * 3;
    (row, column)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::topology::MapWrap;

    #[test]
    fn off_map_polar_neighbors_inherit_the_boundary_tile_knowledge() {
        let wrap = MapWrap::X;
        for (y, directions) in [(0, [0, 1, 7]), (wrap.height() - 1, [3, 4, 5])] {
            for expected in [
                Knowledge::Unknown,
                Knowledge::Remembered,
                Knowledge::Visible,
            ] {
                let at = |_, _| expected;
                for direction in directions {
                    assert_eq!(
                        neighbor_knowledge(wrap, (12, y), direction, &at),
                        expected,
                        "y={y} direction={direction}"
                    );
                }
            }
        }
    }

    #[test]
    fn fog_knowledge_holds_pre_battle_snapshot_while_playback_is_active() {
        let mut sim = crate::sim::Simulation::new(crate::test_support::seeded_map());
        let (id, target) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(true);
        let attacker = sim.unit(id).unwrap().clone();
        let defender = sim
            .units()
            .iter()
            .find(|u| u.owner != crate::client::HUMAN)
            .unwrap()
            .clone();
        let event = sim.presentation_event_view_for_test(crate::sim::VisualEvent::Combat(
            Box::new(civcraft_sim::review::CombatVisual {
                attacker,
                defender,
                hp: vec![(3, 3), (0, 3)],
                city: None,
                trajectory: None,
                battle_ended: true,
            }),
        ));
        let mut game = Game::new(sim);
        game.refresh_fog_snapshot();
        assert_eq!(game.fog_knowledge(target.0, target.1), Knowledge::Visible);

        // Simulate playback starting while the underlying sim tile visibility changes.
        let mut events = std::collections::VecDeque::from([event]);
        if let Some(crate::sim::PresentationEventView::Combat(combat)) = events.front_mut() {
            combat.duration = 1.0;
        }
        game.presentation.playback.enqueue(events, 0.0);
        assert!(game.sim.apply(crate::sim::Command::Disband {
            unit_id: id,
            city_id: None,
        }));
        game.refresh_fog_snapshot();

        assert_eq!(
            game.live_fog_knowledge(target.0, target.1),
            Knowledge::Remembered
        );
        assert_eq!(game.fog_knowledge(target.0, target.1), Knowledge::Visible);

        game.presentation.playback.finish();
        game.refresh_fog_snapshot();
        assert_eq!(
            game.fog_knowledge(target.0, target.1),
            Knowledge::Remembered
        );
    }
}
