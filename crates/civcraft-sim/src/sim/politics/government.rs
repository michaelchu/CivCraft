//! Government selection and government-dependent rules.
use crate::sim::CityId;
pub mod observation;

use crate::sim::Government;
use crate::sim::{BARBARIANS, Building, EffectKind, Simulation, Tech};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct GovernmentAdvisorCache {
    pub(in crate::sim) evaluated_turn: i32,
    pub(in crate::sim) next_evaluation: i32,
    pub(in crate::sim) scores: Vec<f64>,
}

#[derive(Clone, Copy)]
enum AnarchyDuration {
    Fixed(i32),
    Rolled { base: i32, cap: i32 },
}

impl AnarchyDuration {
    fn rolled(cities: i32, optimal: i32, cap: Option<i32>) -> Self {
        Self::Rolled {
            base: 2 + (3 * cities / optimal).min(3),
            cap: cap.unwrap_or(i32::MAX),
        }
    }

    fn turns(self, roll: i32) -> i32 {
        match self {
            Self::Fixed(turns) => turns,
            Self::Rolled { base, cap } => {
                // At 0x568f0e a result of one goes straight to government selection.
                let turns = (base + roll).min(cap);
                if turns == 1 { 0 } else { turns }
            }
        }
    }

    fn mean(self) -> i32 {
        // Apply the cap to each outcome before rounding the nine-way mean.
        let total: i32 = [0, 1, 1, 2, 2, 2, 3, 3, 4]
            .into_iter()
            .map(|roll| self.turns(roll))
            .sum();
        (total + 4) / 9
    }
}

