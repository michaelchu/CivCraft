//! The Trade Advisor: the goods we have and move, our cities' links to the
//! capital, and what each known civilization could sell us.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::{centred, sprite, wrap};
use super::media::MediaResolver;
use super::research_tree::SCREEN_SIZE;
use super::script_text::{self, Line};
use super::*;
use crate::sim::{TradeAdvice, TradePartner, TradeView};
use crate::world::Resource;
use std::collections::HashMap;

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);
const GREEN_INK: Color = Color::new(0.07, 0.45, 0.1, 1.0);
const RED_INK: Color = Color::new(0.75, 0.08, 0.05, 1.0);
const CITY_ROWS: usize = 21;
/// Rows on the art's lines, as the unconnected cities and partners are.
const RULED_ROWS: usize = 8;
/// The left edges of the two city columns and of the partners.
const COLUMNS: [f32; 3] = [96.0, 295.0, 588.0];

pub(super) struct TradeArt {
    screen: Texture2D,
    advisor: Texture2D,
    speech: Texture2D,
    exit: Texture2D,
    scroll: Texture2D,
    labels: Vec<String>,
    advice: HashMap<String, Line>,
}

impl TradeArt {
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
        let labels = script_text::read(media, "labels.txt")?;
        Ok(Self {
            screen: art("Advisors/trade")?,
            advisor: art("SmallHeads/popupTRADE")?,
            speech: art("Advisors/dialogbox")?,
            exit: art("exitBox-backgroundStates")?,
            scroll: art("scroll")?,
            labels: script_text::labels(&labels, "TRADE_ADVISOR"),
            advice: script_text::advice(&script_text::read(media, "script.txt")?),
        })
    }

    /// Any advisor's line from the script, if the file has it.
    pub(super) fn advisor_line(&self, tag: &str) -> Option<&str> {
        self.advice.get(tag).map(|line| line.words.as_str())
    }

    /// A heading as Civ III names it, or `ours` if its file lacks it.
    fn label<'a>(&'a self, index: usize, ours: &'a str) -> &'a str {
        self.labels.get(index).map_or(ours, String::as_str)
    }

    /// The advisor's remark and the mood to say it in.
    fn remark(&self, advice: &TradeAdvice) -> (String, usize) {
        let (tag, ours) = match advice {
            TradeAdvice::NothingToTrade => {
                ("TRADEADVICEWEHAVENOTHING", "We have nothing to trade.")
            }
            TradeAdvice::OneSource(_) => {
                ("TRADEADVICEMORE", "We have only one source of $RESOURCE0.")
            }
            TradeAdvice::NeedRoute(_) => (
                "TRADEADVICEROUTE",
                "We need a trade route to the $CIVNOUN0.",
            ),
            TradeAdvice::AcquireMore => ("TRADEADVICEACQUIREMORE", "We should find more goods."),
            TradeAdvice::TradeMore => ("TRADEADVICERANK", "We should trade more."),
        };
        let line = self.advice.get(tag);
        let words = line.map_or(ours, |line| line.words.as_str());
        let words = match advice {
            TradeAdvice::OneSource(resource) => {
                words.replace("$RESOURCE0", &format!("{resource:?}"))
            }
            TradeAdvice::NeedRoute(noun) => words.replace("$CIVNOUN0", noun),
            _ => words.to_owned(),
        };
        (words, line.map_or(script_text::SAD, |line| line.mood))
    }
}

/// The scrollbar of each column, its right edge.
const BARS: [f32; 3] = [236.0, 502.0, 965.0];
const BAR_TOP: f32 = 343.0;
const BAR_BOTTOM: f32 = 705.0;
const ARROW: f32 = 10.0;

/// How far down its track the thumb sits.
fn thumb_offset(first: usize, count: usize, rows: usize, height: f32) -> f32 {
    let travel = height - 3.0 * ARROW;
    travel * first as f32 / count.saturating_sub(rows).max(1) as f32
}

