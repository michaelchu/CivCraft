//! Civilization traits and personality use the Conquests RACE records.

pub(in crate::sim) fn trait_enabled(
    civ: &crate::rules::native::NativeCivilization,
    name: &str,
) -> bool {
    use crate::rules::native::CivTrait;
    CivTrait::from_name(name).is_some_and(|civ_trait| civ.has_trait(civ_trait))
}

impl crate::sim::Simulation {
    pub(in crate::sim) fn ai_civilization(
        &self,
        owner: usize,
    ) -> Option<&crate::rules::native::NativeCivilization> {
        let id = self.players[owner].civilization_id.as_deref()?;
        crate::rules::native::civilization(id)
    }
}

#[cfg(test)]
mod tests {
    use crate::rules::game_rules::Aggression;
    use crate::sim::Simulation;

    #[test]
    fn aggression_uses_the_nation_and_difficulty_except_at_the_extremes() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.players[1].civilization_id = Some("rome".into());
        sim.game_rules.aggression = Aggression::Normal;
        let race = crate::rules::civilizations::aggression("rome");
        let expected = race - 1 + sim.game_rules.difficulty as i32 / 2;
        assert_eq!(sim.effective_aggression(1), expected.clamp(-2, 2));
        sim.game_rules.aggression = Aggression::Least;
        assert_eq!(sim.effective_aggression(1), -2);
        sim.game_rules.aggression = Aggression::Most;
        assert_eq!(sim.effective_aggression(1), 2);
    }
}
