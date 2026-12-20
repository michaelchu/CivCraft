//! Unit-specific action availability and control construction.

use super::hud::{ConsoleArt, HudIcon, button_state, draw_hud_card, draw_hud_icon};
use super::unit_text::{automate_label, transport_label, work_order_label};
use super::{
    Base, Color, Game, HUD_MARGIN, Production, Rect, UiAction, UnitKind, WHITE, WorkKind,
    draw_circle, draw_text, fit_text, measure_cached, screen_height, screen_width, short_unit_name,
    ui_pointer,
};
use crate::client::ui::sprite;

fn pyramid_row_counts(mut remaining: usize, caps: &[usize]) -> Vec<usize> {
    let mut rows = Vec::new();
    for &cap in caps {
        if remaining == 0 {
            break;
        }
        let take = remaining.min(cap);
        rows.push(take);
        remaining -= take;
    }
    rows
}

fn base_hotkey(base: Base) -> &'static str {
    match base {
        _ if base.has_fortress() => " [Ctrl-F]",
        Base::RadarTower => " [Ctrl-T]",
        Base::Airfield => " [Ctrl-Shift-A]",
        Base::Outpost => " [Ctrl-O]",
        _ => "",
    }
}

impl Game {
    pub(super) fn draw_action_strip(
        &self,
        art: &ConsoleArt,
        actions: &mut Vec<(Rect, UiAction)>,
        available_width: f32,
    ) {
        let mut entries: Vec<(String, UiAction, bool)> = Vec::new();
        let mut automate_explores = false;
        if let Some(view) = self.active_unit_view() {
            if let Some((target, price, affordable)) = view.upgrade {
                entries.push((
                    format!("Upgrade {price}g [U]"),
                    UiAction::UpgradeUnit(target, price),
                    affordable,
                ));
            }
            for (offered, label, action) in [
                (view.paradrop, "Paradrop [A]", UiAction::BeginParadrop),
                (
                    view.capture_units,
                    "Capture Units",
                    UiAction::BeginCaptureUnits,
                ),
            ] {
                if offered {
                    entries.insert(0, (label.to_owned(), action, true));
                }
            }
            if view.bombard {
                entries.insert(0, ("Bombard [B]".to_owned(), UiAction::BeginBombard, true));
                entries.insert(
                    0,
                    ("Auto Bombard".to_owned(), UiAction::BeginAutoBombard, true),
                );
            }
            if view.precision_bombard {
                entries.insert(
                    0,
                    (
                        "Precision Bombing".to_owned(),
                        UiAction::BeginPrecisionBombard,
                        true,
                    ),
                );
                entries.insert(
                    0,
                    (
                        "Auto Precision Bombing".to_owned(),
                        UiAction::BeginAutoPrecisionBombard,
                        true,
                    ),
                );
            }
            for (offered, label, action) in [
                (
                    view.air_superiority,
                    "Air Superiority [S]",
                    UiAction::AirSuperiority,
                ),
                (view.recon, "Recon [R]", UiAction::BeginRecon),
                (view.rebase, "Rebase [Shift-R]", UiAction::BeginRebase),
            ] {
                if offered {
                    entries.insert(0, (label.to_owned(), action, true));
                }
            }
            if view.has_order {
                entries.push((
                    "Cancel unit order".to_owned(),
                    UiAction::CancelUnitOrder,
                    true,
                ));
            }
            if view.form_army {
                entries.push(("Form Army [B]".to_owned(), UiAction::FormArmy, true));
            }
            if view.start_age_of_science {
                entries.push((
                    "Increase Scientific Output".to_owned(),
                    UiAction::StartAgeOfScience,
                    true,
                ));
            }
            let airlift_city_count = view.cities.iter().filter(|city| city.can_airlift).count();
            let single_airlift_hotkey = if airlift_city_count + view.airlift_airfields.len() == 1 {
                " [T]"
            } else {
                ""
            };
            for ((x, y), name) in &view.airlift_airfields {
                entries.push((
                    format!("Airlift to {name}{single_airlift_hotkey}"),
                    UiAction::AirliftToAirfield(*x, *y),
                    true,
                ));
            }
            for city in &view.cities {
                if city.can_airlift {
                    entries.push((
                        format!("Airlift to {}{single_airlift_hotkey}", city.name),
                        UiAction::Airlift(city.id),
                        true,
                    ));
                }
                if city.can_join {
                    entries.push((
                        format!("Join {}", city.name),
                        UiAction::JoinCity(city.id),
                        true,
                    ));
                }
                if city.can_complete_production {
                    entries.push((
                        format!("Complete production: {} [Ctrl-H]", city.name),
                        UiAction::CompleteProduction(city.id),
                        true,
                    ));
                }
            }
            if view.nuclear_weapon {
                entries.push((
                    "Launch nuclear strike".to_owned(),
                    UiAction::BeginNuclearStrike,
                    view.nuclear_strike,
                ));
            }
            if let Some(action) = view.transport_action {
                entries.push((
                    transport_label(action).to_owned(),
                    UiAction::BoardOrDeboard,
                    true,
                ));
            }
            if view.unload_all {
                entries.push(("Unload all".to_owned(), UiAction::UnloadAll, true));
            }
            if view.can_connect {
                entries.push((
                    "Connect by road [Ctrl-R]".to_owned(),
                    UiAction::BeginConnect,
                    true,
                ));
            }
            if view.can_patrol {
                entries.push(("Patrol".to_owned(), UiAction::BeginPatrol, true));
            }
            if let Some(enabled) = view.found_city {
                entries.push(("Found city [B]".to_owned(), UiAction::FoundCity, enabled));
            }
            if let Some(enabled) = view.colony_action {
                entries.push((
                    "Build colony [Ctrl-B / B]".to_owned(),
                    UiAction::Colony,
                    enabled,
                ));
            }
            for (work, offered, action) in [
                (view.road_work, view.road_action, UiAction::Road),
                (
                    view.irrigation_work,
                    view.irrigation_action,
                    UiAction::Irrigate,
                ),
                (view.mine_work, view.mine_action, UiAction::Mine),
            ] {
                if let Some(enabled) = offered {
                    entries.push((work_order_label(work), action, enabled));
                }
            }
            for &kind in &view.terrain_work {
                let label = match kind {
                    WorkKind::Cultivate => "Cultivate [Shift-C]",
                    WorkKind::Plant => "Plant [N]",
                    _ => continue,
                };
                entries.push((
                    label.to_owned(),
                    UiAction::TerrainWork(kind),
                    view.work_left == 0,
                ));
            }
            for &target in &view.clean_targets {
                entries.insert(
                    0,
                    (
                        format!("Clean {} [Shift-C]", target.name()),
                        UiAction::TerrainWork(WorkKind::Clean(target)),
                        view.work_left == 0,
                    ),
                );
            }
            for &base in &view.base_work {
                entries.push((
                    format!("Build {}{}", base.name(), base_hotkey(base)),
                    UiAction::TerrainWork(WorkKind::BuildBase(base)),
                    view.work_left == 0,
                ));
            }
            for &target in &view.pillage_targets {
                entries.push((
                    format!("Pillage {} [P]", target.name()),
                    UiAction::TerrainWork(WorkKind::Pillage(target)),
                    view.work_left == 0,
                ));
            }
            entries.push(("Go to [G]".to_owned(), UiAction::BeginGoto, true));
            entries.push(("Sentry [Y]".to_owned(), UiAction::Sentry, true));
            automate_explores = view.automate_explores;
            if view.fortify {
                entries.push(("Fortify [F]".to_owned(), UiAction::Fortify, true));
            }
            if view.set_home_city {
                entries.push(("Set home city".to_owned(), UiAction::HomeCity, true));
            }
            if view.automate {
                entries.push((
                    automate_label(view.automate_explores).to_owned(),
                    UiAction::Automate,
                    true,
                ));
            }
            entries.push(("Skip turn [Space]".to_owned(), UiAction::Skip, true));
            entries.push(("Wait [W]".to_owned(), UiAction::Wait, true));
            for (city_id, name) in &view.disband_cities {
                entries.push((
                    format!("Recycle: {name}"),
                    UiAction::Disband(Some(*city_id)),
                    true,
                ));
            }
            if view.can_disband {
                entries.push(("Disband [D]".to_owned(), UiAction::Disband(None), true));
            }
        } else if let Some(city_id) = self.play.selection.city
            && let Some(city) = self.sim.city_manager_view(city_id)
        {
            for kind in [
                UnitKind::Worker,
                UnitKind::Warrior,
                UnitKind::Spearman,
                UnitKind::Archer,
                UnitKind::Horseman,
                UnitKind::Catapult,
                UnitKind::Chariot,
                UnitKind::Swordsman,
                UnitKind::Settler,
            ] {
                if let Some(unit) = city.units.iter().find(|unit| unit.kind == kind) {
                    entries.push((
                        format!("{} {}", short_unit_name(kind), unit.cost),
                        UiAction::Produce(Production::Unit(kind)),
                        unit.can_change,
                    ));
                }
            }
        }

        // Civ III leads with the orders most units share, in its sheet's order.
        // Show Advanced Unit Action Buttons: with it off, the standing orders
        // leave the strip; their keys still give them.
        if !self
            .shell
            .preferences
            .is_on(crate::client::preferences_screen::Toggle::AdvancedUnitButtons)
        {
            entries.retain(|(_, action, _)| !advanced_action(action));
        }
        entries.sort_by_key(|(_, action, _)| {
            order_cell(action, automate_explores)
                .filter(|cell| *cell <= 6)
                .unwrap_or(u32::MAX)
        });
        if entries.is_empty() {
            return;
        }
        let width = 32.0;
        let gap = 0.0;
        let step = width + gap;
        let max_bottom = (((available_width + gap) / step).floor() as usize).clamp(2, 9);
        let row_caps = [
            max_bottom,
            max_bottom.saturating_sub(2).max(2),
            max_bottom.saturating_sub(4).max(2),
        ];
        let capacity: usize = row_caps.iter().sum();
        let paginated = entries.len() > capacity;
        let page_size = capacity - usize::from(paginated);
        let pages = entries.len().div_ceil(page_size);
        let page = self.play.action_page.min(pages - 1);
        let mut visible: Vec<_> = entries
            .into_iter()
            .skip(page * page_size)
            .take(page_size)
            .collect();
        if paginated {
            visible.push((
                format!("More actions ({}/{})", page + 1, pages),
                UiAction::ActionPage((page + 1) % pages),
                true,
            ));
        }
        let counts = pyramid_row_counts(visible.len(), &row_caps);
        let base_y = screen_height() - HUD_MARGIN - 32.0;
        let mut tooltip = None;
        let mut iter = visible.into_iter();
        for (row, count) in counts.into_iter().enumerate() {
            let row_width = count as f32 * step - gap;
            let x = (screen_width() - row_width) * 0.5;
            let y = base_y - row as f32 * step;
            for column in 0..count {
                let Some((label, action, enabled)) = iter.next() else {
                    break;
                };
                let rect = Rect::new((x + column as f32 * step).floor(), y, width, 32.0);
                let cell = order_cell(&action, automate_explores);
                let sheet = &art.orders[if enabled { button_state(rect) } else { 0 }];
                let at = cell.unwrap_or(BLANK_CELL);
                let source = Rect::new((at % 8) as f32 * 32.0, (at / 8) as f32 * 32.0, 32.0, 32.0);
                sprite(sheet, source, rect.point());
                // An order Civ III has no picture for keeps ours on a plain one.
                if cell.is_none() {
                    let ink = Color::from_rgba(60, 34, 6, 255);
                    draw_hud_icon(unit_action_icon(action.clone()), rect.center(), 19.0, ink);
                }
                if !enabled {
                    draw_circle(
                        rect.center().x,
                        rect.center().y,
                        15.0,
                        Color::new(0.0, 0.0, 0.0, 0.45),
                    );
                }
                if rect.contains(ui_pointer()) {
                    tooltip = Some((rect, label));
                }
                actions.push((
                    rect,
                    if enabled {
                        action
                    } else {
                        UiAction::BlockMapClick
                    },
                ));
            }
        }
        if let Some((button, label)) = tooltip {
            let label = fit_text(
                &label,
                15.0,
                (screen_width() - 2.0 * HUD_MARGIN - 16.0).max(0.0),
            );
            let width = measure_cached(&label, 15).width + 16.0;
            let x = (button.center().x - width * 0.5)
                .max(HUD_MARGIN)
                .min(screen_width() - HUD_MARGIN - width);
            let rect = Rect::new(x, button.y - 30.0, width, 24.0);
            draw_hud_card(rect);
            draw_text(&label, rect.x + 8.0, rect.y + 17.0, 15.0, WHITE);
        }
    }
}