impl Simulation {
    /// The forms of address `owner`'s government gives its ruler, in the
    /// leader's gender (conquests.biq RACE `leaderGender`).
    pub(crate) fn ruler_titles(&self, owner: usize) -> Vec<&'static str> {
        self.players.get(owner).map_or_else(Vec::new, |player| {
            let gender = player
                .civilization_id
                .as_deref()
                .and_then(crate::rules::civilizations::by_id)
                .map(|civilization| civilization.leader_gender)
                .unwrap_or_default();
            player.government.ruler_titles(gender)
        })
    }

    /// Puts `owner` under `government` with `rates` and rearranges its city
    /// workers, so the government advisor can value the cities as they would
    /// be run. The advisor calls it once per candidate and once more to put
    /// the real government and rates back.
    pub(in crate::sim) fn place_under_government_for_evaluation(
        &mut self,
        owner: usize,
        government: Government,
        rates: [i32; 3],
    ) {
        self.players[owner].government = government;
        self.players[owner].rates = rates;
        self.arrange_government_workers(owner);
    }

    /// The program refuses in Anarchy and asks for no war (`0x4e7750`).
    pub fn can_mobilize(&self, owner: usize) -> bool {
        owner < self.civilization_count
            && !self.players[owner].mobilized
            && self.players[owner].government != Government::during_revolution()
            && self.has_tech(owner, Tech::NATIONALISM)
    }

    /// Peace with anyone, or the end of an enemy, lets `owner` demobilize.
    pub(in crate::sim) fn return_to_normalcy(&mut self, owner: usize) {
        if let Some(player) = self.players.get_mut(owner)
            && std::mem::take(&mut player.mobilized)
        {
            let name = player.name.clone();
            self.add_event(format!("{name} returns to normalcy."));
        }
    }

    pub(in crate::sim) fn mobilize(&mut self, owner: usize) -> bool {
        if !self.can_mobilize(owner) {
            return false;
        }
        self.players[owner].mobilized = true;
        if self.is_viewer(owner) {
            self.add_event(format!("{} mobilizes for war.", self.players[owner].name));
        }
        true
    }

    pub(in crate::sim) fn has_active_wonder(&self, owner: usize, building: Building) -> bool {
        self.cities.iter().any(|city| {
            city.owner == owner
                && city.has_building(building)
                && !self.building_is_obsolete(city, building, None)
        })
    }

    /// conquests.biq BLDG `gain_on_continent`: the wonder's owner has it active
    /// in a city on the same landmass as the tile (`x`, `y`).
    pub(in crate::sim) fn has_active_wonder_on_continent(
        &self,
        owner: usize,
        building: Building,
        x: i32,
        y: i32,
    ) -> bool {
        if !self.has_active_wonder(owner, building) {
            return false;
        }
        let labels = self.continent_labels();
        let continent = labels[self.map_wrap.index(x, y)];
        continent != 0
            && self.cities.iter().any(|city| {
                city.owner == owner
                    && city.has_building(building)
                    && labels[self.map_wrap.index(city.x, city.y)] == continent
            })
    }

    pub(in crate::sim) fn handle_government_tech_loss(&mut self, owner: usize, lost: Tech) {
        let player = &self.players[owner];
        let current = player.government;
        let pending = player.revolution_target;
        if !self.government_requirements_met(owner, current) {
            if let Some(target) = self.random_available_government(owner) {
                self.change_government(owner, target);
            }
        } else if let Some(pending) = pending
            && pending != Government::during_revolution()
            && !self.government_requirements_met(owner, pending)
            && let Some(target) = self.random_available_government(owner)
        {
            self.players[owner].revolution_target = Some(target);
        }
        if self.is_viewer(owner)
            && (current.requirement() == Some(lost)
                || pending.is_some_and(|government| government.requirement() == Some(lost)))
        {
            self.add_event(format!(
                "The lost technology {} changed your government options.",
                lost.name()
            ));
        }
    }

    pub(in crate::sim) fn random_available_government(
        &mut self,
        owner: usize,
    ) -> Option<Government> {
        let available: Vec<_> = Government::targets()
            .iter()
            .copied()
            .filter(|&candidate| self.can_change_government(owner, candidate))
            .collect();
        (!available.is_empty()).then(|| available[self.rand_below(available.len() as i32) as usize])
    }

    #[cfg(any(test, feature = "scenarios"))]
    pub(in crate::sim) fn set_scenario_government(&mut self, owner: usize, government: Government) {
        assert!(
            Government::targets().contains(&government)
                && self.government_requirements_met(owner, government),
            "scenario government {government:?} is unavailable to slot {owner}"
        );
        let player = &mut self.players[owner];
        player.government = government;
        player.revolution_target = None;
        player.revolution_turn = None;
        player.rates = rates_after_government_change(player.rates, government.max_rate());
        self.ai.memory.government_cache.remove(&owner);
    }

    pub(crate) fn can_change_government(&self, owner: usize, target: Government) -> bool {
        target != self.players[owner].government && self.government_requirements_met(owner, target)
    }

    pub(in crate::sim) fn government_requirements_met(
        &self,
        owner: usize,
        target: Government,
    ) -> bool {
        if target.native_record().is_none() {
            return false;
        }
        if self.player_effect(owner, EffectKind::AnyGovernment) > 0 {
            return true;
        }
        target
            .requirement()
            .is_none_or(|technology| self.has_tech(owner, technology))
    }

    pub(in crate::sim) fn change_government(&mut self, owner: usize, target: Government) -> bool {
        if !self.can_change_government(owner, target) {
            return false;
        }
        if self.government_choice_due(owner) {
            self.invalidate_stable_city_advice_for_owner(owner);
            self.players[owner].revolution_target = Some(target);
            self.finish_revolutions();
            return true;
        }
        self.start_government_revolution(owner, target)
    }

    /// Whether the anarchy is over and a government has yet to be chosen.
    pub(crate) fn government_choice_due(&self, owner: usize) -> bool {
        let player = &self.players[owner];
        player.government == Government::during_revolution()
            && player.revolution_target.is_none()
            && player.revolution_turn.is_some_and(|turn| turn <= self.turn)
    }

    pub fn can_revolt(&self, owner: usize) -> bool {
        self.players[owner].government != Government::during_revolution()
            && Government::targets()
                .iter()
                .any(|&target| self.can_change_government(owner, target))
    }

    pub(in crate::sim) fn begin_revolution(&mut self, owner: usize) -> bool {
        if !self.can_revolt(owner) {
            return false;
        }
        self.enter_anarchy(owner);
        true
    }

    /// Anarchy with the next government left to be chosen when it ends.
    fn enter_anarchy(&mut self, owner: usize) {
        self.invalidate_stable_city_advice_for_owner(owner);
        let previous = self.players[owner].government;
        let turns = self.anarchy_length(owner);
        let finish = self.turn + turns;
        let player = &mut self.players[owner];
        player.government = Government::during_revolution();
        player.revolution_target = None;
        player.revolution_turn = Some(finish);
        if self.is_viewer(owner) && turns > 0 {
            self.add_event(format!("Revolution! Anarchy for {turns} turns."));
            self.in_script_words(
                "REVOLUTION",
                &[("$GOVERNMENT0", previous.name().to_owned())],
            );
        }
        self.trace_government_change(owner, previous, "revolution_started");
    }

    fn start_government_revolution(&mut self, owner: usize, target: Government) -> bool {
        self.invalidate_stable_city_advice_for_owner(owner);
        let settings = crate::rules::engine_rules::ResearchRulesetSettings::CAMPAIGN;
        let no_anarchy = self.player_effect(owner, EffectKind::NoAnarchy) > 0;
        let already_revolting = self.players[owner].revolution_turn;
        let anarchy = !no_anarchy;
        let turns = if let Some(finish) = already_revolting {
            finish - self.turn
        } else {
            self.anarchy_length(owner)
        };
        if already_revolting.is_some()
            && anarchy
            && turns <= 0
            && self.players[owner].government != Government::during_revolution()
            && settings.revolution_type == crate::rules::engine_rules::RevolutionType::RandomQuick
        {
            return false;
        }
        let temporary = Government::during_revolution();
        let finish = self.turn + turns;
        let previous = self.players[owner].government;
        let player = &mut self.players[owner];
        player.government = temporary;
        player.revolution_target = Some(target);
        player.revolution_turn = Some(finish);
        if self.is_viewer(owner) && finish > self.turn {
            self.add_event(format!(
                "Revolution toward {}. Anarchy for {} turns.",
                target.name(),
                finish - self.turn
            ));
            self.in_script_words(
                "REVOLUTION",
                &[("$GOVERNMENT0", previous.name().to_owned())],
            );
        }
        self.trace_government_change(owner, previous, "revolution_started");
        if turns == 0 {
            self.finish_revolutions();
        }
        true
    }

    /// 0x56ce4c and 0x50a3b0. Peaceful contacts dilute the average but
    /// contribute no points. Use signed points from before the turn update.
    pub(in crate::sim) fn check_war_weariness_revolution(&mut self, owner: usize) {
        if owner == BARBARIANS || self.players[owner].government.war_weariness() != 2 {
            return;
        }
        let mut total = 0i64;
        let mut contacts = 0;
        for other in 0..self.players.len() {
            if other == owner || other == BARBARIANS || !self.player_alive(other) {
                continue;
            }
            if let Some(pact) = self.contacted_pact(owner, other) {
                contacts += 1;
                if pact == crate::sim::Pact::War {
                    total += i64::from(
                        self.diplomacy
                            .weariness
                            .points
                            .get(&(owner, other))
                            .copied()
                            .unwrap_or(0),
                    );
                }
            }
        }
        if contacts > 0 && total / contacts > 90 {
            self.enter_anarchy(owner);
        }
    }

    pub(in crate::sim) fn update_city_disorder_revolution(&mut self, city_id: CityId) {
        let Some(index) = self.city_index_by_id(city_id) else {
            return;
        };
        let city = self.cities[index].clone();
        let government = self.players[city.owner].government;
        let disorder = self.city_forecast(&city).disorder;
        let turns = self.city_rule_effect(
            &city,
            EffectKind::RevolutionUnhappiness,
            None,
            None,
            None,
            false,
            government,
            None,
        );
        let anarchy = if disorder {
            self.cities[index].anarchy.saturating_add(1)
        } else {
            0
        };
        self.cities[index].anarchy = anarchy;
        if turns > 0
            && anarchy > turns
            && government != Government::during_revolution()
            && self.government_requirements_met(city.owner, government)
        {
            // The people overthrow the government; as in Civ III its
            // successor is chosen once the anarchy is over.
            self.enter_anarchy(city.owner);
        }
    }

    /// Conquests 0x568efb installs Anarchy before 0x544b80 counts cities.
    /// Project that government without mutating a forecast or its caches.
    fn anarchy_duration(&self, owner: usize) -> AnarchyDuration {
        if self.player_effect(owner, EffectKind::NoAnarchy) > 0 {
            return AnarchyDuration::Fixed(0);
        }
        if self
            .ai_civilization(owner)
            .is_some_and(|civ| civ.has_trait(crate::rules::native::CivTrait::Religious))
        {
            return AnarchyDuration::Fixed(2);
        }
        let cities = self.cities_owned_by(owner).count() as i32;
        let optimal = self.optimal_cities_under(owner, Government::during_revolution());
        let cap = self
            .is_computer_controlled(owner)
            .then(|| self.game_rules.difficulty.ai_max_anarchy_turns())
            .flatten();
        AnarchyDuration::rolled(cities, optimal, cap)
    }

    pub(in crate::sim) fn expected_anarchy_turns(&self, owner: usize) -> i32 {
        self.anarchy_duration(owner).mean()
    }

    fn anarchy_length(&mut self, owner: usize) -> i32 {
        match self.anarchy_duration(owner) {
            AnarchyDuration::Fixed(turns) => turns,
            duration => duration.turns(self.rand_below(3) + self.rand_below(3)),
        }
    }

    pub(in crate::sim) fn finish_revolutions(&mut self) {
        // city_refresh_for_player() has no cached-output equivalent here:
        // city forecasts read government and rates directly. Freeciv's worker
        // auto-arrangement is conditional on a city-radius tile-count change,
        // which the selected C2C3 governments do not cause.
        let viewer = self.viewer();
        for owner in 0..self.players.len() {
            if owner == BARBARIANS || !self.player_alive(owner) {
                continue;
            }
            let previous = self.players[owner].government;
            // Freeciv's government_change() caps the rates of human players
            // only (`is_human`); the classic AI sets its own. An agent sets
            // its rates by command like a person, so it is capped too.
            let human_rates = self.is_human_controlled(owner) || self.is_agent(owner);
            {
                let player = &mut self.players[owner];
                if player.revolution_turn.is_some_and(|turn| turn <= self.turn)
                    && player
                        .revolution_target
                        .is_some_and(|target| target != Government::during_revolution())
                    && let Some(target) = player.revolution_target.take()
                {
                    player.government = target;
                    self.government_adoptions[target.index()] += 1;
                    if human_rates {
                        player.rates =
                            rates_after_government_change(player.rates, target.max_rate());
                    }
                    if owner == viewer {
                        self.add_event(format!("{} is now your government.", target.name()));
                    }
                } else if owner == viewer
                    && player.government == Government::during_revolution()
                    && player.revolution_target.is_none()
                    && player.revolution_turn == Some(self.turn)
                {
                    self.add_event("The anarchy is over. Choose a government.".to_owned());
                } else if player.government != Government::during_revolution()
                    && player.revolution_turn.is_some_and(|turn| turn < self.turn)
                {
                    player.revolution_turn = None;
                }
            }
            if previous != self.players[owner].government {
                if self.players[owner].government == Government::FASCISM {
                    for index in 0..self.cities.len() {
                        if self.cities[index].owner == owner {
                            self.force_resettlement(index);
                        }
                    }
                }
                self.trace_government_change(owner, previous, "adopted");
            }
        }
        self.ask_agents_for_government();
    }

    /// An agent seat whose anarchy is over asks its brain for the next
    /// government. The classic AI picks its own in its last activities, and
    /// a person through the government screen.
    fn ask_agents_for_government(&mut self) {
        for owner in 0..self.civilization_count {
            // Choosing calls back into `finish_revolutions`, so check again.
            if self.is_agent(owner)
                && self.player_alive(owner)
                && self.government_choice_due(owner)
                && let Some(brain) = self.brain(owner)
            {
                brain.choose_government(self, owner);
            }
        }
    }
}

pub(in crate::sim) fn rates_after_government_change(rates: [i32; 3], cap: i32) -> [i32; 3] {
    let [science, tax, luxury] = rates;
    if [science, tax, luxury].into_iter().all(|rate| rate <= cap) {
        return rates;
    }
    // Freeciv keeps luxury unchanged, then assigns as much as possible to
    // science and tax under the new maximum government rate.
    let science = (100 - luxury).min(cap);
    let tax = (100 - luxury - science).min(cap);
    let luxury = 100 - science - tax;
    [science, tax, luxury]
}

#[cfg(test)]
mod tests;
