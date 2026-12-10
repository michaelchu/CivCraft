//! The histograph of score and power, and the victory status screen.

use super::asset_error::AssetResult;
use super::media::MediaResolver;
use super::script_text;
use super::sprite_metadata::player_color;
use super::{
    Assets, Color, Game, HUMAN, Rect, Texture2D, UiAction, Vec2, draw_rectangle,
    draw_rectangle_lines, draw_text, measure_cached, ui_pointer, vec2,
};
use crate::client::ui::{INK, SCREEN_SIZE, centred, exit_box, screen_origin, sprite, wrap};
use crate::sim::{NationStanding, Race, StandingsView, year_label};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StandingsPage {
    Score,
    Power,
    Victory,
}

pub(in crate::client) struct StandingsArt {
    histograph: Texture2D,
    victory: Texture2D,
    exit: Texture2D,
    /// Civ III's `#LABELS`.
    labels: Vec<String>,
    /// The United Nations, capture, outbreak and advisor question popups, by
    /// their `script.txt` tags.
    popups: HashMap<&'static str, script_text::Popup>,
}

impl StandingsArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let art = |name: &str| -> AssetResult<Texture2D> {
            let path = match media.lookup(&format!("Conquests/Art/{name}.pcx"))? {
                Some(found) => found.path,
                None => media.resolve(&format!("Art/{name}.pcx"))?,
            };
            crate::client::ui::pcx_texture(&path, &crate::client::ui::KEYS)
        };
        let script = script_text::read(media, "script.txt")?;
        Ok(Self {
            popups: [
                "DIPLOVICTORYVOTEOPTION",
                "DIPLOVICTORYVOTE",
                "DIPLOVICTORYVOTERESULTS",
                "NODIPLOVICTORY",
                "WE_CAPTURE_CITY_GOLD",
                "SEIZE_CITY_WITH_WONDER",
                "VERBOSE_DISEASE_TERRAIN",
                super::advisor_prompts::PROMPT_TAGS[0],
                super::advisor_prompts::PROMPT_TAGS[1],
                super::advisor_prompts::PROMPT_TAGS[2],
                super::advisor_prompts::PROMPT_TAGS[3],
            ]
            .map(|tag| (tag, script_text::popup(&script, tag)))
            .into(),
            histograph: art("histograph-top5_final")?,
            victory: art("histograph-win5_final")?,
            exit: chrome.exit.clone(),
            labels: script_text::labels(&script_text::read(media, "labels.txt")?, "LABELS"),
        })
    }

    pub(in crate::client) fn popup(&self, tag: &str) -> Option<&script_text::Popup> {
        self.popups.get(tag)
    }

    /// A line as Civ III words it, or `ours` if its file lacks it.
    pub(in crate::client) fn label<'a>(&'a self, index: usize, ours: &'a str) -> &'a str {
        self.labels.get(index).map_or(ours, String::as_str)
    }
}

/// The graph, level with the year bar beside it.
const GRAPH: Rect = Rect::new(142.0, 95.0, 604.0, 571.0);
const YEAR_MARKS: usize = 8;
const SHOW: Rect = Rect::new(150.0, 700.0, 190.0, 26.0);

fn text(words: &str, at: Vec2, size: u16) {
    draw_text(words, at.x.floor(), at.y, f32::from(size), INK);
}

fn right(words: &str, at: Vec2, size: u16) {
    text(
        words,
        at - vec2(measure_cached(words, size).width, 0.0),
        size,
    );
}

/// Each column's left edge and width where the nations hold `values`.
fn columns(values: &[i32], width: f32) -> Vec<(f32, f32)> {
    let total: f64 = values.iter().map(|&value| f64::from(value.max(0))).sum();
    let mut before = 0.0;
    values
        .iter()
        .map(|&value| {
            if total == 0.0 {
                return (0.0, 0.0);
            }
            let left = (before / total * f64::from(width)).round();
            before += f64::from(value.max(0));
            let end = (before / total * f64::from(width)).round();
            (left as f32, (end - left) as f32)
        })
        .collect()
}

impl Game {
    pub(in crate::client) fn draw_standings(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = assets.standings();
        let view = self.sim.standings_view(HUMAN);
        let origin = screen_origin();
        let mut actions = Vec::new();
        if self.screens.standings_page == StandingsPage::Victory {
            sprite(
                &art.victory,
                Rect::new(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y),
                origin,
            );
            draw_victory(art, &view, origin);
        } else {
            sprite(
                &art.histograph,
                Rect::new(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y),
                origin,
            );
            self.draw_histograph(art, &view, origin);
        }
        self.draw_show_menu(art, origin, &mut actions);
        exit_box(&art.exit, origin, UiAction::ToggleStandings, &mut actions);
        actions
    }

