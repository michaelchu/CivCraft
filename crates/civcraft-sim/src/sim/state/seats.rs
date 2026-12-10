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
//!   `Player.ai`.
//!
//! [`Simulation::is_interactive_viewer`] is the composite used by sim control
//! decisions that a person at the client makes: the viewer seat while it is not
//! AI-controlled. Sim code should not widen it to plain `is_human_controlled`
//! yet: test fixtures set `ai = false` on every slot to make the opponents
//! *inert* (for example `clear_campaign_entities`), not human. Only slot 0
//! starts non-AI in [`Simulation::new`], so in real games the two coincide.
//!
//! [`HUMAN`] remains the viewer seat constant; the client and scenarios keep
//! using it as such.

use super::{HUMAN, Simulation};

impl Simulation {
    /// The slot the client presents and commands. Always [`HUMAN`] today.
    pub(in crate::sim) fn viewer(&self) -> usize {
        HUMAN
    }

    /// Whether `owner` is the presented/commanded seat. Use for events,
    /// notifications, visual effects, client views and command guards.
    pub(in crate::sim) fn is_viewer(&self, owner: usize) -> bool {
        owner == self.viewer()
    }

    /// Whether `owner` is a seated player that is not AI-controlled.
    ///
    /// Fixtures use `ai = false` to mean "inert", so prefer
    /// [`Self::is_interactive_viewer`] for control decisions in sim code.
    pub(in crate::sim) fn is_human_controlled(&self, owner: usize) -> bool {
        self.players.get(owner).is_some_and(|player| !player.ai)
    }

    /// Whether `owner` is a seated player that is AI-controlled. Not the
    /// negation of [`Self::is_human_controlled`]: both are false past the
    /// player list.
    pub(in crate::sim) fn is_ai_controlled(&self, owner: usize) -> bool {
        self.players.get(owner).is_some_and(|player| player.ai)
    }

    /// The viewer seat while a person controls it (not headless/all-AI).
    pub(in crate::sim) fn is_interactive_viewer(&self, owner: usize) -> bool {
        self.is_viewer(owner) && self.is_human_controlled(owner)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BARBARIANS, HUMAN, Simulation};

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
        let ai = sim.players[BARBARIANS].ai;
        assert_eq!(sim.is_ai_controlled(BARBARIANS), ai);
        sim.players[BARBARIANS].ai = !ai;
        assert_eq!(sim.is_ai_controlled(BARBARIANS), !ai);
        assert_eq!(sim.is_human_controlled(BARBARIANS), ai);
    }
}
