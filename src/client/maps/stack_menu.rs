//! The map's right-click menu, laid out like Civ III's, and its Terrain Info.

use super::list_state::{last_first_row, step_scroll, visible_page};
use super::{
    Assets, CityManagerView, Color, Game, HUMAN, Rect, StackMenu, UiAction, UnitKind, Vec2,
    draw_line, draw_rectangle, draw_rectangle_lines, draw_text, draw_triangle, get_time,
    measure_cached, mouse_wheel, screen_height, screen_width, ui_pointer, vec2,
};

use super::unit_text::move_points;
use crate::sim::{BuildChoice, BuildSection, MovePoints, UnitActivity, UnitContextView, UnitId};

const MIN_WIDTH: f32 = 200.0;
const ROW: f32 = 20.0;
const RULE: f32 = 9.0;
const PADDING: f32 = 6.0;
const INSET: f32 = 10.0;
const FONT: u16 = 15;
/// Between a build's name and its turns.
const GAP: f32 = 24.0;
/// Seconds on another entry before the submenu closes: long enough for the
/// pointer to cross entries on a slanted way into the submenu.
const CLOSE_DELAY: f64 = 0.2;
/// Left clear of the screen's edges.
const MARGIN: f32 = 4.0;

enum Line {
    Rule,
    Text(String),
    Disabled(String),
    Choice(String, Box<UiAction>),
    /// Change production, which opens the submenu; greyed when it cannot.
    Submenu {
        enabled: bool,
        open: bool,
    },
    /// Something to build, its turns, and whether it is the current build.
    Build {
        name: &'static str,
        turns: String,
        current: bool,
        action: Box<UiAction>,
    },
}

const SUBMENU: &str = "Change production";

impl Line {
    fn choice(label: String, action: UiAction) -> Self {
        Self::Choice(label, Box::new(action))
    }

    fn height(&self) -> f32 {
        match self {
            Self::Rule => RULE,
            _ => ROW,
        }
    }

    fn width(&self) -> f32 {
        let wide = |text: &str| measure_cached(text, FONT).width;
        match self {
            Self::Rule => 0.0,
            Self::Text(text) | Self::Disabled(text) | Self::Choice(text, _) => wide(text),
            Self::Submenu { .. } => wide(SUBMENU) + GAP,
            Self::Build { name, turns, .. } => wide(name) + GAP + wide(turns),
        }
    }
}

