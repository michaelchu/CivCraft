//! The Cultural Advisor: each city's culture, and the buildings behind the
//! chosen city's share.

use super::asset_error::AssetResult;
use super::list_state::{highlight_hovered_row, last_first_row, step_scroll, visible_page};
use super::media::MediaResolver;
use super::research_art::icon_key;
use super::script_text::HAPPY;
use super::{
    Assets, Color, DrawTextureParams, Game, HUMAN, Rect, Texture2D, UiAction, Vec2, WHITE,
    clear_background, draw_rectangle, draw_text, draw_texture, draw_texture_ex, mouse_position,
    mouse_wheel, text_in, vec2,
};
use crate::client::reports::notices::advisor_says;
use crate::client::ui::{
    INK, advisor_head, centred, exit_box, screen_origin, speech_bubble, sprite,
};
use crate::sim::{CultureCity, CultureView, year_label};

pub(in crate::client) struct CultureArt {
    screen: Texture2D,
    meter: Texture2D,
    advisor: Texture2D,
    speech: Texture2D,
    exit: Texture2D,
}

impl CultureArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let art = |name: &str, keys: &[u8]| crate::client::ui::art_keyed(media, name, keys);
        let keyed = |name: &str| crate::client::ui::art(media, name);
        Ok(Self {
            screen: art("Advisors/culture", &[])?,
            meter: keyed("Advisors/cultureometer")?,
            advisor: keyed("SmallHeads/popupCULTURE")?,
            speech: chrome.speech.clone(),
            exit: chrome.exit.clone(),
        })
    }
}

const CHOSEN: Color = Color::new(0.05, 0.36, 0.62, 1.0);
const IMPROVEMENT: Color = Color::new(0.45, 0.40, 0.02, 1.0);
const WONDER: Color = Color::new(0.80, 0.27, 0.05, 1.0);

const ROWS: usize = 8;
const FIRST_ROW: f32 = 335.0;
const ROW_HEIGHT: f32 = 45.0;
/// Buildings that fit in the chosen city's panel.
const SOURCES: usize = 7;
const PANEL: Rect = Rect::new(724.0, 245.0, 262.0, 461.0);

impl Game {
    pub(in crate::client) fn scroll_culture_list(&mut self) {
        let (_, wheel) = mouse_wheel();
        if wheel == 0.0 {
            return;
        }
        let view = self.sim.culture_view(HUMAN);
        let origin = screen_origin();
        // The panel scrolls its buildings; the rest of the screen the cities.
        let panel = PANEL.offset(origin).contains(mouse_position().into());
        let (offset, last) = if panel {
            let sources = self
                .shown_culture_city(&view)
                .map_or(0, |city| city.sources.len());
            (
                &mut self.screens.lists.culture_scroll[1],
                last_first_row(sources, SOURCES),
            )
        } else {
            (
                &mut self.screens.lists.culture_scroll[0],
                last_first_row(view.cities.len(), ROWS),
            )
        };
        step_scroll(offset, wheel > 0.0, last);
    }

