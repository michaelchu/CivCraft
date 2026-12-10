//! Durable player-facing campaign notifications.

use crate::sim::Simulation;
use crate::sim::state::entity_ids::CityId;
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
    pub related_city: Option<CityId>,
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
        related_city: Option<CityId>,
        related_civilization: Option<usize>,
    ) {
        let notification = Notification {
            id: self.ids.next_notification_id(),
            turn: self.turn,
            category,
            priority,
            text: text.into(),
            related_city,
            related_civilization,
            read: false,
        };
        #[cfg(test)]
        self.events.push(notification.text.clone());
        self.notifications.push(notification);
        // Keep saved campaign history bounded while retaining a useful chronicle.
        if self.notifications.len() > 500 {
            self.notifications.remove(0);
        }
    }

    #[cfg(test)]
    pub(in crate::sim) fn mark_notifications_read(&mut self) {
        for notification in &mut self.notifications {
            notification.read = true;
        }
    }

    #[cfg(test)]
    pub fn events(&self) -> &[String] {
        &self.events
    }

    #[cfg(any(test, feature = "desktop"))]
    pub(in crate::sim) fn clear_notifications(&mut self) {
        self.notifications.clear();
        #[cfg(test)]
        self.events.clear();
        self.ids.reset_notifications();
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
            Some(CityId::new(23)),
            Some(2),
        );
        game.add_event("Routine update.");

        assert_eq!(game.notifications.len(), 2);
        let important = &game.notifications[0];
        assert_eq!(important.id, 1);
        assert_eq!(important.turn, 7);
        assert_eq!(important.category, NotificationCategory::City);
        assert_eq!(important.priority, NotificationPriority::Important);
        assert_eq!(important.related_city, Some(CityId::new(23)));
        assert_eq!(important.related_civilization, Some(2));
        assert!(!important.read);
        assert_eq!(game.notifications[1].id, 2);
        assert_eq!(game.unread_notifications_view(), 2);

        game.mark_notifications_read();
        assert_eq!(game.unread_notifications_view(), 0);
        assert!(game.notifications.iter().all(|item| item.read));
    }

    /// The saved layout before `related_city` was typed (AD-5 pass 2).
    #[derive(Serialize)]
    struct RawNotification {
        id: u64,
        turn: i32,
        category: NotificationCategory,
        priority: NotificationPriority,
        text: String,
        related_city: Option<u32>,
        related_civilization: Option<usize>,
        read: bool,
    }

    #[test]
    fn notification_encoding_matches_raw_layout() {
        for related_city in [Some(23), None] {
            let typed = Notification {
                id: 9,
                turn: 4,
                category: NotificationCategory::City,
                priority: NotificationPriority::Important,
                text: "A city changed hands.".into(),
                related_city: related_city.map(CityId::new),
                related_civilization: Some(2),
                read: true,
            };
            let raw = RawNotification {
                id: 9,
                turn: 4,
                category: NotificationCategory::City,
                priority: NotificationPriority::Important,
                text: "A city changed hands.".into(),
                related_city,
                related_civilization: Some(2),
                read: true,
            };
            assert_eq!(
                bincode::serialize(&typed).unwrap(),
                bincode::serialize(&raw).unwrap()
            );
            assert_eq!(
                serde_json::to_string(&typed).unwrap(),
                serde_json::to_string(&raw).unwrap()
            );
            let back: Notification =
                bincode::deserialize(&bincode::serialize(&raw).unwrap()).unwrap();
            assert_eq!(back, typed);
        }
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
        assert_eq!(game.ids.notification_bound(), 502);
    }
}
