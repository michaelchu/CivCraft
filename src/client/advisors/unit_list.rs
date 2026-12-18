//! The Military Advisor: the army by unit type, beside a rival's army when an
//! embassy reveals one.

use super::asset_error::AssetResult;
use super::hud::button_state;
use super::list_state::{last_first_row, step_scroll, visible_page};
use super::media::MediaResolver;
use super::research_art::icon_key;
use super::script_text::{ANGRY, HAPPY, SAD};
use super::view_text;
use super::{
    Assets, Color, DrawTextureParams, Game, HUMAN, Rect, Texture2D, UiAction, Vec2, WHITE,
    clear_background, draw_rectangle, draw_text, draw_texture, draw_texture_ex, mouse_position,
    mouse_wheel, text_in, vec2,
};
use crate::client::reports::notices::advisor_says;
use crate::client::ui::{INK, advisor_head, centred, exit_box, screen_origin, speech_bubble};
use crate::sim::{ArmyView, ListedUnit, MilitaryView, UnitGroup};
use std::f32::consts::FRAC_PI_2;

pub(in crate::client) struct MilitaryArt {
    screen: Texture2D,
    advisor: Texture2D,
    speech: Texture2D,
    exit: Texture2D,
    /// A right-pointing arrow in three states, turned to scroll the lists.
    arrows: Texture2D,
}

impl MilitaryArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let art = |name: &str, keys: &[u8]| crate::client::ui::art_keyed(media, name, keys);
        Ok(Self {
            screen: art("Advisors/military", &[])?,
            advisor: crate::client::ui::art(media, "SmallHeads/popupMILITARY")?,
            speech: chrome.speech.clone(),
            exit: chrome.exit.clone(),
            arrows: crate::client::ui::art(media, "Advisors/militaryNAV")?,
        })
    }
}

const ROWS: usize = 6;
const FIRST_ROW: f32 = 381.0;
const ROW_HEIGHT: f32 = 45.0;
/// Left edges of the two armies.
const SIDES: [f32; 2] = [104.0, 562.0];
/// A larger group wraps onto more rows, so that each icon stays clickable.
const ICONS_PER_ROW: usize = 54;
/// Width over which a row's icons are spread.
const ICON_SPAN: f32 = 270.0;

/// The army's rows: each group, with the units that fit on that row.
fn army_rows(army: &ArmyView) -> Vec<(&UnitGroup, &[ListedUnit])> {
    army.groups
        .iter()
        .flat_map(|group| {
            group
                .units
                .chunks(ICONS_PER_ROW)
                .map(move |units| (group, units))
        })
        .collect()
}

impl Game {
    pub(in crate::client) fn scroll_unit_list(&mut self) {
        let (_, wheel) = mouse_wheel();
        if wheel == 0.0 {
            return;
        }
        let view = self.sim.military_view(HUMAN);
        let origin = screen_origin();
        let side = usize::from(mouse_position().0 > origin.x + SIDES[1]);
        let army = if side == 0 {
            Some(&view.army)
        } else {
            self.shown_rival(&view)
        };
        let last = army.map_or(0, |army| last_first_row(army_rows(army).len(), ROWS));
        step_scroll(&mut self.screens.lists.unit_scroll[side], wheel > 0.0, last);
    }

