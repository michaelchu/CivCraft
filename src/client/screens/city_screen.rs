//! Civ III's city screen: its 1024x768 background with the real map showing
//! through the window cut in it.

use super::asset_error::AssetResult;
use super::city_map::CityMapLayout;
use super::hud::button_state;
use super::list_state::visible_page;
use super::map_overlays::draw_health_segments;
use super::media::MediaResolver;
use super::unit_list::draw_small_unit;
use super::view_text;
use super::{
    Assets, BLACK, CityManagerView, Color, DrawTextureParams, Game, HUMAN, KeyCode, MouseButton,
    Production, Rect, Resource, Texture2D, UiAction, Vec2, WHITE, WorklistEdit, draw_line,
    draw_rectangle, draw_rectangle_lines, draw_text, draw_texture_ex, fit_text, is_key_down,
    measure_cached, measure_text, mouse_wheel, research_art, screen_height, screen_width,
    ui::vertical_scrollbar, ui_pointer, vec2, year_label,
};
use crate::client::ui::{DARK_INK, SCREEN_SIZE, centred, sprite};
use crate::sim::{Citizen, CityListRow};
use std::cell::Cell;
use std::collections::HashMap;

thread_local! {
    /// Scroll offset for the garrison strip when a city holds more units than fit in 460px.
    static GARRISON_SCROLL: Cell<(Option<u32>, usize)> = const { Cell::new((None, 0)) };
}

pub(in crate::client) struct CityScreenArt {
    background: Texture2D,
    icons: Texture2D,
    /// Previous and next city.
    arrows: Texture2D,
    pub(in crate::client) close: Texture2D,
    /// The arrows and thumb of the production panel's lists.
    scroll: Texture2D,
    /// The eight luxuries' small icons.
    luxuries: Texture2D,
    /// The Terrain Info card.
    pub(in crate::client) tile_info: Texture2D,
    build: Texture2D,
    queue: Texture2D,
    governor: Texture2D,
    /// The City Governor popup's parchment, arrows, ticks and words.
    pub(in crate::client) governor_back: Texture2D,
    pub(in crate::client) combo: crate::client::ui::ComboArt,
    pub(in crate::client) checks: Texture2D,
    pub(in crate::client) governor_words: super::city_manager::GovernorWords,
    hurry: Texture2D,
    draft: Texture2D,
    heads: Texture2D,
    /// The frame around a citizen a click would change.
    head_highlight: Texture2D,
    /// The city screen's own building pictures, which have no background.
    small: Texture2D,
    large: Texture2D,
    buildings: HashMap<String, (Variant, usize)>,
}

/// What a building's picture changes with: the columns of its sheet row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Single,
    Era,
    Culture,
}

/// Each building's row on the sheets, as `PediaIcons.txt` lists them.
fn building_rows(index: &str) -> HashMap<String, (Variant, usize)> {
    let mut rows = HashMap::new();
    let mut lines = index.lines().map(str::trim);
    while let Some(line) = lines.next() {
        let Some(name) = line.strip_prefix("#ICON_BLDG_") else {
            continue;
        };
        let variant = match lines.next() {
            Some("SINGLE") => Variant::Single,
            Some("ERA") => Variant::Era,
            Some("CULTURE") => Variant::Culture,
            _ => continue,
        };
        if let Some(row) = lines.next().and_then(|line| line.parse().ok()) {
            rows.insert(research_art::icon_key(name), (variant, row));
        }
    }
    rows
}

impl CityScreenArt {
    /// Draws a building's picture; false when the sheets do not list it.
    fn draw_building(&self, name: &str, look: Look, at: Vec2, large: bool) -> bool {
        let Some(&(variant, row)) = self.buildings.get(&research_art::icon_key(name)) else {
            return false;
        };
        let column = match variant {
            Variant::Single => 0,
            Variant::Era => look.era,
            Variant::Culture => look.culture,
        };
        let (sheet, cell) = if large {
            (&self.large, vec2(51.0, 41.0))
        } else {
            (&self.small, vec2(33.0, 33.0))
        };
        let source = Rect::new(
            32.0 + cell.x * column as f32,
            32.0 + cell.y * row as f32,
            cell.x - 1.0,
            cell.y - 1.0,
        );
        sprite(sheet, source, at.floor());
        true
    }

    /// A wonder's small picture, as on the demographics screen.
    pub(in crate::client) fn draw_wonder(&self, name: &str, at: Vec2) {
        let look = Look { era: 0, culture: 0 };
        self.draw_building(name, look, at, false);
    }

    pub(in crate::client) fn draw_map_yields(
        &self,
        center: Vec2,
        (food, shields, trade): (i32, i32, i32),
    ) {
        let cells = std::iter::repeat_n(icon::MAP_FOOD, food.max(0) as usize)
            .chain(std::iter::repeat_n(
                icon::MAP_SHIELD,
                shields.max(0) as usize,
            ))
            .chain(std::iter::repeat_n(icon::MAP_COIN, trade.max(0) as usize))
            .collect::<Vec<_>>();
        let count = cells.len() as i32;
        let width = (count as f32 * 12.0 + 18.0).min(110.0);
        let left = center.x - width * 0.5;
        for (x, cell) in spread(left, width, 30.0, 12.0, count).zip(cells) {
            sprite(
                &self.icons,
                icon_source(cell),
                vec2(x, (center.y - 15.0).floor()),
            );
        }
    }

    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let art = |name: &str| crate::client::ui::art(media, name);
        let buildings = match super::script_text::read_optional(media, "PediaIcons.txt")? {
            Some(text) => building_rows(&text),
            None => HashMap::new(),
        };
        Ok(Self {
            small: art("city screen/buildings-small")?,
            large: art("city screen/buildings-large")?,
            buildings,
            background: art("city screen/background")?,
            icons: art("city screen/CityIcons")?,
            arrows: art("city screen/cityMgmtButtons")?,
            close: art("city screen/XandView")?,
            scroll: chrome.scroll.clone(),
            luxuries: art("city screen/luxuryicons_small")?,
            tile_info: crate::client::ui::art(&media.base_policy(), "TileInfo")?,
            build: art("city screen/ProdButton")?,
            queue: art("city screen/ProductionQueueBox")?,
            governor: art("city screen/govern")?,
            governor_back: art("city screen/governorBack")?,
            combo: crate::client::ui::ComboArt::load(media)?,
            checks: art("3checkboxes-USE")?,
            governor_words: super::city_manager::GovernorWords::read(&super::script_text::read(
                media,
                "labels.txt",
            )?),
            hurry: art("city screen/HurryButton")?,
            draft: art("city screen/draftButton")?,
            heads: art("SmallHeads/popHeads")?,
            head_highlight: art("city screen/Popheadhilite")?,
        })
    }
}

