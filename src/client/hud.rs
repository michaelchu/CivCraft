//! Heads-up display composition and its map, overview, and status panels.

use super::{
    Assets, Color, GOLD, Game, HUD_MARGIN, Rect, UiAction, WHITE, draw_rectangle,
    draw_rectangle_lines, draw_text, draw_ui_button, fit_text, measure_cached, panel_frame,
    screen_height, screen_width, text_in,
};
mod console;
mod icons;
mod minimap;
pub(super) use minimap::MinimapCache;

pub(super) fn new_important_toasts(
    notifications: &[crate::sim::Notification],
    last_seen_id: u64,
    say: &dyn Fn(&crate::sim::Notification) -> String,
) -> (u64, Vec<String>) {
    let mut newest_seen = last_seen_id;
    let mut toasts = Vec::new();
    for item in notifications.iter().filter(|item| item.id > last_seen_id) {
        newest_seen = newest_seen.max(item.id);
        // Only Civ III's own wording is shown; our own is not.
        if item.priority == crate::sim::NotificationPriority::Important
            && item.script.is_some()
            && !crate::client::reports::notices::is_news(item)
        {
            toasts.push(say(item));
        }
    }
    (newest_seen, toasts)
}

pub(super) use console::{ConsoleArt, button_state};
pub(super) use icons::{HudIcon, draw_hud_icon};

/// Messages stack down from the top right corner, level with the buttons.
const MESSAGE_TOP: f32 = 12.0;

impl Game {
    pub(super) fn draw_hud(&mut self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let mut actions = Vec::new();
        self.draw_minimap_frame(&assets.console, &mut actions);
        self.presentation.hud_elements_drawn += 1;
        self.draw_info_box(assets, &mut actions);
        self.presentation.hud_elements_drawn += 1;
        let between = screen_width() - 2.0 * (Self::info_box_rect().w + HUD_MARGIN);
        self.draw_action_strip(&assets.console, &mut actions, between);
        self.draw_messages(assets, &mut actions, screen_width() - 2.0 * HUD_MARGIN);
        self.draw_nav_buttons(&assets.menu, &mut actions);
        self.presentation.hud_elements_drawn += 1;
        self.presentation.hud_elements_drawn += 1;
        actions
    }

    pub(super) fn draw_intro(&self) -> Vec<(Rect, UiAction)> {
        draw_rectangle(
            0.0,
            0.0,
            screen_width(),
            screen_height(),
            Color::from_rgba(4, 9, 12, 178),
        );
        let width = (screen_width() - 2.0 * HUD_MARGIN).min(470.0);
        let height = 254.0;
        let panel = Rect::new(
            (screen_width() - width) * 0.5,
            (screen_height() - height) * 0.5,
            width,
            height,
        );
        panel_frame(panel);
        text_in(
            "Your Chronicle",
            panel.x + 22.0,
            panel.y + 41.0,
            27.0,
            width - 44.0,
            GOLD,
        );
        for (index, line) in [
            "Found a city with your Settlers.",
            "Explore the fog and improve the land.",
            "Research stronger units.",
            "Unite the rival nations.",
            "Click a unit or city for details.",
        ]
        .into_iter()
        .enumerate()
        {
            text_in(
                line,
                panel.x + 22.0,
                panel.y + 75.0 + index as f32 * 25.0,
                17.0,
                width - 44.0,
                WHITE,
            );
        }
        let button = Rect::new(panel.right() - 172.0, panel.bottom() - 52.0, 150.0, 34.0);
        draw_ui_button(button, "Begin [Enter]", true, true);
        vec![(button, UiAction::DismissIntro)]
    }