    /// The chosen city, or the first if none is chosen or it has been lost.
    fn shown_culture_city<'a>(&self, view: &'a CultureView) -> Option<&'a CultureCity> {
        view.cities
            .iter()
            .find(|city| Some(city.id) == self.screens.lists.culture_city)
            .or_else(|| view.cities.first())
    }

    pub(in crate::client) fn draw_culture_list(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.culture;
        let view = self.sim.culture_view(HUMAN);
        let origin = screen_origin();
        let mouse = Vec2::from(mouse_position());
        let at = |x: f32, y: f32| origin + vec2(x, y);
        let mut actions = Vec::new();

        clear_background(Color::from_rgba(23, 19, 13, 255));
        draw_texture(&art.screen, origin.x, origin.y, WHITE);
        centred("CULTURAL ADVISOR", at(470.0, 43.0), 30, INK);
        self.draw_dot_map(
            view.cities.iter().map(|city| (city.x, city.y)),
            at(80.0, 91.0),
            vec2(298.0, 142.0),
        );
        centred("Our Total Culture Value:", at(586.0, 126.0), 15, INK);
        centred(&view.total.to_string(), at(586.0, 146.0), 15, INK);
        let date = format!("Current Date: {}", year_label(view.year));
        centred(&date, at(596.0, 213.0), 17, INK);

        // In Civ III's words: build libraries while there is no culture,
        // then the rank advice.
        let ruler = self.ruler_title();
        let say = |tag: &str, ours: &str| {
            advisor_says(assets.standings().popup(tag), tag, ours, &[], &ruler, HAPPY)
        };
        let (advice, mood) = if view.cities.is_empty() {
            ("We have not founded a city yet.".to_owned(), HAPPY)
        } else if view.cities.iter().all(|city| city.per_turn == 0) {
            say(
                "CULTURALADVICELIBRARIES",
                "Our cities produce no culture. Libraries and Colosseums would change that.",
            )
        } else {
            say(
                "CULTURALADVICERANK",
                "Building cultural improvements in our cities will expand our empire!",
            )
        };
        advisor_head(&art.advisor, view.era, mood, at(860.0, 0.0));
        speech_bubble(&art.speech, at(808.0, 103.0), 132.0, &[&advice], 16.0);

        draw_text("Cities", origin.x + 124.0, origin.y + 273.0, 16.0, INK);
        centred("Culture", at(257.0, 272.0), 15, INK);
        centred("Influence", at(326.0, 272.0), 15, INK);
        centred("Culture", at(404.0, 265.0), 15, CHOSEN);
        centred("Rating", at(404.0, 281.0), 15, CHOSEN);
        centred("Improvements", at(501.0, 272.0), 15, IMPROVEMENT);
        centred("Wonders", at(594.0, 272.0), 15, WONDER);
        // Faith is not in Civ III, so it appears only where it counts.
        let any_faith = view.cities.iter().any(|city| city.faith != 0);
        if any_faith {
            centred("Faith", at(652.0, 272.0), 15, INK);
        }

        let shown = self.shown_culture_city(&view);
        let (first, page) = visible_page(&view.cities, self.screens.lists.culture_scroll[0], ROWS);
        for (row, city) in page {
            let y = FIRST_ROW + row as f32 * ROW_HEIGHT;
            let chosen = shown.is_some_and(|shown| shown.id == city.id);
            let hit = Rect::new(
                origin.x + 115.0,
                origin.y + y - 22.0,
                557.0,
                ROW_HEIGHT - 1.0,
            );
            highlight_hovered_row(hit, mouse);
            let name = if chosen { CHOSEN } else { INK };
            text_in(
                &city.name,
                origin.x + 124.0,
                origin.y + y - 6.0,
                16.0,
                110.0,
                name,
            );
            draw_meter(&art.meter, city, at(124.0, y + 4.0));
            centred(&city.culture.to_string(), at(257.0, y + 5.0), 15, INK);
            centred(&city.border_radius.to_string(), at(326.0, y + 5.0), 15, INK);
            centred(&city.per_turn.to_string(), at(404.0, y + 5.0), 15, CHOSEN);
            centred("=", at(450.0, y + 5.0), 15, INK);
            let improvements = city.improvements.to_string();
            centred(&improvements, at(501.0, y + 5.0), 15, IMPROVEMENT);
            centred("+", at(548.0, y + 5.0), 15, INK);
            centred(&city.wonders.to_string(), at(594.0, y + 5.0), 15, WONDER);
            if city.faith != 0 {
                centred("+", at(627.0, y + 5.0), 15, INK);
                centred(&city.faith.to_string(), at(652.0, y + 5.0), 15, INK);
            }
            actions.push((hit, UiAction::ShowCityCulture(city.id)));
        }
        if view.cities.len() > ROWS {
            let range = format!(
                "Cities {}-{} of {}  (mouse wheel)",
                first + 1,
                first + ROWS,
                view.cities.len()
            );
            draw_text(&range, origin.x + 124.0, origin.y + 706.0, 14.0, INK);
        }
        if let Some(city) = shown {
            self.draw_culture_sources(assets, city, origin);
        }

        exit_box(&art.exit, origin, UiAction::ToggleCultureList, &mut actions);
        super::main_menu::draw_screen_link(
            "Religion",
            origin + vec2(70.0, 728.0),
            UiAction::ToggleReligion,
            &mut actions,
        );
        actions
    }

    fn draw_culture_sources(&self, assets: &Assets, city: &CultureCity, origin: Vec2) {
        let at = |x: f32, y: f32| origin + vec2(x, y);
        centred(&city.name, at(852.0, 271.0), 18, INK);
        if city.sources.is_empty() {
            centred("No cultural buildings.", at(852.0, 320.0), 14, INK);
        }
        let (_, page) = visible_page(&city.sources, self.screens.lists.culture_scroll[1], SOURCES);
        for (row, source) in page {
            let top = 310.0 + row as f32 * 55.0;
            if let Some(icon) = assets.research.unlocks.get(&icon_key(source.name)) {
                draw_texture_ex(
                    icon,
                    origin.x + 734.0,
                    origin.y + top + 6.0,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(32.0, 32.0)),
                        ..Default::default()
                    },
                );
            }
            let left = origin.x + 788.0;
            let y = origin.y + top + 11.0;
            text_in(source.name, left, y, 14.0, 190.0, IMPROVEMENT);
            let built = source.since.map_or_else(
                || "Built before records".to_owned(),
                |year| format!("Built in {}", year_label(year)),
            );
            draw_text(&built, left, y + 15.0, 14.0, INK);
            let value = format!("Culture per turn: {}", source.per_turn);
            draw_text(&value, left, y + 30.0, 14.0, INK);
        }
        if city.sources.len() > SOURCES {
            centred("Mouse wheel for more", at(852.0, 298.0), 13, INK);
        }
    }
}

/// Progress toward the city's next border growth.
fn draw_meter(meter: &Texture2D, city: &CultureCity, at: Vec2) {
    sprite(meter, Rect::new(1.0, 1.0, 73.0, 13.0), at);
    let progress = city
        .next_border
        .map_or(1.0, |next| city.culture as f32 / next as f32)
        .clamp(0.0, 1.0);
    draw_rectangle(
        at.x + 2.0,
        at.y + 2.0,
        (69.0 * progress).floor(),
        9.0,
        Color::from_rgba(214, 190, 60, 255),
    );
}