const FAINT: Color = Color::new(0.45, 0.4, 0.33, 0.8);
/// The window in the background, where the map shows.
const WINDOW: Rect = Rect {
    x: 0.0,
    y: 92.0,
    w: 1024.0,
    h: 416.0,
};
const STRATEGIC: [Resource; 8] = [
    Resource::Horses,
    Resource::Iron,
    Resource::Saltpeter,
    Resource::Coal,
    Resource::Oil,
    Resource::Rubber,
    Resource::Aluminum,
    Resource::Uranium,
];
/// `draw_resource` draws at 0.44 of this width: the art's own 50px.
const RESOURCE_BOX: f32 = 50.0 / 0.44;
/// What can be built, and queued entries, shown at once in the queue panel.
const QUEUE_ROWS: usize = 5;
const QUEUED_ROWS: usize = 5;

/// The queued entries shown, from `first` as far as a full page allows.
fn queue_window(len: usize, first: usize) -> std::ops::Range<usize> {
    let first = first.min(len.saturating_sub(QUEUED_ROWS));
    first..len.min(first + QUEUED_ROWS)
}

/// The panel that opens from the production button, within the screen.
const QUEUE_PANEL: Rect = Rect {
    x: 815.0,
    y: 128.0,
    w: 203.0,
    h: 360.0,
};
const HOVER: Color = Color::new(0.2, 0.5, 0.9, 0.18);
const EMPTY_SLOT: Color = Color::new(0.1, 0.3, 0.75, 1.0);
/// How far down that panel the queued entries end and the choices begin.
const CHOICES_TOP: f32 = 110.0;

/// The first row after a wheel notch or arrow, kept on a full page.
fn scrolled(first: usize, up: bool, len: usize, rows: usize) -> usize {
    let last = len.saturating_sub(rows);
    let first = first.min(last);
    if up {
        first.saturating_sub(1)
    } else {
        (first + 1).min(last)
    }
}

/// A luxury's place along `luxuryicons_small.pcx`.
fn luxury_cell(resource: Resource) -> f32 {
    match resource {
        Resource::Furs => 1.0,
        Resource::Dyes => 2.0,
        Resource::Incense => 3.0,
        Resource::Spice => 4.0,
        Resource::Ivory => 5.0,
        Resource::Silk => 6.0,
        Resource::Gems => 7.0,
        _ => 0.0,
    }
}

/// Cells of `CityIcons.pcx`.
mod icon {
    pub(super) const TREASURY: u32 = 24;
    pub(super) const BEAKER: u32 = 1;
    pub(super) const COIN: u32 = 2;
    pub(super) const SHIELD: u32 = 4;
    pub(super) const FOOD: u32 = 6;
    pub(super) const SHIELD_SLOT: u32 = 8;
    pub(super) const FOOD_SLOT: u32 = 9;
    pub(super) const POLLUTION: u32 = 11;
    pub(super) const HAPPY: u32 = 12;
    pub(super) const POLICE: u32 = 19;
    pub(super) const MAP_SHIELD: u32 = 20;
    pub(super) const MAP_COIN: u32 = 21;
    pub(super) const MAP_FOOD: u32 = 22;
}

impl CityScreenArt {
    /// The beaker and the smiling face, which also knob the advisor's sliders.
    pub(in crate::client) fn draw_rate_knob(&self, luxury: bool, centre: Vec2) {
        // The beaker is drawn a little under its sheet size.
        let (cell, size, middle) = if luxury {
            (icon::HAPPY, 30.0, vec2(15.0, 15.0))
        } else {
            (icon::BEAKER, 24.0, vec2(12.0, 17.0))
        };
        let at = centre - middle;
        draw_texture_ex(
            &self.icons,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                source: Some(icon_source(cell)),
                dest_size: Some(Vec2::splat(size)),
                ..Default::default()
            },
        );
    }
}

fn icon_source(cell: u32) -> Rect {
    Rect::new(1.0 + 31.0 * cell as f32, 1.0, 30.0, 30.0)
}

/// Where each of `count` icons starts along a bar, closing up to fit.
fn spread(left: f32, width: f32, icon: f32, spacing: f32, count: i32) -> impl Iterator<Item = f32> {
    let count = count.max(0);
    let step = if count > 1 {
        spacing.min((width - icon) / (count - 1) as f32)
    } else {
        0.0
    };
    (0..count).map(move |index| (left + index as f32 * step).floor())
}

/// Mood group order for citizen display: Happy, Content, Unhappy, Angry, Resister, specialists.
fn citizen_group(citizen: Citizen) -> usize {
    match citizen {
        Citizen::Happy => 0,
        Citizen::Content => 1,
        Citizen::Unhappy => 2,
        Citizen::Angry => 3,
        Citizen::Resister(_) => 4,
        Citizen::Entertainer
        | Citizen::Scientist
        | Citizen::Taxman
        | Citizen::Policeman
        | Citizen::CivilEngineer => 5,
    }
}

/// X coordinates for grouped citizens centered at `center_x` within 900px, inserting an
/// inter-group gap between non-empty mood groups.
fn citizen_positions(groups: &[usize], center_x: f32) -> Vec<f32> {
    const HEAD_W: f32 = 49.0;
    const BASE_STEP: f32 = 38.0;
    const GROUP_GAP: f32 = 14.0;
    const MAX_WIDTH: f32 = 900.0;

    if groups.is_empty() {
        return Vec::new();
    }
    let gaps = groups.windows(2).filter(|pair| pair[0] != pair[1]).count();
    let unscaled_span = (groups.len() - 1) as f32 * BASE_STEP + gaps as f32 * GROUP_GAP;
    let available = MAX_WIDTH - HEAD_W;
    let scale = if unscaled_span > available && unscaled_span > 0.0 {
        available / unscaled_span
    } else {
        1.0
    };
    let step = BASE_STEP * scale;
    let gap = GROUP_GAP * scale;
    let total_width = (unscaled_span * scale + HEAD_W).min(MAX_WIDTH);
    let left = center_x - total_width * 0.5;

    let mut xs = Vec::with_capacity(groups.len());
    let mut offset = 0.0_f32;
    for (i, &group) in groups.iter().enumerate() {
        if i > 0 {
            offset += step;
            if group != groups[i - 1] {
                offset += gap;
            }
        }
        xs.push((left + offset).floor());
    }
    xs
}

fn specialist_yield_icon(citizen: Citizen) -> Option<u32> {
    match citizen {
        Citizen::Entertainer => Some(icon::HAPPY),
        Citizen::Scientist => Some(icon::BEAKER),
        Citizen::Taxman => Some(icon::COIN),
        Citizen::Policeman => Some(icon::POLICE),
        Citizen::CivilEngineer => Some(icon::SHIELD),
        Citizen::Content
        | Citizen::Happy
        | Citizen::Angry
        | Citizen::Unhappy
        | Citizen::Resister(_) => None,
    }
}

