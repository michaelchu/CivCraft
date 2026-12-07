//! The Domestic Advisor: every city on one screen, with the treasury and the
//! science and luxury sliders.

use super::asset_error::{AssetError, AssetResult};
use super::government_view::rates::rebalanced_rates;
use super::media::MediaResolver;
use super::research_art::icon_key;
use super::research_tree::SCREEN_SIZE;
use super::script_text;
use super::*;
use crate::sim::{Citizen, CityListRow, DomesticView};
use std::collections::HashMap;

pub(super) struct DomesticArt {
    screen: Texture2D,
    icons: Texture2D,
    heads: Texture2D,
    advisor: Texture2D,
    speech: Texture2D,
    exit: Texture2D,
    /// The revolution's popups, by their `script.txt` tags.
    popups: HashMap<&'static str, script_text::Popup>,
}

impl DomesticArt {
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
            screen: art("Advisors/domestic", &[])?,
            icons: keyed("Advisors/domestic_icons")?,
            heads: keyed("SmallHeads/popHeads")?,
            advisor: keyed("SmallHeads/popupDOMESTIC")?,
            speech: keyed("Advisors/dialogbox")?,
            exit: keyed("exitBox-backgroundStates")?,
            popups: {
                let script = script_text::read(media, "script.txt")?;
                [
                    "CHANGE_GOVERNMENT",
                    "CONFIRMREVOLUTION",
                    "ALREADYREVOLTING",
                    "REVOLUTIONNOTAVAILABLE",
                ]
                .map(|tag| (tag, script_text::popup(&script, tag)))
                .into()
            },
        })
    }

    pub(super) fn popup(&self, tag: &str) -> Option<&script_text::Popup> {
        self.popups.get(tag)
    }

    /// The advisor's head in the era's dress.
    pub(super) fn draw_head(&self, era: usize, at: Vec2) {
        sprite(
            &self.advisor,
            Rect::new(1.0, era as f32 * 150.0 + 40.0, 149.0, 110.0),
            at,
        );
    }
}

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);
const LOSS: Color = Color::new(0.62, 0.08, 0.05, 1.0);

const ROWS: usize = 9;
const FIRST_ROW: f32 = 325.0;
const ROW_HEIGHT: f32 = 45.0;

/// Column centres and the icon of each in `domestic_icons.pcx`.
const COLUMNS: [(f32, f32, f32); 6] = [
    (252.0, 103.0, 153.0), // food
    (297.0, 103.0, 201.0), // shields
    (342.0, 172.0, 256.0), // gold
    (425.0, 138.0, 256.0), // science
    (485.0, 303.0, 208.0), // luxury
    (545.0, 101.0, 256.0), // culture
];

const SLIDER_LEFT: f32 = 572.0;
const SLIDER_STEP: f32 = 17.0;

impl Game {
    pub(super) fn scroll_city_list(&mut self) {
        let (_, wheel) = mouse_wheel();
        if wheel == 0.0 {
            return;
        }
        let cities = self.sim.domestic_view(HUMAN).cities.len();
        if wheel < 0.0 {
            self.city_list_scroll += 1;
        } else if wheel > 0.0 {
            self.city_list_scroll = self.city_list_scroll.saturating_sub(1);
        }
        self.city_list_scroll = self.city_list_scroll.min(cities.saturating_sub(ROWS));
    }

    pub(super) fn draw_city_list(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.domestic;
        let view = self.sim.domestic_view(HUMAN);
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
        let mouse = Vec2::from(mouse_position());
        let mut actions = Vec::new();

        clear_background(Color::from_rgba(23, 19, 13, 255));
        draw_texture(&art.screen, origin.x, origin.y, WHITE);
        centred("DOMESTIC ADVISOR", origin + vec2(470.0, 43.0), 30, INK);
        draw_treasury(&view, origin);
        self.draw_rates(art, origin, &mut actions);

        // The advisor's mood follows the cities.
        let rioting = view.cities.iter().find(|city| city.disorder);
        let mood = if rioting.is_some() { 1.0 } else { 0.0 };
        sprite(
            &art.advisor,
            Rect::new(
                1.0 + mood * 150.0,
                view.era as f32 * 150.0 + 40.0,
                149.0,
                110.0,
            ),
            origin + vec2(860.0, 0.0),
        );
        let speech = origin + vec2(808.0, 103.0);
        sprite(&art.speech, Rect::new(0.0, 0.0, 207.0, 132.0), speech);
        let advice = match rioting {
            Some(city) => format!("The citizens of {} are rioting!", city.name),
            None if view.cities.is_empty() => "We have not founded a city yet.".to_owned(),
            None => "Our citizens are content.".to_owned(),
        };
        for (line, text) in wrap(&advice, 15, 185.0).iter().enumerate() {
            draw_text(
                text,
                speech.x + 11.0,
                speech.y + 22.0 + line as f32 * 16.0,
                15.0,
                INK,
            );
        }

        draw_text("Cities", origin.x + 110.0, origin.y + 268.0, 17.0, INK);
        centred("Population", origin + vec2(722.0, 268.0), 17, INK);
        centred("Producing", origin + vec2(918.0, 268.0), 17, INK);
        for (x, icon_x, icon_y) in COLUMNS {
            sprite(
                &art.icons,
                icon_source(icon_x, icon_y),
                origin + vec2(x - 10.0, 249.0),
            );
        }

        let first = self
            .city_list_scroll
            .min(view.cities.len().saturating_sub(ROWS));
        for (row, city) in view.cities.iter().skip(first).take(ROWS).enumerate() {
            let y = origin.y + FIRST_ROW + row as f32 * ROW_HEIGHT;
            let hit = Rect::new(origin.x + 70.0, y - 22.0, 900.0, ROW_HEIGHT - 1.0);
            if hit.contains(mouse) {
                draw_rectangle(hit.x, hit.y, hit.w, hit.h, Color::new(1.0, 0.9, 0.6, 0.35));
            }
            self.draw_city_row(assets, &view, city, origin.x, y);
            actions.push((hit, UiAction::OpenListedCity(city.id)));
        }
        if view.cities.len() > ROWS {
            let shown = format!(
                "Cities {}-{} of {}  (mouse wheel)",
                first + 1,
                (first + ROWS).min(view.cities.len()),
                view.cities.len()
            );
            draw_text(&shown, origin.x + 80.0, origin.y + 706.0, 15.0, INK);
        }

        exit_box(&art.exit, origin, UiAction::ToggleCityList, &mut actions);
        actions
    }

