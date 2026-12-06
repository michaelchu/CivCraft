//! Research selection and progress display.

use super::research_art::ResearchArt;
use super::research_tree::SCREEN_SIZE;
use super::*;

/// Top-left of the science screen, which never scales with the window.
fn screen_origin() -> Vec2 {
    ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor()
}

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);

impl Game {
    pub(super) fn center_research(&mut self) {
        self.research_inspected = None;
        if let Some(progress) = self.sim.research_progress_view(HUMAN) {
            self.focus_research(progress.goal);
        }
    }

    pub(super) fn focus_research(&mut self, tech: Tech) {
        let current = self
            .sim
            .research_progress_view(HUMAN)
            .map_or(tech, |progress| progress.researching);
        self.research_age = self.research_tree.age(focused_research_tech(tech, current));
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
        let age = self.research_age.min(RESEARCH_AGES.len() - 1);
        let mut actions = Vec::new();
        let mut hovered = None;

        clear_background(Color::from_rgba(23, 19, 13, 255));
        draw_texture(&art.screens[age], origin.x, origin.y, WHITE);

        for card in &self.research_tree.cards {
            let tech = card.tech;
            if self.research_tree.age(tech) != age {
                continue;
            }
            let Some(technology) = self.sim.technology_research_view(HUMAN, tech) else {
                continue;
            };
            let rect = card.rect.offset(origin);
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
            draw_card_frame(&art.boxes, age, card.size, state, rect);
            if ancestors.contains(&tech) {
                let thickness = if tech == goal { 4.0 } else { 2.0 };
                let color = Color::from_rgba(179, 38, 30, 255);
                draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, thickness, color);
            }
            let mut y = rect.y + 18.0;
            for line in wrap(tech.name(), 15.0, rect.w - 14.0) {
                text_in(&line, rect.x + 8.0, y, 15.0, rect.w - 14.0, INK);
                y += 13.0;
            }
            if let Some(icon) = art.icons.get(&tech.0) {
                draw_texture(icon, rect.x + 8.0, rect.bottom() - 37.0, WHITE);
            }
            let cost = format!("{} bulbs", technology.target_cost);
            text_in(
                &cost,
                rect.x + 43.0,
                rect.bottom() - 10.0,
                13.0,
                rect.w - 48.0,
                INK,
            );
            // These two advances have no painted arrows.
            if tech == Tech::MEDITATION || tech == Tech::DIVINE_RIGHT {
                let names: Vec<_> = tech.prerequisites().iter().map(|r| r.name()).collect();
                let needs = format!("Needs {}", names.join(" + "));
                text_in(&needs, rect.x, rect.bottom() + 12.0, 13.0, 180.0, INK);
            }
            if rect.contains(mouse) {
                hovered = Some(tech);
            }
            actions.push((rect, UiAction::ResearchGoal(tech)));
        }

        let title = format!(
            "{}  ·  {} {}/{}  ·  Goal: {}",
            RESEARCH_AGES[age].0,
            current.name(),
            progress.points,
            progress.target_cost,
            goal.name()
        );
        let title = fit_text(&title, 20.0, 520.0);
        let width = measure_cached(&title, 20).width;
        draw_text(
            &title,
            origin.x + 514.0 - width * 0.5,
            origin.y + 40.0,
            20.0,
            INK,
        );

        // Era and close buttons fill the notch in the top-right of the art.
        let mut button = Rect::new(origin.x + 842.0, origin.y + 14.0, 166.0, 27.0);
        draw_ui_button(button, "Close [Esc]", true, false);
        actions.push((button, UiAction::CloseResearch));
        for (index, &(name, _)) in RESEARCH_AGES.iter().enumerate() {
            button.y += 31.0;
            draw_ui_button(button, name, true, age == index);
            actions.push((button, UiAction::ResearchAge(index)));
        }

        let inspected = self
            .research_inspected
            .unwrap_or_else(|| focused_research_tech(goal, current));
        let tech = hovered.unwrap_or(inspected);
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
        let heading = format!("{}  ·  {requirements}", tech.name());
        text_in(
            &heading,
            origin.x + 70.0,
            origin.y + 735.0,
            17.0,
            900.0,
            INK,
        );
        let detail = research_unlock_detail(tech);
        text_in(&detail, origin.x + 70.0, origin.y + 755.0, 15.0, 900.0, INK);
        actions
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

/// Splits a name over two lines when one will not fit.
fn wrap(name: &str, size: f32, width: f32) -> Vec<String> {
    if measure_cached(name, size as u16).width > width
        && let Some((first, rest)) = name.split_once(' ')
    {
        return vec![first.to_owned(), rest.to_owned()];
    }
    vec![name.to_owned()]
}

fn focused_research_tech(goal: Tech, current: Tech) -> Tech {
    if goal == Tech::UNSET { current } else { goal }
}

fn research_unlock_detail(tech: Tech) -> String {
    let mut unlocks = ClientSimulation::research_unit_unlocks(tech);
    unlocks.extend(Building::all().filter_map(|building| {
        let data = building.data();
        data.requirements
            .contains(&(Requirement::Tech(tech.0), true))
            .then_some(data.name)
    }));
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
