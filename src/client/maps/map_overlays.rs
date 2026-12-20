//! Native vector overlays for units on the world map.
use super::{
    Assets, BLACK, Color, Game, HUMAN, Rect, RenderedUnitView, UnitState, Vec2, WHITE,
    draw_rectangle, draw_rectangle_lines, vec2,
};
use crate::sim::UnitKind;

const MAX_HP_SEGMENTS: i32 = 20;

fn hp_segment_height(max_hp: i32) -> f32 {
    if max_hp <= 8 {
        4.0
    } else if max_hp <= 16 {
        2.0
    } else {
        1.0
    }
}

fn hp_bar_y_shift(kind: UnitKind) -> f32 {
    if kind == UnitKind::Leader { 4.0 } else { 0.0 }
}

/// A unit's remaining hit points as a column rising from `foot`, coloured by
/// how many are left.
pub(in crate::client) fn draw_health_segments(
    foot: Vec2,
    segment: Vec2,
    gap: f32,
    hp: i32,
    max_hp: i32,
) {
    health_segments(foot, segment, gap, hp, max_hp, draw_rectangle);
}

fn health_segments(
    foot: Vec2,
    segment: Vec2,
    gap: f32,
    hp: i32,
    max_hp: i32,
    mut rect: impl FnMut(f32, f32, f32, f32, Color),
) {
    let fraction = hp as f32 / max_hp.max(1) as f32;
    let color = if fraction >= 0.67 {
        Color::from_rgba(0, 255, 0, 255)
    } else if fraction >= 0.34 && max_hp > 2 {
        Color::from_rgba(255, 255, 0, 255)
    } else {
        Color::from_rgba(255, 0, 0, 255)
    };
    for index in 0..hp.min(MAX_HP_SEGMENTS) {
        let y = foot.y - segment.y - index as f32 * (segment.y + gap);
        rect(foot.x, y, segment.x, segment.y, color);
    }
}

// Macroquad's draw_rectangle_lines(..., 1.0, ...) insets its inner
// vertices by half a pixel. Keep the same ring around the bar.
fn fortified_outline(x: f32, y: f32, width: f32, height: f32) -> [Rect; 4] {
    [
        Rect::new(x - 0.5, y - 0.5, width + 1.0, 0.5),
        Rect::new(x - 0.5, y + height, width + 1.0, 0.5),
        Rect::new(x - 0.5, y, 0.5, height),
        Rect::new(x + width, y, 0.5, height),
    ]
}

impl Game {
    pub(in crate::client) fn unit_has_health_bar(unit: &RenderedUnitView) -> bool {
        unit.attack > 0 || unit.defense > 0
    }

    pub(in crate::client) fn draw_unit_health_at_zoom(
        &self,
        assets: &Assets,
        unit: &RenderedUnitView,
        center: Vec2,
        zoom: f32,
    ) {
        self.draw_unit_markers(assets, unit, center, zoom, 0);
    }

    pub(in crate::client) fn draw_unit_markers(
        &self,
        assets: &Assets,
        unit: &RenderedUnitView,
        center: Vec2,
        zoom: f32,
        stack_count: usize,
    ) {
        // Preserve painter order even when another sprite overlaps this
        // marker. Only human units have an LED to batch the rectangles with.
        let rect = |x, y, w, h, color| {
            if unit.owner == HUMAN {
                assets
                    .art_tileset
                    .draw_unit_marker_rect(Rect::new(x, y, w, h), color);
            } else {
                draw_rectangle(x, y, w, h, color);
            }
        };
        let camera_zoom = zoom.clamp(0.5, 1.0);
        let max_hp = unit.max_hp.max(1);
        let shown_max_hp = max_hp.min(MAX_HP_SEGMENTS);
        let current_hp = unit.hp.clamp(0, max_hp);
        let has_health_bar = Self::unit_has_health_bar(unit);
        let segment_height = hp_segment_height(max_hp) / camera_zoom;
        let width = 2.0 / camera_zoom;
        let gap = 1.0 / camera_zoom;
        let total_height = segment_height * shown_max_hp as f32 + gap * (shown_max_hp - 1) as f32;
        let x = center.x - 26.0;
        let y_shift = hp_bar_y_shift(unit.kind) / camera_zoom;
        let y = if has_health_bar {
            center.y - 8.0 - total_height - y_shift
        } else {
            center.y - 26.0 - y_shift
        };

        if has_health_bar {
            rect(x, y, width, total_height, BLACK);

            let segment = vec2(width, segment_height);
            let foot = vec2(x, y + total_height);
            health_segments(foot, segment, gap, current_hp, max_hp, rect);

            let fortified = unit.state == UnitState::Fortified
                || unit.transport.is_some_and(|transport_id| {
                    self.sim.unit_fidget_view(transport_id).is_some_and(|t| {
                        t.kind == UnitKind::Army && t.state == UnitState::Fortified
                    })
                });
            if fortified {
                if unit.owner == HUMAN {
                    for edge in fortified_outline(x, y, width, total_height) {
                        rect(edge.x, edge.y, edge.w, edge.h, WHITE);
                    }
                } else {
                    draw_rectangle_lines(
                        x - 0.5,
                        y - 0.5,
                        width + 1.0,
                        total_height + 1.0,
                        1.0,
                        WHITE,
                    );
                }
            }
        }

        if unit.owner == HUMAN {
            assets.art_tileset.draw_unit_movement_indicator(
                vec2(x, y),
                unit.moves_left,
                unit.movement_rate,
                camera_zoom,
            );
        }

        // Stack marks extend under the bar, as wide as its outline.
        for mark in 0..stack_marks(stack_count) {
            rect(
                x - gap,
                center.y - 8.0 + (2.0 + 2.0 * mark as f32) * gap,
                4.0 * gap,
                gap,
                WHITE,
            );
        }
    }
}

