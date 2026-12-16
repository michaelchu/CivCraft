//! Campaign status, government, research, and dialog projections.

use super::super::{Simulation, Unit, UnitId, unit_rules};
use super::{Building, Government, Production, Tech, TechEra, UnitKind};

/// Research project and goal of a single player.
pub struct ResearchProgressView {
    pub goal: Tech,
    pub researching: Tech,
}

/// Advances known by a civilization and by each living rival it has met, for
/// the Science Advisor's comparison.
pub struct ScienceStandingView {
    pub known: usize,
    pub rivals: Vec<usize>,
}

/// Simulation facts the research screen needs for one technology.
pub struct TechnologyResearchView {
    pub known: bool,
    pub available: bool,
    pub target_cost: i32,
}

/// Display-ready turn, economy and control state for the HUD.
pub struct TopBarView {
    pub year: i32,
    pub gold: i32,
    pub government_name: &'static str,
    pub research_name: &'static str,
    pub spaceship_status: Option<String>,
    pub civ_name: String,
    /// Science, tax and luxury percentages in force.
    pub rates: [i32; 3],
    pub gold_per_turn: i32,
    /// `None` while no city produces any research.
    pub research_turns: Option<i32>,
}

pub struct GovernmentView {
    pub era: usize,
    pub options: Vec<GovernmentOptionView>,
    /// Science, tax and luxury percentages as shown; anarchy forces all to luxury.
    pub rates: [i32; 3],
    /// The government's maximum share for any one rate.
    pub max_rate: i32,
    /// True during anarchy, when the rates cannot be changed.
    pub rates_locked: bool,
    pub can_revolt: bool,
    /// The anarchy is over and the player has to pick a government.
    pub choice_due: bool,
    pub can_mobilize: bool,
    pub mobilized: bool,
}

pub struct GovernmentOptionView {
    pub government: Government,
    pub name: &'static str,
    pub enabled: bool,
}

pub struct SpaceshipAssemblyView {
    /// The ten Civ III components: modules, components, then structural.
    pub parts: Vec<SpaceshipPartView>,
    /// This side first, then each rival it has an embassy or a spy with.
    pub race: Vec<SpaceRaceRowView>,
}

pub struct SpaceshipPartView {
    pub name: &'static str,
    pub built: bool,
    /// The advance still to be researched before it can be built.
    pub needs: Option<&'static str>,
    /// The city building it and how many turns are left, if any are known.
    pub building: Option<(String, Option<i32>)>,
}

pub struct SpaceRaceRowView {
    pub name: String,
    pub complete: usize,
    pub in_progress: usize,
}

pub struct MusicCueView {
    pub era: TechEra,
    pub culture_group: i32,
}

impl Simulation {
    pub fn campaign_notifications_view(&self) -> &[super::notifications::Notification] {
        &self.notifications
    }

    #[cfg(test)]
    pub(crate) fn unread_notifications_view(&self) -> usize {
        self.notifications
            .iter()
            .filter(|notification| !notification.read)
            .count()
    }

    pub fn music_cue_view(&self, owner: usize) -> Option<MusicCueView> {
        let player = self.players.get(owner)?;
        let culture_group = player
            .civilization_id
            .as_deref()
            .and_then(crate::rules::civilizations::by_id)
            .map(|civilization| civilization.culture_group_index)
            .unwrap_or(1);
        Some(MusicCueView {
            era: self.research_era(owner),
            culture_group,
        })
    }

    /// The age of the civilization whose Airfield or Outpost stands on (x, y).
    pub fn structure_era(&self, x: i32, y: i32) -> Option<crate::rules::TechEra> {
        self.structure_owner(x, y)
            .map(|owner| self.research_era(owner))
    }

    pub fn player_team_palette_view(&self, owner: usize) -> Option<u8> {
        crate::map_palette::resolve_team_palette_indices(
            self.players
                .iter()
                .map(|player| player.civilization_id.as_deref()),
        )
        .get(owner)
        .copied()
        .flatten()
    }

