//! Named seat predicates: who is watching, and who is in control (AD-6).
//!
//! Two different questions used to share the `owner == HUMAN` spelling:
//!
//! * **Viewer** ([`Simulation::is_viewer`]): the slot the client presents and
//!   commands. Events, notifications, visual effects, client views and command
//!   guards ask this. It holds whether or not that slot is AI-controlled; a
//!   headless run still has a viewer.
//! * **Control** ([`Simulation::is_human_controlled`] /
//!   [`Simulation::is_ai_controlled`]): who decides for a slot, read from
//!   `Player.control` ([`ControlMode`]). These are the only readers of that
//!   field.
//!
//! [`ControlMode::Inert`] is a seat nobody controls; test fixtures use it for
//! opponents that must stay still (for example `clear_campaign_entities`). An
//! inert seat is neither human- nor AI-controlled.
//!
//! [`Simulation::is_interactive_viewer`] is the composite for decisions a
//! person at the client makes through the presented seat (prompts, the city
//! governor, automation that hands control back): the viewer seat while a
//! person controls it.
//!
//! The viewer is a stored, saved seat (`Simulation.viewer`). A new campaign
//! presents [`HUMAN`](crate::sim::HUMAN), which remains only the default
//! seat; [`Simulation::set_viewer`] presents another one (hotseat or a
//! spectator) and recomputes live sight for it.

use crate::sim::{ControlMode, Simulation};

impl Simulation {
    /// The slot the client presents and commands.
    pub(in crate::sim) fn viewer(&self) -> usize {
        self.viewer
    }

    /// Present and command another campaign seat. Live sight belongs to the
    /// viewer only, so every seat's current sight is dropped and recomputed
    /// for `seat`; remembered border owners stay with each seat. A seat that
    /// has never been the viewer starts from the border owners its nation's
    /// observed map remembers. Returns false, changing nothing, for a seat
    /// that is not a campaign civilization.
    pub(in crate::sim) fn set_viewer(&mut self, seat: usize) -> bool {
        if seat >= self.civilization_count {
            return false;
        }
        if seat != self.viewer {
            self.viewer = seat;
            self.seed_seat_view(seat);
            self.clear_live_sight();
            self.refresh_visibility();
            self.clear_query_caches();
        }
        true
    }

    /// Whether `owner` is the presented/commanded seat. Use for events,
    /// notifications, visual effects, client views and command guards.
    pub(in crate::sim) fn is_viewer(&self, owner: usize) -> bool {
        owner == self.viewer()
    }

    fn control(&self, owner: usize) -> Option<ControlMode> {
        self.players.get(owner).map(|player| player.control)
    }

    /// Whether a person decides for `owner`. False for AI and inert seats
    /// and past the player list.
    pub fn is_human_controlled(&self, owner: usize) -> bool {
        self.control(owner) == Some(ControlMode::Human)
    }

    /// Whether the computer player decides for `owner`. Not the negation of
    /// [`Self::is_human_controlled`]: both are false for inert seats and past
    /// the player list.
    pub fn is_ai_controlled(&self, owner: usize) -> bool {
        self.control(owner) == Some(ControlMode::Ai)
    }

    /// The viewer seat while a person controls it (not headless/all-AI).
    pub(in crate::sim) fn is_interactive_viewer(&self, owner: usize) -> bool {
        self.is_viewer(owner) && self.is_human_controlled(owner)
    }
}

#[cfg(test)]
mod tests {
    use crate::sim::{BARBARIANS, ControlMode, HUMAN, Simulation};

    #[test]
    fn new_game_viewer_is_interactive() {
        let sim = Simulation::new(crate::test_support::seeded_map());
        assert_eq!(sim.viewer(), HUMAN);
        assert!(sim.is_viewer(0));
        assert!(!sim.is_viewer(1));
        assert!(sim.is_interactive_viewer(0));
        assert!(!sim.is_interactive_viewer(1));
        assert!(sim.is_human_controlled(0));
        assert!(sim.is_ai_controlled(1));
        assert!(!sim.is_human_controlled(usize::MAX));
        assert!(!sim.is_ai_controlled(usize::MAX));
    }

    #[test]
    fn all_ai_game_keeps_viewer_but_not_interactive() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.enable_all_civilizations_as_ai();
        assert!(sim.is_viewer(0));
        assert!(!sim.is_interactive_viewer(0));
        assert!(sim.is_ai_controlled(0));
    }

    #[test]
    fn barbarian_control_follows_player() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        assert!(sim.is_ai_controlled(BARBARIANS));
        sim.players[BARBARIANS].control = ControlMode::Inert;
        assert!(!sim.is_ai_controlled(BARBARIANS));
        assert!(!sim.is_human_controlled(BARBARIANS));
        sim.players[BARBARIANS].control = ControlMode::Human;
        assert!(sim.is_human_controlled(BARBARIANS));
    }

    /// Ratchet, now at zero: sim code picks a named seat predicate
    /// (`is_viewer`, `is_interactive_viewer`, `is_human_controlled`) or the
    /// stored `viewer()` instead of comparing an owner with `HUMAN`. Every
    /// site has migrated (AD-6/AD-8, wave 10); only the initial seat
    /// assignment in `Simulation::new` is exempt.
    #[test]
    fn no_owner_is_compared_with_human() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![root.join("sim.rs")];
        let mut dirs = vec![root.join("sim")];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                if path.is_dir() {
                    if name != "tests" && name != "fixtures" {
                        dirs.push(path);
                    }
                } else if name.ends_with(".rs")
                    && name != "tests.rs"
                    && !name.ends_with("_tests.rs")
                {
                    files.push(path);
                }
            }
        }
        let mut found = Vec::new();
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<_> = text.lines().collect();
            for (index, line) in lines.iter().enumerate() {
                let trimmed = line.trim();
                // Stop at a trailing inline test module (`mod name {`, not
                // an out-of-line `mod name;` declaration).
                if trimmed == "#[cfg(test)]"
                    && lines.get(index + 1).is_some_and(|next| {
                        let next = next.trim();
                        (next.starts_with("mod ") || next.starts_with("pub(crate) mod "))
                            && next.ends_with('{')
                    })
                {
                    break;
                }
                // The initial seat assignment in Simulation::new is allowed.
                if trimmed.starts_with("//") || trimmed == "control: if i == HUMAN {" {
                    continue;
                }
                let compact: String = trimmed.split_whitespace().collect();
                let hits = ["==HUMAN", "!=HUMAN", "HUMAN==", "HUMAN!="]
                    .iter()
                    .map(|needle| {
                        compact
                            .match_indices(needle)
                            .filter(|(at, m)| {
                                // Whole identifier only (not e.g. HUMAN_X or X_HUMAN).
                                let ident = |c: char| c.is_alphanumeric() || c == '_';
                                if m.starts_with('H') {
                                    !compact[..*at].ends_with(ident)
                                } else {
                                    !compact[at + m.len()..].starts_with(ident)
                                }
                            })
                            .count()
                    })
                    .sum::<usize>();
                if hits > 0 {
                    found.push(format!("{}:{}", path.display(), index + 1));
                }
            }
        }
        assert!(
            found.is_empty(),
            "{} lines compare an owner with HUMAN; \
             use is_viewer / is_interactive_viewer / is_human_controlled / viewer() instead:\n{}",
            found.len(),
            found.join("\n")
        );
    }
}
