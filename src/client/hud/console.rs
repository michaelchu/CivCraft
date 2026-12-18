//! Civ III's bottom corners: the framed minimap and the info box, with the
//! next turn swirl, the cycle and stack buttons and the small letter buttons.

use super::super::asset_error::AssetResult;
use super::super::media::MediaResolver;
use super::super::{
    BLACK, HUMAN, MouseButton, Texture2D, Vec2, WHITE, draw_rectangle, draw_rectangle_lines,
    is_mouse_button_down, map_overlays::draw_health_segments, ui_pointer, vec2, year_label,
};
use super::{
    Assets, Game, Rect, UiAction, draw_text, fit_text, measure_cached, screen_height, screen_width,
};
use crate::client::ui::{DARK_INK, centred, sprite};

pub(in crate::client) struct ConsoleArt {
    right: Texture2D,
    left: Texture2D,
    next_turn: Texture2D,
    /// The cycle and stack buttons at rest, hovered and pressed.
    cycle: [Texture2D; 3],
    letters: Texture2D,
    /// The round order buttons at rest, hovered and pressed.
    pub(in crate::client) orders: [Texture2D; 3],
}

impl ConsoleArt {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let image = |name: &str| {
            let path = media.resolve(&format!("Art/interface/{name}.pcx"))?;
            crate::client::ui::pcx_image(&path, &crate::client::ui::KEYS)
        };
        let texture = crate::client::ui::upload;
        // Civ III keeps the transparency of its console art in grey masks.
        let apply_mask = |color: &str, mask: &crate::client::Image| -> AssetResult<Texture2D> {
            let mut picture = image(color)?;
            for y in 0..u32::from(picture.height.min(mask.height)) {
                for x in 0..u32::from(picture.width.min(mask.width)) {
                    let mut pixel = picture.get_pixel(x, y);
                    pixel.a = pixel.a.min(mask.get_pixel(x, y).r);
                    picture.set_pixel(x, y, pixel);
                }
            }
            Ok(texture(&picture))
        };
        let masked = |color: &str, mask_name: &str| -> AssetResult<Texture2D> {
            let mask = image(mask_name)?;
            apply_mask(color, &mask)
        };
        let cycle_alpha = image("x_cycle button alpha")?;
        let order_alpha = image("ButtonAlpha")?;
        let cycle = |state: &str| apply_mask(&format!("x_cycle button {state}"), &cycle_alpha);
        let order = |sheet: &str| apply_mask(sheet, &order_alpha);
        Ok(Self {
            right: masked("box right color", "box right alpha")?,
            left: masked("box left color", "box left alpha")?,
            next_turn: masked("nextturn states color", "nextturn states alpha")?,
            cycle: [cycle("normal")?, cycle("rollover")?, cycle("select")?],
            letters: texture(&image("consoleButtons")?),
            orders: [
                order("NormButtons")?,
                order("RollOverButtons")?,
                order("HighlightedButtons")?,
            ],
        })
    }
}

const RIGHT: Vec2 = Vec2::new(294.0, 137.0);
const LEFT: Vec2 = Vec2::new(280.0, 130.0);
/// How far the cycle buttons stand above the info box.
const CYCLE_RISE: f32 = 20.0;
const TEXT: f32 = 13.0;

/// Which of `rest`, `hover` and `pressed` a control shows.
pub(in crate::client) fn button_state(hit: Rect) -> usize {
    match hit.contains(ui_pointer()) {
        true if is_mouse_button_down(MouseButton::Left) => 2,
        true => 1,
        false => 0,
    }
}

impl Game {
    pub(in crate::client) fn info_box_rect() -> Rect {
        Rect::new(
            screen_width() - RIGHT.x,
            screen_height() - RIGHT.y,
            RIGHT.x,
            RIGHT.y,
        )
    }

    /// The info box and the buttons standing on it, which cover the map.
    pub(in crate::client) fn context_rect(&self) -> Rect {
        let info = Self::info_box_rect();
        Rect::new(info.x, info.y - CYCLE_RISE, info.w, info.h + CYCLE_RISE)
    }

    fn minimap_frame_rect() -> Rect {
        Rect::new(0.0, screen_height() - LEFT.y, LEFT.x, LEFT.y)
    }

