//! Government selection and government-dependent rules.
pub mod observation;

use super::{BARBARIANS, Building, City, EffectKind, HUMAN, Simulation, Tech};
use crate::rules::engine_rules::RulesetData;
use crate::sim::action_rules::SimulationRequirementContext;
use std::sync::OnceLock;

mod advisor;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Government(pub usize);

impl serde::Serialize for Government {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            serializer.serialize_str(self.name())
        } else {
            serializer.serialize_u64(self.0 as u64)
        }
    }
}

impl<'de> serde::Deserialize<'de> for Government {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if deserializer.is_human_readable() {
            let name = String::deserialize(deserializer)?;
            Self::from_rule_name(&name)
                .ok_or_else(|| serde::de::Error::custom(format!("unknown government {name:?}")))
        } else {
            usize::try_from(u64::deserialize(deserializer)?)
                .map(Self)
                .map_err(|_| serde::de::Error::custom("government index overflows usize"))
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct GovernmentAdvisorCache {
    pub(in crate::sim) evaluated_turn: i32,
    pub(in crate::sim) next_evaluation: i32,
    pub(in crate::sim) scores: Vec<f64>,
}

#[allow(dead_code)]
impl Government {
    pub const ANARCHY: Self = Self(0);
    pub const DESPOTISM: Self = Self(1);
    pub const MONARCHY: Self = Self(2);
    pub const COMMUNISM: Self = Self(3);
    pub const REPUBLIC: Self = Self(4);
    pub const DEMOCRACY: Self = Self(5);
    pub const FASCISM: Self = Self(6);
    pub const FEUDALISM: Self = Self(7);

    pub fn count() -> usize {
        crate::rules::native::governments().governments.len()
    }

    pub const fn index(self) -> usize {
        self.0
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (0..Self::count()).map(Self)
    }

    pub(crate) fn during_revolution() -> Self {
        Self::from_rule_name("anarchy").unwrap_or(Self::ANARCHY)
    }

    pub fn targets() -> &'static [Self] {
        static TARGETS: OnceLock<Vec<Government>> = OnceLock::new();
        TARGETS.get_or_init(|| {
            let anarchy = Self::during_revolution();
            Self::all()
                .filter(|government| *government != anarchy)
                .collect()
        })
    }

    pub(crate) fn from_rule_name(name: &str) -> Option<Self> {
        crate::rules::native::governments()
            .governments
            .iter()
            .position(|government| {
                government.government.eq_ignore_ascii_case(name)
                    || government.name.eq_ignore_ascii_case(name)
            })
            .map(Self)
    }

    pub(crate) fn rule_name(self) -> Option<&'static str> {
        self.native_record()
            .map(|government| government.government.as_str())
    }

