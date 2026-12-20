//! Civ III says some events above the place where they happened: rival
//! paratroopers landing, a nuke, a tile that global warming changed. Each
//! caption stays on the map for a few seconds; a section marked
//! `#map_center` also brings the view there.

use super::{Color, Game, Vec2, world};
use crate::client::resources::font::draw_text;
use crate::client::ui::{measure_cached, wrap};
use crate::client::{GameSound, Rect, TILE_H};
use macroquad::prelude::{draw_rectangle, draw_rectangle_lines};

/// How long a caption stays on the map, its last second fading out.
pub(in crate::client) const CAPTION_SECONDS: f64 = 4.0;
const SIZE: u16 = 10;
const WIDTH: f32 = 240.0;
const LINE: f32 = 12.0;

/// A notice said above its tile.
pub(in crate::client) struct MapCaption {
    pub(in crate::client) at: (i32, i32),
    pub(in crate::client) text: String,
    pub(in crate::client) born: f64,
}

/// How opaque a caption `age` seconds old is.
pub(in crate::client) fn caption_alpha(age: f64) -> f32 {
    ((CAPTION_SECONDS - age).clamp(0.0, 1.0)) as f32
}

/// Whether the turn waits while `notice` is read. One an advisor says in a
/// popup is not said over the map, and what a city has built is routine: its
/// caption stays up while the player goes on.
fn takes_time(notice: &crate::sim::Notification) -> bool {
    !crate::client::reports::notices::is_news(notice)
        && notice
            .script
            .as_ref()
            .is_none_or(|line| line.tag != "CITYPRODUCE")
}

/// Whether `pos` sits inside the viewport's inner `(4, 6)` tile margin
/// (`0x4ef460`), so the camera does not need to snap for a caption.
pub(in crate::client) fn in_inner_viewport(viewport: Rect, zoom: f32, pos: Vec2) -> bool {
    let margin_x = (4.0 * super::TILE_W * 0.5 * zoom).min(viewport.w * 0.4);
    let margin_y = (6.0 * TILE_H * 0.5 * zoom).min(viewport.h * 0.4);
    Rect::new(
        viewport.x + margin_x,
        viewport.y + margin_y,
        (viewport.w - margin_x * 2.0).max(0.0),
        (viewport.h - margin_y * 2.0).max(0.0),
    )
    .contains(pos)
}

impl Game {
    /// Whether the notice `id` brings the view to its tile, or nothing if it
    /// is not said over the map: a line an advisor already says in a popup is
    /// not said there as well.
    pub(in crate::client) fn caption_centers(
        &self,
        assets: &super::Assets,
        id: u64,
    ) -> Option<bool> {
        let notice = self
            .sim
            .campaign_notifications_view()
            .iter()
            .find(|notice| notice.id == id)
            .filter(|notice| !crate::client::reports::notices::is_news(notice))?;
        let script = notice.script.as_ref();
        Some(
            script
                .and_then(|line| assets.standings().popup(&line.tag))
                .is_some_and(|popup| popup.map_center)
                // A village's ambush or a lost unit shows where it happened.
                || script.is_some_and(|line| {
                    matches!(line.tag.as_str(), "BARBARIAN_ATTACK" | "UNITDESTROYED")
                }),
        )
    }

    /// Whether the turn waits while the notice `id` is read over the map.
    pub(in crate::client) fn caption_takes_time(&self, id: u64) -> bool {
        self.sim
            .campaign_notifications_view()
            .iter()
            .find(|notice| notice.id == id)
            .is_some_and(takes_time)
    }