/// Whether a human unit in the stack menu can be woken or activated (`0x4f14e0`).
fn unit_activatable(view: &UnitContextView) -> bool {
    (view.moves_left > 0 || view.resting) && !matches!(view.activity, UnitActivity::Aboard { .. })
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
        let lines = self.stack_menu_lines();
        let panel = menu_panel(menu.position, &lines);
        let builds = self.build_menu(menu, panel, &lines);
        let mut actions = draw_menu(panel, lines);
        if let Some((panel, lines)) = builds {
            actions.extend(draw_menu(panel, lines));
        }
        actions
    }

    /// The open Change production submenu: where it goes and what it lists.
    fn build_menu(
        &self,
        menu: &StackMenu,
        parent: Rect,
        parent_lines: &[Line],
    ) -> Option<(Rect, Vec<Line>)> {
        let first = menu.builds?;
        let city = self.sim.city_manager_view(menu.city_id?)?;
        let choices = switchable(&city);
        if choices.is_empty() {
            return None;
        }
        let above: f32 = parent_lines
            .iter()
            .take_while(|line| !matches!(line, Line::Submenu { .. }))
            .map(Line::height)
            .sum();
        // Measured over every choice, so that scrolling keeps the width.
        let width = panel_size(&build_lines(&city, &choices, 0, choices.len())).x;
        let lines = build_lines(&city, &choices, first, build_rows(choices.len()));
        let size = vec2(width, panel_size(&lines).y);
        let screen = vec2(screen_width(), screen_height());
        Some((submenu_rect(parent, parent.y + above, size, screen), lines))
    }

    /// Pointing at Change production opens its submenu; resting on another
    /// entry of the main menu closes it.
    pub(in crate::client) fn hover_build_menu(
        &mut self,
        mouse: Vec2,
        buttons: &[(Rect, UiAction)],
    ) {
        let Some(menu) = &self.play.stack_menu else {
            return;
        };
        let pointed = Self::ui_action_at(mouse, buttons);
        let opening = matches!(pointed, Some(UiAction::OpenBuildMenu));
        // The submenu overlaps the main menu's edge, and its entries win there.
        let away = !opening
            && !matches!(pointed, Some(UiAction::ChangeProduction(..)))
            && menu.builds.is_some()
            && menu_panel(menu.position, &self.stack_menu_lines()).contains(mouse);
        let now = get_time();
        if let Some(menu) = &mut self.play.stack_menu
            && away_too_long(&mut menu.left_builds, away, now)
        {
            menu.builds = None;
        }
        if opening {
            self.perform_action(UiAction::OpenBuildMenu);
        }
    }

    /// The mouse wheel over the open submenu scrolls it. Returns true when
    /// the pointer is there.
    pub(in crate::client) fn scroll_build_menu(&mut self) -> bool {
        let Some(menu) = &self.play.stack_menu else {
            return false;
        };
        if menu.builds.is_none() || menu.terrain_info {
            return false;
        }
        let lines = self.stack_menu_lines();
        let parent = menu_panel(menu.position, &lines);
        let over = self
            .build_menu(menu, parent, &lines)
            .is_some_and(|(panel, _)| panel.contains(ui_pointer()));
        if !over {
            return false;
        }
        let (_, wheel) = mouse_wheel();
        let count = menu
            .city_id
            .and_then(|id| self.sim.city_manager_view(id))
            .map_or(0, |city| switchable(&city).len());
        let last = last_first_row(count, build_rows(count));
        if wheel != 0.0
            && let Some(first) = self
                .play
                .stack_menu
                .as_mut()
                .and_then(|menu| menu.builds.as_mut())
        {
            step_scroll(first, wheel > 0.0, last);
        }
        true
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
            if let Some(city) = self.sim.city_manager_view(city_id) {
                let enabled = !switchable(&city).is_empty();
                let open = enabled && menu.builds.is_some();
                lines.push(Line::Submenu { enabled, open });
            }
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
            if view.owner == HUMAN {
                let label = unit_label(
                    view.resting,
                    view.name,
                    (view.attack, view.defense),
                    view.moves,
                );
                if unit_activatable(&view) {
                    let action = if view.resting {
                        UiAction::WakeUnit(id)
                    } else {
                        UiAction::SelectUnit(id)
                    };
                    lines.push(Line::choice(label, action));
                } else {
                    lines.push(Line::Disabled(label));
                }
            } else {
                lines.push(Line::Text(format!(
                    "{} {} ({}.{}.{})",
                    view.rank, view.name, view.attack, view.defense, view.moves.full
                )));
            }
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
        let human_units: Vec<UnitId> = menu
            .units
            .iter()
            .copied()
            .filter(|&id| {
                self.sim
                    .unit_context_view_by_id(id)
                    .is_some_and(|view| view.owner == HUMAN)
            })
            .collect();
        if menu.city_id.is_none() && human_units.len() > 1 {
            lines.push(Line::choice(
                format!("  Select All ({} units)", human_units.len()),
                UiAction::SelectUnitStack(human_units.clone()),
            ));
            if let Some(kind) = self
                .play
                .selection
                .active_unit()
                .filter(|id| human_units.contains(id))
                .and_then(|id| self.sim.unit_kind_view(id))
            {
                let same = human_units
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

/// Whether the pointer has been `away` for the whole delay; coming back
/// before then starts the wait afresh.
fn away_too_long(since: &mut Option<f64>, away: bool, now: f64) -> bool {
    if !away {
        *since = None;
        return false;
    }
    now - *since.get_or_insert(now) >= CLOSE_DELAY
}

/// What the city can switch to now.
fn switchable(city: &CityManagerView) -> Vec<BuildChoice> {
    let mut choices = city.build_choices();
    choices.retain(|choice| choice.can_change);
    choices
}

/// How many of `count` builds fit on the screen, keeping room for the rules
/// between sections and, when they do not all fit, the line that says so.
fn build_rows(count: usize) -> usize {
    rows_in(screen_height(), count)
}

fn rows_in(height: f32, count: usize) -> usize {
    let room = ((height - (MARGIN + PADDING) * 2.0 - RULE * 3.0) / ROW) as usize;
    if count <= room {
        count
    } else {
        room.saturating_sub(1).max(1)
    }
}

/// The submenu's lines for the page of `rows` choices from `first`, with a
/// rule between sections.
fn build_lines(
    city: &CityManagerView,
    choices: &[BuildChoice],
    first: usize,
    rows: usize,
) -> Vec<Line> {
    let (first, page) = visible_page(choices, first, rows);
    let mut lines = Vec::new();
    let mut section = None;
    for (_, choice) in page {
        if section.is_some_and(|last| last != choice.section) {
            lines.push(Line::Rule);
        }
        section = Some(choice.section);
        let turns = if choice.section == BuildSection::Wealth {
            String::new()
        } else {
            let (stored, rate) = city.progress_on(choice.production);
            turns_left(choice.cost - stored, rate)
        };
        lines.push(Line::Build {
            name: choice.name,
            turns,
            current: choice.name == city.production_name,
            action: Box::new(UiAction::ChangeProduction(city.id, choice.production)),
        });
    }
    if rows < choices.len() {
        lines.push(Line::Text(format!(
            "Scroll: {}-{} of {}",
            first + 1,
            first + rows,
            choices.len()
        )));
    }
    lines
}

fn turns_left(missing: i32, rate: i32) -> String {
    if rate <= 0 {
        return "-- turns".to_owned();
    }
    match (missing.max(1) + rate - 1) / rate {
        1 => "1 turn".to_owned(),
        turns => format!("{turns} turns"),
    }
}

fn panel_size(lines: &[Line]) -> Vec2 {
    let widest = lines.iter().map(Line::width).fold(0.0, f32::max);
    vec2(
        (widest + INSET * 2.0).max(MIN_WIDTH),
        lines.iter().map(Line::height).sum::<f32>() + PADDING * 2.0,
    )
}

fn menu_panel(at: Vec2, lines: &[Line]) -> Rect {
    let size = panel_size(lines);
    on_screen(at, size, vec2(screen_width(), screen_height()))
}

/// A panel at `at`, moved as little as keeps it on the screen.
fn on_screen(at: Vec2, size: Vec2, screen: Vec2) -> Rect {
    let fit = |at: f32, size: f32, screen: f32| {
        at.clamp(MARGIN, (screen - size - MARGIN).max(MARGIN))
            .floor()
    };
    Rect::new(
        fit(at.x, size.x, screen.x),
        fit(at.y, size.y, screen.y),
        size.x,
        size.y,
    )
}

/// The submenu beside its entry: on the right, or on the left when the right
/// has no room.
fn submenu_rect(parent: Rect, entry_top: f32, size: Vec2, screen: Vec2) -> Rect {
    let right = parent.right() - 2.0;
    let x = if right + size.x + MARGIN <= screen.x {
        right
    } else {
        parent.x - size.x + 2.0
    };
    on_screen(vec2(x, entry_top), size, screen)
}

fn draw_menu(panel: Rect, lines: Vec<Line>) -> Vec<(Rect, UiAction)> {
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
        let highlight = |on: bool| {
            if on {
                let wash = Color::from_rgba(220, 196, 142, 255);
                draw_rectangle(row.x, row.y, row.w, row.h, wash);
            }
        };
        let hovered = row.contains(ui_pointer());
        let baseline = row.y + 15.0;
        let write = |text: &str, x: f32, color: Color| {
            draw_text(text, x, baseline, f32::from(FONT), color);
        };
        let left = panel.x + INSET;
        match line {
            Line::Rule => {
                let middle = row.y + row.h * 0.5;
                draw_line(row.x + 6.0, middle, row.right() - 6.0, middle, 1.0, edge);
            }
            Line::Text(text) => write(&text, left, ink),
            Line::Disabled(text) => write(&text, left, edge),
            Line::Choice(text, action) => {
                highlight(hovered);
                write(&text, left, ink);
                actions.push((row, *action));
            }
            Line::Submenu { enabled, open } => {
                highlight(enabled && (hovered || open));
                let color = if enabled { ink } else { edge };
                write(SUBMENU, left, color);
                let tip = vec2(panel.right() - INSET, row.y + row.h * 0.5);
                draw_triangle(tip + vec2(-6.0, -5.0), tip + vec2(-6.0, 5.0), tip, color);
                if enabled {
                    actions.push((row, UiAction::OpenBuildMenu));
                }
            }
            Line::Build {
                name,
                turns,
                current,
                action,
            } => {
                highlight(hovered);
                if current {
                    // A bar down the side marks what is being built.
                    draw_rectangle(row.x + 2.0, row.y + 3.0, 3.0, row.h - 6.0, ink);
                }
                write(name, left, ink);
                let width = measure_cached(&turns, FONT).width;
                write(&turns, panel.right() - INSET - width, ink);
                actions.push((row, *action));
            }
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::{
        CLOSE_DELAY, MARGIN, Rect, away_too_long, rows_in, submenu_rect, turns_left, unit_label,
        vec2,
    };

    #[test]
    fn the_submenu_opens_right_and_turns_left_at_the_edge() {
        let screen = vec2(1376.0, 774.0);
        let size = vec2(220.0, 300.0);
        let parent = Rect::new(100.0, 50.0, 200.0, 100.0);
        let right = submenu_rect(parent, 90.0, size, screen);
        assert_eq!((right.x, right.y), (298.0, 90.0));

        let parent = Rect::new(1172.0, 700.0, 200.0, 70.0);
        let left = submenu_rect(parent, 740.0, size, screen);
        assert_eq!(left.right(), parent.x + 2.0);
        assert_eq!(left.bottom(), screen.y - MARGIN);
    }

    #[test]
    fn the_submenu_closes_on_another_entry_but_not_when_only_crossing_it() {
        let mut since = None;
        assert!(!away_too_long(&mut since, true, 10.0));
        assert!(!away_too_long(&mut since, true, 10.0 + CLOSE_DELAY / 2.0));
        // Reaching the submenu in time keeps it open.
        assert!(!away_too_long(&mut since, false, 10.0 + CLOSE_DELAY));
        assert!(!away_too_long(&mut since, true, 20.0));
        assert!(away_too_long(&mut since, true, 20.0 + CLOSE_DELAY * 1.5));
    }

    #[test]
    fn a_long_build_list_is_paged_and_a_short_one_is_not() {
        assert_eq!(rows_in(774.0, 20), 20);
        let rows = rows_in(774.0, 80);
        assert!((30..40).contains(&rows), "{rows}");
        assert_eq!(rows_in(0.0, 80), 1);
    }

    #[test]
    fn turns_round_up_and_need_shields_coming_in() {
        assert_eq!(turns_left(10, 3), "4 turns");
        assert_eq!(turns_left(-5, 3), "1 turn");
        assert_eq!(turns_left(10, 0), "-- turns");
    }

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

    #[test]
    fn non_activatable_units_are_disabled_in_stack_menu() {
        use crate::sim::{
            HUMAN, MovePoints, UnitActivity, UnitContextView, UnitDress, UnitKind, UnitState,
        };
        let base = || UnitContextView {
            kind: UnitKind::Warrior,
            name: "Warrior",
            owner: HUMAN,
            dress: UnitDress {
                era: 0,
                look: Default::default(),
            },
            hp: 3,
            max_hp: 3,
            terrain_name: "Grassland",
            activity: UnitActivity::Standing(UnitState::Idle),
            air: None,
            moves_left: 3,
            rank: "Regular",
            attack: 1,
            defense: 1,
            moves: MovePoints {
                left: 3,
                fragments: 3,
                full: 1,
            },
            can_march: true,
            resting: false,
        };

        assert!(super::unit_activatable(&base()));

        let mut spent = base();
        spent.moves_left = 0;
        assert!(!super::unit_activatable(&spent));

        let mut resting_spent = spent.clone();
        resting_spent.resting = true;
        assert!(super::unit_activatable(&resting_spent));

        let mut aboard = base();
        aboard.activity = UnitActivity::Aboard {
            carrier: Some(UnitKind::Galley),
        };
        assert!(!super::unit_activatable(&aboard));
    }
}
