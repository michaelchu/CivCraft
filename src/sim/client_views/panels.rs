//! Campaign status, government, research, and dialog projections.

use super::*;

impl Simulation {
    pub(crate) fn campaign_notifications_view(&self) -> &[super::notifications::Notification] {
        &self.notifications
    }

    #[cfg(test)]
    pub(crate) fn unread_notifications_view(&self) -> usize {
        self.notifications
            .iter()
            .filter(|notification| !notification.read)
            .count()
    }

    pub(crate) fn campaign_messages_view(&self) -> Vec<String> {
        self.notifications
            .iter()
            .map(|item| item.text.clone())
            .collect()
    }

    pub(crate) fn music_cue_view(&self, owner: usize) -> Option<MusicCueView> {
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

    pub(crate) fn game_over_view(&self) -> Option<GameOverView> {
        let message = self.game_over.clone()?;
        let standings = self
            .score_standings()
            .into_iter()
            .map(|(owner, score)| ScoreStandingView {
                name: self.players[owner].name.clone(),
                score,
            })
            .collect();
        Some(GameOverView { message, standings })
    }

    pub(crate) fn player_team_palette_view(&self, owner: usize) -> Option<u8> {
        crate::map_palette::resolve_team_palette_indices(
            self.players
                .iter()
                .map(|player| player.civilization_id.as_deref()),
        )
        .get(owner)
        .copied()
        .flatten()
    }

    pub(crate) fn initial_client_focus_view(&self) -> (Option<u32>, Option<(i32, i32)>) {
        let focus = self
            .units_owned_by(HUMAN)
            .find(|unit| unit.kind == UnitKind::Settler)
            .or_else(|| self.units_owned_by(HUMAN).next());
        let selected_unit = focus.map(|unit| unit.id);
        let position = focus.map(|unit| (unit.x, unit.y)).or_else(|| {
            self.cities_owned_by(HUMAN)
                .next()
                .map(|city| (city.x, city.y))
        });
        (selected_unit, position)
    }

    pub(crate) fn spaceship_assembly_view(&self, owner: usize) -> SpaceshipAssemblyView {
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
                        let shields = self.city_forecast(city).shield_surplus();
                        (city.name.clone(), self.production_turns(city, shields))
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
            .filter(|rival| owner == HUMAN && (rival.embassy || rival.spy))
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
                    complete: self.spaceships[side].parts_built(),
                    in_progress: crate::sim::spaceship::SPACE_PART_PROJECTS
                        .iter()
                        .enumerate()
                        .filter(|(part, project)| {
                            self.spaceships[side].built[*part] == 0 && building(project)
                        })
                        .count(),
                }
            })
            .collect();
        SpaceshipAssemblyView { parts, race }
    }

    pub(crate) fn government_view(&self, owner: usize) -> Option<GovernmentView> {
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

    pub(crate) fn top_bar_view(&self, owner: usize) -> Option<TopBarView> {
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
            research_turns: {
                let rate = self.research_rate_view(owner);
                let missing = (self.target_cost(owner, research) - player.research).max(0);
                (rate > 0).then(|| ((missing + rate - 1) / rate).max(1))
            },
        })
    }

    pub(crate) fn research_progress_view(&self, owner: usize) -> Option<ResearchProgressView> {
        let player = self.players.get(owner)?;
        Some(ResearchProgressView {
            goal: player.research_goal,
            researching: player.researching,
            points: player.research,
            target_cost: self.target_cost(owner, player.researching),
        })
    }

    /// Bulbs the civilization's cities currently add each turn.
    pub(crate) fn research_rate_view(&self, owner: usize) -> i32 {
        self.cities_owned_by(owner)
            .map(|city| self.city_forecast(city).science)
            .sum()
    }

    /// Units this advance gives the owner's civilization, by display name.
    pub(crate) fn civilization_unit_unlocks_view(
        &self,
        owner: usize,
        tech: Tech,
    ) -> Vec<&'static str> {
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

    pub(crate) fn technology_research_view(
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
