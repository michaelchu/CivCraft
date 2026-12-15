//! Native vector overlays for units on the world map.
use super::{
    Assets, BLACK, Color, Game, HUMAN, RenderedUnitView, UnitState, Vec2, WHITE, draw_rectangle,
    draw_rectangle_lines, vec2,
};

/// A unit's remaining hit points as a column rising from `foot`, coloured by
/// how many are left.
pub(in crate::client) fn draw_health_segments(
    foot: Vec2,
    segment: Vec2,
    gap: f32,
    hp: i32,
    max_hp: i32,
) {
    let fraction = hp as f32 / max_hp.max(1) as f32;
    let color = if fraction >= 0.67 {
        Color::from_rgba(0, 255, 0, 255)
    } else if fraction >= 0.34 && max_hp > 2 {
        Color::from_rgba(255, 255, 0, 255)
    } else {
        Color::from_rgba(255, 0, 0, 255)
    };
    for index in 0..hp {
        let y = foot.y - segment.y - index as f32 * (segment.y + gap);
        draw_rectangle(foot.x, y, segment.x, segment.y, color);
    }
}

impl Game {
    pub(in crate::client) fn unit_has_health_bar(unit: &RenderedUnitView) -> bool {
        unit.attack > 0 || unit.defense > 0
    }

    /// Civ III's short white lines under the health bar, showing that more
    /// units share the tile.
    pub(in crate::client) fn draw_unit_stack_marks(&self, units: usize, center: Vec2, zoom: f32) {
        let pixel = 1.0 / zoom.clamp(0.5, 1.0);
        // As wide as the bar with its outline, which ends one pixel below it.
        let left = center.x - 26.0 - pixel;
        for mark in 0..stack_marks(units) {
            draw_rectangle(
                left,
                center.y - 8.0 + (2.0 + 2.0 * mark as f32) * pixel,
                4.0 * pixel,
                pixel,
                WHITE,
            );
        }
    }

    pub(in crate::client) fn draw_unit_health_at_zoom(
        &self,
        assets: &Assets,
        unit: &RenderedUnitView,
        center: Vec2,
        zoom: f32,
    ) {
        let camera_zoom = zoom.clamp(0.5, 1.0);
        let max_hp = unit.max_hp.max(1);
        let current_hp = unit.hp.clamp(0, max_hp);
        let has_health_bar = Self::unit_has_health_bar(unit);
        let segment_height = (if max_hp <= 6 {
            4.0
        } else if max_hp <= 12 {
            2.0
        } else {
            1.0
        }) / camera_zoom;
        let width = 2.0 / camera_zoom;
        let gap = 1.0 / camera_zoom;
        let total_height = segment_height * max_hp as f32 + gap * (max_hp - 1) as f32;
        let x = center.x - 26.0;
        let y = if has_health_bar {
            center.y - 8.0 - total_height
        } else {
            center.y - 26.0
        };

        if has_health_bar {
            draw_rectangle(x, y, width, total_height, BLACK);

            let segment = vec2(width, segment_height);
            let foot = vec2(x, y + total_height);
            draw_health_segments(foot, segment, gap, current_hp, max_hp);

            if unit.state == UnitState::Fortified {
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

        if unit.owner == HUMAN {
            assets.art_tileset.draw_unit_movement_indicator(
                vec2(x, y),
                unit.moves_left,
                unit.movement_rate,
                camera_zoom,
            );
        }
    }
}

/// A lone unit has no marks; a stack has one per unit, up to six.
fn stack_marks(units: usize) -> usize {
    if units > 1 { units.min(6) } else { 0 }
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
    fn stacked_units_get_one_mark_each_up_to_six() {
        assert_eq!(stack_marks(1), 0);
        assert_eq!(stack_marks(2), 2);
        assert_eq!(stack_marks(5), 5);
        assert_eq!(stack_marks(40), 6);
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
