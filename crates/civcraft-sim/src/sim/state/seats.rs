//! Named seat predicates: who is watching, and who is in control (AD-6).
//!
//! Two different questions used to share the `owner == HUMAN` spelling:
//!
//! * **Viewer** ([`Simulation::is_viewer`]): the slot the client presents and
//!   commands. Events, notifications, visual effects, client views and command
//!   guards ask this. It holds whether or not that slot is AI-controlled; a
//!   headless run still has a viewer.
//! * **Control** ([`Simulation::is_human_controlled`],
//!   [`Simulation::is_computer_controlled`], [`Simulation::is_classic`]): who
//!   decides for a slot, read from `Player.control` ([`ControlMode`]). These
//!   are the only readers of that field.
//!
//! [`ControlMode::Inert`] is a seat nobody controls; test fixtures use it for
//! opponents that must stay still (for example `clear_campaign_entities`). An
//! inert seat is neither human- nor computer-controlled.
//!
//! Computer seats are the classic AI ([`ControlMode::Ai`]) or a registered
//! agent ([`ControlMode::Agent`]). There is no single "is this the AI?"
//! question; pick by meaning:
//!
//! * [`Simulation::is_computer_controlled`] (`Ai` or `Agent`): a **rule** for
//!   every computer player. Difficulty handicaps (the cost factor, content
//!   faces, the barbarian bonus), AI-only anarchy and other "the computer
//!   plays by different rules" cases; "no person is here, so do not prompt or
//!   wait" (an offer to a computer seat resolves at once); and "the other
//!   side is not a person" in diplomacy. When unsure outside `sim/agents/`,
//!   use this one.
//! * [`Simulation::is_classic`] (`Ai` only): **run classic AI code**, or read
//!   classic AI state (war plans, attitude memory, strategic priorities,
//!   valuations, omniscient search). Inside `sim/agents/` this is the default.
//!   Where code has a classic branch and a non-classic one, an agent seat
//!   takes the non-classic (person-like, fog-honoring) branch. The classic
//!   AI's valuation never decides for an agent.
//! * [`Simulation::brain`] gives the seat's decision code (`state/brains.rs`)
//!   when rule code needs a decision from any computer seat.
//!
//! [`Simulation::actor`] is the seat the current command acts for: the seat
//! given to `apply_for` while it runs, otherwise the viewer.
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

use crate::sim::{AgentId, Brain, ControlMode, PlayerSlot, Simulation};

impl Simulation {
    /// The slot the client presents and commands.
    pub(in crate::sim) fn viewer(&self) -> usize {
        self.viewer
    }

    /// Present and command another campaign seat. Live sight belongs to the
    /// viewer and to agent seats (`Simulation::holds_live_sight`), so every
    /// seat's current sight is dropped and recomputed (for `seat` and the
    /// agent seats); remembered border owners stay with each seat. A seat that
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

    pub(in crate::sim) fn player_slot(&self, index: usize) -> Option<PlayerSlot> {
        PlayerSlot::checked(index, self.players.len())
    }

    fn control(&self, owner: usize) -> Option<ControlMode> {
        let slot = self.player_slot(owner)?;
        Some(self.players[slot.index()].control)
    }

    /// Whether a person decides for `owner`. False for computer and inert
    /// seats and past the player list.
    pub fn is_human_controlled(&self, owner: usize) -> bool {
        self.control(owner) == Some(ControlMode::Human)
    }

    /// The viewer seat while a person controls it (not headless/all-AI).
    pub(in crate::sim) fn is_interactive_viewer(&self, owner: usize) -> bool {
        self.is_viewer(owner) && self.is_human_controlled(owner)
    }

    /// Whether a computer decides for `owner`: the classic AI or an agent.
    /// Use for rules every computer player follows (difficulty handicaps, "no
    /// person is here, so do not prompt"). Not the negation of
    /// [`Self::is_human_controlled`]: both are false for inert seats and past
    /// the player list.
    pub(in crate::sim) fn is_computer_controlled(&self, owner: usize) -> bool {
        matches!(
            self.control(owner),
            Some(ControlMode::Ai | ControlMode::Agent(_))
        )
    }