fn garrison_window(len: usize, offset: usize, visible: usize) -> std::ops::Range<usize> {
    let start = offset.min(len.saturating_sub(visible));
    start..len.min(start + visible)
}

fn turns_label(verb: &str, turns: Option<i32>) -> String {
    match turns {
        Some(1) => format!("{verb} in 1 turn"),
        Some(turns) => format!("{verb} in {turns} turns"),
        None => format!("{verb} in -- turns"),
    }
}

impl Game {
    pub(in crate::client) fn city_manager_rect() -> Rect {
        Rect::new(
            ((screen_width() - SCREEN_SIZE.x) * 0.5).floor().max(0.0),
            ((screen_height() - SCREEN_SIZE.y) * 0.5).floor().max(0.0),
            SCREEN_SIZE.x,
            SCREEN_SIZE.y,
        )
    }

    pub(in crate::client) fn draw_city_manager(
        &self,
        assets: &Assets,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let Some(city) = self
            .play
            .selection
            .city
            .and_then(|id| self.sim.city_manager_view(id))
        else {
            return;
        };
        let art = &assets.city_screen;
        let screen = Self::city_manager_rect();
        let origin = screen.point();
        draw_rectangle(0.0, 0.0, screen_width(), screen_height(), BLACK);

        let window = Rect::new(origin.x + WINDOW.x, origin.y + WINDOW.y, WINDOW.w, WINDOW.h);
        self.draw_city_tiles_map(assets, &city, window, actions);
        sprite(
            &art.background,
            Rect::new(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y),
            origin,
        );
        // Only the window passes clicks on to the map.
        actions.retain(|(rect, _)| window.overlaps(rect));

        let domestic = self.sim.domestic_view(city.owner);
        let row = domestic.cities.iter().find(|row| row.id == city.id);
        self.draw_city_header(assets, &city, origin, actions);
        if let Some(row) = row {
            self.draw_citizens(art, &city, row, domestic.era, origin, actions);
            self.draw_city_yields(art, &city, row, origin, actions);
        }
        self.draw_city_stores(art, &city, row, origin);
        self.draw_city_lists(assets, &city, origin, actions);
        // A click anywhere else closes the production panel. This goes in
        // before the button and the panel, which take their own clicks.
        if self.play.city_panel.worklist_page.is_some() {
            actions.push((
                Rect::new(0.0, 0.0, screen_width(), screen_height()),
                UiAction::WorklistPage(None),
            ));
        }
        self.draw_production_button(assets, &city, row, origin, actions);
        if let Some(first) = self.play.city_panel.worklist_page {
            self.draw_production_queue(assets, &city, origin, first, actions);
        }
        if let Some(draft) = self.play.city_panel.governor_draft
            && city.owner == HUMAN
        {
            actions.clear();
            self.draw_city_governor(assets, draft, origin, actions);
        }
    }

    fn draw_city_header(
        &self,
        assets: &Assets,
        city: &CityManagerView,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let art = &assets.city_screen;
        let at = |x: f32, y: f32| origin + vec2(x, y);
        let text = |text: &str, x: f32, y: f32, size: f32| {
            draw_text(text, origin.x + x, origin.y + y, size, DARK_INK);
        };
        text("STRATEGIC RESOURCES", 17.0, 17.0, 13.0);
        let mut x = 30.0;
        for resource in STRATEGIC {
            if self.sim.city_has_resource_view(city.id, resource) {
                assets
                    .art_tileset
                    .draw_resource(resource, at(x, 52.0), vec2(RESOURCE_BOX, 40.0));
                x += 36.0;
            }
        }

        centred(
            &fit_text(&city.name, 26.0, 380.0),
            at(512.0, 26.0),
            26,
            DARK_INK,
        );
        if let Some(top) = self.sim.top_bar_view(city.owner) {
            centred(
                &format!("{} GOLD      {}", city.treasury, top.government_name),
                at(512.0, 60.0),
                14,
                DARK_INK,
            );
            centred(
                &format!("SIZE {}      {}", city.size, year_label(city.founded_year)),
                at(512.0, 77.0),
                14,
                DARK_INK,
            );
        }
        for (x, column, step) in [(368.0, 0.0, -1), (609.0, 1.0, 1)] {
            let hit = Rect::new(origin.x + x, origin.y + 31.0, 42.0, 47.0);
            let state = button_state(hit) as f32;
            sprite(
                &art.arrows,
                Rect::new(1.0 + 43.0 * column, 1.0 + 48.0 * state, 42.0, 47.0),
                hit.point(),
            );
            actions.push((hit, UiAction::ViewCity(step)));
        }

        text("CULTURE", 713.0, 17.0, 13.0);
        text(
            &format!("{} per turn", city.culture_per_turn),
            775.0,
            15.0,
            12.0,
        );
        let (label, filled) = match city.next_border_threshold {
            Some(target) if city.culture_per_turn > 0 => {
                let missing = (target - city.culture).max(0);
                let turns = (missing + city.culture_per_turn - 1) / city.culture_per_turn;
                let suffix = if turns == 1 { "turn" } else { "turns" };
                (
                    format!("Expand in {turns} {suffix}"),
                    city.culture as f32 / target as f32,
                )
            }
            Some(target) => (String::new(), city.culture as f32 / target as f32),
            None => (String::new(), 1.0),
        };
        draw_rectangle(
            origin.x + 720.0,
            origin.y + 37.0,
            106.0 * filled.clamp(0.0, 1.0),
            15.0,
            Color::from_rgba(232, 210, 90, 255),
        );
        if !label.is_empty() {
            centred(&label, at(773.0, 49.0), 12, DARK_INK);
        }
        let total = match city.next_border_threshold {
            Some(target) => format!("Total: {}/{target}", city.culture),
            None => format!("Total: {}", city.culture),
        };
        text(&total, 720.0, 70.0, 12.0);

        let hit = Rect::new(origin.x + 956.0, origin.y + 22.0, 36.0, 44.0);
        sprite(
            &art.close,
            Rect::new(1.0 + 37.0 * button_state(hit) as f32, 46.0, 36.0, 44.0),
            hit.point(),
        );
        actions.push((hit, UiAction::CloseCity));
    }

