//! Research selection and progress display.

use super::research_art::{ResearchArt, icon_key};
use super::research_tree::MAX_CARD_ICONS;
use super::{
    Building, ClientSimulation, Color, DrawTextureParams, Game, Government, HUMAN, MouseButton,
    RESEARCH_AGES, Rect, Requirement, Tech, Texture2D, UiAction, Vec2, WHITE, clear_background,
    draw_rectangle, draw_rectangle_lines, draw_texture, draw_texture_ex, is_mouse_button_down,
    is_mouse_button_pressed, measure_cached, mouse_position, text_in, vec2,
};
use crate::client::ui::{
    INK, SCREEN_SIZE, advisor_head, centred, exit_box, screen_origin, speech_bubble, sprite, wrap,
};

/// How our research compares with the rivals we have met.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::client) enum ScienceRank {
    Weak,
    Average,
    Strong,
}

/// The `script.txt` verdicts: plain, then the funding version, for each rank.
pub(in crate::client) const RANK_TAGS: [&str; 6] = [
    "SCIENCEADVICERANK_WEAK",
    "SCIENCEADVICERANK_WEAK_FUNDING",
    "SCIENCEADVICERANK_AVERAGE",
    "SCIENCEADVICERANK_AVERAGE_FUNDING",
    "SCIENCEADVICERANK_STRONG",
    "SCIENCEADVICERANK_STRONG_FUNDING",
];

/// Civ III's Science Advisor rank (`0x42c28f..0x42c315`): compares the number
/// of met rivals strictly ahead of us (`ahead_count`) against those behind or
/// equal (`behind_or_equal_count`). With no rival met there is nothing to compare.
pub(in crate::client) fn science_rank(known: usize, rivals: &[usize]) -> Option<ScienceRank> {
    if rivals.is_empty() {
        return None;
    }
    let ahead_count = rivals.iter().filter(|&&their| their > known).count();
    let behind_or_equal_count = rivals.len() - ahead_count;
    Some(if ahead_count == 0 {
        ScienceRank::Strong
    } else if ahead_count > behind_or_equal_count {
        ScienceRank::Weak
    } else {
        ScienceRank::Average
    })
}

/// The verdict's `script.txt` tag (`0x42c0e7..0x42c16f`). Funding advice is
/// gated on `< 70%` when weak, `< 30%` when average, and `>= 70%` when strong.
pub(in crate::client) fn rank_tag(rank: ScienceRank, science_percent: i32) -> &'static str {
    let (index, funding) = match rank {
        ScienceRank::Weak => (0, science_percent < 70),
        ScienceRank::Average => (2, science_percent < 30),
        ScienceRank::Strong => (4, science_percent >= 70),
    };
    RANK_TAGS[index + usize::from(funding)]
}

/// Which era page and technology the research screen is showing.
#[derive(Default)]
pub(in crate::client) struct ResearchScreen {
    pub(in crate::client) age: usize,
    pub(in crate::client) inspected: Option<crate::rules::Tech>,
}

impl Game {
    pub(in crate::client) fn center_research(&mut self) {
        self.screens.research_screen.inspected = None;
        if let Some(progress) = self.sim.research_progress_view(HUMAN) {
            self.focus_research(progress.goal);
        }
    }

    pub(in crate::client) fn focus_research(&mut self, tech: Tech) {
        let current = self
            .sim
            .research_progress_view(HUMAN)
            .map_or(tech, |progress| progress.researching);
        self.screens.research_screen.age = self
            .screens
            .research_tree
            .age(focused_research_tech(tech, current));
    }

    pub(in crate::client) fn handle_research_mouse(&mut self, buttons: &[(Rect, UiAction)]) {
        if is_mouse_button_pressed(MouseButton::Left) {
            let (x, y) = mouse_position();
            if let Some((_, action)) = buttons.iter().find(|(r, _)| r.contains(vec2(x, y))) {
                self.click(action.clone(), true);
            }
        }
    }

