//! Civ III's City Governor popup, shown over the city screen.

use super::{
    Assets, Color, Game, Rect, UiAction, Vec2, draw_rectangle, draw_rectangle_lines, draw_text,
    screen_height, screen_width, ui_pointer, vec2,
};
use crate::client::ui::{DARK_INK, centred, sprite, wrap};
use crate::sim::{
    Frequency, GeneralOrder, GovernorScopes, GovernorSetting, GovernorSheet, ProductionKind, Scope,
};

/// The popup's rows, page by page, as Civ III lays them out: the General
/// orders, then one row per kind of production.
fn page_rows(production_page: bool) -> Vec<GovernorSetting> {
    if production_page {
        ProductionKind::ALL
            .into_iter()
            .map(GovernorSetting::Produce)
            .collect()
    } else {
        GeneralOrder::ALL
            .into_iter()
            .map(GovernorSetting::General)
            .collect()
    }
}

/// A row's place in the popup, counted across both pages: the line its label
/// follows in `labels.txt`.
fn popup_row(setting: GovernorSetting) -> usize {
    match setting {
        GovernorSetting::General(order) => order as usize,
        GovernorSetting::Produce(kind) => GeneralOrder::ALL.len() + kind as usize,
    }
}

const ROWS: usize = GeneralOrder::ALL.len() + ProductionKind::ALL.len();

/// The list entry a setting shows: No or Yes, or Never, Sometimes or Often.
fn choice_of(sheet: &GovernorSheet, setting: GovernorSetting) -> usize {
    match setting {
        GovernorSetting::General(order) => usize::from(sheet.order(order)),
        GovernorSetting::Produce(kind) => sheet.frequency(kind) as usize,
    }
}

fn choose(sheet: &mut GovernorSheet, setting: GovernorSetting, choice: usize) {
    match setting {
        GovernorSetting::General(order) => sheet.set_order(order, choice != 0),
        GovernorSetting::Produce(kind) => {
            sheet.set_frequency(kind, Frequency::ALL[choice.min(Frequency::ALL.len() - 1)]);
        }
    }
}

/// The popup in progress: nothing changes until its O.
#[derive(Clone, Copy)]
pub(crate) struct GovernorDraft {
    pub(in crate::client) values: GovernorSheet,
    pub(in crate::client) scopes: GovernorScopes,
    pub(in crate::client) default_for_new: bool,
    pub(in crate::client) production_page: bool,
    /// The row whose list is open, and whether it is its list of cities.
    pub(in crate::client) open: Option<(GovernorSetting, bool)>,
}

impl GovernorDraft {
    pub(in crate::client) fn new(values: GovernorSheet) -> Self {
        Self {
            values,
            scopes: GovernorScopes::default(),
            default_for_new: false,
            production_page: false,
            open: None,
        }
    }
}

const SCOPES: [Scope; 3] = [Scope::City, Scope::All, Scope::Continent];

/// Civ III's own words, from `labels.txt`.
pub(in crate::client) struct GovernorWords {
    title: String,
    tabs: [String; 2],
    rows: [String; ROWS],
    priorities: [String; 3],
    scopes: [String; 3],
    within: String,
    no_yes: [String; 2],
}

impl GovernorWords {
    pub(in crate::client) fn read(labels: &str) -> Self {
        let lines = super::script_text::labels(labels, "GOVERNOR_WIN");
        let line = |at: usize, ours: &str| lines.get(at).map_or(ours, String::as_str).to_owned();
        let general = [
            "Manage citizen moods",
            "Emphasize Food",
            "Emphasize Production",
            "Emphasize Commerce",
            "Manage Production",
            "Never build Wonders",
            "Never build Small Wonders",
        ];
        let kinds: [&str; ProductionKind::ALL.len()] = [
            "Offensive Ground Units",
            "Defensive Ground Units",
            "Artillery",
            "Settlers",
            "Workers",
            "Naval Units",
            "Air Units",
            "Growth",
            "Production",
            "Happiness",
            "Science",
            "Wealth",
            "Trade",
            "Exploration",
            "Culture",
        ];
        Self {
            title: line(0, "City Governor"),
            tabs: [line(1, "General"), line(2, "Production")],
            rows: std::array::from_fn(|row| match general.get(row) {
                Some(ours) => line(3 + row, ours),
                None => line(
                    3 + row,
                    &format!("Produce {}", kinds[row - GeneralOrder::ALL.len()]),
                ),
            }),
            priorities: [line(25, "Never"), line(26, "Sometimes"), line(27, "Often")],
            scopes: [
                line(28, "This City"),
                line(29, "All Cities"),
                line(30, "Continental Cities"),
            ],
            within: line(34, "in"),
            no_yes: [line(35, "No"), line(36, "Yes")],
        }
    }

    /// What a row can be set to.
    fn choices(&self, setting: GovernorSetting) -> &[String] {
        match setting {
            GovernorSetting::General(_) => &self.no_yes,
            GovernorSetting::Produce(_) => &self.priorities,
        }
    }
}