    /// The left box's window, which the map fills edge to edge.
    pub(in crate::client) fn minimap_rect(&self) -> Rect {
        let frame = Self::minimap_frame_rect();
        let box_x = frame.x + 25.0;
        let box_y = frame.y + 12.0;
        let (box_w, box_h) = (229.0_f32, 105.0_f32);
        let wrap = self.sim.map_wrap();
        let staggered_w = (2 * wrap.width()).max(1);
        let map_h = wrap.height().max(1);
        let ratio = staggered_w / map_h;
        let (mut w, mut h) = (box_w, box_h);
        if ratio > 1 {
            h = (box_h / ratio as f32).floor().max(1.0);
        } else if ratio < 1 {
            let inv = (map_h / staggered_w).max(1);
            w = (box_w / inv as f32).floor().max(2.0);
        }
        if (w as i32) % 2 != 0 {
            w += 1.0;
        }
        let x = box_x + ((box_w - w) * 0.5).floor();
        let y = box_y + ((box_h - h) * 0.5).floor();
        Rect::new(x, y, w, h)
    }

    /// Minimap pixels per half tile across and per row down. The map is
    /// stretched to the window, so the two differ.
    pub(in crate::client) fn minimap_scale(&self, rect: Rect) -> Vec2 {
        let wrap = self.sim.map_wrap();
        vec2(
            rect.w / (2 * wrap.width()) as f32,
            rect.h / wrap.height() as f32,
        )
    }

    pub(super) fn draw_minimap_frame(&self, art: &ConsoleArt, actions: &mut Vec<(Rect, UiAction)>) {
        let frame = Self::minimap_frame_rect();
        let map = self.minimap_rect();
        sprite(
            &art.left,
            Rect::new(0.0, 0.0, LEFT.x, LEFT.y),
            frame.point(),
        );
        self.draw_minimap();
        // The frame, but not the map, swallows clicks.
        for part in [
            Rect::new(frame.x, frame.y, frame.w, map.y - frame.y),
            Rect::new(
                frame.x,
                map.bottom(),
                frame.w,
                frame.bottom() - map.bottom(),
            ),
            Rect::new(frame.x, map.y, map.x - frame.x, map.h),
            Rect::new(map.right(), map.y, frame.right() - map.right(), map.h),
        ] {
            actions.push((part, UiAction::BlockMapClick));
        }
        // Listed after the frame so that the button on it wins.
        self.draw_letter(
            art,
            "G",
            frame.point() + vec2(8.0, 58.0),
            Some(UiAction::ToggleCityList),
            actions,
        );
    }

    /// A small square button with a letter. One with no screen behind it is
    /// drawn but does nothing.
    fn draw_letter(
        &self,
        art: &ConsoleArt,
        letter: &str,
        at: Vec2,
        action: Option<UiAction>,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let hit = Rect::new(at.x, at.y, 15.0, 15.0);
        let state = action.as_ref().map_or(0, |_| button_state(hit));
        let column = [1.0, 33.0, 17.0][state];
        sprite(&art.letters, Rect::new(column, 1.0, 15.0, 15.0), at);
        centred(letter, at + vec2(7.5, 11.5), TEXT as u16, DARK_INK);
        actions.push((hit, action.unwrap_or(UiAction::BlockMapClick)));
    }

