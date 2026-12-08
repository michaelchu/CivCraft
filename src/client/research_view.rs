//! Research selection and progress display.

use super::research_art::{ResearchArt, icon_key};
use super::research_tree::{MAX_CARD_ICONS, SCREEN_SIZE};
use super::{
    Building, ClientSimulation, Color, DrawTextureParams, Game, Government, HUMAN, MouseButton,
    RESEARCH_AGES, Rect, Requirement, Tech, Texture2D, UiAction, Vec2, WHITE, clear_background,
    draw_rectangle, draw_rectangle_lines, draw_text, draw_texture, draw_texture_ex,
    is_mouse_button_down, is_mouse_button_pressed, measure_cached, mouse_position, screen_height,
    screen_width, text_in, vec2,
};
use crate::client::ui::{INK, exit_box, speech_bubble};

/// Top-left of the science screen, which never scales with the window.
fn screen_origin() -> Vec2 {
    ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor()
}

/// Which era page and technology the research screen is showing.
#[derive(Default)]
pub(super) struct ResearchScreen {
    pub(super) age: usize,
    pub(super) inspected: Option<crate::rules::Tech>,
}

impl Game {
    pub(super) fn center_research(&mut self) {
        self.research_screen.inspected = None;
        if let Some(progress) = self.sim.research_progress_view(HUMAN) {
            self.focus_research(progress.goal);
        }
    }

    pub(super) fn focus_research(&mut self, tech: Tech) {
        let current = self
            .sim
            .research_progress_view(HUMAN)
            .map_or(tech, |progress| progress.researching);
        self.research_screen.age = self.research_tree.age(focused_research_tech(tech, current));
    }

    pub(super) fn handle_research_mouse(&mut self, buttons: &[(Rect, UiAction)]) {
        if is_mouse_button_pressed(MouseButton::Left) {
            let (x, y) = mouse_position();
            if let Some((_, action)) = buttons.iter().find(|(r, _)| r.contains(vec2(x, y))) {
                self.perform_action(action.clone());
            }
        }
    }