    pub fn name(self) -> &'static str {
        self.native_record()
            .map(|government| government.name.as_str())
            .unwrap_or("Unknown Government")
    }

    pub fn requirement(self) -> Option<Tech> {
        self.native_record()?.technology
    }

    /// How advisors address a ruler of `gender` under this government:
    /// conquests.biq GOVT ruler titles, as many as `rulerTitlePairsUsed`.
    pub fn ruler_titles(self, gender: crate::rules::native::LeaderGender) -> Vec<&'static str> {
        self.native_record()
            .map_or_else(Vec::new, |record| record.ruler_titles_for(gender).collect())
    }

    /// Conquests war-weariness rating: 0 none, 1 low, 2 high.
    pub(crate) fn war_weariness(self) -> i32 {
        self.native_record()
            .map_or(0, |record| record.war_weariness)
    }

    /// Conquests worker speed modifier in percent (Anarchy 50%, standard 100%,
    /// Democracy 150%, Fascism 200%).
    pub(crate) fn worker_speed_percent(self) -> i32 {
        self.native_record()
            .map_or(100, |record| record.worker_speed_percent)
    }

    /// Most military units that each make one unhappy citizen content
    /// (martial law): BIQ GOVT `militaryPoliceLimit` from the native
    /// government table (0 where the government has no martial law).
    pub(crate) fn military_police_limit(self) -> i32 {
        self.native_record()
            .map_or(0, |record| record.military_police_limit.max(0))
    }

    fn native_record(self) -> Option<&'static crate::rules::native::NativeGovernment> {
        crate::rules::native::governments().governments.get(self.0)
    }

    pub fn max_rate(self) -> i32 {
        self.base_effect(EffectKind::MaxRates)
    }

    pub(in crate::sim) fn empire_size(self) -> i32 {
        self.base_effect(EffectKind::EmpireSizeBase)
    }

    pub(in crate::sim) fn civil_war_chance(self) -> i32 {
        self.base_effect(EffectKind::CivilWarChance)
    }

    fn base_effect(self, kind: EffectKind) -> i32 {
        let name = self
            .rule_name()
            .expect("campaign government has a ruleset identity");
        i32::try_from(RulesetData::campaign_default().government_base_effect(name, kind))
            .expect("government base effect fits i32")
    }

    pub(crate) fn has_flag(self, flag: &str) -> bool {
        self.native_record().is_some_and(|record| {
            record
                .flags
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(flag))
        })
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

    pub fn can_mobilize(&self, owner: usize) -> bool {
        owner < self.civilization_count
            && !self.players[owner].mobilized
            && self.has_tech(owner, Tech::NATIONALISM)
    }

    pub(in crate::sim) fn mobilize(&mut self, owner: usize) -> bool {
        if !self.can_mobilize(owner) {
            return false;
        }
        self.players[owner].mobilized = true;
        self.add_event(format!("{} mobilizes for war.", self.players[owner].name));
        true
    }

    pub(in crate::sim) fn government_center_distance(&self, city: &City) -> Option<i32> {
        let communism = self.players[city.owner].government == Government::COMMUNISM;
        let is_center = |candidate: &City| {
            candidate.has_building(Building::PALACE)
                || candidate.has_building(Building::FORBIDDEN_PALACE)
                || (communism && candidate.has_building(Building::SECRET_POLICE_HQ))
        };
        if is_center(city) {
            Some(0)
        } else {
            self.cities
                .iter()
                .filter(|center| center.owner == city.owner && is_center(center))
                .map(|center| self.map_distance(city.x, city.y, center.x, center.y))
                .min()
        }
    }

    #[cfg(test)]
    pub(in crate::sim) fn government_output_waste(
        &self,
        city: &City,
        shields: i32,
        trade: i32,
        granted: Option<Tech>,
    ) -> (i32, i32) {
        self.government_output_waste_under(
            city,
            shields,
            trade,
            granted,
            self.players[city.owner].government,
        )
    }

    pub(in crate::sim) fn government_output_waste_under(
        &self,
        city: &City,
        shields: i32,
        trade: i32,
        granted: Option<Tech>,
        government: Government,
    ) -> (i32, i32) {
        (
            self.city_output_after_bonus(city, shields, "Shield", government, granted),
            self.city_output_after_bonus(city, trade, "Trade", government, granted),
        )
    }

    pub(in crate::sim) fn has_active_wonder(&self, owner: usize, building: Building) -> bool {
        self.cities.iter().any(|city| {
            city.owner == owner
                && city.has_building(building)
                && !self.building_is_obsolete(city, building, None)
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

    fn government_requirements_met(&self, owner: usize, target: Government) -> bool {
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
        if anarchy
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
        }
        self.trace_government_change(owner, previous, "revolution_started");
        true
    }

    pub(in crate::sim) fn update_city_disorder_revolution(&mut self, city_id: u32) {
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

    /// Civ III: Conquests anarchy length: 0 with `NoAnarchy`, flat 2 turns for
    /// Religious civilizations, and 3–9 turns (`2` base + `1..=4` random +
    /// `0..=3` scaled by city count) for non-Religious civilizations. A
    /// computer player's anarchy is capped by the difficulty's `DIFF` maximum
    /// government transition time.
    fn anarchy_length(&mut self, owner: usize) -> i32 {
        if self.player_effect(owner, EffectKind::NoAnarchy) > 0 {
            return 0;
        }
        let is_religious = self
            .ai_civilization(owner)
            .is_some_and(|civ| civ.has_trait(crate::rules::native::CivTrait::Religious));
        let turns = if is_religious {
            2
        } else {
            let city_count = self
                .cities
                .iter()
                .filter(|city| city.owner == owner)
                .count() as i32;
            let size_penalty = (city_count / 4).min(3);
            let random_turns = self.rand_below(4) + 1;
            (2 + random_turns + size_penalty).clamp(3, 9)
        };
        match self.ai_handicaps(owner) {
            Some(_) => self
                .game_rules
                .difficulty
                .ai_max_anarchy_turns()
                .map_or(turns, |cap| turns.min(cap)),
            None => turns,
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
                    // TODO(AD-6): the rate reset is a control decision; it stays
                    // keyed on the HUMAN slot until seats have a control mode.
                    if owner == HUMAN {
                        player.rates =
                            rates_after_government_change(player.rates, target.max_rate());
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
                self.trace_government_change(owner, previous, "adopted");
            }
        }
    }
}

fn rates_after_government_change(rates: [i32; 3], cap: i32) -> [i32; 3] {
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

#[cfg(test)]
mod constant_tests {
    #[test]
    fn government_index_constants_name_the_catalog_entry_at_their_index() {
        crate::test_support::assert_index_constants_match_catalog(
            include_str!("government.rs"),
            |index| {
                let government = &crate::rules::native::governments().governments[index];
                vec![government.government.clone(), government.name.clone()]
            },
            8,
        );
    }
}