const BLANK_CELL: u32 = 59;

/// The order's picture on Civ III's button sheet, eight to a row.
fn order_cell(action: &UiAction, explores: bool) -> Option<u32> {
    Some(match action {
        UiAction::Skip => 0,
        UiAction::Wait => 1,
        UiAction::Fortify => 2,
        UiAction::Disband(None) => 3,
        UiAction::BeginGoto => 4,
        UiAction::Automate if explores => 5,
        UiAction::Automate => 31,
        UiAction::Sentry => 6,
        UiAction::BoardOrDeboard => 7,
        UiAction::UnloadAll => 8,
        UiAction::Airlift(_) | UiAction::AirliftToAirfield(..) => 9,
        UiAction::TerrainWork(WorkKind::Pillage(_)) => 10,
        UiAction::BeginBombard => 11,
        UiAction::BeginParadrop => 12,
        UiAction::FoundCity => 21,
        UiAction::Road => 22,
        UiAction::Mine => 25,
        UiAction::Irrigate => 26,
        UiAction::TerrainWork(WorkKind::Cultivate) => 27,
        UiAction::TerrainWork(WorkKind::Plant) => 29,
        UiAction::TerrainWork(WorkKind::Clean(_)) => 30,
        UiAction::TerrainWork(WorkKind::BuildBase(Base::Airfield)) => 33,
        UiAction::TerrainWork(WorkKind::BuildBase(Base::RadarTower)) => 34,
        UiAction::TerrainWork(WorkKind::BuildBase(Base::Outpost)) => 35,
        UiAction::TerrainWork(WorkKind::BuildBase(Base::Barricade)) => 36,
        UiAction::JoinCity(_) => 57,
        _ => return None,
    })
}

