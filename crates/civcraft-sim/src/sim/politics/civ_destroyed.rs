//! The news that a civilization has been destroyed, in Civ III's words:
//! by us (`CIV_DESTROYED_BY_PLAYER`), by another nation's forces
//! (`VERBOSE_CIV_DESTROYED_BY_CIV`) or with no one to name
//! (`VERBOSE_CIV_DESTROYED`).
//!
//! Civ III's `$CULTURAL_LEVEL3`, a word for the fallen nation's culture,
//! comes from rules the game does not read, so it is left out.

use crate::sim::{BARBARIANS, Simulation};

impl Simulation {
    /// Tells the viewer of each civilization destroyed since the last look.
    /// The one of `combatants` that survived is named as its destroyer.
    pub(in crate::sim) fn announce_destroyed_civs(&mut self, combatants: &[usize]) {
        let viewer = self.viewer();
        for civ in self.campaign_civilizations() {
            let dead = !self.player_alive(civ);
            let was = self.players[civ].destroyed.replace(dead);
            if !dead || was != Some(false) {
                continue;
            }
            // Conquests `0x574d60` removes any remaining units when a
            // civilization is eliminated (`!player_alive` guarantees no
            // city-founding units remain).
            let remnants: Vec<_> = self
                .units
                .iter()
                .filter(|unit| unit.owner == civ)
                .map(|unit| unit.id)
                .collect();
            if !remnants.is_empty() {
                self.remove_units_with_cargo_because(
                    remnants,
                    crate::sim::lifecycle::UnitRemoval::Destroyed,
                );
            }
            // Only a declared war counts: strangers are at war by default.
            for other in self.campaign_civilizations() {
                if other != civ && self.has_contact(other, civ) && self.at_war(other, civ) {
                    self.return_to_normalcy(other);
                }
            }
            if civ == viewer {
                continue;
            }
            let destroyer = combatants
                .iter()
                .copied()
                .find(|&other| other != civ && other != BARBARIANS);
            let noun = self.civilization_noun(civ);
            let culture = ("$CULTURAL_LEVEL3", String::new());
            match destroyer {
                Some(us) if us == viewer => {
                    self.add_event(format!("We have destroyed the {noun}."));
                    self.in_script_words(
                        "CIV_DESTROYED_BY_PLAYER",
                        &[("$CIVNOUN0", noun), culture],
                    );
                }
                Some(other) => {
                    let adjective = self.civilization_adjective(other);
                    self.add_event(format!("The {noun} were destroyed by {adjective} forces."));
                    self.in_script_words(
                        "VERBOSE_CIV_DESTROYED_BY_CIV",
                        &[("$CIVNOUN0", noun), ("$CIVADJ1", adjective), culture],
                    );
                }
                None => {
                    self.add_event(format!("The {noun} were destroyed."));
                    self.in_script_words("VERBOSE_CIV_DESTROYED", &[("$CIVNOUN0", noun), culture]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sim::{HUMAN, Simulation, UnitKind};

    fn tags(game: &Simulation) -> Vec<String> {
        game.notifications
            .iter()
            .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.clone()))
            .filter(|tag| tag.contains("DESTROYED"))
            .collect()
    }

    #[test]
    fn destroying_an_enemy_ends_mobilization_for_those_at_war_with_it() {
        use crate::sim::{Pact, Terrain};
        let mut game = Simulation::flat_world(Terrain::Grassland);
        for (owner, x) in [(HUMAN, 4), (1, 20), (2, 30)] {
            game.spawn_unit(owner, UnitKind::Settler, x, 10);
        }
        for (other, pact) in [(HUMAN, Pact::War), (2, Pact::Peace)] {
            game.make_diplomatic_contact(other, 1);
            let key = Simulation::relation_key(other, 1);
            game.diplomacy.relations.get_mut(&key).unwrap().pact = pact;
            game.players[other].mobilized = true;
        }
        game.announce_destroyed_civs(&[]);
        assert!(game.players[HUMAN].mobilized);
        game.units.retain(|unit| unit.owner != 1);
        game.announce_destroyed_civs(&[]);
        assert!(!game.players[HUMAN].mobilized);
        assert!(game.players[2].mobilized, "it was at peace");
    }

    #[test]
    fn a_civilization_destroyed_is_news_once_naming_who_did_it() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.units.clear();
        game.spawn_unit(HUMAN, UnitKind::Settler, 4, 10);
        game.spawn_unit(1, UnitKind::Settler, 20, 30);
        game.spawn_unit(2, UnitKind::Settler, 30, 30);
        // As in an older save, the first look takes in those already gone.
        for player in &mut game.players {
            player.destroyed = None;
        }
        game.announce_destroyed_civs(&[]);
        assert!(tags(&game).is_empty());

        game.units.retain(|unit| unit.owner != 1);
        game.announce_destroyed_civs(&[HUMAN, 1]);
        game.announce_destroyed_civs(&[HUMAN, 1]);
        game.units.retain(|unit| unit.owner != 2);
        game.announce_destroyed_civs(&[2, 1]);

        assert_eq!(
            tags(&game),
            ["CIV_DESTROYED_BY_PLAYER", "VERBOSE_CIV_DESTROYED_BY_CIV"]
        );
    }
}