    pub(in crate::client) fn draw_research(&self, art: &ResearchArt) -> Vec<(Rect, UiAction)> {
        let Some(progress) = self.sim.research_progress_view(HUMAN) else {
            return Vec::new();
        };
        let goal = progress.goal;
        let current = progress.researching;
        let ancestors = self.screens.research_tree.ancestors(goal);
        let origin = screen_origin();
        let mouse = crate::client::ui::ui_pointer();
        let age = self
            .screens
            .research_screen
            .age
            .min(RESEARCH_AGES.len() - 1);
        let mut actions = Vec::new();
        let mut hovered = None;

        clear_background(Color::from_rgba(23, 19, 13, 255));
        draw_texture(&art.screens[age], origin.x, origin.y, WHITE);

        let rate = self.sim.research_rate_view(HUMAN);
        let queue = research_queue(&self.sim, goal);
        for card in &self.screens.research_tree.cards {
            let tech = card.tech;
            if self.screens.research_tree.age(tech) != age {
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
            let prefix = queue
                .iter()
                .position(|&queued| queued == tech)
                .map(|index| format!("{}. ", index + 1))
                .unwrap_or_default();
            let suffix = if !technology.known && technology.available {
                let turns = turns_label(self.sim.research_turns_left(HUMAN, tech, rate));
                format!(" ({turns})")
            } else {
                String::new()
            };
            let full = format!("{prefix}{}{suffix}", tech.name());
            let mut size: u16 = 12;
            while size > 10 && measure_cached(&full, size).width > width {
                size -= 1;
            }
            let label = fit_card_label(&prefix, tech.name(), &suffix, width, |text| {
                measure_cached(text, size).width
            });
            let card_hovered = rect.contains(mouse);
            text_in(
                &label,
                rect.x + 8.0,
                rect.y + 19.0,
                f32::from(size),
                width,
                card_text_color(state, card_hovered),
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
                if let Some(shadow) = &art.optional_shadow {
                    draw_texture(shadow, rect.right() - 18.0, rect.y - 16.0, WHITE);
                }
                sprite(
                    &art.optional,
                    Rect::new(1.0, 1.0, 26.0, 26.0),
                    vec2(rect.right() - 12.0, rect.y - 10.0),
                );
            }
            if card_hovered {
                hovered = Some((tech, technology.target_cost));
            }
            actions.push((rect, UiAction::ResearchGoal(tech)));
        }

        centred(
            "S C I E N C E    A D V I S O R",
            origin + vec2(512.0, 39.0),
            24,
            INK,
        );
        centred(RESEARCH_AGES[age].0, origin + vec2(512.0, 750.0), 24, INK);

        // Over a card the advisor talks about that advance, as in Civ III.
        let blurb = hovered.and_then(|(tech, _)| art.advice.get(&tech.0));
        // Otherwise, as in Civ III, he says only how our research measures up.
        let verdict = blurb.is_none().then(|| self.science_verdict(art)).flatten();
        let mood = verdict.map_or(0, |(_, mood)| *mood);
        // The advisor stands in the notch at the top right of the art.
        advisor_head(&art.advisor, age, mood, origin + vec2(860.0, 0.0));
        let mut sentences = Vec::new();
        let research;
        let goal_line;
        if let Some(words) = blurb.or(verdict.map(|(words, _)| words)) {
            sentences.push(words.as_str());
        } else {
            // With no rival met there is no verdict yet: our own research.
            research = if current == Tech::FUTURE && goal == Tech::UNSET {
                "We have learned all we can name.".to_owned()
            } else {
                let turns = turns_label(self.sim.research_turns_left(HUMAN, current, rate));
                format!("We are researching {} ({turns}).", current.name())
            };
            goal_line = (goal != Tech::UNSET && goal != current)
                .then(|| format!("Our goal is {}.", goal.name()));
            sentences.push(research.as_str());
            sentences.extend(goal_line.as_deref());
        }
        let at = origin + vec2(808.0, 103.0);
        // A long blurb stretches the bubble rather than running out of it.
        let rows: usize = sentences
            .iter()
            .map(|text| wrap(text, 15, 185.0).len())
            .sum();
        let height = (rows as f32).mul_add(15.0, 36.0).max(132.0);
        speech_bubble(&art.speech, at, height, &sentences, 15.0);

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
            sprite(
                &art.button,
                Rect::new(1.0, row, 128.0, 33.0),
                button.point(),
            );
            sprite(
                &art.button,
                Rect::new(arrow_column, 103.0, 44.0, 9.0),
                origin + vec2(arrow_x, 739.0),
            );
            let label = format!("To {}", RESEARCH_AGES[index].0);
            centred(&label, button.center() + vec2(0.0, 5.0), 15, INK);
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

impl Game {
    /// The advisor's verdict on our research and his mood, if we have met a
    /// rival to compare with.
    fn science_verdict<'a>(&self, art: &'a ResearchArt) -> Option<&'a (String, usize)> {
        let standing = self.sim.science_standing_view(HUMAN)?;
        let rank = science_rank(standing.known, &standing.rivals)?;
        let science = self.sim.top_bar_view(HUMAN)?.rates[0];
        art.ranks.get(rank_tag(rank, science))
    }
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
fn turns_label(turns: Option<i32>) -> String {
    match turns {
        None => "-- turns".to_owned(),
        Some(1) => "1 turn".to_owned(),
        Some(turns) => format!("{turns} turns"),
    }
}

/// Ordered unknown technologies along the path to `goal` (1-based queue order).
fn research_queue(sim: &ClientSimulation, goal: Tech) -> Vec<Tech> {
    if goal == Tech::UNSET || (!goal.is_researchable_advance() && goal != Tech::FUTURE) {
        return Vec::new();
    }
    fn visit(
        sim: &ClientSimulation,
        tech: Tech,
        queue: &mut Vec<Tech>,
        visited: &mut std::collections::HashSet<usize>,
    ) {
        if !visited.insert(tech.0)
            || sim
                .technology_research_view(HUMAN, tech)
                .is_none_or(|view| view.known)
        {
            return;
        }
        for required in Tech::all()
            .filter(|advance| advance.era() < tech.era() && advance.is_required_for_era())
        {
            visit(sim, required, queue, visited);
        }
        for &req in tech.prerequisites() {
            visit(sim, req, queue, visited);
        }
        queue.push(tech);
    }
    let mut queue = Vec::new();
    let mut visited = std::collections::HashSet::new();
    if goal == Tech::FUTURE {
        for advance in Tech::all().filter(|advance| advance.is_researchable_advance()) {
            visit(sim, advance, &mut queue, &mut visited);
        }
    }
    visit(sim, goal, &mut queue, &mut visited);
    queue
}

/// Card label text color by state (known, researching, available, unavailable) and hover.
fn card_text_color(state: usize, hovered: bool) -> Color {
    if hovered {
        Color::new(0.72, 0.18, 0.08, 1.0)
    } else {
        match state {
            0 => Color::new(0.12, 0.35, 0.12, 1.0),
            1 => Color::new(0.05, 0.25, 0.55, 1.0),
            2 => INK,
            _ => Color::new(0.45, 0.4, 0.33, 1.0),
        }
    }
}

/// Fits `<prefix><name><suffix>` within `max_width`, truncating `<name>` with `"..."`
/// rather than dropping `<suffix>`.
fn fit_card_label(
    prefix: &str,
    name: &str,
    suffix: &str,
    max_width: f32,
    measure: impl Fn(&str) -> f32,
) -> String {
    let full = format!("{prefix}{name}{suffix}");
    if measure(&full) <= max_width {
        return full;
    }
    let mut end = name.len();
    while end > 0 {
        while end > 0 && !name.is_char_boundary(end) {
            end -= 1;
        }
        let candidate = format!("{prefix}{}...{suffix}", &name[..end]);
        if measure(&candidate) <= max_width {
            return candidate;
        }
        end = end.saturating_sub(1);
    }
    format!("{prefix}...{suffix}")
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
    sprite(boxes, source, corner);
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
    fn our_rank_is_judged_by_rivals_strictly_ahead_vs_behind_or_equal() {
        assert_eq!(science_rank(10, &[]), None);
        assert_eq!(science_rank(20, &[20, 19]), Some(ScienceRank::Strong));
        assert_eq!(science_rank(20, &[21, 20]), Some(ScienceRank::Average));
        assert_eq!(science_rank(20, &[21, 19, 18]), Some(ScienceRank::Average));
        assert_eq!(science_rank(17, &[20, 20]), Some(ScienceRank::Weak));
        assert_eq!(science_rank(18, &[20, 20, 17]), Some(ScienceRank::Weak));
    }

    #[test]
    fn funding_lines_gate_on_thirty_and_seventy_percent() {
        use ScienceRank::{Average, Strong, Weak};
        assert_eq!(rank_tag(Weak, 60), "SCIENCEADVICERANK_WEAK_FUNDING");
        assert_eq!(rank_tag(Weak, 70), "SCIENCEADVICERANK_WEAK");
        assert_eq!(rank_tag(Average, 20), "SCIENCEADVICERANK_AVERAGE_FUNDING");
        assert_eq!(rank_tag(Average, 30), "SCIENCEADVICERANK_AVERAGE");
        assert_eq!(rank_tag(Strong, 60), "SCIENCEADVICERANK_STRONG");
        assert_eq!(rank_tag(Strong, 70), "SCIENCEADVICERANK_STRONG_FUNDING");
    }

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
