//! The Domestic Advisor: every city on one screen, with the treasury and the
//! science and luxury sliders.

use super::asset_error::AssetResult;
use super::government_view::rates::rebalanced_rates;
use super::hud::button_state;
use super::list_state::{
    CitySort, CitySortColumn, highlight_hovered_row, last_first_row, step_scroll, visible_page,
};
use super::media::MediaResolver;
use super::research_art::icon_key;
use super::script_text::{self, ANGRY, HAPPY, SAD};
use super::{
    Assets, Color, DrawTextureParams, Game, GameSound, HUMAN, MouseButton, Rect, Texture2D,
    UiAction, Vec2, WHITE, clear_background, draw_rectangle, draw_text, draw_texture,
    draw_texture_ex, is_mouse_button_pressed, mouse_position, mouse_wheel, text_in, vec2,
};
use crate::client::reports::notices::advisor_says;
use crate::client::ui::{
    INK, advisor_head, centred, exit_box, measure_cached, screen_origin, speech_bubble, sprite,
};
use crate::sim::{Citizen, CityListRow, DomesticView};
use std::collections::HashMap;

pub(in crate::client) struct DomesticArt {
    screen: Texture2D,
    icons: Texture2D,
    /// The slider buttons: minus over plus, in three states.
    plus_minus: Texture2D,
    heads: Texture2D,
    advisor: Texture2D,
    speech: Texture2D,
    exit: Texture2D,
    /// The revolution's popups, by their `script.txt` tags.
    popups: HashMap<&'static str, script_text::Popup>,
}

