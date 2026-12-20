//! Civ III's spaceship screen: the ship's blueprint, filled in layer by layer
//! as the ten components are built. Pointing at a component lights its place.

use super::asset_error::AssetResult;
use super::media::MediaResolver;
use super::{
    Assets, BLACK, Color, GRAY, Game, HUMAN, Image, Overlay, Rect, Texture2D, UiAction, Vec2,
    WHITE, draw_line, draw_rectangle, draw_rectangle_lines, draw_text, draw_texture,
    measure_cached, screen_height, screen_width, ui_pointer, vec2,
};
use crate::client::ui::{SCREEN_SIZE, centred, exit_box, screen_origin, sprite};
use crate::sim::SpaceshipPartView;
use std::collections::HashMap;

const HEADING: Color = Color::new(0.2, 0.52, 0.8, 1.0);
const PART: Color = Color::new(0.86, 0.38, 0.24, 1.0);
const PART_LIT: Color = Color::new(1.0, 0.76, 0.5, 1.0);
const DONE: Color = Color::new(0.2, 0.86, 0.2, 1.0);
const TEXT: u16 = 17;

/// The heading, its centre, and which components it covers.
const GROUPS: [(usize, &str, f32, f32, std::ops::Range<usize>); 3] = [
    (2, "STRUCTURAL", 736.0, 88.0, 6..10),
    (1, "COMPONENTS", 736.0, 266.0, 4..6),
    (0, "MODULES", 241.0, 523.0, 0..4),
];

/// The layer files that draw each component, in component order.
const PART_LAYERS: [&[&str]; 10] = [
    &["thrusters_bottom", "thruster_top"],
    &["engine"],
    &["dockingbay"],
    &["cockpit"],
    &["fuelcells_bottom", "fuelcells_top"],
    &["lifesupport"],
    &["stasis"],
    &["storage"],
    &["partylounge"],
    &["casing_back_top"],
];

/// What to draw over the blueprint, back to front.
fn ship_layers(built: [bool; 10]) -> Vec<&'static str> {
    let [
        thrusters,
        engine,
        docking,
        cockpit,
        cells,
        life,
        stasis,
        storage,
        lounge,
        casing,
    ] = built;
    // Fuelled thrusters have their own art, with the tanks capped.
    let pods = match (thrusters, cells) {
        (true, true) => Some(["thrusters_and_cells_bottom", "thrusters_and_cells_top"]),
        (true, false) => Some(["thrusters_bottom", "thruster_top"]),
        (false, true) => Some(["fuelcells_bottom", "fuelcells_top"]),
        (false, false) => None,
    };
    let mut layers = Vec::new();
    if casing {
        layers.push("casing_back_bottom");
    }
    layers.extend(pods.map(|[bottom, _]| bottom));
    for (built, layer) in [
        (engine, "engine"),
        (life, "lifesupport"),
        (stasis, "stasis"),
        (docking, "dockingbay"),
        (storage, "storage"),
        (lounge, "partylounge"),
        (cockpit, "cockpit"),
        (casing, "casing_back_top"),
    ] {
        if built {
            layers.push(layer);
        }
    }
    layers.extend(pods.map(|[_, top]| top));
    layers
}

/// One layer of the ship, cut down to what it covers.
struct Layer {
    texture: Texture2D,
    /// A brightened copy, for the component pointed at.
    lit: Texture2D,
    at: Vec2,
}

pub(in crate::client) struct SpaceshipArt {
    background: Texture2D,
    layers: HashMap<&'static str, Layer>,
    bar: Texture2D,
    button: Texture2D,
    eye: Texture2D,
    /// The close button: plain, pointed at and pressed.
    exit: Texture2D,
    /// Civ III's own words, from its MODULES heading on, as the Conquests
    /// labels file lists them.
    words: Vec<String>,
}

/// The smallest part of `image` holding every pixel that shows.
fn covered(image: &Image) -> Rect {
    let (width, height) = (usize::from(image.width), usize::from(image.height));
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for (index, pixel) in image.bytes.as_chunks::<4>().0.iter().enumerate() {
        if pixel[3] > 0 {
            let (x, y) = (index % width, index / width);
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
        }
    }
    Rect::new(
        left.min(right) as f32,
        top.min(bottom) as f32,
        right.saturating_sub(left) as f32,
        bottom.saturating_sub(top) as f32,
    )
}