    /// The row of faces. Clicking a specialist moves them to the next job.
    fn draw_citizens(
        &self,
        art: &CityScreenArt,
        city: &CityManagerView,
        row: &CityListRow,
        era: usize,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let mut grouped: Vec<(usize, Citizen)> = row.citizens.iter().copied().enumerate().collect();
        grouped.sort_by_key(|&(index, citizen)| (citizen_group(citizen), index));
        let group_ids: Vec<usize> = grouped
            .iter()
            .map(|&(_, citizen)| citizen_group(citizen))
            .collect();
        let xs = citizen_positions(&group_ids, origin.x + 512.0);

        let mut resister_under_pointer = None;
        let mut highlighted = None;
        for (x, (index, citizen)) in xs.into_iter().zip(grouped) {
            let person = (city.id.get() as usize + index) % 10;
            let specialist = |job: usize| (era + 5 * (person % 2), 16 + job);
            let (column, line, job) = match citizen {
                Citizen::Content => (person, era * 4, None),
                Citizen::Happy => (person, era * 4 + 1, None),
                Citizen::Angry | Citizen::Resister(_) => (person, era * 4 + 2, None),
                Citizen::Unhappy => (person, era * 4 + 3, None),
                // The sheet's rows run entertainer, scientist, taxman; the
                // game's jobs run scientist, taxman, entertainer.
                Citizen::Entertainer => (specialist(0).0, 16, Some(2)),
                Citizen::Scientist => (specialist(1).0, 17, Some(0)),
                Citizen::Taxman => (specialist(2).0, 18, Some(1)),
                Citizen::Policeman => (specialist(2).0, 18, Some(3)),
                Citizen::CivilEngineer => (specialist(1).0, 17, Some(4)),
            };
            let at = vec2(x, origin.y + 448.0);
            if let Citizen::Resister(nation) = citizen
                && button_state(Rect::new(at.x, at.y, 38.0, 49.0)) > 0
            {
                resister_under_pointer = Some((at, nation));
            }
            sprite(
                &art.heads,
                Rect::new(
                    1.0 + column as f32 * 50.0,
                    1.0 + line as f32 * 50.0,
                    49.0,
                    49.0,
                ),
                at,
            );
            if let Some(badge) = specialist_yield_icon(citizen) {
                draw_texture_ex(
                    &art.icons,
                    at.x + 26.0,
                    at.y + 28.0,
                    WHITE,
                    DrawTextureParams {
                        source: Some(icon_source(badge)),
                        dest_size: Some(vec2(18.0, 18.0)),
                        ..Default::default()
                    },
                );
            }
            if let Some(job) = job
                && city.owner == HUMAN
            {
                let hit = Rect::new(at.x, at.y, 38.0, 49.0);
                if button_state(hit) > 0 {
                    highlighted = Some(at);
                }
                actions.push((hit, UiAction::CycleSpecialist(city.id, job)));
            }
        }
        // Over the heads, so a neighbor does not cover the frame.
        if let Some(at) = highlighted {
            sprite(&art.head_highlight, Rect::new(0.0, 0.0, 50.0, 50.0), at);
        }
        if let Some((at, nation)) = resister_under_pointer {
            let label = format!(
                "Resisting Laborer ({})",
                super::view_text::player_name(&self.sim, nation)
            );
            let size = measure_text(&label, None, 13, 1.0);
            let frame = Rect::new(at.x, at.y - 19.0, size.width + 10.0, 17.0);
            draw_rectangle(frame.x, frame.y, frame.w, frame.h, WHITE);
            draw_rectangle_lines(frame.x, frame.y, frame.w, frame.h, 1.0, BLACK);
            draw_text(&label, frame.x + 5.0, frame.y + 13.0, 13.0, BLACK);
        }
    }

    /// The production, food and commerce bars with their buttons.
    fn draw_city_yields(
        &self,
        art: &CityScreenArt,
        city: &CityManagerView,
        row: &CityListRow,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let icons = |cell: u32, left: f32, width: f32, y: f32, count: i32| {
            for x in spread(origin.x + left, width, 30.0, 30.0, count) {
                sprite(&art.icons, icon_source(cell), vec2(x, origin.y + y));
            }
        };
        let draw_yield_icons =
            |cell: u32, right: f32, max_w: f32, y: f32, net: i32, wasted: i32| {
                let net = net.max(0);
                let wasted = wasted.max(0);
                let total = net + wasted;
                let width = (30.0 * total as f32).min(max_w);
                let waste_tint = Color::from_rgba(140, 50, 50, 220);
                for (index, x) in
                    spread(origin.x + right - width, width, 30.0, 30.0, total).enumerate()
                {
                    let tint = if (index as i32) < wasted {
                        waste_tint
                    } else {
                        WHITE
                    };
                    draw_texture_ex(
                        &art.icons,
                        x,
                        origin.y + y,
                        tint,
                        DrawTextureParams {
                            source: Some(icon_source(cell)),
                            ..Default::default()
                        },
                    );
                }
            };
        let heading = |name: &str, rate: i32, loss: i32, loss_word: &str, y: f32, after: f32| {
            draw_text(name, origin.x + 294.0, origin.y + y, 13.0, DARK_INK);
            let detail = if loss > 0 {
                format!("{rate} per turn ({loss} {loss_word})")
            } else {
                format!("{rate} per turn")
            };
            draw_text(
                &detail,
                origin.x + after,
                origin.y + y - 2.0,
                12.0,
                DARK_INK,
            );
        };
        heading(
            "PRODUCTION",
            row.shields,
            city.wasted_shields,
            "wasted",
            523.0,
            380.0,
        );
        draw_yield_icons(
            icon::SHIELD,
            830.0,
            30.0 * 18.0,
            520.0,
            row.shields,
            city.wasted_shields,
        );

        let eaten = city.food_eaten;
        heading("FOOD", eaten + city.food_net, 0, "", 569.0, 338.0);
        let eaten_shown = eaten + city.food_net.min(0);
        icons(icon::FOOD, 292.0, 300.0, 566.0, eaten_shown);
        let surplus = city.food_net.max(0);
        let width = (30.0 * surplus as f32).min(170.0);
        icons(icon::FOOD, 770.0 - width, width, 566.0, surplus);

        heading(
            "COMMERCE",
            row.gold + row.science + row.luxury,
            city.corrupted_commerce,
            "corrupted",
            623.0,
            371.0,
        );
        let rates = self
            .sim
            .top_bar_view(city.owner)
            .map_or([0; 3], |top| top.rates);
        for (y, cell, symbol, amount, rate, corrupted) in [
            (
                636.0,
                icon::COIN,
                icon::TREASURY,
                row.gold,
                rates[1],
                city.corrupted_commerce,
            ),
            (668.0, icon::COIN, icon::BEAKER, row.science, rates[0], 0),
            (700.0, icon::COIN, icon::HAPPY, row.luxury, rates[2], 0),
        ] {
            draw_yield_icons(cell, 675.0, 380.0, y - 15.0, amount, corrupted);
            sprite(
                &art.icons,
                icon_source(symbol),
                origin + vec2(690.0, y - 15.0),
            );
            draw_text(
                format!("{amount} ({rate}%)"),
                origin.x + 722.0,
                origin.y + y + 5.0,
                12.0,
                DARK_INK,
            );
        }

        if city.owner != HUMAN {
            return;
        }
        let cell = |texture: &Texture2D, x: f32, width: f32, height: f32, step: f32, on: bool| {
            let hit = Rect::new(origin.x + x, origin.y + 524.0, width, height);
            let state = if on { button_state(hit) as f32 } else { 0.0 };
            sprite(
                texture,
                Rect::new(1.0 + step * state, 1.0, width, height),
                hit.point(),
            );
            hit
        };
        let governor = cell(&art.governor, 841.0, 20.0, 22.0, 21.0, true);
        if city.governor.active {
            draw_rectangle_lines(
                governor.x - 1.0,
                governor.y - 1.0,
                governor.w + 2.0,
                governor.h + 2.0,
                2.0,
                Color::from_rgba(60, 180, 75, 255),
            );
        }
        actions.push((governor, UiAction::CityGovernorPage));
        let can_rush = city.rush_cost.is_some_and(|cost| cost <= city.treasury)
            || city.pop_rush_cost.is_some();
        let hurry = cell(&art.hurry, 864.0, 20.0, 22.0, 21.0, can_rush);
        // Civ III's button also answers why a build cannot be hurried.
        if can_rush || city.hurry_refusal.is_some() {
            actions.push((hurry, UiAction::RushProduction(city.id)));
        }
        let draft = cell(&art.draft, 887.0, 19.0, 22.0, 20.0, city.can_draft);
        if city.can_draft {
            actions.push((draft, UiAction::DraftCitizen(city.id)));
        }
        if governor.contains(ui_pointer()) {
            let tip = if city.governor.active {
                "City Governor (active)"
            } else {
                "City Governor (inactive)"
            };
            draw_city_tip(tip, governor);
        }
        if draft.contains(ui_pointer()) {
            let tip = if city.can_draft {
                "Draft a citizen"
            } else if city.disorder {
                "Cannot draft during civil disorder"
            } else {
                "Cannot draft a citizen"
            };
            draw_city_tip(tip, draft);
        }
        if hurry.contains(ui_pointer()) {
            let tip = if let Some(refused) = city.hurry_refusal {
                hurry_refusal_tip(refused)
            } else if let Some(cost) = city.rush_cost {
                format!("Hurry: {cost} gold")
            } else if let Some(pop) = city.pop_rush_cost {
                format!("Hurry: {pop} citizen{}", if pop == 1 { "" } else { "s" })
            } else {
                "Cannot hurry".to_owned()
            };
            draw_city_tip(&tip, hurry);
        }
    }