impl DomesticArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let art = |name: &str, keys: &[u8]| crate::client::ui::art_keyed(media, name, keys);
        let keyed = |name: &str| crate::client::ui::art(media, name);
        Ok(Self {
            screen: art("Advisors/domestic", &[])?,
            icons: keyed("Advisors/domestic_icons")?,
            plus_minus: keyed("Advisors/domestic_plusminus")?,
            heads: keyed("SmallHeads/popHeads")?,
            advisor: keyed("SmallHeads/popupDOMESTIC")?,
            speech: chrome.speech.clone(),
            exit: chrome.exit.clone(),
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

    pub(in crate::client) fn popup(&self, tag: &str) -> Option<&script_text::Popup> {
        self.popups.get(tag)
    }

    /// The advisor's head in the era's dress, wearing one of the sheet's moods.
    pub(in crate::client) fn draw_head(&self, era: usize, mood: usize, at: Vec2) {
        advisor_head(&self.advisor, era, mood, at);
    }
}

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

/// Centre of a slider's knob at 0%, and the distance to each further 10%.
const SLIDER_LEFT: f32 = 586.0;
const SLIDER_STEP: f32 = 16.0;
/// Left edges of the minus and plus buttons, which sit between the two tracks.
const MINUS_LEFT: f32 = 563.0;
const PLUS_LEFT: f32 = 735.0;
/// The room inside a slider's percentage box, and the largest font that keeps
/// "100%" within it, so every slider's value fits however full it is.
const RATE_BOX_TEXT_WIDTH: f32 = 26.0;
const RATE_LABEL_MAX_SIZE: u16 = 14;

const MAINTENANCE_X: f32 = 384.0;
const HAPPY_X: f32 = 800.0;

fn header_hits(origin: Vec2) -> [(Rect, CitySortColumn); 11] {
    let r = |x: f32, w: f32| Rect::new(origin.x + x, origin.y + 244.0, w, 32.0);
    [
        (r(88.0, 136.0), CitySortColumn::Name),
        (r(234.0, 38.0), CitySortColumn::Food),
        (r(279.0, 38.0), CitySortColumn::Shields),
        (r(324.0, 38.0), CitySortColumn::Gold),
        (r(365.0, 40.0), CitySortColumn::Maintenance),
        (r(407.0, 38.0), CitySortColumn::Science),
        (r(467.0, 38.0), CitySortColumn::Luxury),
        (r(527.0, 38.0), CitySortColumn::Culture),
        (r(650.0, 120.0), CitySortColumn::Population),
        (r(776.0, 48.0), CitySortColumn::Happy),
        (r(858.0, 114.0), CitySortColumn::Producing),
    ]
}

fn sort_cities(rows: &mut [&CityListRow], sort: CitySort) {
    if sort.column == CitySortColumn::Founded {
        return;
    }
    rows.sort_by(|a, b| {
        let ord = match sort.column {
            CitySortColumn::Founded => std::cmp::Ordering::Equal,
            CitySortColumn::Name => a.name.cmp(&b.name),
            CitySortColumn::Food => a.food.cmp(&b.food),
            CitySortColumn::Shields => a.shields.cmp(&b.shields),
            CitySortColumn::Gold => a.gold.cmp(&b.gold),
            CitySortColumn::Maintenance => a.maintenance.cmp(&b.maintenance),
            CitySortColumn::Science => a.science.cmp(&b.science),
            CitySortColumn::Luxury => a.luxury.cmp(&b.luxury),
            CitySortColumn::Culture => a.culture.cmp(&b.culture),
            CitySortColumn::Happy => a.happy_faces.cmp(&b.happy_faces),
            CitySortColumn::Population => a.citizens.len().cmp(&b.citizens.len()),
            CitySortColumn::Producing => a.producing.cmp(b.producing),
        };
        let ord = if sort.ascending { ord } else { ord.reverse() };
        ord.then_with(|| a.id.cmp(&b.id))
    });
}

impl Game {
    pub(in crate::client) fn scroll_city_list(&mut self) {
        if is_mouse_button_pressed(MouseButton::Left) {
            let origin = screen_origin();
            let mouse = Vec2::from(mouse_position());
            if let Some((_, column)) = header_hits(origin)
                .into_iter()
                .find(|(rect, _)| rect.contains(mouse))
            {
                let sort = &mut self.screens.lists.city_sort;
                if sort.column == column {
                    sort.ascending = !sort.ascending;
                } else {
                    sort.column = column;
                    sort.ascending =
                        matches!(column, CitySortColumn::Name | CitySortColumn::Producing);
                }
                self.screens.lists.city_scroll = 0;
                self.play_sound(GameSound::SelectText);
            }
        }
        let (_, wheel) = mouse_wheel();
        if wheel == 0.0 {
            return;
        }
        let cities = self.sim.domestic_view(HUMAN).cities.len();
        step_scroll(
            &mut self.screens.lists.city_scroll,
            wheel > 0.0,
            last_first_row(cities, ROWS),
        );
    }

    pub(in crate::client) fn draw_city_list(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.domestic;
        let view = self.sim.domestic_view(HUMAN);
        let origin = screen_origin();
        let mouse = Vec2::from(mouse_position());
        let mut actions = Vec::new();

        clear_background(Color::from_rgba(23, 19, 13, 255));
        draw_texture(&art.screen, origin.x, origin.y, WHITE);
        centred("DOMESTIC ADVISOR", origin + vec2(470.0, 43.0), 30, INK);
        draw_treasury(&view, origin);
        self.draw_rates(assets, origin, &mut actions);

        // The advisor speaks in Civ III's words: anarchy, then a city in
        // disorder, else the rank advice.
        let rioting = view.cities.iter().find(|city| city.disorder);
        let script = assets.standings();
        let ruler = self.ruler_title();
        let say = |tag: &str, ours: &str, values: &[(&str, String)], mood| {
            advisor_says(script.popup(tag), tag, ours, values, &ruler, mood)
        };
        let (advice, mood) = match (view.anarchy_turns, rioting) {
            (Some(turns), _) => say(
                "DOMESTICADVICEANARCHY",
                "We are in anarchy for about $NUM0 more turns.",
                &[("$NUM0", turns.to_string())],
                SAD,
            ),
            (None, Some(city)) => say(
                "DOMESTICADVICEHAPPINESS",
                "$RULER_TITLE0, our citizens in $CITY1 are $HAPPY2.",
                &[
                    ("$RULER_TITLE0", ruler.to_string()),
                    ("$CITY1", city.name.clone()),
                    ("$HAPPY2", "unhappy".to_owned()),
                ],
                ANGRY,
            ),
            (None, None) if view.cities.is_empty() => {
                ("We have not founded a city yet.".to_owned(), HAPPY)
            }
            (None, None) => say("DOMESTICADVICERANK", "Build more cities!", &[], HAPPY),
        };
        art.draw_head(view.era, mood, origin + vec2(860.0, 0.0));
        speech_bubble(
            &art.speech,
            origin + vec2(808.0, 103.0),
            132.0,
            &[&advice],
            16.0,
        );

        draw_text("Cities", origin.x + 110.0, origin.y + 268.0, 17.0, INK);
        centred("Maint", origin + vec2(MAINTENANCE_X, 268.0), 15, INK);
        centred("Population", origin + vec2(722.0, 268.0), 17, INK);
        centred("Happy", origin + vec2(HAPPY_X, 268.0), 15, INK);
        centred("Producing", origin + vec2(918.0, 268.0), 17, INK);
        for (x, icon_x, icon_y) in COLUMNS {
            sprite(
                &art.icons,
                icon_source(icon_x, icon_y),
                origin + vec2(x - 10.0, 249.0),
            );
        }
        let sort = self.screens.lists.city_sort;
        for (hit, column) in header_hits(origin) {
            highlight_hovered_row(hit, mouse);
            if sort.column == column {
                let marker = if sort.ascending { "^" } else { "v" };
                centred(marker, vec2(hit.center().x, hit.bottom() + 9.0), 12, INK);
            }
        }

        let mut sorted: Vec<&CityListRow> = view.cities.iter().collect();
        sort_cities(&mut sorted, sort);
        let (first, page) = visible_page(&sorted, self.screens.lists.city_scroll, ROWS);
        for (row, &city) in page {
            let y = origin.y + FIRST_ROW + row as f32 * ROW_HEIGHT;
            let hit = Rect::new(origin.x + 70.0, y - 22.0, 900.0, ROW_HEIGHT - 1.0);
            highlight_hovered_row(hit, mouse);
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
        centred(
            &city.maintenance.to_string(),
            vec2(left + MAINTENANCE_X, y + 5.0),
            17,
            INK,
        );
        centred(
            &city.happy_faces.to_string(),
            vec2(left + HAPPY_X, y + 5.0),
            17,
            INK,
        );

        // Faces overlap more as the city grows, to stay inside the column.
        let count = city.citizens.len().max(1) as f32;
        let step = (150.0 / count).min(30.0);
        for (index, &citizen) in city.citizens.iter().enumerate() {
            let person = (city.id.get() as usize + index) % 10;
            let (column, row) = match citizen {
                Citizen::Content => (person, view.era * 4),
                Citizen::Happy => (person, view.era * 4 + 1),
                Citizen::Angry | Citizen::Resister(_) => (person, view.era * 4 + 2),
                Citizen::Unhappy => (person, view.era * 4 + 3),
                // Specialists have one man and one woman for each era.
                Citizen::Entertainer => (view.era + 5 * (person % 2), 16),
                Citizen::Scientist | Citizen::CivilEngineer => (view.era + 5 * (person % 2), 17),
                Citizen::Taxman | Citizen::Policeman => (view.era + 5 * (person % 2), 18),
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
    fn draw_rates(&self, assets: &Assets, origin: Vec2, actions: &mut Vec<(Rect, UiAction)>) {
        let Some(view) = self.sim.government_view(HUMAN) else {
            return;
        };
        // Rates are ordered science, tax, luxury; tax takes what is left.
        // Each slider's buttons are on the side facing the other slider.
        for (index, track, buttons) in [(0, 101.0, 111.0), (2, 146.0, 125.0)] {
            let y = origin.y + track;
            let x = origin.x + SLIDER_LEFT + SLIDER_STEP * (view.rates[index] / 10) as f32;
            assets.city_screen.draw_rate_knob(index == 2, vec2(x, y));
            centred(
                &format!("{}%", view.rates[index]),
                origin + vec2(772.0, track + 4.0),
                rate_label_size(),
                INK,
            );
            if view.rates_locked {
                continue;
            }
            // Minus and plus each move the rate one step.
            for (change, left, source_top, height) in
                [(-10, MINUS_LEFT, 1.0, 7.0), (10, PLUS_LEFT, 9.0, 12.0)]
            {
                let hit = Rect::new(origin.x + left - 2.0, origin.y + buttons, 15.0, 12.0);
                let state = button_state(hit) as f32;
                sprite(
                    &assets.domestic.plus_minus,
                    Rect::new(1.0 + 12.0 * state, source_top, 11.0, height),
                    vec2(
                        origin.x + left,
                        origin.y + buttons + ((12.0 - height) * 0.5).floor(),
                    ),
                );
                let rate = (view.rates[index] + change).clamp(0, view.max_rate);
                let rates = rebalanced_rates(view.rates, view.max_rate, index, rate);
                actions.push((hit, UiAction::SetRates(rates)));
            }
            for tick in 0..=10 {
                let hit = Rect::new(
                    origin.x + SLIDER_LEFT + SLIDER_STEP * (tick as f32 - 0.5),
                    y - 10.0,
                    SLIDER_STEP,
                    19.0,
                );
                let rates = rebalanced_rates(view.rates, view.max_rate, index, tick * 10);
                actions.push((hit, UiAction::DragRates(rates)));
            }
        }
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

/// The font size for a slider's percentage: the largest, up to the usual size,
/// at which the widest value still fits its box.
fn rate_label_size() -> u16 {
    (1..=RATE_LABEL_MAX_SIZE)
        .rev()
        .find(|&size| measure_cached("100%", size).width <= RATE_BOX_TEXT_WIDTH)
        .unwrap_or(1)
}