impl SpaceshipArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let art = |name: &str| {
            crate::client::ui::pcx_image(&media.resolve(name)?, &crate::client::ui::KEYS)
        };
        let image = |name: &str| art(&format!("Art/SpaceShip/{name}.pcx"));
        let upload = crate::client::ui::upload;
        let mut layers = HashMap::new();
        let names = PART_LAYERS.iter().flat_map(|names| names.iter()).chain(&[
            "thrusters_and_cells_bottom",
            "thrusters_and_cells_top",
            "casing_back_bottom",
        ]);
        for &name in names {
            let full = image(name)?;
            let area = covered(&full);
            let mut part = full.sub_image(area);
            let texture = upload(&part);
            for pixel in part.bytes.as_chunks_mut::<4>().0 {
                for channel in &mut pixel[..3] {
                    *channel = channel.saturating_add(80);
                }
            }
            let lit = upload(&part);
            layers.insert(
                name,
                Layer {
                    texture,
                    lit,
                    at: area.point(),
                },
            );
        }
        let words = super::script_text::read(media, "labels.txt")?
            .lines()
            .map(str::trim)
            .skip_while(|line| *line != "MODULES")
            .take(21)
            .map(str::to_owned)
            .collect();
        Ok(Self {
            background: upload(&image("SHIPbackground")?),
            layers,
            bar: upload(&image("progressbar")?),
            button: upload(&image("launchbutton")?),
            eye: upload(&image("bigbrother")?),
            exit: chrome.exit.clone(),
            words,
        })
    }

    fn word<'a>(&'a self, index: usize, ours: &'a str) -> &'a str {
        self.words.get(index).map_or(ours, String::as_str)
    }
}

/// Each component's line: its centre, height and the area to point at.
fn part_rows(origin: Vec2) -> impl Iterator<Item = (usize, f32, f32, Rect)> {
    GROUPS.iter().flat_map(move |(_, _, centre, top, parts)| {
        parts.clone().enumerate().map(move |(row, part)| {
            let y = top + 25.0 * (row + 1) as f32;
            let hit = Rect::new(origin.x + centre - 215.0, origin.y + y - 18.0, 430.0, 25.0);
            (part, *centre, y, hit)
        })
    })
}

/// The component whose line is under `mouse`.
pub(in crate::client) fn part_at(mouse: Vec2) -> Option<usize> {
    part_rows(screen_origin())
        .find(|(.., hit)| hit.contains(mouse))
        .map(|(part, ..)| part)
}

impl Game {
    pub(in crate::client) fn draw_spaceship(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = assets.spaceship();
        let view = self.sim.spaceship_assembly_view(HUMAN);
        let mouse = ui_pointer();
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        draw_rectangle(screen.x, screen.y, screen.w, screen.h, BLACK);
        let origin = screen_origin();
        let at = |x: f32, y: f32| origin + vec2(x, y);
        let write = |text: &str, x: f32, y: f32, color: Color| {
            draw_text(text, origin.x + x, origin.y + y, f32::from(TEXT), color);
        };
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        sprite(
            &art.background,
            Rect::new(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y),
            origin,
        );

        let pointed = part_at(mouse);

        let mut built = [false; 10];
        for (built, part) in built.iter_mut().zip(&view.parts) {
            *built = part.built;
        }
        for name in ship_layers(built) {
            if let Some(layer) = art.layers.get(name) {
                draw_texture(
                    &layer.texture,
                    at(0.0, 0.0).x + layer.at.x,
                    origin.y + layer.at.y,
                    WHITE,
                );
            }
        }
        if let Some(part) = pointed {
            for name in PART_LAYERS[part] {
                if let Some(layer) = art.layers.get(name) {
                    let to = origin + layer.at;
                    draw_texture(&layer.lit, to.x, to.y, Color::new(1.0, 1.0, 1.0, 0.65));
                }
            }
        }

        for (word, ours, centre, top, _) in &GROUPS {
            centred(art.word(*word, ours), at(*centre, *top), TEXT, HEADING);
        }
        for (part, centre, y, hit) in part_rows(origin) {
            let Some(SpaceshipPartView {
                name,
                built,
                needs,
                building,
            }) = view.parts.get(part)
            else {
                continue;
            };
            if let Some(advance) = needs {
                let lead = format!("{} ", art.word(3, "Needs"));
                let lead_width = measure_cached(&lead, TEXT).width;
                let width = measure_cached(advance, TEXT).width;
                let left = (centre - (lead_width + width) * 0.5).floor();
                write(&lead, left, y, HEADING);
                write(advance, left + lead_width, y, HEADING);
                let start = at(left + lead_width, y + 3.0);
                draw_line(start.x, start.y, start.x + width, start.y, 1.0, HEADING);
                actions.push((hit, UiAction::OpenResearch));
                continue;
            }
            let label = measure_cached(name, TEXT).width;
            let color = if pointed == Some(part) {
                PART_LIT
            } else {
                PART
            };
            write(name, centre - 85.0 - label, y, color);
            let bar = at(centre - 71.0, y - 9.0);
            if *built {
                sprite(&art.bar, Rect::new(0.0, 0.0, 140.0, 6.0), bar);
                write(art.word(6, "COMPLETE"), centre + 84.0, y, DONE);
            } else {
                if let Some((city, turns)) = building {
                    if let Some(fill) = self.spaceship_part_progress(city, name) {
                        sprite(&art.bar, Rect::new(0.0, 0.0, fill, 6.0), bar);
                    }
                    let when = match turns {
                        Some(1) => format!("{city} (1 turn)"),
                        Some(turns) => format!("{city} ({turns} turns)"),
                        None => city.clone(),
                    };
                    write(&when, centre + 84.0, y, PART_LIT);
                }
                draw_rectangle_lines(bar.x, bar.y - 1.0, 140.0, 8.0, 1.0, GRAY);
            }
        }

        // Rivals are listed once there is an embassy or a spy to ask.
        let eye = Rect::new(origin.x + 792.0, origin.y + 368.0, 180.0, 32.0);
        let lit = eye.contains(mouse) || self.screens.spaceship.race_shown;
        sprite(
            &art.eye,
            Rect::new(if lit { 41.0 } else { 1.0 }, 1.0, 39.0, 39.0),
            eye.point(),
        );
        write(art.word(20, "View Space Race"), 833.0, 391.0, HEADING);
        actions.push((eye, UiAction::ToggleSpaceRace));

        // Lit, and it launches, once all ten components are in place.
        let complete = built.iter().all(|&built| built);
        let launch = Rect::new(origin.x + 798.0, origin.y + 484.0, 120.0, 35.0);
        let column = if complete { 1.0 } else { 153.0 };
        let row = if launch.contains(mouse) { 69.0 } else { 1.0 };
        sprite(
            &art.button,
            Rect::new(column, row, 151.0, 67.0),
            at(782.0, 468.0),
        );
        actions.push((launch, UiAction::LaunchSpaceship));
        centred(
            art.word(4, "LAUNCH"),
            at(857.0, 508.0),
            TEXT,
            if complete { BLACK } else { HEADING },
        );

        if self.screens.spaceship.race_shown {
            let panel = Rect::new(
                origin.x + 310.0,
                origin.y + 250.0,
                404.0,
                64.0 + 26.0 * view.race.len() as f32,
            );
            draw_rectangle(
                panel.x,
                panel.y,
                panel.w,
                panel.h,
                Color::new(0.07, 0.07, 0.16, 0.96),
            );
            draw_rectangle_lines(panel.x, panel.y, panel.w, panel.h, 1.0, HEADING);
            let columns = [330.0, 540.0, 620.0];
            for (x, title) in columns.into_iter().zip([
                art.word(16, "Civilization"),
                art.word(18, "complete"),
                art.word(19, "in progress"),
            ]) {
                write(title, x, 282.0, HEADING);
            }
            for (row, side) in view.race.iter().enumerate() {
                let y = 312.0 + 26.0 * row as f32;
                write(&side.name, columns[0], y, PART_LIT);
                write(&side.complete.to_string(), columns[1], y, DONE);
                write(&side.in_progress.to_string(), columns[2], y, PART_LIT);
            }
        }

        exit_box(&art.exit, origin, UiAction::ToggleSpaceship, &mut actions);
        actions
    }

