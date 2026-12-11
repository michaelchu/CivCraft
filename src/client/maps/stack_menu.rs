//! The map's right-click menu, laid out like Civ III's, and its Terrain Info.

use super::{
    Assets, Color, Game, HUMAN, Rect, UiAction, UnitKind, draw_line, draw_rectangle,
    draw_rectangle_lines, draw_text, measure_cached, screen_height, screen_width, ui_pointer,
};

use super::unit_text::move_points;
use crate::sim::{MovePoints, UnitId};

const MIN_WIDTH: f32 = 200.0;
const ROW: f32 = 20.0;
const RULE: f32 = 9.0;
const PADDING: f32 = 6.0;
const INSET: f32 = 10.0;
const FONT: u16 = 15;

enum Line {
    Rule,
    Text(String),
    Choice(String, Box<UiAction>),
}

impl Line {
    fn choice(label: String, action: UiAction) -> Self {
        Self::Choice(label, Box::new(action))
    }

    fn height(&self) -> f32 {
        match self {
            Self::Rule => RULE,
            Self::Text(_) | Self::Choice(..) => ROW,
        }
    }
}

/// "Activate Worker (0.0.1/1)": attack, defence, then moves left of a turn's.
fn unit_label(
    resting: bool,
    name: &str,
    (attack, defense): (i32, i32),
    moves: MovePoints,
) -> String {
    let verb = if resting { "Wake" } else { "Activate" };
    let left = move_points(moves);
    format!("{verb} {name} ({attack}.{defense}.{left}/{})", moves.full)
}

impl Game {
    pub(in crate::client) fn draw_stack_menu(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(menu) = &self.play.stack_menu else {
            return Vec::new();
        };
        if menu.terrain_info {
            self.draw_tile_info(assets, menu.position, menu.tile);
            return Vec::new();
        }
        draw_menu(menu.position.x, menu.position.y, self.stack_menu_lines())
    }

    fn stack_menu_lines(&self) -> Vec<Line> {
        let Some(menu) = &self.play.stack_menu else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        if self.sim.tile_info_view(menu.tile.0, menu.tile.1).is_some() {
            lines.push(Line::choice(
                "Terrain Info".to_owned(),
                UiAction::ShowTerrainInfo,
            ));
        }
        if let Some(city_id) = menu.city_id {
            lines.push(Line::choice(
                "Show city info".to_owned(),
                UiAction::ShowCityInfo(city_id),
            ));
            if self.sim.can_abandon_city(city_id) {
                lines.push(Line::choice(
                    "Abandon City".to_owned(),
                    UiAction::AbandonCity(city_id),
                ));
            }
        }
        if menu.units.is_empty() {
            return lines;
        }
        lines.push(Line::Rule);

        // A tall stack scrolls, keeping room for the other entries.
        let room = ((screen_height() - 8.0) / ROW) as usize;
        let shown = menu.units.len().min(room.saturating_sub(8).max(1));
        let first = menu.scroll_offset.min(menu.units.len() - shown);
        for &id in menu.units.iter().skip(first).take(shown) {
            let Some(view) = self.sim.unit_context_view_by_id(id) else {
                continue;
            };
            let label = unit_label(
                view.resting,
                view.kind.name(),
                (view.attack, view.defense),
                view.moves,
            );
            let action = if view.resting {
                UiAction::WakeUnit(id)
            } else {
                UiAction::SelectUnit(id)
            };
            lines.push(Line::choice(label, action));
        }
        if shown < menu.units.len() {
            lines.push(Line::Text(format!(
                "Scroll: {}-{} of {}",
                first + 1,
                first + shown,
                menu.units.len()
            )));
        }

        let can_fortify: Vec<UnitId> = menu
            .units
            .iter()
            .copied()
            .filter(|&id| {
                self.sim
                    .unit_context_view_by_id(id)
                    .is_some_and(|view| view.owner == HUMAN && !view.resting)
                    && self
                        .sim
                        .unit_action_view(id)
                        .is_some_and(|view| view.fortify)
            })
            .collect();
        if can_fortify.len() > 1 {
            lines.push(Line::choice(
                format!("  Fortify All ({} units)", can_fortify.len()),
                UiAction::FortifyUnits(can_fortify),
            ));
        }
        if menu.city_id.is_none() && menu.units.len() > 1 {
            lines.push(Line::choice(
                format!("  Select All ({} units)", menu.units.len()),
                UiAction::SelectUnitStack(menu.units.clone()),
            ));
            if let Some(kind) = self
                .play
                .selection
                .unit
                .filter(|id| menu.units.contains(id))
                .and_then(|id| self.sim.unit_kind_view(id))
            {
                let same = menu
                    .units
                    .iter()
                    .copied()
                    .filter(|&id| self.sim.unit_kind_view(id) == Some(kind))
                    .collect();
                lines.push(Line::choice(
                    format!("  Select All {}", Self::plural_unit_label(kind)),
                    UiAction::SelectSameUnitType(same),
                ));
            }
        }
        lines
    }