    /// The chosen rival, or the last one if the list has since shortened.
    fn shown_rival<'a>(&self, view: &'a MilitaryView) -> Option<&'a ArmyView> {
        let last = view.rivals.len().checked_sub(1)?;
        view.rivals.get(self.screens.lists.unit_rival.min(last))
    }

    pub(in crate::client) fn draw_unit_list(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.military;
        let view = self.sim.military_view(HUMAN);
        let origin = screen_origin();
        let mouse = Vec2::from(mouse_position());
        let at = |x: f32, y: f32| origin + vec2(x, y);
        let mut actions = Vec::new();

        clear_background(Color::from_rgba(23, 19, 13, 255));
        draw_texture(&art.screen, origin.x, origin.y, WHITE);
        centred("MILITARY ADVISOR", at(470.0, 43.0), 30, INK);
        let tiles = view.army.groups.iter().flat_map(|group| &group.units);
        self.draw_dot_map(
            tiles.map(|unit| (unit.x, unit.y)),
            at(80.0, 91.0),
            vec2(295.0, 142.0),
        );

        let total = view.army.total();
        let allowed = view
            .free_units
            .map_or_else(|| "Unlimited".to_owned(), |free| free.to_string());
        for (row, (label, value)) in [
            ("Total Units", total.to_string()),
            ("Allowed Units", allowed),
            (
                "Army Support Cost",
                format!("{} gold/turn", view.support_cost),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 107.0 + row as f32 * 49.0;
            centred(label, at(462.0, y), 15, INK);
            centred(&value, at(462.0, y + 19.0), 15, INK);
        }
        centred("Available Leader", at(669.0, 130.0), 15, INK);
        match view.leader {
            Some(leader) => {
                let palette = self.sim.player_team_palette_view(HUMAN);
                draw_small_unit(assets, "Leader", palette, at(669.0, 160.0));
                centred(view_text::leader_role(leader), at(669.0, 197.0), 15, INK);
            }
            None => centred("None", at(669.0, 170.0), 15, INK),
        }

        let rival = self.shown_rival(&view);

        // The advisor compares the two armies on screen by weighted military power.
        // In Civ III's words (`MILITARYADVICERANK_*`, `0x42b57e..0x42b636`).
        let our_power = view.army.power;
        let rank = match rival {
            Some(rival) if 4 * our_power / 5 > rival.power => Some((
                "MILITARYADVICERANK_STRONG",
                "Compared to these guys, we have a strong military!",
                HAPPY,
            )),
            Some(rival) if 4 * rival.power / 5 > our_power => Some((
                "MILITARYADVICERANK_WEAK",
                "Compared to these guys, our military is weak!",
                ANGRY,
            )),
            Some(_) => Some((
                "MILITARYADVICERANK_AVERAGE",
                "Compared to them, we have an average military.",
                SAD,
            )),
            // With no rival to compare, the support advice.
            None => match view.free_units {
                Some(free) if (view.supported_units as i64) > free => Some((
                    "MILITARYADVICESUPPORT_TOO_COSTLY",
                    "Unless we get more gold, we cannot support more of our glorious armies.",
                    SAD,
                )),
                Some(free) if (view.supported_units as i64) < free => Some((
                    "MILITARYADVICESUPPORT_NOTENOUGHUNITS",
                    "We could support a larger military.",
                    HAPPY,
                )),
                _ => None,
            },
        };
        let (advice, mood) = match rank {
            Some((tag, ours, mood)) => {
                let ruler = self.ruler_title();
                advisor_says(assets.standings().popup(tag), tag, ours, &[], &ruler, mood)
            }
            None => (
                "With an embassy I could compare our army with theirs.".to_owned(),
                HAPPY,
            ),
        };
        advisor_head(&art.advisor, view.era, mood, at(860.0, 0.0));
        speech_bubble(&art.speech, at(808.0, 103.0), 132.0, &[&advice], 16.0);

        let title =
            |army: &ArmyView| format!("The Army of {} - {}", army.civilization, army.government);
        centred(&title(&view.army), at(310.0, 275.0), 17, INK);
        self.draw_army(assets, &view.army, 0, origin, &mut actions);
        match rival {
            Some(rival) => {
                centred(&title(rival), at(758.0, 275.0), 17, INK);
                self.draw_army(assets, rival, 1, origin, &mut actions);
                if view.rivals.len() > 1 {
                    let index = self.screens.lists.unit_rival.min(view.rivals.len() - 1);
                    let count = view.rivals.len();
                    for (label, x, target) in [
                        ("<", 566.0, (index + count - 1) % count),
                        (">", 930.0, (index + 1) % count),
                    ] {
                        let button = Rect::new(origin.x + x, origin.y + 256.0, 24.0, 28.0);
                        let color = if button.contains(mouse) {
                            Color::from_rgba(25, 90, 180, 255)
                        } else {
                            INK
                        };
                        centred(label, button.center() + vec2(0.0, 7.0), 24, color);
                        actions.push((button, UiAction::ShowRivalArmy(target)));
                    }
                }
            }
            None => {
                centred("No embassy", at(758.0, 275.0), 17, INK);
                centred(
                    "Establish an embassy to see a rival's army.",
                    at(758.0, 350.0),
                    15,
                    INK,
                );
            }
        }

        exit_box(&art.exit, origin, UiAction::ToggleUnitList, &mut actions);
        actions
    }

    /// The explored world with a dot on each of the given tiles.
    pub(in crate::client) fn draw_dot_map(
        &self,
        tiles: impl Iterator<Item = (i32, i32)>,
        at: Vec2,
        size: Vec2,
    ) {
        let map = self.minimap_picture();
        draw_texture_ex(
            &map,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
        let wrap = self.sim.map_wrap();
        let scale = vec2(
            size.x / (2 * wrap.width()) as f32,
            size.y / wrap.height() as f32,
        );
        for (tile_x, tile_y) in tiles {
            let x = (2 * tile_x + tile_y.rem_euclid(2)) as f32 * scale.x;
            let y = tile_y as f32 * scale.y;
            draw_rectangle((at.x + x).floor(), (at.y + y).floor(), 3.0, 3.0, WHITE);
        }
    }

    /// Highlights a single tile on the dot map.
    pub(in crate::client) fn draw_dot_map_highlight(
        &self,
        (tile_x, tile_y): (i32, i32),
        at: Vec2,
        size: Vec2,
    ) {
        let wrap = self.sim.map_wrap();
        let scale = vec2(
            size.x / (2 * wrap.width()) as f32,
            size.y / wrap.height() as f32,
        );
        let x = (at.x + (2 * tile_x + tile_y.rem_euclid(2)) as f32 * scale.x).floor();
        let y = (at.y + tile_y as f32 * scale.y).floor();
        let highlight = Color::from_rgba(255, 220, 40, 255);
        draw_rectangle(x - 1.0, y - 1.0, 5.0, 5.0, highlight);
        draw_rectangle(x, y, 3.0, 3.0, WHITE);
    }

    fn draw_army(
        &self,
        assets: &Assets,
        army: &ArmyView,
        side: usize,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let left = origin.x + SIDES[side];
        if army.groups.is_empty() {
            draw_text("No units.", left, origin.y + FIRST_ROW + 5.0, 15.0, INK);
        }
        let rows = army_rows(army);
        let palette = self.sim.player_team_palette_view(army.owner);
        let (first, page) = visible_page(&rows, self.screens.lists.unit_scroll[side], ROWS);
        for (row, &(group, units)) in page {
            let y = origin.y + FIRST_ROW + row as f32 * ROW_HEIGHT;
            let label = format!("({}) {}", group.units.len(), group.name);
            text_in(&label, left, y + 5.0, 15.0, 105.0, INK);
            // Icons overlap more as the group grows, to stay on their side.
            let step = (ICON_SPAN / group.units.len().min(ICONS_PER_ROW) as f32).min(32.0);
            let sprite = small_unit_sprite(assets, group.name, palette);
            for (index, unit) in units.iter().enumerate() {
                let centre = vec2(left + 126.0 + index as f32 * step, y).floor();
                if let Some((texture, source)) = &sprite {
                    draw_texture_ex(
                        texture,
                        (centre.x - 16.0).floor(),
                        (centre.y - 16.0).floor(),
                        WHITE,
                        DrawTextureParams {
                            source: *source,
                            dest_size: Some(vec2(32.0, 32.0)),
                            ..Default::default()
                        },
                    );
                }
                if side == 0 {
                    // Later icons cover earlier ones, as they are drawn.
                    let hit = Rect::new(centre.x - 16.0, centre.y - 16.0, 32.0, 32.0);
                    actions.push((hit, UiAction::SelectListedUnit(unit.id, unit.x, unit.y)));
                }
            }
        }
        if rows.len() > ROWS {
            let last = rows.len() - ROWS;
            let shown = format!("Rows {}-{} of {}", first + 1, first + ROWS, rows.len());
            draw_text(&shown, left, origin.y + 326.0, 14.0, INK);
            // Up, then down.
            for (x, turn, target) in [
                (150.0, -FRAC_PI_2, first.saturating_sub(1)),
                (178.0, FRAC_PI_2, (first + 1).min(last)),
            ] {
                let centre = vec2(left + x, origin.y + 321.0);
                let hit = Rect::new(centre.x - 12.0, centre.y - 10.0, 24.0, 20.0);
                draw_texture_ex(
                    &assets.military.arrows,
                    centre.x - 5.5,
                    centre.y - 10.0,
                    WHITE,
                    DrawTextureParams {
                        source: Some(Rect::new(
                            1.0 + 12.0 * button_state(hit) as f32,
                            13.0,
                            11.0,
                            20.0,
                        )),
                        rotation: turn,
                        ..Default::default()
                    },
                );
                actions.push((hit, UiAction::ScrollUnitList(side, target)));
            }
        }
    }
}

fn small_unit_sprite(
    assets: &Assets,
    name: &str,
    palette: Option<u8>,
) -> Option<(crate::client::Texture2D, Option<Rect>)> {
    let key = icon_key(name);
    let colored = assets.research.unit_cells.get(&key).and_then(|&cell| {
        let sheet = &assets.research.unit_sheet;
        let texture = assets.art_tileset.team_icon_sheet(sheet, palette?)?;
        Some((texture, Some(cell)))
    });
    let plain = || Some((assets.research.unlocks.get(&key)?.clone(), None));
    colored.or_else(plain)
}

/// A unit's small picture from Civ III's icon sheet, at its own size and in
/// its owner's colour.
pub(in crate::client) fn draw_small_unit(
    assets: &Assets,
    name: &str,
    palette: Option<u8>,
    centre: Vec2,
) {
    if let Some((texture, source)) = small_unit_sprite(assets, name, palette) {
        draw_texture_ex(
            &texture,
            (centre.x - 16.0).floor(),
            (centre.y - 16.0).floor(),
            WHITE,
            DrawTextureParams {
                source,
                dest_size: Some(vec2(32.0, 32.0)),
                ..Default::default()
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::UnitId;

    #[test]
    fn a_large_group_wraps_and_keeps_every_unit() {
        let units = (0..300)
            .map(|id| ListedUnit {
                id: UnitId::new(id),
                x: 0,
                y: 0,
            })
            .collect();
        let army = ArmyView {
            owner: HUMAN,
            civilization: "Romans".to_owned(),
            government: "Despotism",
            groups: vec![UnitGroup {
                name: "Warrior",
                units,
            }],
            power: 0,
        };
        let rows = army_rows(&army);
        assert_eq!(rows.len(), 6);
        assert!(rows.iter().all(|(_, units)| units.len() <= ICONS_PER_ROW));
        let listed = rows.iter().flat_map(|(_, units)| units.iter());
        assert!(listed.map(|unit| unit.id.get()).eq(0..300));
    }
}