    pub(super) fn draw_info_box(&self, assets: &Assets, actions: &mut Vec<(Rect, UiAction)>) {
        let art = &assets.console;
        let info = Self::info_box_rect();
        // Listed first so that the buttons on the box win over it.
        let mut hits = vec![(self.context_rect(), UiAction::BlockMapClick)];
        sprite(
            &art.right,
            Rect::new(0.0, 0.0, RIGHT.x, RIGHT.y),
            info.point(),
        );
        self.draw_selected_unit(assets, info);

        let top_bar = self.sim.top_bar_view(HUMAN);
        if let Some(view) = top_bar.as_deref() {
            let [science, tax, luxury] = view.rates.map(|rate| rate / 10);
            let research = match view.research_turns {
                Some(turns) => format!("{} ({turns} turns)", view.research_name),
                None => format!("{} (-- turns)", view.research_name),
            };
            let research = if view.anarchy {
                format!("Anarchy: {research}")
            } else if view.golden_age {
                format!("Golden Age: {research}")
            } else {
                research
            };
            for (y, max_width, line) in [
                (
                    94.0,
                    232.0,
                    format!(
                        "{} - {} ({tax}.{science}.{luxury})",
                        view.civ_name, view.government_name
                    ),
                ),
                (
                    107.0,
                    232.0,
                    format!(
                        "{}   {} Gold ({:+} per turn)",
                        year_label(view.year),
                        view.gold,
                        view.gold_per_turn
                    ),
                ),
                (120.0, 210.0, research),
            ] {
                let line = fit_text(&line, TEXT, max_width);
                centred(&line, info.point() + vec2(147.0, y), TEXT as u16, DARK_INK);
            }
            hits.push((
                Rect::new(info.x + 30.0, info.y + 82.0, 232.0, 42.0),
                UiAction::ToggleCityList,
            ));
        }

        // The swirl lights up blue once no unit waits for orders.
        let swirl = Rect::new(info.x, info.y, 47.0, 28.0);
        let turn_ready = self.play.selection.active_unit().is_none()
            && !self.turn_busy()
            && !self.presentation.turn_flow.playing;
        let state = match button_state(swirl) {
            0 if turn_ready => 2,
            0 => 0,
            _ => 1,
        };
        sprite(
            &art.next_turn,
            Rect::new(47.0 * state as f32, 0.0, 47.0, 28.0),
            swirl.point(),
        );
        hits.push((swirl, UiAction::EndTurn));

        self.draw_cycle_buttons(art, info, &mut hits);

        let diplomacy = self
            .sim
            .has_diplomacy_rivals()
            .then_some(UiAction::ToggleDiplomacy);
        let espionage = self
            .sim
            .has_espionage_rivals()
            .then_some(UiAction::ToggleEspionage);
        let spaceship = top_bar
            .as_deref()
            .and_then(|view| view.spaceship_status.as_deref())
            .map(|_| UiAction::ToggleSpaceship);
        // D, E and S appear once usable. There is no palace view for P.
        for (y, letter, action, shown) in [
            (31.0, "D", diplomacy.clone(), diplomacy.is_some()),
            (48.0, "E", espionage.clone(), espionage.is_some()),
            (65.0, "P", None, true),
            (82.0, "V", Some(UiAction::ToggleStandings), true),
            (99.0, "S", spaceship.clone(), spaceship.is_some()),
        ] {
            if shown {
                self.draw_letter(
                    art,
                    letter,
                    info.point() + vec2(269.0, y),
                    action,
                    &mut hits,
                );
            }
        }
        actions.extend(hits);
    }

    fn draw_selected_unit(&self, assets: &Assets, info: Rect) {
        let Some(id) = self.play.selection.active_unit() else {
            return;
        };
        let animated = self
            .presentation
            .playback
            .active()
            .into_iter()
            .map(|(unit, _)| unit)
            .find(|shown| shown.id == id);
        let Some(view) = animated.as_ref().map_or_else(
            || self.sim.unit_context_view_by_id(id),
            |unit| self.sim.unit_context_view_for_rendered(unit),
        ) else {
            return;
        };
        assets.art_tileset.draw_unit_icon(
            view.kind,
            view.owner,
            self.sim.player_team_palette_view(view.owner),
            view.dress,
            info.point() + vec2(80.0, 52.0),
            vec2(72.0, 54.0),
            view.moves_left > 0,
        );
        if view.max_hp > 0 {
            let height = match view.max_hp {
                ..=6 => 4.0,
                7..=12 => 2.0,
                _ => 1.0,
            };
            let foot = info.point() + vec2(36.0, 68.0);
            let total_h = view.max_hp as f32 * (height + 1.0);
            draw_rectangle(
                foot.x - 1.0,
                foot.y - total_h - 1.0,
                6.0,
                total_h + 2.0,
                BLACK,
            );
            draw_health_segments(foot, vec2(4.0, height), 1.0, view.hp, view.max_hp);
        }
        if let Some((x, y)) = self.sim.unit_position_view(id) {
            let tile_units = self.sim.human_units_at_view(x, y);
            let max_strip = 14usize;
            let shown = tile_units.len().min(max_strip);
            let step = if shown > 1 {
                18.0_f32.min(234.0 / (shown - 1) as f32)
            } else {
                0.0
            };
            for (index, unit) in tile_units.into_iter().take(max_strip).enumerate() {
                let Some(unit_view) = self.sim.unit_context_view_by_id(unit.id) else {
                    continue;
                };
                let center = info.point() + vec2(18.0 + index as f32 * step, 76.0);
                assets.art_tileset.draw_unit_icon(
                    unit_view.kind,
                    unit_view.owner,
                    self.sim.player_team_palette_view(unit_view.owner),
                    unit_view.dress,
                    center,
                    vec2(14.0, 14.0),
                    unit_view.moves_left > 0,
                );
                if unit.id == id {
                    draw_rectangle_lines(center.x - 8.0, center.y - 8.0, 16.0, 16.0, 1.5, WHITE);
                }
            }
        }
        let count = self.play.selection.units().len();
        let name = if count > 1 {
            format!("{} (+{})", view.name, count - 1)
        } else {
            view.name.to_owned()
        };
        let stats = format!(
            "{}.{}.{}/{}",
            view.attack,
            view.defense,
            super::super::unit_text::move_points(view.moves),
            view.moves.full
        );
        let mut rank = view.rank.to_owned();
        if let Some(first) = rank.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        for (row, line) in [name.as_str(), &rank, &stats, view.terrain_name]
            .into_iter()
            .enumerate()
        {
            let line = fit_text(line, TEXT, 140.0);
            let width = measure_cached(&line, TEXT as u16).width;
            draw_text(
                &line,
                info.x + 258.0 - width,
                info.y + 32.0 + row as f32 * 14.0,
                TEXT,
                DARK_INK,
            );
        }
    }

