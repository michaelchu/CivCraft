//! Heads-up display composition and its map, overview, and status panels.

use super::*;
mod context_panel;
mod icons;
mod info_block;
mod minimap;
pub(super) use minimap::MinimapCache;

fn new_important_toast(
    notifications: &[crate::sim::Notification],
    last_seen_id: u64,
) -> (u64, Option<String>) {
    let mut newest_seen = last_seen_id;
    let mut toast = None;
    for item in notifications.iter().filter(|item| item.id > last_seen_id) {
        newest_seen = newest_seen.max(item.id);
        if item.priority == crate::sim::NotificationPriority::Important {
            toast = Some(item.text.clone());
        }
    }
    (newest_seen, toast)
}

pub(super) use context_panel::{EMPTY_CARD_H, unit_card_height, unit_status_inline};
pub(super) use icons::{HudIcon, draw_hud_icon};
pub(super) use info_block::INFO_BLOCK_H;

/// Messages start under the three buttons.
const MESSAGE_TOP: f32 = super::main_menu::NAV_BOTTOM + 6.0;

impl Game {
    pub(super) fn draw_hud(&mut self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let mut actions = Vec::new();
        self.draw_minimap();
        self.hud_elements_drawn += 1;

        let context = self.context_rect();
        draw_hud_card(context);
        let end = Rect::new(
            context.x + 10.0,
            context.bottom() - 38.0,
            context.w - 20.0,
            28.0,
        );
        let info = self.draw_context_panel(assets, context, end.y);
        draw_ui_button(end, "", !self.turn_busy(), true);
        let shortcut = "Shift+Enter";
        let shortcut_width = measure_cached(shortcut, 11).width;
        draw_text(
            if self.turn_busy() {
                "Processing turn..."
            } else {
                "End Turn"
            },
            end.x + 8.0,
            end.y + 18.0,
            13.0,
            WHITE,
        );
        draw_text(
            shortcut,
            end.right() - 8.0 - shortcut_width,
            end.y + 18.0,
            11.0,
            Color::from_rgba(241, 223, 189, 255),
        );
        actions.push((context, UiAction::BlockMapClick));
        actions.push((end, UiAction::EndTurn));
        // The year, gold and government open the Domestic Advisor.
        if let Some(info) = info {
            actions.push((info, UiAction::ToggleCityList));
        }
        self.hud_elements_drawn += 1;

        let action_width = screen_width() - 2.0 * (Self::corner_width() + 2.0 * HUD_MARGIN);
        self.draw_action_strip(&mut actions, action_width);
        self.draw_messages(&mut actions, screen_width() - 2.0 * HUD_MARGIN);
        self.draw_nav_buttons(&assets.menu, &mut actions);
        self.hud_elements_drawn += 1;
        self.hud_elements_drawn += 1;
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

    fn draw_messages(&mut self, actions: &mut Vec<(Rect, UiAction)>, available: f32) {
        let notifications = self.sim.campaign_notifications_view();
        let (newest_seen, toast) = new_important_toast(notifications, self.last_notification_id);
        if let Some(message) = toast {
            self.active_toast = Some((message, macroquad::time::get_time() + 6.0));
        }
        self.last_notification_id = newest_seen;
        if self
            .active_toast
            .as_ref()
            .is_some_and(|(_, until)| macroquad::time::get_time() > *until)
        {
            self.active_toast = None;
        }
        let width = (screen_width() * 0.65).min(620.0).min(available);
        let mut routine = notifications
            .iter()
            .filter(|item| item.priority == crate::sim::NotificationPriority::Routine)
            .rev()
            .take(2)
            .collect::<Vec<_>>();
        routine.reverse();
        let toast_visible = self.active_toast.is_some();
        if let Some((message, _)) = &self.active_toast {
            let clipped = fit_text(message, 15.0, width - 16.0);
            let rect = Rect::new(
                HUD_MARGIN,
                MESSAGE_TOP,
                measure_cached(&clipped, 15).width + 16.0,
                23.0,
            );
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
        for (index, notification) in routine.iter().enumerate() {
            let clipped = fit_text(&notification.text, 15.0, width - 16.0);
            let y =
                MESSAGE_TOP + if toast_visible { 25.0 } else { 0.0 } + (1 - index) as f32 * 21.0;
            let rect = Rect::new(
                HUD_MARGIN,
                y,
                measure_cached(&clipped, 15).width + 16.0,
                21.0,
            );
            draw_rectangle(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                Color::from_rgba(16, 20, 20, 218),
            );
            let color = if index + 1 == routine.len() {
                Color::from_rgba(230, 228, 211, 255)
            } else {
                Color::from_rgba(174, 177, 171, 255)
            };
            draw_text(&clipped, rect.x + 8.0, rect.y + 15.0, 15.0, color);
            actions.push((rect, UiAction::BlockMapClick));
        }
    }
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
    use crate::sim::{Notification, NotificationCategory, NotificationPriority};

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
            },
        ];

        assert_eq!(
            new_important_toast(&items, 4),
            (5, Some("New important item".to_owned()))
        );
        assert_eq!(new_important_toast(&items, 5), (5, None));
    }
}