    fn draw_histograph(&self, art: &StandingsArt, view: &StandingsView, origin: Vec2) {
        let power = self.screens.standings_page == StandingsPage::Power;
        let heading = if power {
            art.label(466, "Power")
        } else {
            art.label(462, "SCORE")
        };
        centred(
            art.label(461, "HISTOGRAPH"),
            origin + vec2(445.0, 40.0),
            30,
            INK,
        );
        centred(&heading.to_uppercase(), origin + vec2(876.0, 40.0), 24, INK);

        // Columns keep their places: the nations in the order they play.
        let mut nations: Vec<&NationStanding> = view.nations.iter().collect();
        nations.sort_by_key(|nation| nation.owner);
        let series = |nation: &NationStanding, turn: usize| {
            let values = if power { &nation.power } else { &nation.scores };
            values.get(turn).copied().unwrap_or(0)
        };
        let turns = view.years.len();
        let nation_colors: Vec<Color> = nations
            .iter()
            .map(|nation| {
                player_color(
                    self.sim.player_team_palette_view(nation.owner),
                    nation.owner,
                )
            })
            .collect();
        let corner = origin + GRAPH.point();
        let rows = GRAPH.h as usize;
        let mut last = Vec::new();
        let mut values = Vec::with_capacity(nations.len());
        let mut row = 0;
        while row < rows {
            let turn = (row * turns / rows).min(turns - 1);
            let mut end = row + 1;
            while end < rows && (end * turns / rows).min(turns - 1) == turn {
                end += 1;
            }
            values.clear();
            values.extend(nations.iter().map(|nation| series(nation, turn)));
            last = columns(&values, GRAPH.w);
            let height = (end - row) as f32;
            for (&color, &(left, width)) in nation_colors.iter().zip(&last) {
                draw_rectangle(corner.x + left, corner.y + row as f32, width, height, color);
            }
            row = end;
        }
        // Name tabs over the columns as they stand now, where there is room.
        for ((nation, &color), &(left, width)) in nations.iter().zip(&nation_colors).zip(&last) {
            let room = width - 4.0;
            if room < 16.0 {
                continue;
            }
            let mut name = nation.name.clone();
            while !name.is_empty() && measure_cached(&name, 14).width > room {
                name.pop();
            }
            draw_rectangle(corner.x + left, origin.y + 73.0, width, 20.0, color);
            draw_rectangle(corner.x + left + 1.0, origin.y + 75.0, width - 2.0, 16.0, {
                Color::new(1.0, 0.96, 0.84, 0.85)
            });
            centred(
                &name,
                vec2(corner.x + left + width * 0.5, origin.y + 88.0),
                14,
                INK,
            );
        }
        for mark in 0..YEAR_MARKS {
            let turn = mark * (turns - 1) / (YEAR_MARKS - 1);
            let y = GRAPH.y + 12.0 + mark as f32 * (GRAPH.h - 16.0) / (YEAR_MARKS - 1) as f32;
            centred(
                &year_label(view.years[turn]),
                origin + vec2(109.0, y),
                11,
                INK,
            );
            if turns == 1 {
                break;
            }
        }
        draw_ranking(art, view, origin);
    }

    fn draw_show_menu(
        &self,
        art: &StandingsArt,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let pages = [
            (StandingsPage::Score, art.label(467, "Score")),
            (StandingsPage::Power, art.label(466, "Power")),
            (StandingsPage::Victory, art.label(469, "Victory Status")),
        ];
        let current = pages
            .iter()
            .find(|(page, _)| *page == self.screens.standings_page)
            .map_or("", |&(_, name)| name);
        let button = SHOW.offset(origin);
        let draw_choice = |rect: Rect, words: &str| {
            let lit = rect.contains(ui_pointer());
            let fill = if lit {
                Color::new(1.0, 0.98, 0.9, 1.0)
            } else {
                Color::new(0.96, 0.9, 0.74, 1.0)
            };
            draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
            draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 2.0, INK);
            text(words, rect.point() + vec2(8.0, 18.0), 17);
        };
        draw_choice(button, &format!("{}: {current}", art.label(465, "Show")));
        actions.push((button, UiAction::ToggleStandingsMenu));
        if self.screens.standings_menu {
            for (index, (page, name)) in pages.into_iter().enumerate() {
                let rect = Rect::new(
                    button.x,
                    button.y - (3 - index) as f32 * button.h,
                    button.w,
                    button.h,
                );
                draw_choice(rect, name);
                actions.push((rect, UiAction::ShowStandings(page)));
            }
        }
    }
}

fn draw_ranking(art: &StandingsArt, view: &StandingsView, origin: Vec2) {
    let at = |x, y| origin + vec2(x, y);
    text(art.label(481, "World Ranking:"), at(804.0, 90.0), 18);
    let mut y = 112.0;
    for nation in &view.nations {
        text(&nation.name, at(804.0, y), 15);
        right(&nation.score.to_string(), at(954.0, y), 15);
        y += 18.0;
    }
    y += 24.0;
    text(art.label(474, "Your Score:"), at(804.0, y), 18);
    right(&view.score.own.to_string(), at(954.0, y), 18);
    y += 36.0;
    text(art.label(475, "Summary:"), at(804.0, y), 18);
    let names = [
        (476, "Happy Citizens:"),
        (477, "Content and Specialist Citizens:"),
        (478, "Territory:"),
        (479, "Future Tech.:"),
    ];
    for ((index, ours), part) in names.into_iter().zip(view.parts) {
        for line in wrap(art.label(index, ours), 15, 150.0) {
            y += 18.0;
            text(&line, at(804.0, y), 15);
        }
        y += 18.0;
        right(&format!("{part:.1}"), at(954.0, y), 15);
    }
    y += 34.0;
    let note =
        "Score is the average of every turn so far, and decides the winner at the time limit.";
    for line in wrap(note, 14, 150.0) {
        text(&line, at(804.0, y), 14);
        y += 16.0;
    }
}