/// Civ III's list scrollbar, for a list with more entries than rows. `list` is
/// the first row shown, the entries and the rows; `step` is what an arrow asks.
pub(super) fn vertical_scrollbar(
    sheet: &Texture2D,
    at: Vec2,
    height: f32,
    (first, count, rows): (usize, usize, usize),
    actions: &mut Vec<(Rect, UiAction)>,
    step: impl Fn(bool) -> UiAction,
) {
    if count <= rows {
        return;
    }
    let (x, top) = (at.x, at.y);
    let bottom = top + height - ARROW;
    // The track is tiled: stretching it turns its grain into stripes.
    let mut y = top + ARROW;
    while y < bottom {
        let height = (bottom - y).min(20.0);
        sprite(sheet, Rect::new(10.0, 139.0, ARROW, height), vec2(x, y));
        y += height;
    }
    draw_texture_ex(
        sheet,
        x,
        top + ARROW + thumb_offset(first, count, rows, height),
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(46.0, 139.0, 20.0, 20.0)),
            dest_size: Some(vec2(ARROW, ARROW)),
            ..Default::default()
        },
    );
    // The sheet holds the down arrows above the up arrows.
    for (y, source_y, up) in [(top, 15.0, true), (bottom, 2.0, false)] {
        let hit = Rect::new(x, y, ARROW, ARROW);
        let hover = hit.contains(Vec2::from(mouse_position()));
        let source_x = if hover { 131.0 } else { 118.0 };
        sprite(
            sheet,
            Rect::new(source_x, source_y, ARROW, ARROW),
            hit.point(),
        );
        actions.push((hit, step(up)));
    }
}

/// The scrollbar of one of this screen's columns.
fn scrollbar(
    art: &TradeArt,
    origin: Vec2,
    column: usize,
    first: usize,
    count: usize,
    rows: usize,
    actions: &mut Vec<(Rect, UiAction)>,
) {
    vertical_scrollbar(
        &art.scroll,
        origin + vec2(BARS[column], BAR_TOP),
        BAR_BOTTOM - BAR_TOP,
        (first, count, rows),
        actions,
        |up| UiAction::TradeScroll(column, up),
    );
}

/// The size `draw_resource` needs to draw a 49 pixel icon unscaled and centred:
/// it takes 44% of the width, a map tile's share.
const NATIVE_ICON: Vec2 = Vec2::new(49.0 / 0.44, 0.0);

/// Icons in a row from `start`, closing up when there are too many to fit.
fn goods(assets: &Assets, resources: &[Resource], start: Vec2, width: f32) {
    let step = (width / resources.len().max(1) as f32).min(36.0);
    for (index, &resource) in resources.iter().enumerate() {
        let at = start + vec2(index as f32 * step + 14.0, 0.0);
        if !assets.art_tileset.draw_resource(resource, at, NATIVE_ICON) {
            draw_text(format!("{resource:?}"), at.x - 14.0, at.y, 13.0, INK);
        }
    }
}

/// The partners column: those we can trade with, then a heading (`None`) and
/// those we cannot reach or are fighting.
fn partner_rows(partners: &[TradePartner]) -> Vec<Option<&TradePartner>> {
    let (open, closed): (Vec<_>, Vec<_>) = partners.iter().partition(|partner| partner.open);
    let heading = (!closed.is_empty()).then_some(None);
    open.into_iter()
        .map(Some)
        .chain(heading)
        .chain(closed.into_iter().map(Some))
        .collect()
}

impl Game {
    pub(super) fn scroll_trade_list(&mut self) {
        let (_, wheel) = mouse_wheel();
        if wheel == 0.0 {
            return;
        }
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
        let x = mouse_position().0 - origin.x;
        let column = COLUMNS.iter().rposition(|&left| x >= left).unwrap_or(0);
        self.step_trade_list(column, wheel > 0.0);
    }

    pub(super) fn step_trade_list(&mut self, column: usize, up: bool) {
        let view = self.sim.trade_view(HUMAN);
        let (count, rows) = [
            (view.trading_cities.len(), CITY_ROWS),
            (view.unconnected_cities.len(), RULED_ROWS),
            (partner_rows(&view.partners).len(), RULED_ROWS),
        ][column];
        let scroll = &mut self.trade_scroll[column];
        *scroll = if up {
            scroll.saturating_sub(1)
        } else {
            *scroll + 1
        }
        .min(count.saturating_sub(rows));
    }