    pub fn initial_client_focus_view(&self) -> (Option<UnitId>, Option<(i32, i32)>) {
        let focus = self
            .units_owned_by(self.viewer())
            .find(|unit| unit.kind == UnitKind::Settler)
            .or_else(|| self.units_owned_by(self.viewer()).next());
        let selected_unit = focus.map(Unit::unit_id);
        let position = focus.map(|unit| (unit.x, unit.y)).or_else(|| {
            self.cities_owned_by(self.viewer())
                .next()
                .map(|city| (city.x, city.y))
        });
        (selected_unit, position)
    }

    pub fn spaceship_assembly_view(&self, owner: usize) -> SpaceshipAssemblyView {
        let parts = self
            .spaceship_parts(owner)
            .into_iter()
            .enumerate()
            .map(|(part, (name, built))| {
                let project = crate::sim::spaceship::SPACE_PART_PROJECTS[part].0;
                let needs = project
                    .data()
                    .requirements
                    .iter()
                    .find_map(|&(requirement, _)| match requirement {
                        crate::rules::Requirement::Tech(id)
                            if !built && !self.has_tech(owner, Tech(id)) =>
                        {
                            Some(Tech(id).name())
                        }
                        _ => None,
                    });
                let building = self
                    .cities_owned_by(owner)
                    .filter(|city| !built && city.production == Production::Building(project))
                    .map(|city| {
                        let forecast = self.city_forecast(city);
                        (city.name.clone(), self.production_turns(city, &forecast))
                    })
                    .min_by_key(|(_, turns)| turns.unwrap_or(i32::MAX));
                SpaceshipPartView {
                    name: name.strip_prefix("SS ").unwrap_or(name),
                    built,
                    needs,
                    building,
                }
            })
            .collect();
        let known = self
            .espionage_rivals_view()
            .into_iter()
            .filter(|rival| self.is_viewer(owner) && (rival.embassy || rival.spy))
            .map(|rival| rival.owner);
        let race = std::iter::once(owner)
            .chain(known)
            .map(|side| {
                let building = |(project, _): &(Building, usize)| {
                    self.cities_owned_by(side)
                        .any(|city| city.production == Production::Building(*project))
                };
                SpaceRaceRowView {
                    name: self.players[side].name.clone(),
                    complete: self.space_race.ship(side).parts_built(),
                    in_progress: crate::sim::spaceship::SPACE_PART_PROJECTS
                        .iter()
                        .enumerate()
                        .filter(|(part, project)| {
                            self.space_race.ship(side).built[*part] == 0 && building(project)
                        })
                        .count(),
                }
            })
            .collect();
        SpaceshipAssemblyView { parts, race }
    }

    pub fn government_view(&self, owner: usize) -> Option<GovernmentView> {
        let player = self.players.get(owner)?;
        let options = Government::targets()
            .iter()
            .copied()
            .map(|government| GovernmentOptionView {
                government,
                name: government.name(),
                enabled: self.can_change_government(owner, government),
            })
            .collect();
        let in_anarchy = player.government == Government::during_revolution();
        Some(GovernmentView {
            era: self.research_era(owner).index(),
            rates: if in_anarchy {
                [0, 0, 100]
            } else {
                player.rates
            },
            max_rate: player.government.max_rate(),
            rates_locked: in_anarchy,
            can_revolt: self.can_revolt(owner),
            choice_due: self.government_choice_due(owner),
            options,
            can_mobilize: self.can_mobilize(owner),
            mobilized: player.mobilized,
        })
    }

