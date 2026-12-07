//! The Cultural Advisor: each city's culture, and the buildings behind the
//! chosen city's share.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::{centred, sprite, wrap};
use super::media::MediaResolver;
use super::research_art::icon_key;
use super::research_tree::SCREEN_SIZE;
use super::*;
use crate::sim::{CultureCity, CultureView, year_label};

pub(super) struct CultureArt {
    screen: Texture2D,
    meter: Texture2D,
    advisor: Texture2D,
    speech: Texture2D,
    exit: Texture2D,
}

impl CultureArt {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let art = |name: &str, transparent: &[u8]| -> AssetResult<Texture2D> {
            let path = media.resolve(&format!("Art/{name}.pcx"))?;
            let bytes =
                std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
            let image = super::tileset::decode_pcx(&bytes, transparent)
                .map_err(|error| AssetError::decode(&path, error))?;
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Nearest);
            Ok(texture)
        };
        let keyed = |name: &str| art(name, &[254, 255]);
        Ok(Self {
            screen: art("Advisors/culture", &[])?,
            meter: keyed("Advisors/cultureometer")?,
            advisor: keyed("SmallHeads/popupCULTURE")?,
            speech: keyed("Advisors/dialogbox")?,
            exit: keyed("Advisors/advisor_EXIT")?,
        })
    }
}

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);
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
    pub(super) fn scroll_culture_list(&mut self) {
        let (_, wheel) = mouse_wheel();
        if wheel == 0.0 {
            return;
        }
        let view = self.sim.culture_view(HUMAN);
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
        // The panel scrolls its buildings; the rest of the screen the cities.
        let panel = PANEL.offset(origin).contains(mouse_position().into());
        let (offset, last) = if panel {
            let sources = self
                .shown_culture_city(&view)
                .map_or(0, |city| city.sources.len());
            (&mut self.culture_scroll[1], sources.saturating_sub(SOURCES))
        } else {
            (
                &mut self.culture_scroll[0],
                view.cities.len().saturating_sub(ROWS),
            )
        };
        *offset = if wheel < 0.0 {
            (*offset + 1).min(last)
        } else {
            offset.saturating_sub(1).min(last)
        };
    }

    /// The chosen city, or the first if none is chosen or it has been lost.
    fn shown_culture_city<'a>(&self, view: &'a CultureView) -> Option<&'a CultureCity> {
        view.cities
            .iter()
            .find(|city| Some(city.id) == self.culture_city)
            .or_else(|| view.cities.first())
    }

    pub(super) fn draw_culture_list(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.culture;
        let view = self.sim.culture_view(HUMAN);
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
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

        let advice = if view.cities.is_empty() {
            "We have not founded a city yet."
        } else if view.cities.iter().all(|city| city.per_turn == 0) {
            "Our cities produce no culture. Temples and libraries would change that."
        } else {
            "Our culture is growing."
        };
        sprite(
            &art.advisor,
            Rect::new(1.0, view.era as f32 * 150.0 + 40.0, 149.0, 110.0),
            at(860.0, 0.0),
        );
        let speech = at(808.0, 103.0);
        sprite(&art.speech, Rect::new(0.0, 0.0, 207.0, 132.0), speech);
        for (line, text) in wrap(advice, 15, 185.0).iter().enumerate() {
            draw_text(
                text,
                speech.x + 11.0,
                speech.y + 22.0 + line as f32 * 16.0,
                15.0,
                INK,
            );
        }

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
        let first = self.culture_scroll[0].min(view.cities.len().saturating_sub(ROWS));
        for (row, city) in view.cities.iter().skip(first).take(ROWS).enumerate() {
            let y = FIRST_ROW + row as f32 * ROW_HEIGHT;
            let chosen = shown.is_some_and(|shown| shown.id == city.id);
            let hit = Rect::new(
                origin.x + 115.0,
                origin.y + y - 22.0,
                557.0,
                ROW_HEIGHT - 1.0,
            );
            if hit.contains(mouse) {
                draw_rectangle(hit.x, hit.y, hit.w, hit.h, Color::new(1.0, 0.9, 0.6, 0.35));
            }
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

        let exit = Rect::new(origin.x + 976.0, origin.y + 728.0, 25.0, 29.0);
        let column = if exit.contains(mouse) { 27.0 } else { 1.0 };
        sprite(&art.exit, Rect::new(column, 1.0, 25.0, 29.0), exit.point());
        actions.push((exit, UiAction::ToggleCultureList));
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
        let first = self.culture_scroll[1].min(city.sources.len().saturating_sub(SOURCES));
        for (row, source) in city.sources.iter().skip(first).take(SOURCES).enumerate() {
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
