//! Conquests-style diplomacy and espionage missions.
//!
//! Civ III represents an embassy and planted spy as player-to-player assets,
//! not map units. Mission calculations are kept here so the UI never changes
//! campaign state directly.

use super::{BARBARIANS, HUMAN, Pact, Simulation, Tech, TreatyMap};
use crate::sim::CityId;
use crate::sim::{Building, City, Government, lifecycle, research_observation};

const STANDARD_ESPIONAGE_TECH_RATE: i64 = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EspionageMission {
    EstablishEmbassy,
    InvestigateCity,
    StealTechnology,
    PlantSpy,
    StealWorldMap,
    StealMilitaryPlans,
    SabotageProduction,
    InitiatePropaganda,
    ExposeEnemySpy,
}

impl EspionageMission {
    pub fn name(self) -> &'static str {
        match self {
            Self::EstablishEmbassy => "Establish Embassy",
            Self::InvestigateCity => "Investigate City",
            Self::StealTechnology => "Steal Technology",
            Self::PlantSpy => "Plant Spy",
            Self::StealWorldMap => "Steal World Map",
            Self::StealMilitaryPlans => "Steal Military Plans",
            Self::SabotageProduction => "Sabotage Production",
            Self::InitiatePropaganda => "Initiate Propaganda",
            Self::ExposeEnemySpy => "Expose Enemy Spy",
        }
    }

    pub fn needs_city(self) -> bool {
        matches!(
            self,
            Self::InvestigateCity | Self::SabotageProduction | Self::InitiatePropaganda
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EspionageRisk {
    #[default]
    Immediate,
    Carefully,
    Safely,
}

impl EspionageRisk {
    pub fn name(self) -> &'static str {
        match self {
            Self::Immediate => "Immediate",
            Self::Carefully => "Carefully",
            Self::Safely => "Safely",
        }
    }

    fn cost_multiplier(self) -> (i64, i64) {
        match self {
            Self::Immediate => (1, 1),
            Self::Carefully => (3, 2),
            Self::Safely => (2, 1),
        }
    }

    fn escape_chance(self, spy: bool, veteran: bool) -> i32 {
        match (spy, veteran, self) {
            (false, _, Self::Immediate) => 40,
            (false, _, Self::Carefully) => 55,
            (false, _, Self::Safely) => 65,
            (true, false, Self::Immediate) => 60,
            (true, false, Self::Carefully) => 75,
            (true, false, Self::Safely) => 85,
            (true, true, Self::Immediate) => 70,
            (true, true, Self::Carefully) => 85,
            (true, true, Self::Safely) => 95,
        }
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct SpyAsset {
    pub veteran: bool,
}

#[cfg(any(test, feature = "desktop"))]
#[derive(Clone, Debug)]
pub struct EspionageRivalView {
    pub owner: usize,
    pub name: String,
    pub contacted: bool,
    pub at_war: bool,
    pub embassy: bool,
    pub spy: bool,
    pub espionage_ready: bool,
    pub can_establish_embassy: bool,
    pub can_plant_spy: bool,
    pub cities: Vec<(CityId, String)>,
    pub military_units: Vec<(String, i32, i32)>,
    pub civilization_id: Option<String>,
    /// The column of the leader's portraits.
    pub era: usize,
    /// Whether the planted Spy is a veteran; `None` without one.
    pub spy_veteran: Option<bool>,
}

#[cfg(any(test, feature = "desktop"))]
impl EspionageRivalView {
    /// Whether `mission` can be ordered against this rival from the chosen list
    /// (`spy_list == false` for diplomatic missions, `true` for spy missions).
    pub fn mission_open(&self, spy_list: bool, mission: EspionageMission) -> bool {
        use EspionageMission::*;
        let diplomatic = matches!(
            mission,
            EstablishEmbassy | InvestigateCity | StealTechnology
        );
        if diplomatic == spy_list || (mission.needs_city() && self.cities.is_empty()) {
            return false;
        }
        match mission {
            EstablishEmbassy => self.can_establish_embassy,
            InvestigateCity => self.embassy && !self.at_war,
            PlantSpy => self.can_plant_spy,
            StealTechnology | StealWorldMap | StealMilitaryPlans | SabotageProduction => {
                self.espionage_ready && (self.embassy || self.spy)
            }
            InitiatePropaganda | ExposeEnemySpy => self.espionage_ready && self.spy,
        }
    }
}

#[cfg(any(test, feature = "desktop"))]
/// What the player brings to espionage.
#[derive(Clone, Debug)]
pub struct EspionageAssets {
    pub nation: String,
    pub treasury: i32,
    pub diplomatic_advance: bool,
    pub espionage_advance: bool,
    pub intelligence_agency: bool,
}

impl Simulation {
    /// Writing opens the espionage panel: embassies and city reports.
    pub(crate) fn espionage_available(&self) -> bool {
        self.has_tech(self.viewer(), Tech::WRITING)
    }

    /// Spy missions need the Espionage advance and an Intelligence Agency.
    pub(in crate::sim) fn espionage_unlocked(&self, owner: usize) -> bool {
        self.has_tech(owner, Tech::ESPIONAGE) && self.has_active_intelligence_agency(owner)
    }

    #[cfg(any(test, feature = "desktop"))]
    pub fn has_espionage_rivals(&self) -> bool {
        self.espionage_available()
            && (0..self.players.len()).any(|owner| {
                !self.is_viewer(owner) && owner != BARBARIANS && self.player_alive(owner)
            })
    }

    #[cfg(any(test, feature = "desktop"))]
    pub fn espionage_rivals_view(&self) -> Vec<EspionageRivalView> {
        if !self.espionage_available() {
            return Vec::new();
        }
        let viewer = self.viewer();
        (0..self.players.len())
            .filter(|&owner| owner != viewer && owner != BARBARIANS && self.player_alive(owner))
            .map(|owner| {
                let contacted = self.contacted_pact(viewer, owner).is_some();
                let at_war = self.at_war(viewer, owner);
                let relation = self
                    .diplomacy
                    .relations
                    .get(&Self::relation_key(viewer, owner));
                // The viewer's side of the pair (its spy, its plans).
                let direction = usize::from(viewer > owner);
                let has_spy = relation.is_some_and(|relation| relation.spy[direction].is_some());
                let military_plans_active = relation
                    .is_some_and(|relation| relation.military_plans_until[direction] > self.turn);
                let military_units = if military_plans_active {
                    self.units
                        .iter()
                        .filter(|unit| unit.owner == owner && unit.kind.is_military())
                        .map(|unit| (unit.kind.name().to_owned(), unit.x, unit.y))
                        .collect()
                } else {
                    Vec::new()
                };
                let cities = self
                    .cities
                    .iter()
                    .filter(|city| city.owner == owner)
                    .map(|city| (city.city_id(), city.name.clone()))
                    .collect();
                EspionageRivalView {
                    owner,
                    name: self.players[owner].name.clone(),
                    contacted,
                    at_war,
                    embassy: !at_war && self.has_embassy(viewer, owner),
                    spy: has_spy,
                    espionage_ready: self.has_tech(viewer, Tech::ESPIONAGE)
                        && self.has_active_intelligence_agency(viewer),
                    can_establish_embassy: contacted && !at_war && !self.has_embassy(viewer, owner),
                    can_plant_spy: self.has_tech(viewer, Tech::ESPIONAGE)
                        && self.has_active_intelligence_agency(viewer)
                        && self.has_embassy(viewer, owner)
                        && !has_spy
                        && !at_war
                        && relation.is_none_or(|relation| {
                            relation.failed_spy_plant_turn[direction]
                                .is_none_or(|failed_turn| self.turn > failed_turn)
                        }),
                    cities,
                    military_units,
                    civilization_id: self.players[owner].civilization_id.clone(),
                    era: self.advisor_era(owner),
                    spy_veteran: relation
                        .and_then(|relation| relation.spy[direction])
                        .map(|spy| spy.veteran),
                }
            })
            .collect()
    }

    #[cfg(any(test, feature = "desktop"))]
    pub fn espionage_assets_view(&self) -> EspionageAssets {
        EspionageAssets {
            nation: self.players[self.viewer()].name.clone(),
            treasury: self.players[self.viewer()].gold,
            diplomatic_advance: self.espionage_available(),
            espionage_advance: self.has_tech(self.viewer(), Tech::ESPIONAGE),
            intelligence_agency: self.has_active_intelligence_agency(self.viewer()),
        }
    }

    /// What a mission would cost the player.
    pub fn espionage_quote(
        &self,
        opponent: usize,
        mission: EspionageMission,
        city_id: Option<CityId>,
        risk: EspionageRisk,
    ) -> i32 {
        self.espionage_price(self.viewer(), opponent, mission, city_id, risk)
    }

    /// City missions are priced by their target, the rest by the capital.
    fn espionage_price(
        &self,
        actor: usize,
        opponent: usize,
        mission: EspionageMission,
        city_id: Option<CityId>,
        risk: EspionageRisk,
    ) -> i32 {
        let target = city_id.and_then(|id| self.cities.iter().find(|city| city.id == id));
        let city = target.or_else(|| {
            self.cities
                .iter()
                .find(|city| city.owner == opponent && city.has_building(Building::PALACE))
                .or_else(|| self.cities.iter().find(|city| city.owner == opponent))
        });
        let without_a_city = match mission {
            EspionageMission::EstablishEmbassy => 20,
            EspionageMission::PlantSpy => 60,
            _ => 10,
        };
        city.map_or(without_a_city, |city| {
            self.espionage_cost(actor, opponent, city, mission, risk)
        })
    }

    /// Our Intelligence Agency's city, or a rival capital we can act against.
    pub(in crate::sim) fn shows_espionage_shield(&self, city: &City) -> bool {
        if self.is_viewer(city.owner) {
            return city.has_building(Building::INTELLIGENCE_AGENCY);
        }
        let viewer = self.viewer();
        let spy = self
            .diplomacy
            .relations
            .get(&Self::relation_key(viewer, city.owner))
            .is_some_and(|relation| relation.spy[usize::from(viewer > city.owner)].is_some());
        city.has_building(Building::PALACE) && (spy || self.has_embassy(viewer, city.owner))
    }

    fn has_active_intelligence_agency(&self, owner: usize) -> bool {
        self.cities
            .iter()
            .any(|city| city.owner == owner && city.has_building(Building::INTELLIGENCE_AGENCY))
    }

    pub(in crate::sim) fn run_ai_espionage(&mut self, actor: usize) {
        if actor >= self.civilization_count
            || !self.player_alive(actor)
            || !self.is_classic(actor)
            || !self.has_tech(actor, Tech::WRITING)
        {
            return;
        }
        let opponents: Vec<_> = (0..self.civilization_count)
            .filter(|&owner| owner != actor && self.player_alive(owner))
            .collect();
        for opponent in opponents {
            if self.contacted_pact(actor, opponent).is_none() {
                continue;
            }
            let at_war = self.at_war(actor, opponent);
            let relation_key = Self::relation_key(actor, opponent);
            let direction = usize::from(actor > opponent);
            let relation = self.diplomacy.relations.get(&relation_key);
            let spy = relation.is_some_and(|relation| relation.spy[direction].is_some());
            let failed_plant = relation
                .is_some_and(|relation| relation.failed_spy_plant_turn[direction].is_some());
            let embassy = !at_war && self.has_embassy(actor, opponent);

            if !at_war && !embassy {
                let capital = self
                    .cities
                    .iter()
                    .find(|city| city.owner == opponent && city.has_building(Building::PALACE))
                    .or_else(|| self.cities.iter().find(|city| city.owner == opponent));
                if let Some(capital) = capital {
                    let cost = self.espionage_cost(
                        actor,
                        opponent,
                        capital,
                        EspionageMission::EstablishEmbassy,
                        EspionageRisk::Immediate,
                    );
                    if self.players[actor].gold >= cost.saturating_add(100)
                        && self.rand_below(8) == 0
                    {
                        self.perform_espionage_for(
                            actor,
                            opponent,
                            EspionageMission::EstablishEmbassy,
                            None,
                            EspionageRisk::Immediate,
                        );
                        continue;
                    }
                }
            }

            if !at_war
                && embassy
                && !spy
                && !failed_plant
                && self.has_tech(actor, Tech::ESPIONAGE)
                && self.has_active_intelligence_agency(actor)
            {
                let capital = self
                    .cities
                    .iter()
                    .find(|city| city.owner == opponent && city.has_building(Building::PALACE))
                    .or_else(|| self.cities.iter().find(|city| city.owner == opponent));
                let cost = capital.map_or(60, |city| {
                    self.espionage_cost(
                        actor,
                        opponent,
                        city,
                        EspionageMission::PlantSpy,
                        EspionageRisk::Immediate,
                    )
                });
                if self.players[actor].gold >= cost.saturating_add(100) && self.rand_below(8) == 0 {
                    self.perform_espionage_for(
                        actor,
                        opponent,
                        EspionageMission::PlantSpy,
                        None,
                        EspionageRisk::Immediate,
                    );
                    continue;
                }
            }

            if !spy
                || !self.has_tech(actor, Tech::ESPIONAGE)
                || !self.has_active_intelligence_agency(actor)
                || self.players[actor].gold < 150
                || self.rand_below(4) != 0
            {
                continue;
            }
            let mut missions = Vec::new();
            if Tech::all().any(|tech| {
                tech.is_researchable_advance()
                    && self.has_tech(opponent, tech)
                    && !self.has_tech(actor, tech)
            }) {
                missions.push((EspionageMission::StealTechnology, None));
            }
            if self
                .units
                .iter()
                .any(|unit| unit.owner == opponent && unit.kind.is_military())
            {
                missions.push((EspionageMission::StealMilitaryPlans, None));
            }
            if self
                .tiles
                .iter()
                .any(|tile| tile.known_by[opponent] && !tile.known_by[actor])
            {
                missions.push((EspionageMission::StealWorldMap, None));
            }
            let target_city = self
                .cities
                .iter()
                .filter(|city| city.owner == opponent)
                .max_by_key(|city| (city.shields, city.size));
            if let Some(city) = target_city {
                if city.shields > 0 {
                    missions.push((EspionageMission::SabotageProduction, Some(city.id)));
                }
                if self.players[opponent].government != Government::DEMOCRACY {
                    missions.push((EspionageMission::InitiatePropaganda, Some(city.id)));
                }
            }
            let reverse = usize::from(opponent > actor);
            if self
                .diplomacy
                .relations
                .get(&relation_key)
                .is_some_and(|relation| relation.spy[reverse].is_some())
            {
                missions.push((EspionageMission::ExposeEnemySpy, None));
            }
            if !missions.is_empty() {
                let (mission, city) = missions[self.rand_below(missions.len() as i32) as usize];
                self.perform_espionage_for(
                    actor,
                    opponent,
                    mission,
                    city,
                    EspionageRisk::Immediate,
                );
            }
        }
    }

    pub(crate) fn perform_espionage(
        &mut self,
        opponent: usize,
        mission: EspionageMission,
        city_id: Option<CityId>,
        risk: EspionageRisk,
    ) -> bool {
        self.perform_espionage_for(self.actor(), opponent, mission, city_id, risk)
    }

    fn perform_espionage_for(
        &mut self,
        actor: usize,
        opponent: usize,
        mission: EspionageMission,
        city_id: Option<CityId>,
        risk: EspionageRisk,
    ) -> bool {
        let fail = |game: &mut Self, message: &str| {
            game.add_espionage_event(actor, opponent, message.to_owned());
            false
        };
        if actor >= self.players.len()
            || actor == BARBARIANS
            || opponent >= self.players.len()
            || opponent == actor
            || opponent == BARBARIANS
            || !self.player_alive(opponent)
            || !self.player_alive(actor)
            || !self.has_tech(actor, Tech::WRITING)
        {
            return fail(self, "That espionage action is not available.");
        }
        let Some(pact) = self.contacted_pact(actor, opponent) else {
            return fail(
                self,
                "You must meet a civilization before taking diplomatic action.",
            );
        };
        let at_war = pact == Pact::War;
        let direction = usize::from(actor > opponent);
        let relation_key = Self::relation_key(actor, opponent);
        // Conquests embassies close during war and become available again at
        // peace; keep the stored asset so a peace treaty reopens it.
        let embassy = !at_war && self.has_embassy(actor, opponent);
        let spy = self
            .diplomacy
            .relations
            .get(&relation_key)
            .and_then(|relation| relation.spy[direction]);
        let target = city_id.and_then(|id| self.cities.iter().find(|city| city.id == id));
        if mission.needs_city() && target.is_none_or(|city| city.owner != opponent) {
            return fail(self, "Select a city belonging to the chosen civilization.");
        }

        if mission == EspionageMission::EstablishEmbassy {
            if at_war || embassy {
                return fail(
                    self,
                    "An embassy can only be established with a contacted civilization at peace.",
                );
            }
            let capital = self
                .cities
                .iter()
                .find(|city| city.owner == opponent && city.has_building(Building::PALACE))
                .or_else(|| self.cities.iter().find(|city| city.owner == opponent))
                .cloned();
            let cost = self.espionage_price(actor, opponent, mission, None, risk);
            if !self.spend_espionage_gold(actor, cost) {
                return fail(self, "Your treasury cannot cover the embassy cost.");
            }
            self.diplomacy
                .relations
                .entry(relation_key)
                .or_default()
                .embassy[direction] = true;
            self.add_espionage_event(
                actor,
                opponent,
                format!(
                    "{} embassy established for {cost} gold.",
                    self.players[opponent].name
                ),
            );
            if let Some(capital) = capital.as_ref() {
                self.report_city_intelligence(actor, capital, None);
            }
            return true;
        }

        if mission == EspionageMission::PlantSpy {
            if !self.has_tech(actor, Tech::ESPIONAGE)
                || !self.has_active_intelligence_agency(actor)
                || !embassy
                || at_war
                || spy.is_some()
            {
                return fail(
                    self,
                    "Planting a Spy requires an embassy, Espionage, an Intelligence Agency, peace, and no existing Spy in that civilization.",
                );
            }
            if self
                .diplomacy
                .relations
                .get(&relation_key)
                .and_then(|relation| relation.failed_spy_plant_turn[direction])
                .is_some()
            {
                return fail(
                    self,
                    "A failed planting attempt is still being investigated.",
                );
            }
            let cost = self.espionage_price(actor, opponent, mission, None, risk);
            if !self.spend_espionage_gold(actor, cost) {
                return fail(self, "Your treasury cannot cover the Spy planting cost.");
            }
            let veteran = matches!(
                self.players[actor].government,
                Government::COMMUNISM | Government::FASCISM
            );
            let success = self.rand_below(100) < if veteran { 60 } else { 50 };
            let relation = self.diplomacy.relations.entry(relation_key).or_default();
            if success {
                relation.spy[direction] = Some(SpyAsset { veteran });
                relation.failed_spy_plant_turn[direction] = None;
                self.add_espionage_event(
                    actor,
                    opponent,
                    format!(
                        "A Spy was planted in {} for {cost} gold.",
                        self.players[opponent].name
                    ),
                );
            } else {
                relation.spy[direction] = None;
                relation.failed_spy_plant_turn[direction] = Some(self.turn);
                self.record_espionage_discovery(opponent, actor);
                self.add_espionage_event(
                    actor,
                    opponent,
                    format!(
                        "The attempt to plant a Spy in {} failed; the operation was discovered.",
                        self.players[opponent].name
                    ),
                );
            }
            return true;
        }

        let requires_espionage = !matches!(
            mission,
            EspionageMission::EstablishEmbassy | EspionageMission::InvestigateCity
        );
        if requires_espionage && !self.espionage_unlocked(actor) {
            return fail(
                self,
                "This mission requires Espionage and an Intelligence Agency.",
            );
        }
        if mission == EspionageMission::InvestigateCity {
            if !embassy || at_war {
                return fail(
                    self,
                    "Investigating a city requires an open embassy and peace.",
                );
            }
        } else if matches!(
            mission,
            EspionageMission::StealTechnology
                | EspionageMission::StealWorldMap
                | EspionageMission::StealMilitaryPlans
                | EspionageMission::SabotageProduction
        ) {
            if !embassy && spy.is_none() {
                return fail(self, "This mission requires an embassy or a planted Spy.");
            }
        } else if spy.is_none() {
            return fail(self, "This mission requires a planted Spy.");
        }

        let city = target.cloned();
        let cost = self.espionage_price(actor, opponent, mission, city_id, risk);
        if !self.spend_espionage_gold(actor, cost) {
            return fail(self, "Your treasury cannot cover that mission.");
        }

        if mission == EspionageMission::InvestigateCity {
            let city = city.unwrap();
            self.report_city_intelligence(actor, &city, Some(cost));
            return true;
        }

        if mission == EspionageMission::InitiatePropaganda {
            let city_id = city.as_ref().unwrap().id;
            return self.execute_propaganda(
                opponent,
                actor,
                city_id,
                cost,
                spy.is_some_and(|asset| asset.veteran),
            );
        }

        let escape_chance =
            risk.escape_chance(spy.is_some(), spy.is_some_and(|asset| asset.veteran));
        let escaped = self.rand_below(100) < escape_chance;
        let succeeded = escaped && self.rand_below(100) < 80;
        if !escaped {
            self.diplomacy
                .relations
                .entry(relation_key)
                .or_default()
                .spy[direction] = None;
            self.record_espionage_discovery(opponent, actor);
            let loss = if spy.is_some() {
                "Your Spy was lost."
            } else {
                "No Spy was lost."
            };
            self.add_espionage_event(
                actor,
                opponent,
                format!(
                    "The {} mission was discovered in {}. {loss}",
                    mission.name(),
                    self.players[opponent].name
                ),
            );
            return true;
        }
        if !succeeded {
            self.add_espionage_event(
                actor,
                opponent,
                format!(
                    "The {} mission failed in {} without discovery.",
                    mission.name(),
                    self.players[opponent].name
                ),
            );
            return true;
        }

        match mission {
            EspionageMission::StealTechnology => {
                let eligible: Vec<_> = Tech::all()
                    .filter(|&tech| {
                        tech.is_researchable_advance()
                            && self.has_tech(opponent, tech)
                            && !self.has_tech(actor, tech)
                    })
                    .collect();
                if eligible.is_empty() {
                    self.add_espionage_event(
                        actor,
                        opponent,
                        "The intelligence mission found no available technology to steal."
                            .to_owned(),
                    );
                    return true;
                }
                let tech = eligible[self.rand_below(eligible.len() as i32) as usize];
                self.discover_with_source(
                    actor,
                    tech,
                    research_observation::TechnologySource::Espionage,
                    Some(opponent),
                );
                self.add_espionage_event(
                    actor,
                    opponent,
                    format!(
                        "Espionage acquired {} from {} for {cost} gold.",
                        tech.name(),
                        self.players[opponent].name
                    ),
                );
            }
            EspionageMission::StealWorldMap => {
                self.transfer_treaty_map(opponent, actor, TreatyMap::World);
                self.refresh_visibility();
                self.add_espionage_event(
                    actor,
                    opponent,
                    format!(
                        "Your Spy stole {}'s world map for {cost} gold.",
                        self.players[opponent].name
                    ),
                );
            }
            EspionageMission::StealMilitaryPlans => {
                self.diplomacy
                    .relations
                    .entry(relation_key)
                    .or_default()
                    .military_plans_until[direction] = self.turn.saturating_add(1);
                self.add_espionage_event(actor, opponent, format!("Your Spy stole {}'s military plans. Enemy unit locations are available for this turn.", self.players[opponent].name));
            }
            EspionageMission::SabotageProduction => {
                let target = city.unwrap();
                let Some(index) = self
                    .cities
                    .iter()
                    .position(|candidate| candidate.id == target.id)
                else {
                    return false;
                };
                self.cities[index].shields = 0;
                self.add_espionage_event(
                    actor,
                    opponent,
                    format!(
                        "Your Spy sabotaged production in {} for {cost} gold.",
                        target.name
                    ),
                );
            }
            EspionageMission::ExposeEnemySpy => {
                let reverse = usize::from(opponent > actor);
                if let Some(relation) = self.diplomacy.relations.get_mut(&relation_key) {
                    if relation.spy[reverse].is_some() {
                        relation.spy[reverse] = None;
                        self.add_espionage_event(
                            actor,
                            opponent,
                            format!(
                                "Your counterespionage operation exposed {}'s Spy.",
                                self.players[opponent].name
                            ),
                        );
                    } else {
                        self.add_espionage_event(
                            actor,
                            opponent,
                            "The counterespionage operation found no enemy Spy.".to_owned(),
                        );
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn execute_propaganda(
        &mut self,
        opponent: usize,
        actor: usize,
        city_id: CityId,
        cost: i32,
        veteran: bool,
    ) -> bool {
        let Some(index) = self
            .cities
            .iter()
            .position(|city| city.id == city_id && city.owner == opponent)
        else {
            return false;
        };
        let city = self.cities[index].clone();
        if self.players[opponent].government == Government::DEMOCRACY {
            self.add_espionage_event(
                actor,
                opponent,
                format!(
                    "Propaganda cannot persuade citizens of democratic {}.",
                    city.name
                ),
            );
            return true;
        }
        let culture_modifier = propaganda_culture_modifier(
            self.civilization_culture(actor),
            self.civilization_culture(opponent),
        );
        let government_modifier = propaganda_government_modifier(
            self.players[opponent].government,
            self.players[actor].government,
        );
        let garrison = self
            .units
            .iter()
            .filter(|unit| {
                unit.owner == opponent
                    && unit.x == city.x
                    && unit.y == city.y
                    && unit.kind.is_military()
            })
            .count() as i32;
        let modifier = government_modifier + culture_modifier + if veteran { 10 } else { 0 }
            - 5 * garrison
            - if city.has_building(Building::COURTHOUSE) {
                20
            } else {
                0
            }
            - if city.has_building(Building::PALACE) {
                40
            } else {
                0
            };
        let human_nationals = city
            .foreign_citizens
            .iter()
            .find(|(nation, _)| *nation == actor)
            .map_or(0, |(_, count)| *count);
        let influenced = (0..city.size)
            .filter(|citizen| {
                let nationality_bonus = if *citizen < human_nationals { 20 } else { 0 };
                self.rand_below(100) < (modifier + nationality_bonus).clamp(0, 100)
            })
            .count() as i32;
        if influenced * 4 >= city.size * 3 {
            self.transfer_city_because(index, actor, lifecycle::TransferReason::Propaganda);
            self.add_espionage_event(
                actor,
                opponent,
                format!(
                    "Propaganda succeeded. {} joined your civilization for {cost} gold.",
                    city.name
                ),
            );
        } else {
            let index = self
                .cities
                .iter()
                .position(|candidate| candidate.id == city_id)
                .unwrap();
            self.cities[index].confused_citizens =
                self.cities[index].confused_citizens.max(influenced);
            self.add_espionage_event(actor, opponent, format!("Propaganda failed to turn {}. {influenced} citizen(s) are confused for the coming turn.", city.name));
        }
        true
    }

    fn report_city_intelligence(&mut self, actor: usize, city: &City, cost: Option<i32>) {
        let garrison = self
            .units
            .iter()
            .filter(|unit| unit.owner == city.owner && unit.x == city.x && unit.y == city.y)
            .count();
        let buildings = city
            .buildings
            .iter()
            .map(|building| building.data().name)
            .collect::<Vec<_>>()
            .join(", ");
        let cost = cost.map_or_else(String::new, |gold| format!(" Cost: {gold} gold."));
        if self.is_viewer(actor) {
            self.add_event(format!(
                "Intelligence report: {} (size {}) produces {}; {} shield(s) invested; {garrison} unit(s); buildings: {}.{cost}",
                city.name, city.size, city.production.name(), city.build_progress(), if buildings.is_empty() { "none" } else { &buildings }
            ));
        }
    }

    fn add_espionage_event(&mut self, actor: usize, _opponent: usize, message: String) {
        if self.is_viewer(actor) {
            self.add_event(message);
        }
    }

    fn record_espionage_discovery(&mut self, victim: usize, offender: usize) {
        self.record_provocation(victim, offender);
        let caught = &mut self.diplomacy.weariness.caught_spies;
        *caught.entry((victim, offender)).or_default() += 1;
        self.record_diplomatic_incident(
            offender,
            Some(victim),
            super::DiplomaticIncident::Snooping,
            false,
        );
        if self.is_viewer(victim) && !self.is_viewer(offender) {
            self.add_event(format!(
                "Espionage alert: {} was caught conducting a covert operation.",
                self.players[offender].name
            ));
        }
    }

    fn spend_espionage_gold(&mut self, owner: usize, cost: i32) -> bool {
        if cost < 0 || self.players[owner].gold < cost {
            return false;
        }
        self.players[owner].gold -= cost;
        true
    }

    fn espionage_cost(
        &self,
        actor: usize,
        opponent: usize,
        city: &City,
        mission: EspionageMission,
        risk: EspionageRisk,
    ) -> i32 {
        let distance = self
            .cities
            .iter()
            .filter(|own| own.owner == actor)
            .map(|own| self.map_distance(own.x, own.y, city.x, city.y))
            .min()
            .unwrap_or(0) as i64;
        let level = if city.size <= 6 {
            1
        } else if city.size <= 12 {
            2
        } else {
            3
        };
        let pop = i64::from(city.size);
        let base = match mission {
            EspionageMission::EstablishEmbassy => 20,
            EspionageMission::InvestigateCity => 10,
            EspionageMission::StealTechnology => 10,
            EspionageMission::PlantSpy => 60,
            EspionageMission::StealWorldMap => 1,
            EspionageMission::StealMilitaryPlans => 10,
            EspionageMission::SabotageProduction => 10,
            EspionageMission::InitiatePropaganda => 100,
            EspionageMission::ExposeEnemySpy => 80,
        };
        let scale = (distance * i64::from(level)).saturating_add(base);
        let factor = match mission {
            EspionageMission::EstablishEmbassy => scale.saturating_add(pop),
            EspionageMission::InvestigateCity => distance * i64::from(level) + base * pop,
            EspionageMission::StealTechnology => {
                distance * i64::from(level)
                    + base
                        * self.players[opponent].known.len() as i64
                        * STANDARD_ESPIONAGE_TECH_RATE
                        / 100
            }
            EspionageMission::PlantSpy | EspionageMission::ExposeEnemySpy => scale,
            EspionageMission::StealWorldMap => {
                distance * i64::from(level)
                    + base * ((self.map_wrap.width() + self.map_wrap.height()) / 2) as i64
            }
            EspionageMission::StealMilitaryPlans => {
                distance * i64::from(level)
                    + base
                        * self
                            .units
                            .iter()
                            .filter(|unit| unit.owner == opponent)
                            .count() as i64
            }
            EspionageMission::SabotageProduction => {
                distance * i64::from(level) + base * i64::from(city.shields.max(0))
            }
            EspionageMission::InitiatePropaganda => {
                let own_culture = i128::from(self.civilization_culture(actor).max(1));
                let rival_culture = i128::from(self.civilization_culture(opponent).max(0));
                // The price follows what the city holds, not just its size, so a
                // small wonder city is not a bargain. Wonders count double.
                let holdings: i64 =
                    city.buildings
                        .iter()
                        .filter(|building| {
                            !matches!(building.data().genus, crate::rules::Genus::Special)
                                && **building != Building::PALACE
                        })
                        .map(|building| {
                            let data = building.data();
                            let weight = match data.genus {
                                crate::rules::Genus::SmallWonder
                                | crate::rules::Genus::GreatWonder => 2,
                                _ => 1,
                            };
                            i64::from(data.cost.max(0)) * weight
                        })
                        .sum();
                distance * i64::from(level)
                    + ((i128::from(base * pop + holdings) * (own_culture + rival_culture)
                        / own_culture)
                        .min(i128::from(i64::MAX)) as i64)
            }
        };
        let (num, den) = risk.cost_multiplier();
        ((factor.saturating_mul(num) / den).clamp(1, i64::from(i32::MAX))) as i32
    }
}

#[cfg(test)]
fn espionage_test_game() -> Simulation {
    espionage_test_game_with_map(crate::test_support::seeded_map())
}

fn espionage_test_game_with_map(map: crate::world::GeneratedMap) -> Simulation {
    let mut game = Simulation::new(map);
    game.units.clear();
    game.cities.clear();
    game.create_city(HUMAN, 5, 5);
    game.create_city(1, 20, 20);
    let writing = Tech::all().find(|tech| tech.name() == "Writing").unwrap();
    game.players[HUMAN].known.extend([writing, Tech::ESPIONAGE]);
    game.players[1].known.extend([writing, Tech::ESPIONAGE]);
    game.players[HUMAN].gold = 20_000;
    game.players[1].gold = 20_000;
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.cities
        .iter_mut()
        .filter(|city| matches!(city.owner, HUMAN | 1))
        .for_each(|city| city.buildings.push(Building::INTELLIGENCE_AGENCY));
    game.make_diplomatic_contact(HUMAN, 1);
    game.diplomacy
        .relations
        .get_mut(&Simulation::relation_key(HUMAN, 1))
        .unwrap()
        .pact = Pact::Peace;
    game
}

impl Simulation {
    /// A player able to run any mission against the first rival.
    #[doc(hidden)]
    pub fn espionage_ready_game(map: crate::world::GeneratedMap, embassy: bool, spy: bool) -> Self {
        let mut game = espionage_test_game_with_map(map);
        game.players[HUMAN].gold = 1_000_000;
        let relation = game
            .diplomacy
            .relations
            .entry(Self::relation_key(HUMAN, 1))
            .or_default();
        relation.embassy[0] = embassy;
        relation.spy[0] = spy.then_some(SpyAsset { veteran: false });
        game
    }
}

fn propaganda_government_modifier(attacker: Government, defender: Government) -> i32 {
    let row = match attacker {
        Government::DESPOTISM => [15, 0, -10, -15, -20, -30, 0, 0],
        Government::MONARCHY => [20, 15, 0, -5, -10, -25, 0, 0],
        Government::COMMUNISM => [25, 20, 5, 0, -10, -20, 0, 0],
        Government::REPUBLIC => [30, 25, 10, 8, 0, -5, 0, 0],
        Government::DEMOCRACY => [35, 30, 20, 10, 5, 0, 0, 0],
        Government::FASCISM => [0, 0, -5, -20, -10, -10, 0, 0],
        Government::FEUDALISM => [0, 15, 0, -10, -10, -20, -25, 0],
        _ => return 0,
    };
    row.get(defender.index()).copied().unwrap_or(0)
}

fn propaganda_culture_modifier(attacker_culture: i64, defender_culture: i64) -> i32 {
    let attacker = i128::from(attacker_culture.max(0));
    let defender = i128::from(defender_culture.max(0));
    if attacker == 0 {
        3
    } else if defender == 0 || attacker >= defender * 3 {
        30
    } else if attacker >= defender * 2 {
        25
    } else if attacker >= defender {
        20
    } else if attacker * 4 >= defender * 3 {
        10
    } else if attacker * 2 >= defender {
        5
    } else {
        3
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod shield_tests {
    use super::*;

    #[test]
    fn the_espionage_shield_marks_our_agency_and_capitals_we_can_reach() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.cities.clear();
        sim.create_city(HUMAN, 20, 24);
        sim.create_city(1, 40, 24);
        let shields = |sim: &Simulation| {
            sim.cities
                .iter()
                .map(|city| sim.shows_espionage_shield(city))
                .collect::<Vec<_>>()
        };
        assert_eq!(shields(&sim), [false, false]);

        sim.cities[0].buildings.push(Building::INTELLIGENCE_AGENCY);
        assert_eq!(shields(&sim), [true, false]);

        let key = Simulation::relation_key(HUMAN, 1);
        sim.diplomacy.relations.entry(key).or_default().embassy[0] = true;
        assert!(sim.cities[1].has_building(Building::PALACE));
        assert_eq!(shields(&sim), [true, true]);
    }
}
