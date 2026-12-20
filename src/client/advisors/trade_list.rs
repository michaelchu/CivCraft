//! The Trade Advisor: the goods we have and move, our cities' links to the
//! capital, and what each known civilization could sell us.

use super::asset_error::AssetResult;
use super::list_state::{highlight_hovered_row, last_first_row, step_scroll, visible_page};
use super::media::MediaResolver;
use super::script_text::{self, Line};
use super::{
    Assets, Color, Game, HUMAN, Rect, Texture2D, UiAction, Vec2, WHITE, clear_background,
    draw_text, draw_texture, mouse_position, mouse_wheel, vec2,
};
use crate::client::ui::{
    INK, advisor_head, centred, exit_box, screen_origin, speech_bubble, vertical_scrollbar, wrap,
};
use crate::sim::{TradeAdvice, TradePartner};
use crate::world::Resource;
use std::collections::HashMap;

const GREEN_INK: Color = Color::new(0.07, 0.45, 0.1, 1.0);
const RED_INK: Color = Color::new(0.75, 0.08, 0.05, 1.0);
const CITY_ROWS: usize = 21;
/// Rows on the art's lines, as the unconnected cities and partners are.
const RULED_ROWS: usize = 8;
/// The left edges of the two city columns and of the partners.
const COLUMNS: [f32; 3] = [96.0, 295.0, 588.0];

pub(in crate::client) struct TradeArt {
    screen: Texture2D,
    advisor: Texture2D,
    speech: Texture2D,
    exit: Texture2D,
    scroll: Texture2D,
    labels: Vec<String>,
    advice: HashMap<String, Line>,
}

impl TradeArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let art = |name: &str| crate::client::ui::art(media, name);
        let labels = script_text::read(media, "labels.txt")?;
        Ok(Self {
            screen: art("Advisors/trade")?,
            advisor: art("SmallHeads/popupTRADE")?,
            speech: chrome.speech.clone(),
            exit: chrome.exit.clone(),
            scroll: chrome.scroll.clone(),
            labels: script_text::labels(&labels, "TRADE_ADVISOR"),
            advice: script_text::advice(&script_text::read(media, "script.txt")?),
        })
    }

    /// Any advisor's line from the script, if the file has it.
    pub(in crate::client) fn advisor_line(&self, tag: &str) -> Option<&str> {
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
            TradeAdvice::Embargo { .. } => (
                "TRADEADVICEEMBARGO",
                "If we sign a trade embargo with the $CIVNOUN0, it may help us in our war with \
                 $CIVNAME1.",
            ),
        };
        let line = self.advice.get(tag);
        let words = line.map_or(ours, |line| line.words.as_str());
        let words = match advice {
            TradeAdvice::OneSource(resource) => words.replace("$RESOURCE0", resource.name()),
            TradeAdvice::NeedRoute(noun) => words.replace("$CIVNOUN0", noun),
            TradeAdvice::Embargo { partner, enemy } => words
                .replace("$CIVNOUN0", partner)
                .replace("$CIVNAME1", enemy),
            _ => words.to_owned(),
        };
        (words, line.map_or(script_text::SAD, |line| line.mood))
    }
}

/// The scrollbar of each column, its right edge.
const BARS: [f32; 3] = [236.0, 502.0, 965.0];
const BAR_TOP: f32 = 343.0;
const BAR_BOTTOM: f32 = 705.0;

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
            draw_text(resource.name(), at.x - 14.0, at.y, 13.0, INK);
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
    pub(in crate::client) fn scroll_trade_list(&mut self) {
        let (_, wheel) = mouse_wheel();
        if wheel == 0.0 {
            return;
        }
        let origin = screen_origin();
        let x = mouse_position().0 - origin.x;
        let column = COLUMNS.iter().rposition(|&left| x >= left).unwrap_or(0);
        self.step_trade_list(column, wheel > 0.0);
    }

    pub(in crate::client) fn step_trade_list(&mut self, column: usize, up: bool) {
        let view = self.sim.trade_view(HUMAN);
        let (count, rows) = [
            (view.trading_cities.len(), CITY_ROWS),
            (view.unconnected_cities.len(), RULED_ROWS),
            (partner_rows(&view.partners).len(), RULED_ROWS),
        ][column];
        step_scroll(
            &mut self.screens.lists.trade_scroll[column],
            up,
            last_first_row(count, rows),
        );
    }

    pub(in crate::client) fn draw_trade_list(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.trade;
        let view = self.sim.trade_view(HUMAN);
        let origin = screen_origin();
        let mouse = Vec2::from(mouse_position());
        let at = |x: f32, y: f32| origin + vec2(x, y);
        let mut actions = Vec::new();
        let domestic = self.sim.domestic_view(HUMAN);
        let city_ids: HashMap<&str, crate::sim::CityId> = domestic
            .cities
            .iter()
            .map(|city| (city.name.as_str(), city.id))
            .collect();
        let foreign = self.sim.foreign_view(HUMAN);
        let partner_owners: HashMap<&str, usize> = foreign
            .leaders
            .iter()
            .filter(|leader| leader.owner != HUMAN)
            .map(|leader| (leader.nation.as_str(), leader.owner))
            .collect();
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
        let (first, shown) = visible_page(
            &view.trading_cities,
            self.screens.lists.trade_scroll[0],
            CITY_ROWS,
        );
        for (row, city) in shown {
            let y = 376.0 + row as f32 * 16.0;
            if let Some(&city_id) = city_ids.get(city.as_str()) {
                let hit = Rect::new(
                    origin.x + COLUMNS[0] - 4.0,
                    origin.y + y - 12.0,
                    128.0,
                    16.0,
                );
                highlight_hovered_row(hit, mouse);
                actions.push((hit, UiAction::OpenListedCity(city_id)));
            }
            write(city, COLUMNS[0], y, GREEN_INK);
        }
        scrollbar(art, origin, 0, first, count, CITY_ROWS, &mut actions);

        let name = art.label(8, "Unconnected Cities");
        write(name, COLUMNS[1], 346.0, RED_INK);
        let count = view.unconnected_cities.len();
        let (first, shown) = visible_page(
            &view.unconnected_cities,
            self.screens.lists.trade_scroll[1],
            RULED_ROWS,
        );
        for (row, (city, stranded)) in shown {
            let y = 385.0 + row as f32 * 44.0;
            if let Some(&city_id) = city_ids.get(city.as_str()) {
                let hit = Rect::new(
                    origin.x + COLUMNS[1] - 4.0,
                    origin.y + y - 14.0,
                    195.0,
                    42.0,
                );
                highlight_hovered_row(hit, mouse);
                actions.push((hit, UiAction::OpenListedCity(city_id)));
            }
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
        let (first, page) = visible_page(&rows, self.screens.lists.trade_scroll[2], RULED_ROWS);
        for (row, partner) in page {
            let y = 385.0 + row as f32 * 44.0;
            if let Some(partner) = partner {
                if let Some(&owner) = partner_owners.get(partner.name.as_str()) {
                    let hit = Rect::new(
                        origin.x + COLUMNS[2] - 4.0,
                        origin.y + y - 14.0,
                        360.0,
                        42.0,
                    );
                    highlight_hovered_row(hit, mouse);
                    actions.push((hit, UiAction::OpenDiplomacyWith(owner)));
                }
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
        advisor_head(&art.advisor, view.era, mood, at(860.0, 0.0));
        speech_bubble(&art.speech, at(806.0, 109.0), 132.0, &[&words], 16.0);

        exit_box(&art.exit, origin, UiAction::ToggleTradeList, &mut actions);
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
}