    /// Takes in the captions whose moment in the playback has come, and drops
    /// those whose time is up.
    pub(in crate::client) fn take_in_captions(&mut self, assets: &super::Assets, now: f64) {
        let now = self.presentation.caption_clock.unwrap_or(now);
        let reached = self.presentation.playback.take_reached_captions();
        if !reached.is_empty() {
            let standings = assets.standings();
            let ruler = self.ruler_title().into_owned();
            for (at, id) in reached {
                let Some(center) = self.caption_centers(assets, id) else {
                    continue;
                };
                let Some(notice) = self
                    .sim
                    .campaign_notifications_view()
                    .iter()
                    .find(|notice| notice.id == id)
                else {
                    continue;
                };
                let camp = notice
                    .script
                    .as_ref()
                    .is_some_and(|line| line.tag == "CAPTURE_BARBARIAN");
                let text = crate::client::reports::notices::notice_words(
                    |tag| standings.popup(tag),
                    notice,
                    &ruler,
                )
                .into_owned();
                // Played in its turn, the view is already on its way there.
                if center && self.play.map_camera.glide.is_none() {
                    let viewport = Self::viewport_rect();
                    let pos = world::projected_screen_position(
                        self.sim.map_wrap(),
                        viewport,
                        self.camera_overview_position(),
                        self.play.map_camera.zoom,
                        at.0,
                        at.1,
                    );
                    if !in_inner_viewport(viewport, self.play.map_camera.zoom, pos) {
                        self.focus_camera_on(at.0, at.1);
                    }
                }
                self.play_sound(GameSound::PopupConsole);
                if camp {
                    self.play_sound(GameSound::BagOfMoney);
                }
                self.presentation.captions.push(MapCaption {
                    at,
                    text,
                    born: now,
                });
            }
        }
        self.presentation
            .captions
            .retain(|caption| now - caption.born < CAPTION_SECONDS);
    }

    /// Each caption in a box above its tile; several on one tile stack up.
    pub(in crate::client) fn draw_map_captions(&self, view: world::WorldMapView) {
        let now = self
            .presentation
            .caption_clock
            .unwrap_or(self.presentation.stage_clock.time());
        let wrap_map = self.sim.map_wrap();
        let mut stacked: Vec<((i32, i32), f32)> = Vec::new();
        for caption in &self.presentation.captions {
            let alpha = caption_alpha(now - caption.born);
            if alpha <= 0.0 {
                continue;
            }
            let lines = wrap(&caption.text, SIZE, WIDTH);
            let width = lines
                .iter()
                .map(|line| measure_cached(line, SIZE).width)
                .fold(0.0, f32::max)
                + 12.0;
            let height = lines.len() as f32 * LINE + 5.0;
            let center = view.project(wrap_map, caption.at.0, caption.at.1);
            let raised = stacked
                .iter()
                .filter(|(at, _)| *at == caption.at)
                .map(|(_, h)| h + 4.0)
                .sum::<f32>();
            stacked.push((caption.at, height));
            let x = center.x - width / 2.0;
            let y = center.y - 34.0 * view.zoom - height - raised;
            let fade = |color: Color| Color {
                a: color.a * alpha,
                ..color
            };
            draw_rectangle(x, y, width, height, fade(Color::from_rgba(16, 20, 20, 150)));
            draw_rectangle_lines(
                x,
                y,
                width,
                height,
                1.0,
                fade(Color::from_rgba(196, 170, 104, 255)),
            );
            for (row, line) in lines.iter().enumerate() {
                draw_text(
                    line,
                    x + 6.0,
                    y + 11.0 + row as f32 * LINE,
                    f32::from(SIZE),
                    fade(Color::from_rgba(240, 236, 214, 255)),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caption_holds_then_fades_in_its_last_second() {
        assert_eq!(caption_alpha(0.0), 1.0);
        assert_eq!(caption_alpha(CAPTION_SECONDS - 1.0), 1.0);
        assert!((caption_alpha(CAPTION_SECONDS - 0.5) - 0.5).abs() < 1e-6);
        assert_eq!(caption_alpha(CAPTION_SECONDS), 0.0);
    }

    #[test]
    fn the_turn_waits_for_a_loss_but_not_for_what_a_city_built() {
        let said = |tag: &str| crate::sim::Notification {
            id: 1,
            turn: 1,
            category: Default::default(),
            priority: Default::default(),
            text: String::new(),
            related_city: None,
            related_civilization: None,
            read: false,
            script: Some(crate::sim::ScriptLine {
                tag: tag.into(),
                ..Default::default()
            }),
        };
        assert!(takes_time(&said("STARVE")));
        assert!(!takes_time(&said("CITYPRODUCE")));
        // An advisor's popup says this one.
        assert!(!takes_time(&said("NOSUPPORT")));
    }
}
