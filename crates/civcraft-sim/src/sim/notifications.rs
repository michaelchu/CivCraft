//! Durable player-facing campaign notifications.

use super::Simulation;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationPriority {
    #[default]
    Routine,
    Important,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationCategory {
    #[default]
    General,
    Diplomacy,
    City,
    Economy,
    Military,
    Research,
    World,
    Religion,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    pub id: u64,
    pub turn: i32,
    pub category: NotificationCategory,
    pub priority: NotificationPriority,
    pub text: String,
    pub related_city: Option<u32>,
    pub related_civilization: Option<usize>,
    pub read: bool,
}

impl Simulation {
    pub(in crate::sim) fn last_notification_id(&self) -> u64 {
        self.notifications.last().map_or(0, |notice| notice.id)
    }

    pub(in crate::sim) fn notification_texts_since(&self, last_id: u64) -> Vec<String> {
        self.notifications
            .iter()
            .filter(|notice| notice.id > last_id)
            .map(|notice| notice.text.clone())
            .collect()
    }

    pub(in crate::sim) fn add_event(&mut self, text: impl Into<String>) {
        self.add_notification(
            text,
            NotificationCategory::General,
            NotificationPriority::Routine,
        );
    }

    pub(in crate::sim) fn add_important_event(&mut self, text: impl Into<String>) {
        self.add_notification(
            text,
            NotificationCategory::General,
            NotificationPriority::Important,
        );
    }

    pub(in crate::sim) fn add_notification(
        &mut self,
        text: impl Into<String>,
        category: NotificationCategory,
        priority: NotificationPriority,
    ) {
        self.add_contextual_notification(text, category, priority, None, None);
    }

    pub(in crate::sim) fn add_contextual_notification(
        &mut self,
        text: impl Into<String>,
        category: NotificationCategory,
        priority: NotificationPriority,
        related_city: Option<u32>,
        related_civilization: Option<usize>,
    ) {
        if self.ids.notification == 0 {
            self.ids.notification = 1;
        }
        let notification = Notification {
            id: self.ids.notification,
            turn: self.turn,
            category,
            priority,
            text: text.into(),
            related_city,
            related_civilization,
            read: false,
        };
        self.ids.notification = self.ids.notification.saturating_add(1);
        #[cfg(test)]
        self.events.push(notification.text.clone());
        self.notifications.push(notification);
        // Keep saved campaign history bounded while retaining a useful chronicle.
        if self.notifications.len() > 500 {
            self.notifications.remove(0);
        }
    }

    #[cfg(test)]
    pub fn mark_notifications_read(&mut self) {
        for notification in &mut self.notifications {
            notification.read = true;
        }
    }

    #[cfg(test)]
    pub fn events(&self) -> &[String] {
        &self.events
    }

    pub(in crate::sim) fn clear_notifications(&mut self) {
        self.notifications.clear();
        #[cfg(test)]
        self.events.clear();
        self.ids.notification = 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_get_distinct_ids_context_priority_and_unread_state() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.clear_notifications();
        game.turn = 7;

        game.add_contextual_notification(
            "A city changed hands.",
            NotificationCategory::City,
            NotificationPriority::Important,
            Some(23),
            Some(2),
        );
        game.add_event("Routine update.");

        assert_eq!(game.notifications.len(), 2);
        let important = &game.notifications[0];
        assert_eq!(important.id, 1);
        assert_eq!(important.turn, 7);
        assert_eq!(important.category, NotificationCategory::City);
        assert_eq!(important.priority, NotificationPriority::Important);
        assert_eq!(important.related_city, Some(23));
        assert_eq!(important.related_civilization, Some(2));
        assert!(!important.read);
        assert_eq!(game.notifications[1].id, 2);
        assert_eq!(game.unread_notifications_view(), 2);

        game.mark_notifications_read();
        assert_eq!(game.unread_notifications_view(), 0);
        assert!(game.notifications.iter().all(|item| item.read));
    }

    #[test]
    fn notification_history_is_bounded_and_ids_keep_advancing() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.clear_notifications();
        for index in 0..501 {
            game.add_event(format!("Notice {index}"));
        }
        assert_eq!(game.notifications.len(), 500);
        assert_eq!(game.notifications.first().unwrap().id, 2);
        assert_eq!(game.notifications.last().unwrap().id, 501);
        assert_eq!(game.ids.notification, 502);
    }
}