    /// Whether the classic AI decides for `owner`: run classic AI code.
    /// Public for scenario checks that need an all-classic game.
    pub fn is_classic(&self, owner: usize) -> bool {
        self.control(owner) == Some(ControlMode::Ai)
    }

    /// Whether a registered agent decides for `owner` (`ControlMode::Agent`):
    /// a computer seat that is not the classic AI. Such a seat takes the
    /// person-like, fog-honoring branch and keeps no classic AI records.
    pub(in crate::sim) fn is_agent(&self, owner: usize) -> bool {
        matches!(self.control(owner), Some(ControlMode::Agent(_)))
    }

    /// The registered agent id `owner` is played by, for an agent seat.
    pub(in crate::sim) fn agent_id(&self, owner: usize) -> Option<AgentId> {
        match self.control(owner)? {
            ControlMode::Agent(id) => Some(id),
            _ => None,
        }
    }

    /// Whether `owner` is an agent seat in the middle of its own turn
    /// (`SeatAgent::take_turn`). Decisions its commands raise then wait for
    /// it, as pending items in its view, instead of prompting it.
    pub(in crate::sim) fn is_agent_turn_open(&self, owner: usize) -> bool {
        self.agent_turn == Some(owner)
    }

    /// The seat the current command acts for: the seat `apply_for` was given
    /// while it runs, otherwise the viewer. Rules follow the actor;
    /// presentation stays on the viewer.
    pub(in crate::sim) fn actor(&self) -> usize {
        self.acting_seat.unwrap_or_else(|| self.viewer())
    }

    /// Whether `owner` is the seat the current command acts for.
    pub(in crate::sim) fn is_actor(&self, owner: usize) -> bool {
        owner == self.actor()
    }

    /// The brain that decides for `owner`: the classic one for `Ai` seats,
    /// the agent one for `Agent` seats, and none for human and inert seats
    /// or past the player list.
    pub(in crate::sim) fn brain(&self, owner: usize) -> Option<&'static dyn Brain> {
        match self.control(owner)? {
            ControlMode::Ai => Some(self.brains.classic),
            ControlMode::Agent(_) => Some(self.brains.agent),
            ControlMode::Human | ControlMode::Inert => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sim::{AgentId, BARBARIANS, ControlMode, HUMAN, Simulation, TreatyOffer};

    #[test]
    fn player_slots_are_checked_against_the_live_roster() {
        let sim = Simulation::new(crate::test_support::seeded_map());
        let last = sim.players.len() - 1;
        assert_eq!(sim.player_slot(last).unwrap().index(), last);
        assert!(sim.player_slot(sim.players.len()).is_none());
        assert!(sim.player_slot(usize::MAX).is_none());
    }

    #[test]
    fn new_game_viewer_is_interactive() {
        let sim = Simulation::new(crate::test_support::seeded_map());
        assert_eq!(sim.viewer(), HUMAN);
        assert!(sim.is_viewer(0));
        assert!(!sim.is_viewer(1));
        assert!(sim.is_interactive_viewer(0));
        assert!(!sim.is_interactive_viewer(1));
        assert!(sim.is_human_controlled(0));
        assert!(sim.is_classic(1));
        assert!(!sim.is_human_controlled(usize::MAX));
        assert!(!sim.is_computer_controlled(usize::MAX));
    }

    #[test]
    fn all_ai_game_keeps_viewer_but_not_interactive() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.enable_all_civilizations_as_ai();
        assert!(sim.is_viewer(0));
        assert!(!sim.is_interactive_viewer(0));
        assert!(sim.is_classic(0));
    }

