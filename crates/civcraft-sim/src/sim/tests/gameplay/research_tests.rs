//! Unit checks and fixtures for private simulation behavior.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_RESEARCH_SAVE: AtomicU64 = AtomicU64::new(0);

impl Simulation {
    pub fn native_unset_goal_save_test(&self) {
        let mut game = self.clone();
        let human_goal = game.players[HUMAN].research_goal;
        let command_guard = !game.apply(Command::Research(Tech::UNSET))
            && game.players[HUMAN].research_goal == human_goal;
        game.players[1].research_goal = Tech::UNSET;
        game.players[1].researching = Tech::UNSET;
        let path = std::env::temp_dir().join(format!(
            "civcraft-unset-goal-{}-{}.save",
            std::process::id(),
            NEXT_RESEARCH_SAVE.fetch_add(1, Ordering::Relaxed)
        ));
        let roundtrip = game
            .save_campaign(&path)
            .and_then(|_| Self::load_campaign(&path))
            .is_ok_and(|loaded| {
                loaded.players[1].research_goal == Tech::UNSET
                    && loaded.players[1].researching == Tech::UNSET
                    && !loaded.tech_available(1, Tech::UNSET)
            });
        game.players[1].known.push(Tech::UNSET);
        let invalid_known =
            game.save_campaign(&path).is_ok() && Self::load_campaign(&path).is_err();
        let _ = std::fs::remove_file(path);
        assert!(command_guard);
        assert!(roundtrip);
        assert!(invalid_known);
    }
}