    pub(super) fn draw_research(&self, art: &ResearchArt) -> Vec<(Rect, UiAction)> {
        let Some(progress) = self.sim.research_progress_view(HUMAN) else {
            return Vec::new();
        };
        let goal = progress.goal;
        let current = progress.researching;
        let ancestors = self.research_tree.ancestors(goal);
        let origin = screen_origin();
        let (mx, my) = mouse_position();
        let mouse = vec2(mx, my);
        let age = self.research_screen.age.min(RESEARCH_AGES.len() - 1);
        let mut actions = Vec::new();
        let mut hovered = None;

        clear_background(Color::from_rgba(23, 19, 13, 255));
        draw_texture(&art.screens[age], origin.x, origin.y, WHITE);

        let rate = self.sim.research_rate_view(HUMAN);
        for card in &self.research_tree.cards {
            let tech = card.tech;
            if self.research_tree.age(tech) != age {
                continue;
            }
            let Some(technology) = self.sim.technology_research_view(HUMAN, tech) else {
                continue;
            };
            let mut icons: Vec<&Texture2D> = art.icons.get(&tech.0).into_iter().collect();
            let units = self.sim.civilization_unit_unlocks_view(HUMAN, tech);
            icons.extend(
                units
                    .into_iter()
                    .chain(unlocked_buildings(tech))
                    .filter_map(|name| art.unlocks.get(&icon_key(name))),
            );
            icons.truncate(MAX_CARD_ICONS);
            let (size, rect) = card.fitted(icons.len());
            // The widest card holds five icons in its row.
            let per_row = if size == 3 { 5 } else { 4 };
            let rect = rect.offset(origin);
            // Sprite columns: researched, researching, available, unavailable.
            let state = if technology.known {
                0
            } else if tech == current {
                1
            } else if technology.available {
                2
            } else {
                3
            };
            draw_card_frame(&art.boxes, age, size, state, rect);
            if ancestors.contains(&tech) {
                let thickness = if tech == goal { 4.0 } else { 2.0 };
                let color = Color::from_rgba(179, 38, 30, 255);
                draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, thickness, color);
            }
            let width = rect.w - 14.0;
            let timed = (!technology.known && technology.available).then(|| {
                let banked = if tech == current { progress.points } else { 0 };
                let turns = turns_label(technology.target_cost - banked, rate);
                format!("{} ({turns})", tech.name())
            });
            let name = timed
                .filter(|label| measure_cached(label, 13).width <= width)
                .unwrap_or_else(|| tech.name().to_owned());
            let mut size: u16 = 13;
            while size > 11 && measure_cached(&name, size).width > width {
                size -= 1;
            }
            text_in(
                &name,
                rect.x + 8.0,
                rect.y + 16.0,
                f32::from(size),
                width,
                INK,
            );
            for (index, icon) in icons.iter().enumerate() {
                draw_texture_ex(
                    icon,
                    rect.x + 8.0 + (index % per_row) as f32 * 34.0,
                    rect.y + 23.0 + (index / per_row) as f32 * 36.0,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(32.0, 32.0)),
                        ..Default::default()
                    },
                );
            }
            if tech.optional_for_era() {
                draw_sprite(
                    &art.optional,
                    Rect::new(1.0, 1.0, 26.0, 26.0),
                    vec2(rect.right() - 12.0, rect.y - 10.0),
                );
            }
            if rect.contains(mouse) {
                hovered = Some((tech, technology.target_cost));
            }
            actions.push((rect, UiAction::ResearchGoal(tech)));
        }

        centred(
            "S C I E N C E    A D V I S O R",
            origin + vec2(512.0, 39.0),
            24,
        );
        centred(RESEARCH_AGES[age].0, origin + vec2(512.0, 750.0), 24);

        // The advisor stands in the notch at the top right of the art.
        draw_sprite(
            &art.advisor,
            Rect::new(1.0, age as f32 * 150.0 + 40.0, 149.0, 110.0),
            origin + vec2(860.0, 0.0),
        );
        let advice = if current == Tech::FUTURE && goal == Tech::UNSET {
            "We have learned all we can name.".to_owned()
        } else {
            let turns = turns_label(progress.target_cost - progress.points, rate);
            format!("We are researching {} ({turns}).", current.name())
        };
        let goal_line = (goal != Tech::UNSET && goal != current)
            .then(|| format!("Our goal is {}.", goal.name()));
        let mut sentences = vec![advice.as_str()];
        sentences.extend(goal_line.as_deref());
        let at = origin + vec2(808.0, 103.0);
        speech_bubble(&art.speech, at, 132.0, &sentences, 15.0);

        // Era navigation along the bottom, as on the Civ III screen. Each
        // button has an arrow on its outer side.
        let previous = age.checked_sub(1).map(|index| (index, 224.0, 170.0, 1.0));
        let next = (age + 1 < RESEARCH_AGES.len()).then_some((age + 1, 673.0, 812.0, 46.0));
        for (index, x, arrow_x, arrow_column) in previous.into_iter().chain(next) {
            let button = Rect::new(origin.x + x, origin.y + 727.0, 128.0, 33.0);
            let row = if !button.contains(mouse) {
                1.0
            } else if is_mouse_button_down(MouseButton::Left) {
                69.0
            } else {
                35.0
            };
            draw_sprite(
                &art.button,
                Rect::new(1.0, row, 128.0, 33.0),
                button.point(),
            );
            draw_sprite(
                &art.button,
                Rect::new(arrow_column, 103.0, 44.0, 9.0),
                origin + vec2(arrow_x, 739.0),
            );
            let label = format!("To {}", RESEARCH_AGES[index].0);
            centred(&label, button.center() + vec2(0.0, 5.0), 15);
            actions.push((button, UiAction::ResearchAge(index)));
        }
        exit_box(&art.exit, origin, UiAction::CloseResearch, &mut actions);
        if self
            .sim
            .top_bar_view(HUMAN)
            .is_some_and(|view| view.spaceship_status.is_some())
        {
            super::main_menu::draw_screen_link(
                "Spaceship",
                origin + vec2(780.0, 728.0),
                UiAction::ToggleSpaceship,
                &mut actions,
            );
        }

        if let Some((tech, cost)) = hovered {
            draw_research_tip(tech, cost, mouse, origin);
        }
        actions
    }
}