    /// The growth box and the production box.
    fn draw_city_stores(
        &self,
        art: &CityScreenArt,
        city: &CityManagerView,
        row: Option<&CityListRow>,
        origin: Vec2,
    ) {
        let boxes = |full: u32, empty: u32, area: Rect, columns: i32, size: i32, stored: i32| {
            let rows = (size + columns - 1) / columns;
            let cell = vec2(area.w / columns as f32, area.h / rows as f32);
            for index in 0..size {
                let at = origin
                    + vec2(
                        area.x + (index % columns) as f32 * cell.x,
                        area.y + (index / columns) as f32 * cell.y,
                    );
                // The cell only spaces the icons; scaling to it would squash them.
                sprite(
                    &art.icons,
                    icon_source(if index < stored { full } else { empty }),
                    (at + cell * 0.5 - Vec2::splat(15.0)).floor(),
                );
            }
        };
        let columns = (city.growth_box / 10).clamp(2, 6);
        let growth = if city.disorder {
            "Civil disorder".to_owned()
        } else if city.growth_limited {
            "Growth limited".to_owned()
        } else if city.food_net < 0 {
            "SHORTAGE".to_owned()
        } else if city.food_net == 0 {
            "Zero Income".to_owned()
        } else {
            let turns = ((city.growth_box - city.food + city.food_net - 1) / city.food_net).max(1);
            turns_label("Growth", Some(turns))
        };
        centred(&growth, origin + vec2(835.0, 571.0), 12, DARK_INK);
        let width = 16.0 * columns as f32;
        boxes(
            icon::FOOD,
            icon::FOOD_SLOT,
            Rect::new(835.0 - width * 0.5 + 8.0, 589.0, width, 170.0),
            columns,
            city.growth_box,
            city.food,
        );
        let turns = row.and_then(|row| row.turns);
        centred(
            &turns_label("Complete", turns),
            origin + vec2(963.0, 619.0),
            12,
            DARK_INK,
        );
        // Ten rows as in Civ III; a costly wonder's columns slide together.
        let cost = city.production_cost.min(1000);
        let columns = ((cost + 9) / 10).max(1);
        // The first and last shields' centres stay 97 apart at most, which
        // leaves room for their own width inside the panel.
        let step = (97.0 / (columns - 1).max(1) as f32).min(14.0);
        let width = step * columns as f32;
        let progress = city.progress_on(city.production).0;
        boxes(
            icon::SHIELD,
            icon::SHIELD_SLOT,
            Rect::new(963.0 - width * 0.5, 628.0, width, 135.0),
            columns,
            cost,
            progress,
        );
        if city.production_cost > 0 && progress >= city.production_cost {
            let overflow = progress - city.production_cost;
            let text = if overflow > 0 {
                format!("+{overflow} overflow")
            } else {
                "Box full".to_owned()
            };
            centred(
                &text,
                origin + vec2(963.0, 761.0),
                11,
                Color::from_rgba(20, 110, 30, 255),
            );
        }
    }