    fn spaceship_part_progress(&self, city_name: &str, part_name: &str) -> Option<f32> {
        let domestic = self.sim.domestic_view(HUMAN);
        let city = domestic.cities.iter().find(|city| {
            city.name == city_name
                && city.producing.strip_prefix("SS ").unwrap_or(city.producing) == part_name
        })?;
        let manager = self.sim.city_manager_view(city.id)?;
        if manager.production_cost <= 0 {
            return None;
        }
        let (shields, _) = manager.progress_on(manager.production);
        let fill =
            (140.0 * shields.max(0) as f32 / manager.production_cost as f32).clamp(0.0, 140.0);
        (fill > 0.0).then_some(fill)
    }

    /// Civ III brings the screen up as each component is finished.
    pub(in crate::client) fn show_new_spaceship_parts(&mut self) {
        let built = self
            .sim
            .spaceship_assembly_view(HUMAN)
            .parts
            .iter()
            .filter(|part| part.built)
            .count();
        let clear = self.screens.overlay == Overlay::None
            && self.play.selection.city.is_none()
            && !self.presentation.playback.pending();
        if self.screens.spaceship.note_built(built, clear) {
            self.screens.overlay = Overlay::Spaceship;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(parts: &[usize]) -> [bool; 10] {
        let mut built = [false; 10];
        for &part in parts {
            built[part] = true;
        }
        built
    }

    #[test]
    fn thrusters_and_fuel_cells_pick_the_pod_art() {
        assert!(ship_layers(built(&[])).is_empty());
        assert_eq!(
            ship_layers(built(&[0])),
            ["thrusters_bottom", "thruster_top"]
        );
        assert_eq!(
            ship_layers(built(&[4])),
            ["fuelcells_bottom", "fuelcells_top"]
        );
        assert_eq!(
            ship_layers(built(&[0, 4])),
            ["thrusters_and_cells_bottom", "thrusters_and_cells_top"]
        );
    }

    #[test]
    fn casing_wraps_around_the_rooms() {
        assert_eq!(
            ship_layers(built(&[3, 9])),
            ["casing_back_bottom", "cockpit", "casing_back_top"]
        );
    }
}