/// A lone unit has no marks; a stack has one per unit, up to eight.
fn stack_marks(units: usize) -> usize {
    if units > 1 { units.min(8) } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{UnitDress, UnitKind};

    fn rendered_for(kind: UnitKind) -> RenderedUnitView {
        let stats = kind.stats();
        RenderedUnitView {
            id: crate::sim::UnitId::new(1),
            kind,
            owner: HUMAN,
            dress: UnitDress {
                era: 3,
                look: Default::default(),
            },
            x: 10,
            y: 20,
            facing: 0,
            hp: stats.hp,
            max_hp: stats.hp,
            attack: stats.attack,
            defense: stats.defense,
            moves_left: 6,
            movement_rate: 6,
            state: UnitState::Idle,
            transport: None,
            is_transporter: false,
            work_kind: None,
            clearing: None,
            visible: true,
            context: None,
        }
    }

    #[test]
    fn batched_health_segments_keep_their_positions_and_color() {
        let mut rects = Vec::new();
        health_segments(
            vec2(20.0, 45.0),
            vec2(2.0, 4.0),
            1.0,
            2,
            4,
            |x, y, w, h, color| rects.push((Rect::new(x, y, w, h), color)),
        );
        let yellow = Color::from_rgba(255, 255, 0, 255);
        assert_eq!(
            rects,
            [
                (Rect::new(20.0, 41.0, 2.0, 4.0), yellow),
                (Rect::new(20.0, 36.0, 2.0, 4.0), yellow),
            ]
        );
    }

    #[test]
    fn fortified_outline_covers_the_ring_without_covering_health_segments() {
        for zoom in [0.5, 0.75, 1.0] {
            let (x, y, w, h) = (15.0, 10.5, 2.0 / zoom, 19.0 / zoom);
            let edges = fortified_outline(x, y, w, h);
            let inner = Rect::new(x, y, w, h);
            let outer = Rect::new(x - 0.5, y - 0.5, w + 1.0, h + 1.0);
            for i in -4..32 {
                for j in -4..160 {
                    let point = vec2(x + i as f32 * 0.25 + 0.125, y + j as f32 * 0.25 + 0.125);
                    let count = edges.iter().filter(|r| r.contains(point)).count();
                    assert_eq!(
                        count,
                        usize::from(outer.contains(point) && !inner.contains(point))
                    );
                }
            }
        }
    }

    #[test]
    fn stacked_units_get_one_mark_each_up_to_eight() {
        assert_eq!(stack_marks(1), 0);
        assert_eq!(stack_marks(2), 2);
        assert_eq!(stack_marks(5), 5);
        assert_eq!(stack_marks(8), 8);
        assert_eq!(stack_marks(40), 8);
    }

    #[test]
    fn hp_segment_height_and_leader_y_shift_match_civ3_thresholds() {
        assert_eq!(hp_segment_height(4), 4.0);
        assert_eq!(hp_segment_height(8), 4.0);
        assert_eq!(hp_segment_height(9), 2.0);
        assert_eq!(hp_segment_height(16), 2.0);
        assert_eq!(hp_segment_height(17), 1.0);
        assert_eq!(hp_bar_y_shift(UnitKind::Leader), 4.0);
        assert_eq!(hp_bar_y_shift(UnitKind::Warrior), 0.0);
    }

    #[test]
    fn aircraft_health_bars_render_for_fixed_wing_and_helicopters_but_not_missiles() {
        for kind in [
            UnitKind::Fighter,
            UnitKind::Bomber,
            UnitKind::JetFighter,
            UnitKind::F15,
            UnitKind::StealthFighter,
            UnitKind::StealthBomber,
            UnitKind::Helicopter,
        ] {
            assert!(
                Game::unit_has_health_bar(&rendered_for(kind)),
                "{} should render a health bar",
                kind.name()
            );
        }
        for kind in [
            UnitKind::CruiseMissile,
            UnitKind::TacticalNuke,
            UnitKind::ICBM,
        ] {
            assert!(
                !Game::unit_has_health_bar(&rendered_for(kind)),
                "{} should not render a health bar",
                kind.name()
            );
        }
    }
}