    pub fn top_bar_view(&self, owner: usize) -> Option<TopBarView> {
        let player = self.players.get(owner)?;
        let research = player.researching;
        Some(TopBarView {
            year: self.year,
            gold: player.gold,
            government_name: player.government.name(),
            research_name: research.name(),
            spaceship_status: self.spaceship_status(owner),
            civ_name: player.name.clone(),
            rates: if player.government == Government::during_revolution() {
                [0, 0, 100]
            } else {
                player.rates
            },
            gold_per_turn: {
                let domestic = self.domestic_view(owner);
                domestic.city_income + domestic.interest
                    - domestic.maintenance
                    - domestic.unit_costs
            },
            research_turns: self.research_turns_left(
                owner,
                research,
                self.research_rate_view(owner),
            ),
        })
    }

    pub fn research_progress_view(&self, owner: usize) -> Option<ResearchProgressView> {
        let player = self.players.get(owner)?;
        Some(ResearchProgressView {
            goal: player.research_goal,
            researching: player.researching,
        })
    }

    /// Researchable advances known by `owner` and by each living rival it has
    /// met (barbarians aside).
    pub fn science_standing_view(&self, owner: usize) -> Option<ScienceStandingView> {
        let known = |player: usize| {
            self.players[player]
                .known
                .iter()
                .filter(|tech| tech.is_researchable_advance())
                .count()
        };
        self.players.get(owner)?;
        let rivals = (0..self.players.len())
            .filter(|&other| {
                other != owner
                    && other != super::super::BARBARIANS
                    && self.player_alive(other)
                    && self.contacted_pact(owner, other).is_some()
            })
            .map(known)
            .collect();
        Some(ScienceStandingView {
            known: known(owner),
            rivals,
        })
    }

    /// Bulbs the civilization's cities currently add each turn.
    pub fn research_rate_view(&self, owner: usize) -> i32 {
        let science = self
            .cities_owned_by(owner)
            .map(|city| self.city_forecast(city).science)
            .sum();
        self.with_age_of_science(owner, science)
    }

    /// Units this advance gives the owner's civilization, by display name.
    pub fn civilization_unit_unlocks_view(&self, owner: usize, tech: Tech) -> Vec<&'static str> {
        let Some(civilization) = self
            .players
            .get(owner)
            .and_then(|player| player.civilization_id.as_deref())
        else {
            return Vec::new();
        };
        UnitKind::all()
            .filter(|kind| !kind.has_no_build() && kind.required_tech() == Some(tech))
            .filter(|kind| {
                kind.conquests_id()
                    .and_then(unit_rules::get)
                    .is_some_and(|rule| rule.available_to(civilization))
            })
            .map(UnitKind::name)
            .collect()
    }

    pub fn technology_research_view(
        &self,
        owner: usize,
        tech: Tech,
    ) -> Option<TechnologyResearchView> {
        self.players.get(owner)?;
        Some(TechnologyResearchView {
            known: self.has_tech(owner, tech),
            available: self.tech_available(owner, tech),
            target_cost: self.target_cost(owner, tech),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::diplomacy::war_planning_game;

    #[test]
    fn science_standing_counts_advances_of_us_and_of_rivals_met() {
        let mut game = war_planning_game();
        game.make_diplomatic_contact(HUMAN, 1);
        let met = game.foreign_view(HUMAN).leaders.len() - 1;
        let before = game.science_standing_view(HUMAN).unwrap();
        assert_eq!(before.rivals.len(), met);
        let ours = |game: &Simulation| {
            game.players[HUMAN]
                .known
                .iter()
                .filter(|tech| tech.is_researchable_advance())
                .count()
        };
        assert_eq!(before.known, ours(&game));
        // Rival 1 comes first; learning an advance shows in its count.
        let new = Tech::all()
            .find(|&tech| tech.is_researchable_advance() && !game.players[1].known.contains(&tech))
            .unwrap();
        game.players[1].known.push(new);
        let after = game.science_standing_view(HUMAN).unwrap();
        assert_eq!(after.rivals[0], before.rivals[0] + 1);
        assert!(game.science_standing_view(99).is_none());
    }
}