    /// Improvements, luxuries, pollution and the garrison.
    fn draw_city_lists(
        &self,
        assets: &Assets,
        city: &CityManagerView,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let text = |text: &str, x: f32, y: f32, size: f32, color: Color| {
            draw_text(text, origin.x + x, origin.y + y, size, color);
        };
        text("IMPROVEMENTS", 11.0, 523.0, 13.0, DARK_INK);
        let look = Look::of(city);
        let built: Vec<_> = city.buildings.iter().filter(|item| item.built).collect();
        const ROWS: usize = 7;
        let pages = built.len().div_ceil(ROWS).max(1);
        let page = self.play.city_panel.buildings_page.min(pages - 1);
        for (index, item) in built.iter().skip(page * ROWS).take(ROWS).enumerate() {
            let y = 530.0 + index as f32 * 31.0;
            let hit = Rect::new(origin.x + 4.0, origin.y + y, 148.0, 31.0);
            draw_small_icon(assets, item.name, look, hit.point());
            let name = fit_text(item.name, 12.0, 112.0);
            text(&name, 40.0, y + 14.0, 12.0, DARK_INK);
            if city.owner == HUMAN && item.sale_price.is_some() {
                actions.push((hit, UiAction::AskSellBuilding(item.building)));
            }
        }
        if pages > 1 {
            let hit = Rect::new(origin.x + 100.0, origin.y + 510.0, 50.0, 18.0);
            text(
                &format!("{}/{pages} >", page + 1),
                108.0,
                523.0,
                12.0,
                DARK_INK,
            );
            actions.push((hit, UiAction::CityBuildingsPage((page + 1) % pages)));
        }

        text("LUXURIES", 162.0, 523.0, 13.0, DARK_INK);
        // One column as in Civ III; past four, two without the copy counts.
        let paired = city.luxuries.len() > 4;
        for (index, luxury) in city.luxuries.iter().enumerate() {
            let (column, row) = if paired {
                (index / 4, index % 4)
            } else {
                (0, index)
            };
            let top = 530.0 + row as f32 * 19.0;
            let mut left = 162.0 + column as f32 * 62.0;
            let (icon_left, faces_left, step) = if paired {
                (left, left + 18.0, 7.0)
            } else {
                text(
                    &format!("({})", luxury.copies),
                    left,
                    top + 15.0,
                    12.0,
                    DARK_INK,
                );
                left += 20.0;
                (left, left + 26.0, 15.0)
            };
            sprite(
                &assets.city_screen.luxuries,
                Rect::new(1.0 + 22.0 * luxury_cell(luxury.resource), 1.0, 21.0, 21.0),
                origin + vec2(icon_left, top),
            );
            for face in 0..luxury.faces {
                sprite(
                    &assets.city_screen.icons,
                    icon_source(icon::HAPPY),
                    origin + vec2(faces_left - 7.0 + face as f32 * step, top - 5.0),
                );
            }
            let hit = Rect::new(origin.x + icon_left, origin.y + top, 21.0, 19.0);
            if hit.contains(ui_pointer()) {
                draw_city_tip(view_text::luxury_name(luxury.resource), hit);
            }
        }
        text("POLLUTION", 162.0, 727.0, 13.0, DARK_INK);
        let signs = self.sim.city_pollution_view(city.id);
        for x in spread(162.0, 130.0, 30.0, 30.0, signs) {
            sprite(
                &assets.city_screen.icons,
                icon_source(icon::POLLUTION),
                origin + vec2(x, 737.0),
            );
        }

        text("GARRISON", 304.0, 727.0, 13.0, DARK_INK);
        let garrison = self.sim.human_units_at_view(city.x, city.y);
        let police = self.sim.city_police(city.id);
        let units: Vec<_> = garrison
            .iter()
            .filter_map(|unit| {
                let view = self.sim.unit_context_view_by_id(unit.id)?;
                Some((unit.id, view))
            })
            .collect();
        const GARRISON_FIT: usize = 14;
        const GARRISON_VISIBLE: usize = 13;
        let overflowing = units.len() > GARRISON_FIT;
        let window = if overflowing {
            let max_offset = units.len().saturating_sub(GARRISON_VISIBLE);
            let mut offset = GARRISON_SCROLL.with(|cell| {
                let (saved_city, saved_offset) = cell.get();
                if saved_city == Some(city.id.get()) {
                    saved_offset.min(max_offset)
                } else {
                    0
                }
            });
            let left_btn = Rect::new(origin.x + 296.0, origin.y + 734.0, 16.0, 24.0);
            let right_btn = Rect::new(origin.x + 738.0, origin.y + 734.0, 16.0, 24.0);
            let strip_rect = Rect::new(origin.x + 296.0, origin.y + 728.0, 460.0, 36.0);
            let pointer = ui_pointer();
            if macroquad::prelude::is_mouse_button_pressed(MouseButton::Left) {
                if left_btn.contains(pointer) {
                    offset = offset.saturating_sub(1);
                } else if right_btn.contains(pointer) {
                    offset = (offset + 1).min(max_offset);
                }
            }
            let (_, wheel) = mouse_wheel();
            if wheel != 0.0 && strip_rect.contains(pointer) {
                offset = if wheel > 0.0 {
                    offset.saturating_sub(1)
                } else {
                    (offset + 1).min(max_offset)
                };
            }
            GARRISON_SCROLL.with(|cell| cell.set((Some(city.id.get()), offset)));

            let mut draw_arrow = |btn: Rect, label: &str, enabled: bool| {
                let color = if !enabled {
                    FAINT
                } else if button_state(btn) > 0 {
                    BLACK
                } else {
                    DARK_INK
                };
                draw_rectangle_lines(btn.x, btn.y, btn.w, btn.h, 1.0, color);
                centred(label, vec2(btn.center().x, btn.y + 16.0), 14, color);
                actions.push((btn, UiAction::BlockMapClick));
            };
            draw_arrow(left_btn, "<", offset > 0);
            draw_arrow(right_btn, ">", offset < max_offset);
            garrison_window(units.len(), offset, GARRISON_VISIBLE)
        } else {
            GARRISON_SCROLL.with(|cell| cell.set((Some(city.id.get()), 0)));
            0..units.len()
        };
        let start_x = if overflowing { 316.0 } else { 296.0 };
        for (slot, (id, view)) in units[window].iter().enumerate() {
            let x = start_x + slot as f32 * 32.0;
            let centre = origin + vec2(x + 14.0, 746.0);
            let palette = self.sim.player_team_palette_view(view.owner);
            draw_small_unit(assets, view.kind.name(), palette, centre);
            let height = match view.max_hp {
                ..=6 => 4.0,
                7..=12 => 2.0,
                _ => 1.0,
            };
            let foot = centre + vec2(-14.0, 9.0);
            draw_health_segments(foot, vec2(2.0, height), 1.0, view.hp, view.max_hp);
            if police.contains(id) {
                draw_texture_ex(
                    &assets.city_screen.icons,
                    centre.x,
                    centre.y - 19.0,
                    WHITE,
                    DrawTextureParams {
                        source: Some(icon_source(icon::POLICE)),
                        dest_size: Some(vec2(20.0, 20.0)),
                        ..Default::default()
                    },
                );
            }
        }
    }

    /// The picture of what is being built, which opens the queue.
    fn draw_production_button(
        &self,
        assets: &Assets,
        city: &CityManagerView,
        row: Option<&CityListRow>,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let hit = Rect::new(origin.x + 905.0, origin.y + 516.0, 115.0, 95.0);
        let state = button_state(hit) as f32;
        sprite(
            &assets.city_screen.build,
            Rect::new(116.0 * state, 0.0, 115.0, 95.0),
            hit.point(),
        );
        let name = row.map_or(city.production_name.as_str(), |row| row.producing);
        let look = Look::of(city);
        let picture = hit.point() + vec2(33.0, 18.0);
        if !assets.city_screen.draw_building(name, look, picture, true) {
            draw_small_icon(assets, name, look, picture + vec2(9.0, 4.0));
        }
        let label = match row.and_then(|row| row.turns) {
            Some(turns) => {
                let unit = if turns == 1 { "turn" } else { "turns" };
                let suffix = format!(" ({turns} {unit})");
                let name_w = (104.0 - measure_cached(&suffix, 12).width).max(20.0);
                format!("{}{suffix}", fit_text(name, 12.0, name_w))
            }
            None => fit_text(name, 12.0, 104.0).into_owned(),
        };
        centred(&label, hit.point() + vec2(58.0, 76.0), 12, DARK_INK);
        if city.owner == HUMAN {
            let open = self.play.city_panel.worklist_page.is_none();
            actions.push((hit, UiAction::WorklistPage(open.then_some(0))));
        }
    }