fn draw_sprite(texture: &Texture2D, source: Rect, at: Vec2) {
    draw_texture_ex(
        texture,
        at.x,
        at.y,
        WHITE,
        DrawTextureParams {
            source: Some(source),
            ..Default::default()
        },
    );
}

fn centred(text: &str, at: Vec2, size: u16) {
    let width = measure_cached(text, size).width;
    draw_text(text, at.x - width * 0.5, at.y, f32::from(size), INK);
}

/// Requirements, cost and unlocks for the card under the pointer.
fn draw_research_tip(tech: Tech, cost: i32, mouse: Vec2, origin: Vec2) {
    let requirements = if tech == Tech::FUTURE {
        "Requires all 82 Civ III advances".to_owned()
    } else if let Some(era) = tech.era_gate() {
        format!("Opens after all required {} advances are known", era.name())
    } else if tech.prerequisites().is_empty() {
        "No prerequisites".to_owned()
    } else {
        let names: Vec<_> = tech.prerequisites().iter().map(|req| req.name()).collect();
        format!("Requires {}", names.join(" + "))
    };
    let mut lines = vec![format!("{}  ·  {cost} bulbs", tech.name()), requirements];
    if tech.optional_for_era() {
        lines.push("Not required to advance an era".to_owned());
    }
    lines.extend(wrap(&research_unlock_detail(tech), 15, 330.0));
    let size = vec2(350.0, lines.len() as f32 * 16.0 + 14.0);
    let at = (mouse + vec2(14.0, 18.0)).min(origin + SCREEN_SIZE - size);
    draw_rectangle(
        at.x,
        at.y,
        size.x,
        size.y,
        Color::from_rgba(247, 240, 214, 250),
    );
    draw_rectangle_lines(at.x, at.y, size.x, size.y, 2.0, INK);
    for (index, line) in lines.iter().enumerate() {
        text_in(
            line,
            at.x + 10.0,
            at.y + 18.0 + index as f32 * 16.0,
            15.0,
            330.0,
            INK,
        );
    }
}

fn unlocked_buildings(tech: Tech) -> impl Iterator<Item = &'static str> {
    Building::all().filter_map(move |building| {
        let data = building.data();
        data.requirements
            .contains(&(Requirement::Tech(tech.0), true))
            .then_some(data.name)
    })
}

/// Whole turns to collect `bulbs` at `rate`, or dashes with no income.
fn turns_label(bulbs: i32, rate: i32) -> String {
    if rate <= 0 {
        return "-- turns".to_owned();
    }
    match (bulbs.max(1) + rate - 1) / rate {
        1 => "1 turn".to_owned(),
        turns => format!("{turns} turns"),
    }
}

/// Left, top, width and height of each size's art within its cell, per era.
const CARD_SPRITES: [[[f32; 4]; 4]; 4] = [
    [
        [2.0, 8.0, 98.0, 64.0],
        [0.0, 4.0, 159.0, 70.0],
        [0.0, 3.0, 161.0, 101.0],
        [0.0, 4.0, 187.0, 70.0],
    ],
    [
        [2.0, 8.0, 98.0, 64.0],
        [0.0, 5.0, 159.0, 70.0],
        [0.0, 6.0, 160.0, 100.0],
        [0.0, 6.0, 187.0, 70.0],
    ],
    [
        [2.0, 6.0, 104.0, 67.0],
        [2.0, 2.0, 158.0, 75.0],
        [1.0, 4.0, 159.0, 101.0],
        [0.0, 3.0, 187.0, 72.0],
    ],
    [
        [0.0, 6.0, 106.0, 69.0],
        [0.0, 4.0, 163.0, 75.0],
        [0.0, 3.0, 163.0, 103.0],
        [0.0, 4.0, 187.0, 72.0],
    ],
];

