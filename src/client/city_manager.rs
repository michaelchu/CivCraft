//! Civ III's City Governor popup, shown over the city screen.

use super::*;
use crate::client::ui::{DARK_INK, centred, sprite};
use crate::sim::GovernorOrders;

/// The popup in progress: nothing changes until its O.
#[derive(Clone, Copy)]
pub(super) struct GovernorDraft {
    pub(super) orders: GovernorOrders,
    /// The row whose list of choices is open.
    pub(super) open: Option<usize>,
}

/// Civ III's own words, from `labels.txt`.
pub(super) struct GovernorWords {
    title: String,
    tabs: [String; 2],
    rows: [String; 7],
    this_city: String,
    within: String,
    no_yes: [String; 2],
}

impl GovernorWords {
    pub(super) fn read(labels: &str) -> Self {
        let lines = super::script_text::labels(labels, "GOVERNOR_WIN");
        let line = |at: usize, ours: &str| lines.get(at).map_or(ours, String::as_str).to_owned();
        let rows = [
            "Manage citizen moods",
            "Emphasize Food",
            "Emphasize Production",
            "Emphasize Commerce",
            "Manage Production",
            "Never build Wonders",
            "Never build Small Wonders",
        ];
        Self {
            title: line(0, "City Governor"),
            tabs: [line(1, "General"), line(2, "Production")],
            rows: std::array::from_fn(|row| line(3 + row, rows[row])),
            this_city: line(28, "This City"),
            within: line(34, "in"),
            no_yes: [line(35, "No"), line(36, "Yes")],
        }
    }
}

/// The popup inside its 1024x768 background.
const PANEL: Rect = Rect::new(172.0, 83.0, 678.0, 621.0);
const ROW: f32 = 30.0;
const CHOICE: f32 = 19.0;
const SELECTED_TAB: Color = Color::new(0.07, 0.42, 0.62, 1.0);
const FADED: Color = Color::new(0.1, 0.08, 0.05, 0.4);
const BOX: Color = Color::new(0.74, 0.72, 0.62, 1.0);
const BOX_EDGE: Color = Color::new(0.45, 0.43, 0.35, 1.0);
const LIST: Color = Color::new(1.0, 0.96, 0.86, 1.0);
const EDGE: Color = Color::new(0.12, 0.33, 0.2, 1.0);
const LIT: Color = Color::new(0.98, 0.76, 0.43, 1.0);

/// The orders a row stands for. The production rows have none yet.
fn order(orders: &mut GovernorOrders, row: usize) -> Option<&mut bool> {
    match row {
        0 => Some(&mut orders.moods),
        1 => Some(&mut orders.food),
        2 => Some(&mut orders.production),
        3 => Some(&mut orders.commerce),
        _ => None,
    }
}

impl Game {
    pub(super) fn draw_city_governor(
        &self,
        assets: &Assets,
        draft: GovernorDraft,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let art = &assets.city_screen;
        let words = &art.governor_words;
        let at = |x: f32, y: f32| origin + vec2(x, y);
        let text = |words: &str, x: f32, y: f32, color: Color| {
            draw_text(words, origin.x + x, origin.y + y, 15.0, color);
        };
        sprite(
            &art.governor_back,
            Rect::new(PANEL.x, PANEL.y, PANEL.w, PANEL.h),
            at(PANEL.x, PANEL.y),
        );
        // The art's own edge is drawn in see-through entries.
        let corner = at(PANEL.x, PANEL.y);
        draw_rectangle_lines(corner.x, corner.y, PANEL.w, PANEL.h, 2.0, EDGE);
        centred(&words.title, at(510.0, 106.0), 24, DARK_INK);
        draw_text(
            &words.tabs[0],
            origin.x + 177.0,
            origin.y + 140.0,
            18.0,
            SELECTED_TAB,
        );
        draw_text(
            &words.tabs[1],
            origin.x + 256.0,
            origin.y + 140.0,
            18.0,
            FADED,
        );
        // Plain, or yellow under the pointer.
        let arrow = |x: f32, y: f32, lit: bool| {
            let column = if lit { 21.0 } else { 1.0 };
            sprite(&art.pulldown, Rect::new(column, 1.0, 19.0, 20.0), at(x, y));
        };
        let dropdown = |x: f32, y: f32, shown: &str, color: Color| {
            let hit = Rect::new(origin.x + x, origin.y + y, 199.0, 22.0);
            draw_rectangle(hit.x, hit.y, hit.w, hit.h, BOX);
            draw_rectangle_lines(hit.x, hit.y, hit.w, hit.h, 1.0, BOX_EDGE);
            centred(shown, at(x + 88.0, y + 16.0), 16, color);
            arrow(x + 179.0, y + 1.0, hit.contains(ui_pointer()));
            hit
        };

        let mut orders = draft.orders;
        for (row, label) in words.rows.iter().enumerate() {
            let y = 175.0 + row as f32 * ROW;
            let value = order(&mut orders, row).map(|value| *value);
            let color = if value.is_some() { DARK_INK } else { FADED };
            text(label, 177.0, y + 13.0, color);
            text(&words.within, 577.0, y + 13.0, color);
            let shown = &words.no_yes[usize::from(value.unwrap_or(false))];
            let hit = dropdown(358.0, y, shown, color);
            // Only this city can be ordered about so far.
            dropdown(618.0, y, &words.this_city, FADED);
            if value.is_some() {
                actions.push((hit, UiAction::GovernorList(Some(row))));
            }
        }
        let check = at(203.0, 656.0);
        sprite(&art.checks, Rect::new(1.0, 1.0, 15.0, 15.0), check);
        text("Default Setting for New Cities", 222.0, 668.0, FADED);
        let panel = Rect::new(origin.x + PANEL.x, origin.y + PANEL.y, PANEL.w, PANEL.h);
        assets.menu.ok_cancel(
            panel,
            UiAction::CloseGovernor(true),
            Some(UiAction::CloseGovernor(false)),
            actions,
        );

        // The open list lies over the rows below it, so it comes last.
        let Some(row) = draft.open else { return };
        let top = 197.0 + row as f32 * ROW;
        // A click anywhere else only puts the list away.
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        actions.push((screen, UiAction::GovernorList(None)));
        for (choice, label) in words.no_yes.iter().enumerate() {
            let y = top + choice as f32 * CHOICE;
            let hit = Rect::new(origin.x + 358.0, origin.y + y, 199.0, CHOICE);
            let lit = hit.contains(ui_pointer());
            draw_rectangle(hit.x, hit.y, hit.w, hit.h, if lit { LIT } else { LIST });
            text(label, 360.0, y + 15.0, DARK_INK);
            let mut changed = draft.orders;
            if let Some(value) = order(&mut changed, row) {
                *value = choice == 1;
                actions.push((hit, UiAction::GovernorChoice(changed)));
            }
        }
    }
}