    fn plural_unit_label(kind: UnitKind) -> String {
        let name = kind.name();
        match kind {
            UnitKind::Cavalry | UnitKind::Infantry | UnitKind::Artillery => {
                format!("{name} units")
            }
            _ if name.ends_with("man") => {
                format!("{}men", name.strip_suffix("man").unwrap())
            }
            _ if name.ends_with('y')
                && !name.ends_with("ey")
                && !name.ends_with("ay")
                && !name.ends_with("oy")
                && !name.ends_with("uy") =>
            {
                format!("{}ies", name.strip_suffix('y').unwrap())
            }
            _ if name.ends_with('s') || name.ends_with('x') => format!("{name}es"),
            _ => format!("{name}s"),
        }
    }
}

fn draw_menu(x: f32, y: f32, lines: Vec<Line>) -> Vec<(Rect, UiAction)> {
    let widest = lines
        .iter()
        .map(|line| match line {
            Line::Rule => 0.0,
            Line::Text(text) | Line::Choice(text, _) => measure_cached(text, FONT).width,
        })
        .fold(0.0, f32::max);
    let width = (widest + INSET * 2.0).max(MIN_WIDTH);
    let height = lines.iter().map(Line::height).sum::<f32>() + PADDING * 2.0;
    let panel = Rect::new(
        x.clamp(4.0, (screen_width() - width - 4.0).max(4.0))
            .floor(),
        y.clamp(4.0, (screen_height() - height - 4.0).max(4.0))
            .floor(),
        width,
        height,
    );
    let ink = Color::from_rgba(35, 28, 18, 255);
    let edge = Color::from_rgba(138, 112, 70, 255);
    draw_rectangle(
        panel.x,
        panel.y,
        panel.w,
        panel.h,
        Color::from_rgba(246, 234, 204, 250),
    );
    draw_rectangle_lines(panel.x, panel.y, panel.w, panel.h, 2.0, edge);

    let mut actions = Vec::new();
    let mut top = panel.y + PADDING;
    for line in lines {
        let row = Rect::new(panel.x + 2.0, top, panel.w - 4.0, line.height());
        top += row.h;
        let text = match line {
            Line::Rule => {
                let middle = row.y + row.h * 0.5;
                draw_line(row.x + 6.0, middle, row.right() - 6.0, middle, 1.0, edge);
                continue;
            }
            Line::Text(text) => text,
            Line::Choice(text, action) => {
                if row.contains(ui_pointer()) {
                    draw_rectangle(
                        row.x,
                        row.y,
                        row.w,
                        row.h,
                        Color::from_rgba(220, 196, 142, 255),
                    );
                }
                actions.push((row, *action));
                text
            }
        };
        draw_text(&text, panel.x + INSET, row.y + 15.0, f32::from(FONT), ink);
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::unit_label;

    #[test]
    fn a_unit_line_says_what_picking_it_does_and_what_it_has_left() {
        let moves = crate::sim::MovePoints {
            left: 6,
            fragments: 6,
            full: 1,
        };
        assert_eq!(
            unit_label(false, "Worker", (0, 0), moves),
            "Activate Worker (0.0.1/1)"
        );
        assert_eq!(
            unit_label(true, "Spearman", (1, 2), moves),
            "Wake Spearman (1.2.1/1)"
        );
    }
}