/// One frame from `techboxes.pcx`: eras are stacked, sizes are rows within an
/// era and research states are columns.
fn draw_card_frame(boxes: &Texture2D, era: usize, size: usize, state: usize, rect: Rect) {
    let [left, top, width, height] = CARD_SPRITES[era][size];
    let row = [1.0, 84.0, 167.0, 274.0][size];
    let source = Rect::new(
        state as f32 * 189.0 + 1.0 + left,
        era as f32 * 356.0 + row + top,
        width,
        height,
    );
    let corner = (rect.center() - source.size() * 0.5).floor();
    draw_texture_ex(
        boxes,
        corner.x,
        corner.y,
        WHITE,
        DrawTextureParams {
            source: Some(source),
            ..Default::default()
        },
    );
}

/// Greedy word wrap.
fn wrap(text: &str, size: u16, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if measure_cached(&format!("{line} {word}"), size).width <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn focused_research_tech(goal: Tech, current: Tech) -> Tech {
    if goal == Tech::UNSET { current } else { goal }
}

fn research_unlock_detail(tech: Tech) -> String {
    let mut unlocks = ClientSimulation::research_unit_unlocks(tech);
    unlocks.extend(unlocked_buildings(tech));
    unlocks.extend(
        Government::targets()
            .iter()
            .copied()
            .filter(|government| government.requirement() == Some(tech))
            .map(|government| government.name()),
    );
    let art = match tech {
        Tech::STEAM_POWER => Some("Industrial"),
        Tech::MOTORIZED_TRANSPORTATION => Some("Electric Age"),
        Tech::ROCKETRY => Some("Modern"),
        Tech::SUPERCONDUCTOR => Some("Postmodern"),
        _ => None,
    };
    let mut detail = if unlocks.is_empty() {
        String::new()
    } else {
        format!("Unlocks: {}", unlocks.join(", "))
    };
    let faiths = ClientSimulation::religion_research_unlocks(tech);
    if !faiths.is_empty() {
        if !detail.is_empty() {
            detail.push_str(" · ");
        }
        detail.push_str(&format!("Founding: {}", faiths.join(", ")));
    }
    if let Some(age) = art {
        if !detail.is_empty() {
            detail.push_str(" · ");
        }
        detail.push_str(&format!("City art: {age}"));
    }
    if detail.is_empty() {
        "No direct unit or building unlock in CivCraft.".to_owned()
    } else {
        detail
    }
}

#[cfg(test)]
mod tests {
    use super::super::ResearchTree;
    use super::*;
    use crate::rules::TechEra;

    #[test]
    fn cleared_goal_focuses_current_research_without_a_phantom_future_branch() {
        let tree = ResearchTree::new();
        let focus = focused_research_tech(Tech::UNSET, Tech::BRONZE_WORKING);
        assert_eq!(focus, Tech::BRONZE_WORKING);
        assert!(tree.card(focus).is_some());
        assert!(tree.ancestors(Tech::UNSET).is_empty());
        assert!(tree.card(Tech::UNSET).is_none());
        assert_eq!(
            focused_research_tech(Tech::FUTURE, Tech::BRONZE_WORKING),
            Tech::FUTURE
        );
    }

    #[test]
    fn research_tree_goal_branch_includes_critical_advances_from_earlier_eras() {
        let tree = ResearchTree::new();
        let branch = tree.ancestors(Tech::COMPUTERS);

        let critical: Vec<_> = Tech::all()
            .filter(|tech| tech.era() < TechEra::Modern && tech.is_required_for_era())
            .collect();
        assert!(
            !critical.is_empty(),
            "fixture must exercise earlier-era requirements"
        );
        for tech in critical {
            assert!(branch.contains(&tech), "missing critical advance {tech:?}");
        }
        assert!(branch.contains(&Tech::COMPUTERS));
    }

    #[test]
    fn research_details_include_new_units_and_buildings_together() {
        let feudalism = Tech::all().find(|tech| tech.name() == "Feudalism").unwrap();
        let detail = research_unlock_detail(feudalism);
        assert!(detail.contains("Pikeman") && detail.contains("Sun Tzu"));
        assert!(
            research_unlock_detail(Tech::ADVANCED_FLIGHT).contains("Helicopter")
                && research_unlock_detail(Tech::ADVANCED_FLIGHT).contains("Paratrooper")
        );
        let detail = research_unlock_detail(Tech::ROCKETRY);
        assert!(detail.contains("Cruise Missile") && detail.contains("City art: Modern"));
    }
}