    fn draw_city_row(
        &self,
        assets: &Assets,
        view: &DomesticView,
        city: &CityListRow,
        left: f32,
        y: f32,
    ) {
        let ink = if city.disorder { LOSS } else { INK };
        text_in(&city.name, left + 90.0, y + 5.0, 17.0, 135.0, ink);
        let values = [
            i64::from(city.food),
            i64::from(city.shields),
            i64::from(city.gold),
            i64::from(city.science),
            i64::from(city.luxury),
            city.culture,
        ];
        for ((x, _, _), value) in COLUMNS.into_iter().zip(values) {
            let color = if value < 0 { LOSS } else { INK };
            centred(&value.to_string(), vec2(left + x, y + 5.0), 17, color);
        }

        // Faces overlap more as the city grows, to stay inside the column.
        let count = city.citizens.len().max(1) as f32;
        let step = (150.0 / count).min(30.0);
        for (index, &citizen) in city.citizens.iter().enumerate() {
            let person = (city.id as usize + index) % 10;
            let (column, row) = match citizen {
                Citizen::Content => (person, view.era * 4),
                Citizen::Happy => (person, view.era * 4 + 1),
                Citizen::Angry => (person, view.era * 4 + 2),
                Citizen::Unhappy => (person, view.era * 4 + 3),
                // Specialists have one man and one woman for each era.
                Citizen::Entertainer => (view.era + 5 * (person % 2), 16),
                Citizen::Scientist => (view.era + 5 * (person % 2), 17),
                Citizen::Taxman => (view.era + 5 * (person % 2), 18),
            };
            sprite(
                &assets.domestic.heads,
                Rect::new(
                    1.0 + column as f32 * 50.0,
                    1.0 + row as f32 * 50.0,
                    49.0,
                    49.0,
                ),
                vec2(left + 612.0 + index as f32 * step, y - 28.0).floor(),
            );
        }

        if let Some(icon) = assets.research.unlocks.get(&icon_key(city.producing)) {
            draw_texture_ex(
                icon,
                left + 843.0,
                y - 17.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(32.0, 32.0)),
                    ..Default::default()
                },
            );
        }
        text_in(city.producing, left + 880.0, y - 2.0, 14.0, 92.0, INK);
        let turns = match city.turns {
            Some(1) => "1 turn".to_owned(),
            Some(turns) => format!("{turns} turns"),
            None => "--".to_owned(),
        };
        draw_text(&turns, left + 880.0, y + 14.0, 14.0, INK);
    }

    /// Science and luxury sliders and the government, as on the Civ III screen.
    fn draw_rates(&self, art: &DomesticArt, origin: Vec2, actions: &mut Vec<(Rect, UiAction)>) {
        let Some(view) = self.sim.government_view(HUMAN) else {
            return;
        };
        // Rates are ordered science, tax, luxury; tax takes what is left.
        for (index, track, icon) in [(0, 101.0, (138.0, 256.0)), (2, 146.0, (303.0, 208.0))] {
            let y = origin.y + track;
            let x = origin.x + SLIDER_LEFT + SLIDER_STEP * (view.rates[index] / 10) as f32;
            sprite(
                &art.icons,
                icon_source(icon.0, icon.1),
                vec2(x - 10.0, y - 16.0),
            );
            centred(
                &format!("{}%", view.rates[index]),
                origin + vec2(772.0, track + 4.0),
                14,
                INK,
            );
            if view.rates_locked {
                continue;
            }
            for tick in 0..=10 {
                let hit = Rect::new(
                    origin.x + SLIDER_LEFT + SLIDER_STEP * (tick as f32 - 0.5),
                    y - 18.0,
                    SLIDER_STEP,
                    32.0,
                );
                let rates = rebalanced_rates(view.rates, view.max_rate, index, tick * 10);
                actions.push((hit, UiAction::SetRates(rates)));
            }
        }
        centred(
            &format!("Tax {}%", view.rates[1]),
            origin + vec2(660.0, 128.0),
            14,
            INK,
        );
        draw_text("Government", origin.x + 560.0, origin.y + 190.0, 16.0, INK);
        let government = Rect::new(origin.x + 655.0, origin.y + 173.0, 140.0, 24.0);
        draw_rectangle(
            government.x,
            government.y,
            government.w,
            government.h,
            Color::from_rgba(222, 232, 160, 255),
        );
        let name = self
            .sim
            .top_bar_view(HUMAN)
            .map_or("", |bar| bar.government_name);
        draw_text(name, government.x + 8.0, government.y + 17.0, 16.0, INK);
        actions.push((government, UiAction::ToggleGovernment));

        let mobilize = Rect::new(origin.x + 655.0, origin.y + 201.0, 140.0, 24.0);
        draw_text(
            "Mobilization",
            origin.x + 560.0,
            mobilize.y + 17.0,
            16.0,
            INK,
        );
        let state = if view.mobilized {
            "War footing"
        } else if view.can_mobilize {
            "Mobilize"
        } else {
            "Peacetime"
        };
        if view.can_mobilize {
            draw_rectangle(
                mobilize.x,
                mobilize.y,
                mobilize.w,
                mobilize.h,
                Color::from_rgba(222, 232, 160, 255),
            );
            actions.push((mobilize, UiAction::Mobilize));
        }
        draw_text(state, mobilize.x + 8.0, mobilize.y + 17.0, 16.0, INK);
    }
}