    fn draw_messages(
        &mut self,
        assets: &Assets,
        actions: &mut Vec<(Rect, UiAction)>,
        available: f32,
    ) {
        // Notices are said in Civ III's words where `script.txt` has them.
        let standings = assets.standings();
        let ruler = self.ruler_title().into_owned();
        let say = |notice: &crate::sim::Notification| {
            crate::client::reports::notices::notice_words(
                |tag| standings.popup(tag),
                notice,
                &ruler,
            )
            .into_owned()
        };
        let notifications = self.sim.campaign_notifications_view();
        self.shell.toast.refresh(
            notifications,
            &mut self.shell.notices,
            macroquad::time::get_time(),
            &say,
        );
        let width = (screen_width() * 0.65).min(620.0).min(available);
        if let Some(message) = self.shell.toast.message() {
            let clipped = fit_text(message, 15.0, width - 16.0);
            let rect = right_aligned(MESSAGE_TOP, measure_cached(&clipped, 15).width + 16.0, 23.0);
            draw_rectangle(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                Color::from_rgba(35, 31, 21, 235),
            );
            draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.0, GOLD);
            draw_text(&clipped, rect.x + 8.0, rect.y + 16.0, 15.0, WHITE);
            actions.push((rect, UiAction::BlockMapClick));
        }
    }
}

/// A message box of `width` against the right edge, `top` pixels down.
fn right_aligned(top: f32, width: f32, height: f32) -> Rect {
    Rect::new(screen_width() - HUD_MARGIN - width, top, width, height)
}

pub(super) fn draw_hud_card(card: Rect) {
    draw_rectangle(
        card.x,
        card.y,
        card.w,
        card.h,
        Color::from_rgba(26, 29, 26, 237),
    );
    draw_rectangle_lines(
        card.x,
        card.y,
        card.w,
        card.h,
        2.0,
        Color::from_rgba(160, 126, 61, 255),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Notification, NotificationPriority};
    use civcraft_sim::review::NotificationCategory;

    #[test]
    fn only_new_important_notifications_create_toasts() {
        let items = [
            Notification {
                id: 3,
                turn: 2,
                category: NotificationCategory::General,
                priority: NotificationPriority::Important,
                text: "Old important item".to_owned(),
                related_city: None,
                related_civilization: None,
                read: false,
                script: None,
            },
            Notification {
                id: 4,
                turn: 2,
                category: NotificationCategory::General,
                priority: NotificationPriority::Routine,
                text: "Routine item".to_owned(),
                related_city: None,
                related_civilization: None,
                read: false,
                script: None,
            },
            Notification {
                id: 5,
                turn: 3,
                category: NotificationCategory::Diplomacy,
                priority: NotificationPriority::Important,
                text: "New important item".to_owned(),
                related_city: None,
                related_civilization: Some(1),
                read: false,
                script: Some(crate::sim::ScriptLine {
                    tag: "TEST".to_owned(),
                    values: Vec::new(),
                }),
            },
            Notification {
                id: 6,
                turn: 3,
                category: NotificationCategory::General,
                priority: NotificationPriority::Important,
                text: "Important item in our own words".to_owned(),
                related_city: None,
                related_civilization: None,
                read: false,
                script: None,
            },
        ];

        assert_eq!(
            new_important_toasts(&items, 4, &|item| item.text.clone()),
            (6, vec!["New important item".to_owned()])
        );
        assert_eq!(
            new_important_toasts(&items, 6, &|item| item.text.clone()),
            (6, Vec::new())
        );
    }

    #[test]
    fn toasts_show_one_after_another() {
        use crate::client::game_state::{ClientNotices, Toast};
        let notice = |id| Notification {
            id,
            turn: 3,
            category: NotificationCategory::General,
            priority: NotificationPriority::Important,
            text: format!("News {id}"),
            related_city: None,
            related_civilization: None,
            read: false,
            script: Some(crate::sim::ScriptLine {
                tag: "TEST".to_owned(),
                values: Vec::new(),
            }),
        };
        let news = [notice(1), notice(2)];
        let mut toast = Toast::starting_after(0);
        let mut notices = ClientNotices::default();
        let say = |item: &Notification| item.text.clone();
        let mut shown = |now| {
            toast.refresh(&news, &mut notices, now, &say);
            toast.message().map(str::to_owned)
        };
        assert_eq!(shown(2.0).as_deref(), Some("News 1"));
        assert_eq!(shown(4.0).as_deref(), Some("News 1"));
        assert_eq!(shown(5.0).as_deref(), Some("News 2"));
        assert_eq!(shown(10.5).as_deref(), Some("News 2"));
        assert_eq!(shown(11.5), None);
    }
}