    #[test]
    fn barbarian_control_follows_player() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        assert!(sim.is_classic(BARBARIANS));
        sim.players[BARBARIANS].control = ControlMode::Inert;
        assert!(!sim.is_computer_controlled(BARBARIANS));
        assert!(!sim.is_human_controlled(BARBARIANS));
        sim.players[BARBARIANS].control = ControlMode::Human;
        assert!(sim.is_human_controlled(BARBARIANS));
    }

    /// AD-6/AD-8: a campaign presented from a seat other than slot 0 works
    /// end to end. Sight, rendering, commands and saves follow the stored
    /// viewer, not `HUMAN`.
    #[test]
    fn a_non_zero_viewer_sees_and_commands_its_own_seat() {
        use crate::sim::{Command, Tech, UnitKind, UnitState, io::save::tests::temporary_save};

        let mut sim = Simulation::new(crate::test_support::seeded_map());
        // Hotseat-style hand-over: a person takes seat 1, the computer seat 0.
        sim.players[0].control = ControlMode::Ai;
        sim.players[1].control = ControlMode::Human;
        assert!(!sim.set_viewer(BARBARIANS));
        assert!(!sim.set_viewer(sim.civilization_count));
        assert_eq!(sim.viewer(), HUMAN);
        assert!(sim.set_viewer(1));
        assert_eq!(sim.viewer(), 1);
        assert!(sim.is_viewer(1) && !sim.is_viewer(0));
        assert!(sim.is_interactive_viewer(1) && !sim.is_interactive_viewer(0));

        // Live sight is the new viewer's alone, and implies its knowledge.
        let tiles = sim.tiles.len();
        assert!((0..tiles).all(|index| !sim.seat_sees(HUMAN, index)));
        assert!((0..tiles).any(|index| sim.viewer_sees(index)));
        assert!((0..tiles).all(|index| !sim.viewer_sees(index) || sim.tiles[index].known_by[1]));
        assert!((0..tiles).all(|index| sim.viewer_has_seen(index) == sim.tiles[index].known_by[1]));
        let ours: Vec<_> = sim.units.iter().filter(|unit| unit.owner == 1).collect();
        assert!(!ours.is_empty());
        assert!(ours.iter().all(|unit| {
            sim.viewer_sees_at(unit.x, unit.y) && sim.unit_visible_to_viewer(unit)
        }));
        assert!(
            sim.units
                .iter()
                .filter(|unit| unit.owner == HUMAN)
                .any(|unit| !sim.unit_visible_to_viewer(unit)),
            "slot 0's start lies outside seat 1's sight"
        );
        let unseen = (0..tiles)
            .find(|&index| !sim.tiles[index].known_by[1])
            .expect("seat 1 has not explored the whole map");
        let (ux, uy) = sim.map_wrap.position(unseen);
        assert_eq!(sim.displayed_tile_owner(ux, uy), None);
        assert!(sim.viewer_known_tile(ux, uy).is_none());

        // Unit and nation commands act for the viewer's seat only.
        let (x, y) = (ours[0].x, ours[0].y);
        let warrior = sim.spawn_unit(1, UnitKind::Warrior, x, y);
        let foreign = sim
            .units
            .iter()
            .find(|unit| unit.owner == HUMAN)
            .map(|unit| unit.unit_id())
            .unwrap();
        assert!(!sim.apply(Command::Fortify(foreign)));
        assert!(sim.apply(Command::Fortify(warrior)));
        assert!(matches!(
            sim.unit(warrior).unwrap().state,
            UnitState::Fortifying | UnitState::Fortified
        ));
        let goal = Tech::all()
            .find(|&tech| {
                tech.data().is_some() && tech.is_researchable_advance() && !sim.has_tech(1, tech)
            })
            .unwrap();
        let slot_zero_goal = sim.players[HUMAN].research_goal;
        assert!(sim.apply(Command::Research(goal)));
        assert_eq!(sim.players[1].research_goal, goal);
        assert_eq!(sim.players[HUMAN].research_goal, slot_zero_goal);

        // The viewer and its view survive a save.
        let path = temporary_save("non-zero-viewer");
        sim.save_campaign(&path).unwrap();
        let mut loaded = Simulation::load_campaign(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.viewer(), 1);
        assert!((0..tiles).all(|index| loaded.viewer_sees(index) == sim.viewer_sees(index)));

        // A turn passes with slot 0 played by the computer; sight stays on seat 1.
        let turn = loaded.turn;
        assert!(loaded.apply(Command::EndTurn));
        assert_eq!(loaded.turn, turn + 1);
        assert_eq!(loaded.viewer(), 1);
        assert!((0..tiles).all(|index| !loaded.seat_sees(HUMAN, index)));
        assert!(
            loaded
                .units
                .iter()
                .filter(|unit| unit.owner == 1)
                .all(|unit| loaded.viewer_sees_at(unit.x, unit.y))
        );

        // Handing the seat back restores slot 0's sight and drops seat 1's.
        assert!(loaded.set_viewer(HUMAN));
        assert!((0..tiles).all(|index| !loaded.seat_sees(1, index)));
        assert!(
            loaded
                .units
                .iter()
                .filter(|unit| unit.owner == HUMAN)
                .all(|unit| loaded.viewer_sees_at(unit.x, unit.y))
        );
    }

    #[test]
    fn computer_predicates_split_classic_from_agents() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.players[1].control = ControlMode::Agent(AgentId(7));
        assert!(sim.is_computer_controlled(1));
        assert!(!sim.is_classic(1));
        assert!(sim.is_computer_controlled(2) && sim.is_classic(2));
        for seat in [HUMAN, usize::MAX] {
            assert!(!sim.is_computer_controlled(seat) && !sim.is_classic(seat));
        }
        sim.players[2].control = ControlMode::Inert;
        assert!(!sim.is_computer_controlled(2) && !sim.is_classic(2));
    }

    /// The difficulty cost factor is a computer-player rule, not classic AI
    /// code: an agent seat pays what a classic seat pays.
    #[test]
    fn agent_seats_pay_the_computer_cost_factor() {
        use crate::rules::game_rules::Difficulty;
        use crate::sim::{Building, Production, Tech};

        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.game_rules.difficulty = Difficulty::Deity;
        assert_ne!(sim.game_rules.difficulty.handicaps().ai_cost_percent, 100);
        let seat = 1;
        let build = Production::Building(Building::GRANARY);
        let tech = Tech::all()
            .find(|&tech| tech.is_researchable_advance() && !sim.has_tech(seat, tech))
            .unwrap();
        let costs = |sim: &Simulation| {
            (
                sim.production_cost(seat, build),
                sim.target_cost(seat, tech),
            )
        };

        sim.players[seat].control = ControlMode::Human;
        let human = costs(&sim);
        sim.players[seat].control = ControlMode::Ai;
        let classic = costs(&sim);
        assert_ne!(classic.0, human.0, "the factor applies to production");
        assert_ne!(classic.1, human.1, "only the human pays the surcharge");
        sim.players[seat].control = ControlMode::Agent(AgentId(7));
        assert_eq!(costs(&sim), classic);
    }

    #[test]
    fn brain_is_none_for_human_and_inert_seats() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.players[1].control = ControlMode::Agent(AgentId(7));
        sim.players[2].control = ControlMode::Inert;
        assert!(sim.brain(HUMAN).is_none());
        assert!(sim.brain(2).is_none());
        assert!(sim.brain(usize::MAX).is_none());
        // Told apart by their answers: the classic brain consents (its
        // valuation runs inside the offer checks), the stub never does.
        let offer = TreatyOffer::default();
        let classic = sim.brain(3).expect("an Ai seat has the classic brain");
        assert!(classic.consents(&mut sim, 3, HUMAN, &offer));
        let agent = sim.brain(1).expect("an Agent seat has the agent brain");
        assert!(!agent.consents(&mut sim, 1, HUMAN, &offer));
    }

    #[test]
    fn actor_is_the_viewer_outside_apply_for() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        assert_eq!(sim.actor(), sim.viewer());
        assert!(sim.is_actor(HUMAN) && !sim.is_actor(1));
        sim.players[0].control = ControlMode::Ai;
        sim.players[1].control = ControlMode::Human;
        assert!(sim.set_viewer(1));
        assert_eq!(sim.actor(), 1);
        assert!(sim.is_actor(1) && !sim.is_actor(HUMAN));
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
