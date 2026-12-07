//! The Military Advisor: the army by unit type, beside a rival's army when an
//! embassy reveals one.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::{centred, sprite, wrap};
use super::media::MediaResolver;
use super::research_art::icon_key;
use super::research_tree::SCREEN_SIZE;
use super::*;
use crate::sim::{ArmyView, ListedUnit, MilitaryView, UnitGroup};

pub(super) struct MilitaryArt {
    screen: Texture2D,
    advisor: Texture2D,
    speech: Texture2D,
    exit: Texture2D,
}

impl MilitaryArt {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let art = |name: &str, transparent: &[u8]| -> AssetResult<Texture2D> {
            let path = media.resolve(&format!("Art/{name}.pcx"))?;
            let bytes =
                std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
            let image = super::tileset::decode_pcx(&bytes, transparent)
                .map_err(|error| AssetError::decode(&path, error))?;
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Nearest);
            Ok(texture)
        };
        Ok(Self {
            screen: art("Advisors/military", &[])?,
            advisor: art("SmallHeads/popupMILITARY", &[254, 255])?,
            speech: art("Advisors/dialogbox", &[254, 255])?,
            exit: art("Advisors/advisor_EXIT", &[254, 255])?,
        })
    }
}

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);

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
    pub(super) fn scroll_unit_list(&mut self) {
        let (_, wheel) = mouse_wheel();
        if wheel == 0.0 {
            return;
        }
        let view = self.sim.military_view(HUMAN);
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
        let side = usize::from(mouse_position().0 > origin.x + SIDES[1]);
        let army = if side == 0 {
            Some(&view.army)
        } else {
            self.shown_rival(&view)
        };
        let last = army.map_or(0, |army| army_rows(army).len().saturating_sub(ROWS));
        let first = self.unit_list_scroll[side];
        self.unit_list_scroll[side] = if wheel < 0.0 {
            (first + 1).min(last)
        } else {
            first.saturating_sub(1).min(last)
        };
    }

    /// The chosen rival, or the last one if the list has since shortened.
    fn shown_rival<'a>(&self, view: &'a MilitaryView) -> Option<&'a ArmyView> {
        let last = view.rivals.len().checked_sub(1)?;
        view.rivals.get(self.unit_list_rival.min(last))
    }

    pub(super) fn draw_unit_list(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.military;
        let view = self.sim.military_view(HUMAN);
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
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
                self.draw_unit_icon(assets, "Leader", at(669.0, 160.0));
                centred(leader, at(669.0, 197.0), 15, INK);
            }
            None => centred("None", at(669.0, 170.0), 15, INK),
        }

        let rival = self.shown_rival(&view);

        // The advisor compares the two armies on screen.
        let (mood, advice) = match rival {
            Some(rival) if total > rival.total() * 5 / 4 => {
                (0.0, "Compared to these guys, we have a strong military!")
            }
            Some(rival) if total * 5 / 4 < rival.total() => {
                (2.0, "Compared to these guys, our military is weak.")
            }
            Some(_) => (0.0, "Our military is about a match for theirs."),
            None => (0.0, "With an embassy I could compare our army with theirs."),
        };
        sprite(
            &art.advisor,
            Rect::new(
                1.0 + mood * 150.0,
                view.era as f32 * 150.0 + 40.0,
                149.0,
                110.0,
            ),
            at(860.0, 0.0),
        );
        let speech = at(808.0, 103.0);
        sprite(&art.speech, Rect::new(0.0, 0.0, 207.0, 132.0), speech);
        for (line, text) in wrap(advice, 15, 185.0).iter().enumerate() {
            draw_text(
                text,
                speech.x + 11.0,
                speech.y + 22.0 + line as f32 * 16.0,
                15.0,
                INK,
            );
        }

        let title =
            |army: &ArmyView| format!("The Army of {} - {}", army.civilization, army.government);
        centred(&title(&view.army), at(310.0, 275.0), 17, INK);
        self.draw_army(assets, &view.army, 0, origin, &mut actions);
        match rival {
            Some(rival) => {
                centred(&title(rival), at(758.0, 275.0), 17, INK);
                self.draw_army(assets, rival, 1, origin, &mut actions);
                if view.rivals.len() > 1 {
                    let index = self.unit_list_rival.min(view.rivals.len() - 1);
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

        let exit = Rect::new(origin.x + 976.0, origin.y + 728.0, 25.0, 29.0);
        let column = if exit.contains(mouse) { 27.0 } else { 1.0 };
        sprite(&art.exit, Rect::new(column, 1.0, 25.0, 29.0), exit.point());
        actions.push((exit, UiAction::ToggleUnitList));
        actions
    }

    /// The explored world with a dot on each of the given tiles.
    pub(super) fn draw_dot_map(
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
        let first = self.unit_list_scroll[side].min(rows.len().saturating_sub(ROWS));
        for (row, &(group, units)) in rows.iter().skip(first).take(ROWS).enumerate() {
            let y = origin.y + FIRST_ROW + row as f32 * ROW_HEIGHT;
            let label = format!("({}) {}", group.units.len(), group.name);
            text_in(&label, left, y + 5.0, 15.0, 105.0, INK);
            // Icons overlap more as the group grows, to stay on their side.
            let step = (ICON_SPAN / group.units.len().min(ICONS_PER_ROW) as f32).min(32.0);
            for (index, unit) in units.iter().enumerate() {
                let centre = vec2(left + 126.0 + index as f32 * step, y).floor();
                self.draw_unit_icon(assets, group.name, centre);
                if side == 0 {
                    // Later icons cover earlier ones, as they are drawn.
                    let hit = Rect::new(centre.x - 16.0, centre.y - 16.0, 32.0, 32.0);
                    actions.push((hit, UiAction::SelectListedUnit(unit.id, unit.x, unit.y)));
                }
            }
        }
        if rows.len() > ROWS {
            let shown = format!(
                "Rows {}-{} of {}  (mouse wheel)",
                first + 1,
                first + ROWS,
                rows.len()
            );
            draw_text(&shown, left, origin.y + 326.0, 14.0, INK);
        }
    }

    fn draw_unit_icon(&self, assets: &Assets, name: &str, centre: Vec2) {
        if let Some(icon) = assets.research.unlocks.get(&icon_key(name)) {
            draw_texture_ex(
                icon,
                centre.x - 16.0,
                centre.y - 16.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(32.0, 32.0)),
                    ..Default::default()
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_group_wraps_and_keeps_every_unit() {
        let units = (0..300).map(|id| ListedUnit { id, x: 0, y: 0 }).collect();
        let army = ArmyView {
            civilization: "Romans".to_owned(),
            government: "Despotism",
            groups: vec![UnitGroup {
                name: "Warrior",
                units,
            }],
        };
        let rows = army_rows(&army);
        assert_eq!(rows.len(), 6);
        assert!(rows.iter().all(|(_, units)| units.len() <= ICONS_PER_ROW));
        let listed = rows.iter().flat_map(|(_, units)| units.iter());
        assert!(listed.map(|unit| unit.id).eq(0..300));
    }
}