fn draw_treasury(view: &DomesticView, origin: Vec2) {
    let income = view.city_income + view.interest;
    let expenses = view.maintenance + view.unit_costs;
    let net = income - expenses;
    let at = |x, y| origin + vec2(x, y);
    centred(
        &format!("From cities: +{}", view.city_income),
        at(160.0, 110.0),
        15,
        INK,
    );
    centred(
        &format!("From interest: +{}", view.interest),
        at(160.0, 130.0),
        15,
        INK,
    );
    centred(&format!("Income: {income}"), at(307.0, 114.0), 16, INK);
    centred(&format!("Expenses: {expenses}"), at(307.0, 168.0), 16, INK);
    for (line, text) in [
        format!("-{} Maintenance", view.maintenance),
        format!("-{} Unit costs", view.unit_costs),
    ]
    .iter()
    .enumerate()
    {
        draw_text(
            text,
            origin.x + 386.0,
            origin.y + 106.0 + line as f32 * 20.0,
            15.0,
            INK,
        );
    }
    centred(
        &format!("Treasury: {} Gold", view.treasury),
        at(160.0, 208.0),
        15,
        INK,
    );
    let color = if net < 0 { LOSS } else { INK };
    centred(&format!("Net Gain: {net:+}"), at(302.0, 208.0), 15, color);
    let trend = match net {
        1.. => "Growing.",
        0 => "Steady.",
        _ => "Shrinking.",
    };
    draw_text(trend, origin.x + 385.0, origin.y + 208.0, 15.0, color);
}

/// The picture inside the blue frame that marks each icon on the sheet.
fn icon_source(x: f32, y: f32) -> Rect {
    Rect::new(x + 1.0, y + 1.0, 21.0, 27.0)
}

pub(super) fn sprite(texture: &Texture2D, source: Rect, at: Vec2) {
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

/// Civ III's close button in a 1024x768 screen's bottom right corner, from
/// `Art/exitBox-backgroundStates.pcx`: plain, pointed at and pressed.
pub(super) fn exit_box(
    states: &Texture2D,
    origin: Vec2,
    close: UiAction,
    actions: &mut Vec<(Rect, UiAction)>,
) {
    let exit = Rect::new(origin.x + 952.0, origin.y + 720.0, 72.0, 48.0);
    let column = match (
        exit.contains(ui_pointer()),
        is_mouse_button_down(MouseButton::Left),
    ) {
        (false, _) => 0.0,
        (true, false) => 72.0,
        (true, true) => 144.0,
    };
    sprite(states, Rect::new(column, 0.0, 72.0, 48.0), exit.point());
    actions.push((exit, close));
}

pub(super) fn centred(text: &str, at: Vec2, size: u16, color: Color) {
    let width = measure_cached(text, size).width;
    draw_text(
        text,
        (at.x - width * 0.5).floor(),
        at.y,
        f32::from(size),
        color,
    );
}

pub(super) fn wrap(text: &str, size: u16, width: f32) -> Vec<String> {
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