    /// The queue and what can be built. Clicking builds it now; with Shift it
    /// joins the queue.
    fn draw_production_queue(
        &self,
        assets: &Assets,
        city: &CityManagerView,
        origin: Vec2,
        first: usize,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let panel = QUEUE_PANEL.offset(origin);
        sprite(
            &assets.city_screen.queue,
            Rect::new(0.0, 0.0, panel.w, panel.h),
            panel.point(),
        );
        actions.push((panel, UiAction::BlockMapClick));
        centred(
            "QUEUE (hold Shift to add)",
            vec2(panel.center().x, panel.y + 18.0),
            12,
            DARK_INK,
        );
        // The queued entries and, after them, the place the next one takes.
        let queued = city.worklist.len() + 1;
        let window = queue_window(queued, self.play.city_panel.queued_first);
        vertical_scrollbar(
            &assets.city_screen.scroll,
            vec2(panel.right() - 17.0, panel.y + 24.0),
            84.0,
            (window.start, queued, QUEUED_ROWS),
            actions,
            |up| UiAction::QueuedPage(scrolled(window.start, up, queued, QUEUED_ROWS)),
        );
        // Room for the scrollbar, when the queue needs one.
        let gutter = if queued > QUEUED_ROWS { 14.0 } else { 0.0 };
        // Clicking a queued entry takes it out.
        for index in window.clone() {
            let y = panel.y + 34.0 + (index - window.start) as f32 * 16.0;
            let Some(entry) = city.worklist.get(index) else {
                let line = format!("{}. Empty Slot", index + 2);
                draw_text(&line, panel.x + 10.0, y, 12.0, EMPTY_SLOT);
                continue;
            };
            let hit = Rect::new(panel.x + 6.0, y - 12.0, panel.w - 12.0 - gutter, 16.0);
            if hit.contains(ui_pointer()) {
                draw_rectangle(hit.x, hit.y, hit.w, hit.h, HOVER);
            }
            let note = if !entry.available {
                " (unavailable)".to_owned()
            } else if entry.target != entry.production {
                format!(" (now {})", entry.target_name)
            } else {
                String::new()
            };
            let turns_text = if entry.available {
                match production_cost(city, entry.target) {
                    Some(cost) if cost > 0 => {
                        let (_, rate) = city.progress_on(entry.target);
                        if rate > 0 {
                            let turns = (cost + rate - 1) / rate;
                            let unit = if turns == 1 { "turn" } else { "turns" };
                            format!("{turns} {unit}")
                        } else {
                            "--".to_owned()
                        }
                    }
                    _ => String::new(),
                }
            } else {
                String::new()
            };
            let turns_w = if turns_text.is_empty() {
                0.0
            } else {
                measure_cached(&turns_text, 12).width + 6.0
            };
            let line = format!("{}. {}{note}", index + 2, entry.name);
            let line = fit_text(&line, 12.0, hit.w - 8.0 - turns_w);
            draw_text(&line, panel.x + 10.0, y, 12.0, DARK_INK);
            if !turns_text.is_empty() {
                draw_text(&turns_text, hit.right() - turns_w + 2.0, y, 12.0, DARK_INK);
            }
            actions.push((
                hit,
                UiAction::EditWorklist(city.id, WorklistEdit::Remove(index)),
            ));
        }
        let divide = panel.y + CHOICES_TOP + 4.0;
        draw_line(
            panel.x + 6.0,
            divide,
            panel.right() - 6.0,
            divide,
            1.0,
            FAINT,
        );

        let choices = city.build_choices();
        let (first, page) = visible_page(&choices, first, QUEUE_ROWS);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        for (index, choice) in page {
            let (production, name) = (choice.production, choice.name);
            let gutter = if choices.len() > QUEUE_ROWS {
                14.0
            } else {
                0.0
            };
            let hit = Rect::new(
                panel.x + 4.0,
                panel.y + 118.0 + index as f32 * 42.0,
                panel.w - 8.0 - gutter,
                40.0,
            );
            let enabled = if shift {
                choice.can_queue
            } else {
                choice.can_change
            };
            if enabled && hit.contains(ui_pointer()) {
                draw_rectangle(hit.x, hit.y, hit.w, hit.h, HOVER);
            }
            let color = if enabled { DARK_INK } else { FAINT };
            draw_small_icon(assets, name, Look::of(city), hit.point() + vec2(2.0, 4.0));
            let (stored, rate) = city.progress_on(production);
            let turns = if rate > 0 {
                let missing = (choice.cost - stored).max(1);
                let n = (missing + rate - 1) / rate;
                let unit = if n == 1 { "turn" } else { "turns" };
                format!("{n} {unit}")
            } else {
                "--".to_owned()
            };
            let cost_rate = format!("{} ({rate}/t)", choice.cost);
            let turns_w = measure_cached(&turns, 12).width;
            let cost_w = measure_cached(&cost_rate, 11).width;
            let right_w = turns_w.max(cost_w) + 6.0;
            let label = fit_text(name, 12.0, (hit.w - 44.0 - right_w).max(40.0));
            // A unit's attack, defence and moves go under its name.
            if let Production::Unit(kind) = production {
                let stats = kind.stats();
                let stats = format!("{}.{}.{}", stats.attack, stats.defense, stats.moves);
                draw_text(&label, hit.x + 40.0, hit.y + 18.0, 12.0, color);
                draw_text(&stats, hit.x + 40.0, hit.y + 32.0, 12.0, color);
            } else {
                draw_text(&label, hit.x + 40.0, hit.y + 24.0, 12.0, color);
            }
            draw_text(
                &turns,
                hit.right() - turns_w - 4.0,
                hit.y + 18.0,
                12.0,
                color,
            );
            draw_text(
                &cost_rate,
                hit.right() - cost_w - 4.0,
                hit.y + 32.0,
                11.0,
                color,
            );
            if enabled {
                actions.push((
                    hit,
                    if shift {
                        UiAction::EditWorklist(city.id, WorklistEdit::Append(production))
                    } else {
                        UiAction::Produce(production)
                    },
                ));
            }
        }
        let count = choices.len();
        vertical_scrollbar(
            &assets.city_screen.scroll,
            vec2(panel.right() - 17.0, panel.y + 118.0),
            208.0,
            (first, count, QUEUE_ROWS),
            actions,
            |up| UiAction::WorklistPage(Some(scrolled(first, up, count, QUEUE_ROWS))),
        );
    }

