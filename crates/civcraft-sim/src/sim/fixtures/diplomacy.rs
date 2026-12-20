//! Typed diplomacy preparation for deterministic fixtures.

use super::WorldBuilder;
use crate::sim::Pact;

impl WorldBuilder<'_> {
    pub fn clear_relationships(&mut self) {
        self.game.diplomacy.relations.clear();
        self.game.diplomacy.vassalage = Default::default();
        self.game.ai.memory.war_plans.clear();
    }

    /// `attitude` adds to the score `first` gives `second`, and to the one
    /// `second` gives `first`: below 0 for a friend, above 0 for an enemy.
    pub fn diplomacy(
        &mut self,
        first: usize,
        second: usize,
        pact: Pact,
        first_contact: i32,
        attitude: [i32; 2],
    ) {
        assert!(
            first != second
                && first < self.game.civilization_count
                && second < self.game.civilization_count,
            "diplomacy requires two active scenario civilizations"
        );
        assert!(
            (0..=self.game.turn).contains(&first_contact),
            "first contact cannot occur after the scenario starts"
        );
        self.game
            .set_scenario_diplomacy(first, second, pact, first_contact, attitude);
    }

    /// A Military Alliance between `first` and `second` against `target`.
    /// No pact changes: set each side's war with the target separately.
    pub fn military_alliance(&mut self, first: usize, second: usize, target: usize) {
        assert!(
            [first, second, target]
                .iter()
                .all(|&owner| owner < self.game.civilization_count)
                && first != second
                && target != first
                && target != second,
            "an alliance needs three distinct scenario civilizations"
        );
        self.game
            .set_scenario_military_alliance(first, second, target);
    }

    /// Ends every deal between the two, alliances included, without blame.
    pub fn end_deals(&mut self, first: usize, second: usize) {
        let key = crate::sim::Simulation::relation_key(first, second);
        self.game
            .diplomacy
            .deals
            .deals
            .retain(|deal| deal.parties != key);
    }

    /// The holder has an embassy with the host, independent of the reverse direction.
    pub fn embassy(&mut self, holder: usize, host: usize) {
        self.game.grant_scenario_embassy(holder, host);
    }

    /// The receiver sees the tiles currently visible to the giver.
    /// Override the established pact and attitude without running treaty actions.
    pub fn diplomatic_state(
        &mut self,
        first: usize,
        second: usize,
        pact: Pact,
        attitude: [i32; 2],
    ) {
        let relation = self
            .game
            .diplomacy
            .relations
            .get_mut(&(first.min(second), first.max(second)))
            .expect("fixture relationship exists");
        relation.pact = pact;
        self.game.set_scenario_attitude(first, second, attitude[0]);
        self.game.set_scenario_attitude(second, first, attitude[1]);
    }

    /// Makes `holder`'s attitude score of `other` exactly `score` right now.
    pub fn attitude(&mut self, holder: usize, other: usize, score: i32) {
        self.game.hold_scenario_attitude(holder, other, score);
    }

    /// Lets the two sides of a staged war talk, which they otherwise never do.
    pub fn open_to_talks(&mut self, first: usize, second: usize) {
        self.game.diplomacy.hold_war(first, second, false);
    }

    /// `owner` secretly plans a war on `target`, which its first attack opens.
    pub fn war_plan(&mut self, owner: usize, target: usize) {
        self.game.plan_war_on(owner, target);
    }

    /// An agent in the target's seat hears that `owner` will attack, which no
    /// rule of the game tells it. For the next eight turns, as after a war,
    /// `owner` plans none of its own accord.
    pub fn war_warning(&mut self, owner: usize, target: usize) {
        let turn = self.game.turn;
        self.game
            .diplomacy
            .cool_down_from_peace(owner, target, turn);
        self.game.tell_agent(
            target,
            crate::sim::DiplomaticNews::WarPrepared { by: owner },
        );
    }

    pub fn declare_war(&mut self, owner: usize, target: usize) {
        self.game.declare_ai_war_now(owner, target);
    }
}

impl WorldBuilder<'_> {
    /// A threatened AI neighbor, a protector and a third independent nation.
    /// Modern Armor makes the force ratio explicit without simulating a long war.
    pub fn vassalage_campaign(&mut self, kind: crate::sim::diplomacy::VassalKind) {
        use crate::{
            rules::Tech,
            sim::{HUMAN, UnitKind, diplomacy::VassalKind},
        };
        self.clear_campaign_entities();
        for (owner, position) in [(HUMAN, (8, 20)), (1, (12, 24)), (2, (18, 30))] {
            self.founding_city(owner, position);
            self.treasury(owner, 1000);
        }
        self.known_technologies(HUMAN, &[Tech::FEUDALISM]);
        self.ai_control(1, true);
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            self.diplomacy(a, b, Pact::Peace, 0, [-24, -24]);
            self.embassy(a, b);
            self.embassy(b, a);
        }
        self.diplomatic_state(
            0,
            1,
            if kind == VassalKind::Capitulation {
                Pact::War
            } else {
                Pact::Peace
            },
            [-24, -24],
        );
        self.grassland((12, 23));
        self.unit(1, UnitKind::Warrior, (12, 24));
        for _ in 0..3 {
            self.unit(HUMAN, UnitKind::ModernArmor, (12, 23));
        }
        if kind == VassalKind::Voluntary {
            self.grassland((13, 24));
            for _ in 0..3 {
                self.unit(2, UnitKind::ModernArmor, (13, 24));
            }
            self.diplomatic_state(1, 2, Pact::War, [0, 0]);
        }
    }
}