    fn draw_cycle_buttons(&self, art: &ConsoleArt, info: Rect, hits: &mut Vec<(Rect, UiAction)>) {
        let has_unit = self.play.selection.active_unit().is_some();
        // Positions are the ones printed on Civ III's own button sheet; the
        // source cells are column, row of that sheet.
        let left = Rect::new(58.0, 28.0, 14.0, 27.0);
        let right = Rect::new(58.0, 0.0, 14.0, 27.0);
        let cell = |column: f32, row: f32| Rect::new(29.0 * column, 28.0 * row, 28.0, 27.0);
        for (x, source, action) in [
            (60.0, left, UiAction::CycleCity(-1)),
            (75.0, cell(0.0, 1.0), UiAction::CycleCity(0)),
            (104.0, right, UiAction::CycleCity(1)),
            (128.0, cell(0.0, 0.0), UiAction::SelectStack(false)),
            (157.0, cell(1.0, 0.0), UiAction::SelectStack(true)),
            (195.0, left, UiAction::CycleUnit(-1)),
            (210.0, cell(0.0, 2.0), UiAction::CycleUnit(0)),
            (239.0, right, UiAction::CycleUnit(1)),
        ] {
            // The stack buttons belong to a selected unit.
            if matches!(action, UiAction::SelectStack(_)) && !has_unit {
                continue;
            }
            let at = vec2(info.x + x, info.y - CYCLE_RISE);
            let hit = Rect::new(at.x, at.y, source.w, source.h);
            sprite(&art.cycle[button_state(hit)], source, at);
            hits.push((hit, action));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{ClientSimulation, Command, TargetingMode};
    use super::*;

    #[test]
    fn stack_buttons_gather_the_units_free_to_march() {
        let mut sim = ClientSimulation::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let first = sim.selectable_unit_ids_view().next().unwrap();
        let (x, y) = sim.unit_position_view(first).unwrap();
        let [warrior, other, fortified] = [(); 3].map(|()| sim.review_fixture().warrior(x, y));
        assert!(sim.apply(Command::Fortify(fortified)));
        let mut game = Game::from_client_simulation(sim);
        game.perform_action(UiAction::DismissIntro);
        game.set_unit_selection(vec![warrior], Some(warrior));

        game.perform_action(UiAction::SelectStack(true));
        let mut gathered = game.play.selection.units().to_vec();
        gathered.sort_unstable();
        assert_eq!(gathered, vec![warrior, other]);
        assert_eq!(game.play.targeting, TargetingMode::Goto);

        game.perform_action(UiAction::SelectStack(false));
        assert!(game.play.selection.units().contains(&first));
        assert!(!game.play.selection.units().contains(&fortified));
    }
}
