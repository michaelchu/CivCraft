//! Civ III's bottom corners: the framed minimap and the info box, with the
//! next turn swirl, the cycle and stack buttons and the small letter buttons.

use super::super::asset_error::{AssetError, AssetResult};
use super::super::city_list::{centred, sprite};
use super::super::media::MediaResolver;
use super::*;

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
        let image = |name: &str| -> AssetResult<Image> {
            let path = media.resolve(&format!("Art/interface/{name}.pcx"))?;
            let bytes =
                std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
            super::super::tileset::decode_pcx(&bytes, &[254, 255])
                .map_err(|error| AssetError::decode(&path, error))
        };
        let texture = |image: &Image| {
            let texture = Texture2D::from_image(image);
            texture.set_filter(FilterMode::Nearest);
            texture
        };
        // Civ III keeps the transparency of its console art in grey masks.
        let masked = |color: &str, mask: &str| -> AssetResult<Texture2D> {
            let mut picture = image(color)?;
            let mask = image(mask)?;
            for y in 0..u32::from(picture.height.min(mask.height)) {
                for x in 0..u32::from(picture.width.min(mask.width)) {
                    let mut pixel = picture.get_pixel(x, y);
                    pixel.a = pixel.a.min(mask.get_pixel(x, y).r);
                    picture.set_pixel(x, y, pixel);
                }
            }
            Ok(texture(&picture))
        };
        let cycle =
            |state: &str| masked(&format!("x_cycle button {state}"), "x_cycle button alpha");
        let order = |sheet: &str| masked(sheet, "ButtonAlpha");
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
const INK: Color = Color::new(0.08, 0.06, 0.03, 1.0);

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

    /// The map inside the left box's window, as large as keeps its shape.
    pub(in crate::client) fn minimap_rect(&self) -> Rect {
        let frame = Self::minimap_frame_rect();
        let window = Rect::new(frame.x + 25.0, frame.y + 12.0, 229.0, 105.0);
        let wrap = self.sim.map_wrap();
        let aspect = (2 * wrap.width()) as f32 / wrap.height() as f32;
        let width = window.w.min(window.h * aspect);
        let height = width / aspect;
        Rect::new(
            window.x + (window.w - width) * 0.5,
            window.y + (window.h - height) * 0.5,
            width,
            height,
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
        // The window is black around a map of another shape.
        draw_rectangle(frame.x + 25.0, frame.y + 12.0, 229.0, 105.0, BLACK);
        self.draw_minimap();
        self.draw_letter(
            art,
            "G",
            frame.point() + vec2(8.0, 58.0),
            Some(UiAction::ToggleCityList),
            actions,
        );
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
        centred(letter, at + vec2(7.5, 12.0), 15, INK);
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

        if let Some(view) = self.sim.top_bar_view(HUMAN) {
            let [science, tax, luxury] = view.rates.map(|rate| rate / 10);
            let research = match view.research_turns {
                Some(turns) => format!("{} ({turns} turns)", view.research_name),
                None => format!("{} (-- turns)", view.research_name),
            };
            for (y, line) in [
                (
                    94.0,
                    format!(
                        "{} - {} ({tax}.{science}.{luxury})",
                        view.civ_name, view.government_name
                    ),
                ),
                (
                    107.0,
                    format!(
                        "{}   {} Gold ({:+} per turn)",
                        year_label(view.year),
                        view.gold,
                        view.gold_per_turn
                    ),
                ),
                (120.0, research),
            ] {
                let line = fit_text(&line, 15.0, 240.0);
                centred(&line, info.point() + vec2(147.0, y), 15, INK);
            }
            hits.push((
                Rect::new(info.x + 30.0, info.y + 82.0, 232.0, 42.0),
                UiAction::ToggleCityList,
            ));
        }

        // The swirl lights up blue once no unit waits for orders.
        let swirl = Rect::new(info.x, info.y, 47.0, 28.0);
        let state = match button_state(swirl) {
            0 if self.selected_unit.is_none() && !self.turn_busy() => 2,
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

        let diplomacy =
            (!self.sim.diplomacy_overview_view().is_empty()).then_some(UiAction::ToggleDiplomacy);
        let espionage =
            (!self.sim.espionage_rivals_view().is_empty()).then_some(UiAction::ToggleEspionage);
        let spaceship = self
            .sim
            .top_bar_view(HUMAN)
            .and_then(|view| view.spaceship_status)
            .map(|_| UiAction::ToggleSpaceship);
        // D, E and S appear once usable. There is no palace or victory screen
        // for P and V yet, and no histograph for Civ III's H.
        for (y, letter, action, shown) in [
            (31.0, "D", diplomacy.clone(), diplomacy.is_some()),
            (48.0, "E", espionage.clone(), espionage.is_some()),
            (65.0, "P", None, true),
            (82.0, "V", None, true),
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
        let Some(id) = self.selected_unit else {
            return;
        };
        let animated = self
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
            view.era_index,
            info.point() + vec2(80.0, 52.0),
            vec2(72.0, 54.0),
            view.moves_left > 0,
        );
        let count = self.selected_units.len();
        let name = if count > 1 {
            format!("{} (+{})", view.kind.name(), count - 1)
        } else {
            view.kind.name().to_owned()
        };
        let stats = format!(
            "{}.{}.{}/{}",
            view.attack, view.defense, view.moves.0, view.moves.1
        );
        let mut rank = view.rank.to_owned();
        if let Some(first) = rank.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        for (row, line) in [name.as_str(), &rank, &stats, view.terrain_name]
            .into_iter()
            .enumerate()
        {
            let line = fit_text(line, 15.0, 140.0);
            let width = measure_cached(&line, 15).width;
            draw_text(
                &line,
                info.x + 258.0 - width,
                info.y + 32.0 + row as f32 * 14.0,
                15.0,
                INK,
            );
        }
    }

    fn draw_cycle_buttons(&self, art: &ConsoleArt, info: Rect, hits: &mut Vec<(Rect, UiAction)>) {
        let has_unit = self.selected_unit.is_some();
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
    use super::*;

    #[test]
    fn stack_buttons_gather_the_units_free_to_march() {
        let mut sim =
            ClientSimulation::new(crate::sim::Simulation::new(crate::mapgen::generate(42)));
        let first = sim.selectable_unit_ids_view().next().unwrap();
        let (x, y) = sim.unit_position_view(first).unwrap();
        let [warrior, other, fortified] = [(); 3].map(|()| sim.review_fixture().warrior(x, y));
        assert!(sim.apply(Command::Fortify(fortified)));
        let mut game = Game::from_client_simulation(sim);
        game.perform_action(UiAction::DismissIntro);
        game.set_unit_selection(vec![warrior], Some(warrior));

        game.perform_action(UiAction::SelectStack(true));
        let mut gathered = game.selected_units.clone();
        gathered.sort_unstable();
        assert_eq!(gathered, vec![warrior, other]);
        assert_eq!(game.targeting, TargetingMode::Goto);

        game.perform_action(UiAction::SelectStack(false));
        assert!(game.selected_units.contains(&first));
        assert!(!game.selected_units.contains(&fortified));
    }
}