/// The orders Civ III keeps for its advanced buttons: standing orders a
/// unit carries out over many turns.
fn advanced_action(action: &UiAction) -> bool {
    matches!(
        action,
        UiAction::BeginConnect
            | UiAction::BeginPatrol
            | UiAction::BeginAutoBombard
            | UiAction::BeginAutoPrecisionBombard
    )
}

pub(super) fn unit_action_icon(action: UiAction) -> HudIcon {
    match action {
        UiAction::BeginGoto => HudIcon::More,
        UiAction::Sentry => HudIcon::Shield,
        UiAction::FoundCity | UiAction::JoinCity(_) | UiAction::Produce(_) => HudIcon::City,
        UiAction::Road => HudIcon::Road,
        UiAction::Irrigate => HudIcon::Water,
        UiAction::Mine => HudIcon::Pickaxe,
        UiAction::Colony => HudIcon::City,
        UiAction::TerrainWork(WorkKind::Cultivate) => HudIcon::Wheat,
        UiAction::TerrainWork(WorkKind::Plant) => HudIcon::Tree,
        UiAction::Disband(Some(_)) => HudIcon::Cycle,
        UiAction::TerrainWork(WorkKind::Clean(_)) => HudIcon::Broom,
        UiAction::TerrainWork(WorkKind::BuildBase(_)) | UiAction::Fortify => HudIcon::Shield,
        UiAction::TerrainWork(WorkKind::Pillage(_)) | UiAction::BeginNuclearStrike => {
            HudIcon::Burst
        }
        UiAction::HomeCity => HudIcon::Home,
        UiAction::Automate => HudIcon::Gear,
        UiAction::Wait => HudIcon::Pause,
        UiAction::UpgradeUnit(..) => HudIcon::Upgrade,
        UiAction::BeginParadrop => HudIcon::Parachute,
        UiAction::BeginBombard
        | UiAction::BeginAutoBombard
        | UiAction::BeginPrecisionBombard
        | UiAction::BeginAutoPrecisionBombard => HudIcon::Target,
        UiAction::AirSuperiority => HudIcon::Shield,
        UiAction::BeginRebase => HudIcon::Plane,
        UiAction::BeginRecon => HudIcon::Research,
        UiAction::CancelUnitOrder => HudIcon::Cross,
        UiAction::Airlift(_) | UiAction::AirliftToAirfield(..) => HudIcon::Plane,
        UiAction::BoardOrDeboard => HudIcon::Boat,
        UiAction::FormArmy => HudIcon::Shield,
        UiAction::StartAgeOfScience => HudIcon::Research,
        UiAction::CompleteProduction(_) => HudIcon::Wonder,
        UiAction::Disband(None) => HudIcon::Cross,
        _ => HudIcon::More,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_turn_and_wait_take_the_first_two_pictures() {
        assert_eq!(order_cell(&UiAction::Skip, false), Some(0));
        assert_eq!(order_cell(&UiAction::Wait, false), Some(1));
    }

    #[test]
    fn action_buttons_stack_into_a_pyramid_above_nine() {
        assert_eq!(super::pyramid_row_counts(7, &[9, 7, 5]), vec![7]);
        assert_eq!(super::pyramid_row_counts(9, &[9, 7, 5]), vec![9]);
        assert_eq!(super::pyramid_row_counts(13, &[9, 7, 5]), vec![9, 4]);
        assert_eq!(super::pyramid_row_counts(18, &[9, 7, 5]), vec![9, 7, 2]);
    }

    #[test]
    fn each_base_has_its_own_picture() {
        let cell = |base| order_cell(&UiAction::TerrainWork(WorkKind::BuildBase(base)), false);
        assert_eq!(cell(Base::RadarTower), Some(34));
        assert_eq!(cell(Base::Barricade), Some(36));
        assert_eq!(cell(Base::Airfield), Some(33));
        assert_eq!(cell(Base::Outpost), Some(35));
        assert_ne!(cell(Base::Fortress), cell(Base::Barricade));
    }
}