/// The popup inside its 1024x768 background.
const PANEL: Rect = Rect::new(172.0, 83.0, 678.0, 621.0);
const ROW: f32 = 30.0;
const CHOICE: f32 = 19.0;
const SELECTED_TAB: Color = Color::new(0.07, 0.42, 0.62, 1.0);
const BOX: Color = Color::new(0.74, 0.72, 0.62, 1.0);
const BOX_EDGE: Color = Color::new(0.45, 0.43, 0.35, 1.0);
const LIST: Color = Color::new(1.0, 0.96, 0.86, 1.0);
const EDGE: Color = Color::new(0.12, 0.33, 0.2, 1.0);
const LIT: Color = Color::new(0.98, 0.76, 0.43, 1.0);

impl Game {
    pub(in crate::client) fn draw_city_governor(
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
        for (page, (label, x)) in words.tabs.iter().zip([177.0, 256.0]).enumerate() {
            let shown = usize::from(draft.production_page) == page;
            let color = if shown { SELECTED_TAB } else { DARK_INK };
            draw_text(label, origin.x + x, origin.y + 140.0, 18.0, color);
            let hit = Rect::new(origin.x + x, origin.y + 124.0, 76.0, 20.0);
            actions.push((hit, UiAction::GovernorTab(page == 1)));
        }
        // Plain, or yellow under the pointer.
        let arrow = |x: f32, y: f32, lit: bool| {
            let column = if lit { 21.0 } else { 1.0 };
            sprite(&art.pulldown, Rect::new(column, 1.0, 19.0, 20.0), at(x, y));
        };
        let dropdown = |x: f32, y: f32, shown: &str| {
            let hit = Rect::new(origin.x + x, origin.y + y, 199.0, 22.0);
            draw_rectangle(hit.x, hit.y, hit.w, hit.h, BOX);
            draw_rectangle_lines(hit.x, hit.y, hit.w, hit.h, 1.0, BOX_EDGE);
            centred(shown, at(x + 88.0, y + 16.0), 16, DARK_INK);
            arrow(x + 179.0, y + 1.0, hit.contains(ui_pointer()));
            hit
        };

        let rows = page_rows(draft.production_page);
        for (place, &row) in rows.iter().enumerate() {
            let y = 175.0 + place as f32 * ROW;
            // A long label takes a second line, as in Civ III.
            for (line, label) in wrap(&words.rows[popup_row(row)], 15, 180.0)
                .iter()
                .enumerate()
            {
                text(label, 177.0, y + 13.0 + line as f32 * 13.0, DARK_INK);
            }
            text(&words.within, 577.0, y + 13.0, DARK_INK);
            let choice = &words.choices(row)[choice_of(&draft.values, row)];
            let value = dropdown(358.0, y, choice);
            actions.push((value, UiAction::GovernorList(Some((row, false)))));
            let scope = &words.scopes[draft.scopes[row] as usize];
            let cities = dropdown(618.0, y, scope);
            actions.push((cities, UiAction::GovernorList(Some((row, true)))));
        }
        let check = at(203.0, 656.0);
        let ticked = if draft.default_for_new { 33.0 } else { 1.0 };
        sprite(&art.checks, Rect::new(ticked, 1.0, 15.0, 15.0), check);
        text("Default Setting for New Cities", 222.0, 668.0, DARK_INK);
        actions.push((
            Rect::new(check.x, check.y, 230.0, 16.0),
            UiAction::GovernorDefault,
        ));
        let panel = Rect::new(origin.x + PANEL.x, origin.y + PANEL.y, PANEL.w, PANEL.h);
        assets.menu.ok_cancel(
            panel,
            UiAction::CloseGovernor(true),
            Some(UiAction::CloseGovernor(false)),
            actions,
        );

        // The open list lies over the rows below it, so it comes last.
        let Some((row, cities)) = draft.open else {
            return;
        };
        let Some(place) = rows.iter().position(|&shown| shown == row) else {
            return;
        };
        let top = 197.0 + place as f32 * ROW;
        let x = if cities { 618.0 } else { 358.0 };
        // A click anywhere else only puts the list away.
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        actions.push((screen, UiAction::GovernorList(None)));
        let labels = if cities {
            &words.scopes[..]
        } else {
            words.choices(row)
        };
        for (choice, label) in labels.iter().enumerate() {
            let y = top + choice as f32 * CHOICE;
            let hit = Rect::new(origin.x + x, origin.y + y, 199.0, CHOICE);
            let lit = hit.contains(ui_pointer());
            draw_rectangle(hit.x, hit.y, hit.w, hit.h, if lit { LIT } else { LIST });
            text(label, x + 2.0, y + 15.0, DARK_INK);
            let mut changed = draft;
            changed.open = None;
            if cities {
                changed.scopes[row] = SCOPES[choice];
            } else {
                choose(&mut changed.values, row, choice);
            }
            actions.push((hit, UiAction::GovernorChoice(Box::new(changed))));
        }
    }
}