fn draw_victory(art: &StandingsArt, view: &StandingsView, origin: Vec2) {
    let at = |x, y| origin + vec2(x, y);
    centred(
        art.label(821, "VICTORY STATUS"),
        at(SCREEN_SIZE.x * 0.5, 40.0),
        28,
        INK,
    );
    text(art.label(822, "VICTORY CONDITION"), at(167.0, 105.0), 19);
    right(art.label(823, "To Win"), at(422.0, 105.0), 19);
    text(&view.own_name, at(480.0, 105.0), 19);
    text(art.label(824, "Your Rivals"), at(735.0, 105.0), 19);
    let top = art.label(825, "Top Rival");
    text(top, at(697.0, 135.0), 16);
    let width = measure_cached(top, 16).width;
    draw_rectangle(origin.x + 697.0, origin.y + 138.0, width, 1.0, INK);

    let line = |y: f32, goal: &str, own: &str, rival: &str| {
        right(goal, at(422.0, y), 15);
        text(own, at(455.0, y), 15);
        text(rival, at(697.0, y), 15);
    };
    let heading = |y: f32, words: &str| text(words, at(167.0, y), 18);
    let part = |y: f32, words: &str| text(words, at(187.0, y), 15);
    let both = |race: &Race| (race.own.to_string(), race.rival.to_string());

    // Rows keep their places, and a victory that is switched off is left out.
    if let Some(domination) = &view.domination {
        heading(165.0, art.label(826, "Domination"));
        let target = domination.target.to_string();
        for (y, index, ours, yours, our_own, race) in [
            (
                183.0,
                829,
                "% of world area:",
                830,
                "Your % of world area:",
                &domination.area,
            ),
            (
                201.0,
                827,
                "% of world population:",
                828,
                "Your % of world population:",
                &domination.people,
            ),
        ] {
            part(y, art.label(index, ours));
            let own = format!("{} {}", art.label(yours, our_own), race.own);
            line(y, &target, &own, &race.rival.to_string());
        }
    }
    if let Some(culture) = &view.culture {
        heading(231.0, art.label(831, "Cultural"));
        part(249.0, art.label(832, "One city"));
        line(
            249.0,
            &culture.city_target.to_string(),
            &super::view_text::best_city(culture.own_city.as_ref(), false),
            &super::view_text::best_city(culture.rival_city.as_ref(), true),
        );
        part(267.0, art.label(833, "Entire civilization"));
        let (own, rival) = both(&culture.empire);
        line(267.0, &culture.empire_target.to_string(), &own, &rival);
    }
    heading(297.0, art.label(834, "Score"));
    part(315.0, art.label(835, "(tie-breaker at time limit)"));
    let own = format!("{} {}", art.label(836, "Current score:"), view.score.own);
    line(315.0, "", &own, &view.score.rival.to_string());
    if let Some(parts) = &view.spaceship {
        heading(345.0, art.label(840, "Space Race"));
        let built = art.label(841, "Parts Built:");
        line(
            345.0,
            &format!("{built} 10"),
            &format!("{built} {}", parts.own),
            &parts.rival.to_string(),
        );
    }
    if let Some(builder) = &view.united_nations {
        heading(376.0, art.label(842, "Diplomatic"));
        line(
            376.0,
            art.label(843, "Elected as leader"),
            &format!(
                "{} {}",
                art.label(844, "The United Nations built by:"),
                builder.as_deref().unwrap_or(art.label(845, "no one"))
            ),
            "",
        );
    }
    heading(406.0, art.label(846, "Conquest"));
    let alive = format!(
        "{} {}",
        art.label(848, "Rivals still alive:"),
        view.rivals_alive
    );
    line(406.0, art.label(847, "Eliminate all rivals"), &alive, "");
    heading(446.0, art.label(849, "TIME LIMITS"));
    heading(476.0, art.label(854, "Turns"));
    let current = format!("{} {}", art.label(856, "Current Turn:"), view.turn);
    let limit = format!("{} {}", art.label(855, "Turns in game:"), view.turn_limit);
    line(476.0, &limit, &current, "");
}

#[cfg(test)]
mod tests {
    use super::columns;

    #[test]
    fn columns_share_the_width_without_gaps() {
        assert_eq!(
            columns(&[1, 1, 2], 100.0),
            [(0.0, 25.0), (25.0, 25.0), (50.0, 50.0)]
        );
        assert_eq!(columns(&[0, 3], 90.0), [(0.0, 0.0), (0.0, 90.0)]);
        assert_eq!(columns(&[0, 0], 90.0), [(0.0, 0.0), (0.0, 0.0)]);
    }
}