    /// The mouse wheel over the production panel scrolls the list under it.
    pub(in crate::client) fn scroll_production_panel(&mut self) {
        let (_, wheel) = mouse_wheel();
        let Some(first) = self.play.city_panel.worklist_page else {
            return;
        };
        let panel = QUEUE_PANEL.offset(Self::city_manager_rect().point());
        let pointer = ui_pointer();
        if wheel == 0.0 || !panel.contains(pointer) {
            return;
        }
        let Some(city) = self
            .play
            .selection
            .city
            .and_then(|id| self.sim.city_manager_view(id))
        else {
            return;
        };
        let up = wheel > 0.0;
        if pointer.y < panel.y + CHOICES_TOP {
            let len = city.worklist.len() + 1;
            self.play.city_panel.queued_first =
                scrolled(self.play.city_panel.queued_first, up, len, QUEUED_ROWS);
        } else {
            let len = city.build_choices().len();
            self.play.city_panel.worklist_page = Some(scrolled(first, up, len, QUEUE_ROWS));
        }
    }
}

#[derive(Clone, Copy)]
struct Look {
    era: usize,
    culture: usize,
}

impl Look {
    fn of(city: &CityManagerView) -> Self {
        Self {
            era: city.era_index.min(3),
            culture: city.culture_group,
        }
    }
}

/// The building's or unit's small picture from the Civilopedia index.
fn draw_small_icon(assets: &Assets, name: &str, look: Look, at: Vec2) {
    if assets.city_screen.draw_building(name, look, at, false) {
        return;
    }
    // Units have no picture on the building sheets.
    let size = 32.0;
    if let Some(icon) = assets.research.unlocks.get(&research_art::icon_key(name)) {
        draw_texture_ex(
            icon,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(size, size)),
                ..Default::default()
            },
        );
    }
}

fn production_cost(city: &CityManagerView, production: Production) -> Option<i32> {
    match production {
        Production::Unit(kind) => city.units.iter().find(|u| u.kind == kind).map(|u| u.cost),
        Production::Building(building) => city
            .buildings
            .iter()
            .find(|b| b.building == building)
            .map(|b| b.cost),
    }
}

fn hurry_refusal_tip(refusal: crate::sim::HurryRefusal) -> String {
    match refusal {
        crate::sim::HurryRefusal::Revolt => "Cannot hurry during anarchy".to_owned(),
        crate::sim::HurryRefusal::Government => "Government cannot hurry".to_owned(),
        crate::sim::HurryRefusal::Resistance => "Cannot hurry while resisting".to_owned(),
        crate::sim::HurryRefusal::Disorder => "Cannot hurry during civil disorder".to_owned(),
        crate::sim::HurryRefusal::Cannot => "Cannot hurry this item".to_owned(),
        crate::sim::HurryRefusal::NotNecessary => "Production already complete".to_owned(),
        crate::sim::HurryRefusal::NotEnoughPeople => "Not enough citizens to hurry".to_owned(),
        crate::sim::HurryRefusal::NotEnoughGold(cost) => format!("Need {cost} gold to hurry"),
    }
}

fn draw_city_tip(text: &str, anchor: Rect) {
    let width = measure_cached(text, 13).width + 10.0;
    let rect = Rect::new(
        anchor.center().x - width * 0.5,
        anchor.y - 20.0,
        width,
        18.0,
    );
    draw_rectangle(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        Color::from_rgba(250, 238, 204, 255),
    );
    draw_text(text, rect.x + 5.0, rect.y + 13.0, 13.0, DARK_INK);
}

impl CityMapLayout {
    /// Civ III's own tile size on the city screen.
    pub(in crate::client) fn native(bounds: Rect) -> Self {
        Self {
            bounds,
            tile_w: 128.0,
            tile_h: 64.0,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_list_scrolls_a_row_and_stops_on_its_last_page() {
        use super::scrolled;
        assert_eq!(scrolled(0, true, 9, 5), 0);
        assert_eq!(scrolled(0, false, 9, 5), 1);
        assert_eq!(scrolled(4, false, 9, 5), 4);
        // A queue left past its end, as after adding to it, steps from the end.
        assert_eq!(scrolled(usize::MAX, true, 9, 5), 3);
        assert_eq!(scrolled(0, false, 3, 5), 0);
    }

    use super::*;

    #[test]
    fn a_long_queue_can_be_paged_to_every_entry() {
        assert_eq!(queue_window(3, 0), 0..3);
        assert_eq!(queue_window(12, 0), 0..5);
        assert_eq!(queue_window(12, 5), 5..10);
        // Past the end shows the last full page, as after adding an entry.
        assert_eq!(queue_window(12, usize::MAX), 7..12);
        assert_eq!(queue_window(0, usize::MAX), 0..0);
    }

    #[test]
    fn building_pictures_are_found_by_row_and_what_they_vary_with() {
        let rows =
            building_rows("#ICON_BLDG_Test_Hall\nERA\n7\na.pcx\n#ICON_BLDG_Hut\nSINGLE\n2\n");
        assert_eq!(
            rows[&research_art::icon_key("Test Hall")],
            (Variant::Era, 7)
        );
        assert_eq!(rows[&research_art::icon_key("Hut")], (Variant::Single, 2));
    }

    #[test]
    fn crowded_bars_close_their_icons_up() {
        let loose: Vec<_> = spread(10.0, 300.0, 30.0, 30.0, 3).collect();
        assert_eq!(loose, [10.0, 40.0, 70.0]);
        let tight: Vec<_> = spread(0.0, 300.0, 30.0, 30.0, 28).collect();
        assert_eq!(*tight.last().unwrap(), 270.0);
        assert_eq!(spread(0.0, 300.0, 30.0, 30.0, -2).count(), 0);
    }

    #[test]
    fn citizen_mood_groups_insert_inter_group_gaps() {
        let xs = citizen_positions(&[0, 0, 1, 5], 512.0);
        assert_eq!(xs.len(), 4);
        assert_eq!(xs[1] - xs[0], 38.0);
        assert!(xs[2] - xs[1] > 38.0);
        assert!(xs[3] - xs[2] > 38.0);
    }

    #[test]
    fn garrison_window_clamps_to_visible_slice() {
        assert_eq!(garrison_window(20, 0, 13), 0..13);
        assert_eq!(garrison_window(20, 4, 13), 4..17);
        assert_eq!(garrison_window(20, 99, 13), 7..20);
        assert_eq!(garrison_window(5, 3, 13), 0..5);
    }
}