    pub(super) fn draw_trade_list(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.trade;
        let view: TradeView = self.sim.trade_view(HUMAN);
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
        let at = |x: f32, y: f32| origin + vec2(x, y);
        let mut actions = Vec::new();
        let write = |text: &str, x: f32, y: f32, color: Color| {
            let place = at(x, y);
            draw_text(text, place.x, place.y, 15.0, color);
        };

        clear_background(Color::from_rgba(23, 19, 13, 255));
        draw_texture(&art.screen, origin.x, origin.y, WHITE);
        centred(art.label(0, "TRADE ADVISOR"), at(470.0, 43.0), 30, INK);
        let heading = art.label(1, "Trade Agreements");
        write(&format!("{} - {heading}", view.nation), 97.0, 101.0, INK);

        let rows = [
            (art.label(2, "Local"), &view.local, 142.0),
            (art.label(3, "Import"), &view.imports, 202.0),
            (art.label(4, "Export"), &view.exports, 261.0),
        ];
        for (name, resources, y) in rows {
            write(name, 98.0, y + 4.0, INK);
            goods(assets, resources, at(166.0, y), 600.0);
        }

        let name = art.label(5, "Trading Cities");
        write(name, COLUMNS[0], 346.0, GREEN_INK);
        let count = view.trading_cities.len();
        let first = self.trade_scroll[0].min(count.saturating_sub(CITY_ROWS));
        let shown = view.trading_cities.iter().skip(first).take(CITY_ROWS);
        for (row, city) in shown.enumerate() {
            write(city, COLUMNS[0], 376.0 + row as f32 * 16.0, GREEN_INK);
        }
        scrollbar(art, origin, 0, first, count, CITY_ROWS, &mut actions);

        let name = art.label(8, "Unconnected Cities");
        write(name, COLUMNS[1], 346.0, RED_INK);
        let count = view.unconnected_cities.len();
        let first = self.trade_scroll[1].min(count.saturating_sub(RULED_ROWS));
        let shown = view.unconnected_cities.iter().skip(first).take(RULED_ROWS);
        for (row, (city, stranded)) in shown.enumerate() {
            let y = 385.0 + row as f32 * 44.0;
            write(city, COLUMNS[1], y + 4.0, RED_INK);
            goods(assets, stranded, at(404.0, y), 90.0);
        }
        scrollbar(art, origin, 1, first, count, RULED_ROWS, &mut actions);

        write(art.label(11, "Can trade with"), COLUMNS[2], 345.0, RED_INK);
        if view.partners.is_empty() {
            let none = art.label(14, "We know of no one to trade with.");
            for (row, line) in wrap(none, 15, 340.0).iter().enumerate() {
                write(line, COLUMNS[2], 389.0 + row as f32 * 18.0, INK);
            }
        }
        let rows = partner_rows(&view.partners);
        let first = self.trade_scroll[2].min(rows.len().saturating_sub(RULED_ROWS));
        for (row, partner) in rows.iter().skip(first).take(RULED_ROWS).enumerate() {
            let y = 385.0 + row as f32 * 44.0;
            if let Some(partner) = partner {
                write(&partner.name, COLUMNS[2], y + 4.0, INK);
                goods(assets, &partner.offers, at(700.0, y), 240.0);
            } else {
                let closed = art.label(12, "Cannot Trade With");
                write(closed, COLUMNS[2], y + 4.0, RED_INK);
            }
        }
        let count = rows.len();
        scrollbar(art, origin, 2, first, count, RULED_ROWS, &mut actions);

        // The advisor, with the remark below.
        let (words, mood) = art.remark(&view.advice);
        sprite(
            &art.advisor,
            Rect::new(
                1.0 + mood as f32 * 150.0,
                view.era as f32 * 150.0 + 40.0,
                149.0,
                110.0,
            ),
            at(860.0, 0.0),
        );
        let speech = at(806.0, 109.0);
        draw_texture(&art.speech, speech.x, speech.y, WHITE);
        for (row, line) in wrap(&words, 15, 185.0).iter().enumerate() {
            let y = speech.y + 22.0 + row as f32 * 16.0;
            draw_text(line, speech.x + 11.0, y, 15.0, INK);
        }

        super::city_list::exit_box(&art.exit, origin, UiAction::ToggleTradeList, &mut actions);
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partners_out_of_reach_come_after_their_own_heading() {
        let partner = |name: &str, open| TradePartner {
            name: name.to_owned(),
            open,
            offers: Vec::new(),
        };
        let partners = [partner("Far", false), partner("Near", true)];
        let names: Vec<_> = partner_rows(&partners)
            .into_iter()
            .map(|row| row.map(|partner| partner.name.as_str()))
            .collect();
        assert_eq!(names, [Some("Near"), None, Some("Far")]);
    }

    #[test]
    fn the_thumb_runs_from_the_top_of_its_track_to_the_bottom() {
        assert_eq!(thumb_offset(0, 25, 21, BAR_BOTTOM - BAR_TOP), 0.0);
        let end = BAR_BOTTOM - BAR_TOP - 3.0 * ARROW;
        assert_eq!(thumb_offset(4, 25, 21, BAR_BOTTOM - BAR_TOP), end);
    }
}
