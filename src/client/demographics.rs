//! The demographics screen, with the five greatest cities beside it.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::{centred, exit_box, sprite};
use super::media::MediaResolver;
use super::research_tree::SCREEN_SIZE;
use super::script_text;
use super::*;
use crate::sim::{DemographicsView, Statistic};

pub(super) struct DemographicsArt {
    background: Texture2D,
    exit: Texture2D,
    /// Civ III's `#DEMO_WIN`.
    labels: Vec<String>,
}

impl DemographicsArt {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let art = |name: &str| -> AssetResult<Texture2D> {
            let path = media.resolve(&format!("Art/{name}.pcx"))?;
            let bytes =
                std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
            let image = super::tileset::decode_pcx(&bytes, &[254, 255])
                .map_err(|error| AssetError::decode(&path, error))?;
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Nearest);
            Ok(texture)
        };
        Ok(Self {
            background: art("Advisors/demographics")?,
            exit: art("exitBox-backgroundStates")?,
            labels: script_text::labels(&script_text::read(media, "labels.txt")?, "DEMO_WIN"),
        })
    }

    /// A line as Civ III words it, or `ours` if its file lacks it.
    fn label<'a>(&'a self, index: usize, ours: &'a str) -> &'a str {
        self.labels.get(index).map_or(ours, String::as_str)
    }
}

const INK: Color = Color::new(0.1, 0.08, 0.05, 1.0);
/// Civ III writes the rows we lead in blue.
const LEADING: Color = Color::new(0.1, 0.42, 0.72, 1.0);
const HEADER: Color = Color::new(0.8, 0.12, 0.08, 1.0);
const WONDER_FRAME: Color = Color::new(0.95, 0.9, 0.1, 1.0);

/// Middles of the name, value and rank columns.
const COLUMNS: [f32; 3] = [621.0, 798.0, 925.0];
const FIRST_ROW: f32 = 161.0;
const ROW: f32 = 42.0;
/// Each city's band, and where its wonder pictures start.
const CITY_ROW: f32 = 122.0;
const WONDERS: Vec2 = Vec2::new(231.0, 101.0);
const WONDERS_ACROSS: usize = 8;
const WONDER_CELL: f32 = 33.0;

/// Capitals set apart, as Civ III writes these headings.
fn spaced(words: &str) -> String {
    words
        .chars()
        .map(String::from)
        .collect::<Vec<_>>()
        .join(" ")
}

/// A figure as Civ III writes it.
fn written(art: &DemographicsArt, statistic: Statistic, value: i64) -> String {
    let unit = |index, ours| format!("{value} {}", art.label(index, ours));
    match statistic {
        Statistic::Approval | Statistic::Literacy | Statistic::Disease => unit(15, "%"),
        Statistic::Population | Statistic::Productivity => value.to_string(),
        Statistic::Gnp => unit(17, "million"),
        Statistic::Goods => unit(18, "megatons"),
        Statistic::Land => unit(19, "square miles"),
        Statistic::Pollution => unit(20, "tons"),
        Statistic::LifeExpectancy | Statistic::MilitaryService => unit(21, "years"),
        Statistic::FamilySize => unit(22, "children"),
        Statistic::Income => unit(23, "per capita"),
    }
}

fn draw_figures(art: &DemographicsArt, view: &DemographicsView, origin: Vec2) {
    let at = |column: usize, y: f32| origin + vec2(COLUMNS[column], y);
    centred(art.label(24, "Rank"), at(2, 118.0), 15, HEADER);
    let names = [
        "Approval Rating",
        "Population",
        "GNP",
        "Mfg. Goods",
        "Land Area",
        "Literacy",
        "Disease",
        "Pollution",
        "Life Expectancy",
        "Family Size",
        "Military Service",
        "Annual Income",
        "Productivity",
    ];
    for (index, statistic) in Statistic::ALL.into_iter().enumerate() {
        let figure = view.figure(statistic);
        let y = FIRST_ROW + index as f32 * ROW;
        let ink = if figure.rank == 1 { LEADING } else { INK };
        centred(art.label(2 + index, names[index]), at(0, y), 15, ink);
        centred(&written(art, statistic, figure.value), at(1, y), 15, ink);
        centred(&figure.rank.to_string(), at(2, y), 15, INK);
    }
}

impl Game {
    pub(super) fn draw_demographics(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.demographics;
        let view = self.sim.demographics_view(HUMAN);
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
        let mut actions = Vec::new();
        sprite(
            &art.background,
            Rect::new(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y),
            origin,
        );
        for (index, middle, ours) in [(0, 288.0, "TOP 5 CITIES"), (1, 756.0, "DEMOGRAPHICS")] {
            let title = spaced(art.label(index, ours));
            centred(&title, origin + vec2(middle, 52.0), 24, INK);
        }
        draw_figures(art, &view, origin);
        for (row, great) in view.cities.iter().enumerate() {
            let down = vec2(0.0, row as f32 * CITY_ROW);
            let middle = origin + vec2(138.0, 140.0) + down;
            self.draw_observed_city(assets, &great.city, middle, 1.0 / WORLD_ART_SCALE);
            // The label hangs below the point it is given.
            let label_top = origin.y + 181.0 + down.y;
            let anchor = vec2(middle.x, label_top - super::city_bar::label_top(0.0, 1.0));
            self.draw_city_label_at_zoom(assets, &great.city, anchor, 1.0);
            for (index, name) in great.wonders.iter().take(2 * WONDERS_ACROSS).enumerate() {
                let cell = vec2(
                    (index % WONDERS_ACROSS) as f32,
                    (index / WONDERS_ACROSS) as f32,
                );
                let at = origin + WONDERS + down + cell * WONDER_CELL;
                assets.city_screen.draw_wonder(name, at);
                draw_rectangle_lines(at.x, at.y, WONDER_CELL, WONDER_CELL, 2.0, WONDER_FRAME);
            }
        }
        exit_box(
            &art.exit,
            origin,
            UiAction::ToggleDemographics,
            &mut actions,
        );
        actions
    }
}
