//! Fixtures for popups, advisor screens and campaign events.

use super::{Building, HUMAN, Production, ReviewFixture, Tech};

impl ReviewFixture<'_> {
    /// A small, content city for a cash hurry confirmation.
    pub fn calm_for_hurry(&mut self, id: crate::sim::CityId) {
        let city = self.0.cities.iter_mut().find(|c| c.id == id).unwrap();
        city.size = 3;
        city.specialists = [0, 0, 3];
        city.worked_tiles.clear();
    }

    /// Many turns of uneven fortunes, with one civilization dying out.
    pub fn history(&mut self) {
        let sim = &mut self.0;
        for owner in 0..sim.nation_scores.len() {
            let history = (0..120).map(|turn| {
                let dies = owner == 2 && turn > 80;
                let grows = 20 + turn * (owner as i32 % 4 + 1) / 3;
                crate::sim::score::HistoryRecord {
                    year: -4000 + turn * 50,
                    score: if dies { 0 } else { grows },
                    power: if dies { 0 } else { grows + owner as i32 * 7 },
                }
            });
            sim.nation_scores[owner].history = history.collect();
            sim.nation_scores[owner].totals = [0, 100 * 120 + owner as i64 * 900, 0, 0];
        }
    }

    /// The player leads `civilization` (a catalog id) under `government`.
    pub fn ruler(&mut self, civilization: &str, government: crate::sim::Government) {
        let player = &mut self.0.players[HUMAN];
        player.civilization_id = Some(civilization.to_owned());
        player.government = government;
    }

    /// The player's anarchy has ended and no government has been chosen.
    pub fn anarchy_over(&mut self) {
        let turn = self.0.turn;
        let player = &mut self.0.players[HUMAN];
        player.revolution_turn = Some(turn);
        player.government = crate::sim::Government::during_revolution();
        player.revolution_target = None;
    }

    /// The player knows every advance before the modern era.
    pub fn modern_era(&mut self) {
        self.0.players[HUMAN].known = crate::rules::Tech::all()
            .filter(|tech| tech.era() < crate::rules::TechEra::Modern)
            .collect();
    }

    /// The player learns `tech`, and whatever it opens.
    pub fn learned(&mut self, tech: crate::rules::Tech) {
        let known = &mut self.0.players[HUMAN].known;
        if !known.contains(&tech) {
            known.push(tech);
        }
    }

    /// The player's first discovery of `discovered`'s era is waiting for the
    /// choice of a free advance.
    pub fn free_advance_pending(&mut self, discovered: crate::rules::Tech) {
        self.0.players[HUMAN].pending_free_advance = Some(discovered);
    }

    /// Every city was founded before this turn, so it may hurry its build.
    pub fn settled(&mut self) {
        let turn = self.0.turn;
        for city in &mut self.0.cities {
            city.founded_turn = turn - 1;
        }
    }

    /// A second city of ours, a few tiles from the capital.
    pub fn second_city(&mut self) -> crate::sim::CityId {
        let sim = &mut *self.0;
        let capital = sim
            .cities
            .iter()
            .find(|city| sim.is_viewer(city.owner))
            .map(|city| (city.x, city.y));
        let (x, y) = capital.map_or((10, 10), |(x, y)| super::offset_native_by_map(x, y, 3, 0));
        sim.create_city(HUMAN, x, y);
        let city = sim.cities.last_mut().unwrap();
        city.name = "Antium".into();
        city.id
    }

    /// `city` has `shields` in its box, all made this turn.
    pub fn shields(&mut self, city: crate::sim::CityId, shields: i32) {
        if let Some(city) = self.0.cities.iter_mut().find(|row| row.id == city) {
            city.shields = shields;
        }
    }

    /// A village gave the player 25 gold, as `enter_village` says it.
    pub fn village_gold(&mut self) {
        let sim = &mut self.0;
        sim.players[HUMAN].gold += 25;
        sim.add_event("The village gave your expedition 25 gold.");
        sim.in_script_words(
            "GOODY_MONEY",
            &[
                ("$BARBARIAN0", "Goth".to_owned()),
                ("$NUM0", "25".to_owned()),
            ],
        );
    }

    /// The player knows no advance yet and has no research goal, as at the
    /// start of a game.
    pub fn opening_research(&mut self) {
        let player = &mut self.0.players[HUMAN];
        player.known.clear();
        player.research_goal = crate::rules::Tech::UNSET;
        player.researching = crate::rules::Tech::BRONZE_WORKING;
        player.research = 0;
    }

    /// A finished game whose score is high or low.
    pub fn finished(&mut self, well: bool) {
        let sim = &mut self.0;
        let total = if well { 6000 } else { 250 };
        sim.nation_scores[HUMAN].history = vec![crate::sim::score::HistoryRecord {
            year: 2050,
            score: total,
            power: 1,
        }];
        sim.nation_scores[HUMAN].totals = [0, i64::from(total), 0, 0];
        sim.finish_game(
            crate::sim::VictoryKind::Score,
            Some(HUMAN),
            "The game is over.".to_owned(),
        );
    }

    /// A game just ended in `kind`, won by us or by the first rival, with the
    /// last rival wiped out.
    pub fn verdict(&mut self, kind: crate::sim::VictoryKind, won: bool) {
        let sim = &mut self.0;
        if let Some(last) = sim.campaign_civilizations().last() {
            sim.units.retain(|unit| unit.owner != last);
            sim.cities.retain(|city| city.owner != last);
        }
        let winner = if won { HUMAN } else { 1 };
        // The game took 42 hours, 56 minutes and 23 seconds of play.
        sim.play_seconds = 42 * 3600 + 56 * 60 + 23;
        sim.finish_game(kind, Some(winner), "The game is over.".to_owned());
    }

    /// The United Nations at `stage`: the offer, the ballot or the results.
    pub fn election(&mut self, stage: usize) {
        let sim = &mut self.0;
        let viewer = sim.viewer();
        if let Some(city) = sim.cities.iter_mut().find(|city| city.owner == viewer) {
            city.buildings.push(crate::rules::Building::UNITED_NATIONS);
        }
        sim.make_diplomatic_contact(HUMAN, 1);
        sim.advance_united_nations();
        if stage > 0 {
            sim.answer_election_offer(true);
        }
        if stage > 1 {
            sim.cast_vote(Some(HUMAN));
        }
    }

    /// Prepares the spaceship review scene without adding setup to campaign APIs.
    pub fn spaceship(&mut self) {
        let sim = &mut *self.0;
        let city_id = sim
            .cities
            .iter()
            .find(|city| sim.is_viewer(city.owner))
            .unwrap()
            .id;
        sim.finish_building(city_id, HUMAN, Building::APOLLO_PROGRAM, 600);
        // A ship part-built: some done, one on the way, the rest not researched.
        for (project, _) in &crate::sim::spaceship::SPACE_PART_PROJECTS[..9] {
            for &(requirement, _) in project.data().requirements {
                if let crate::rules::Requirement::Tech(id) = requirement
                    && *project != Building::SS_STASIS_CHAMBER
                {
                    sim.discover_with_source(
                        HUMAN,
                        Tech(id),
                        crate::sim::research_observation::TechnologySource::FreeAdvance,
                        None,
                    );
                }
            }
        }
        for part in [1, 2, 3, 4, 5, 7, 8] {
            sim.complete_space_part(HUMAN, part);
        }
        if let Some(city) = sim.cities.iter_mut().find(|city| city.id == city_id) {
            city.production = Production::Building(Building::SS_THRUSTERS);
        }
    }
}

impl ReviewFixture<'_> {
    /// A road reaches Wine beside the capital, after the cities' goods were
    /// taken in: the Trade Advisor's `HAVE_LUXURY`.
    pub fn new_luxury(&mut self) {
        let sim = &mut *self.0;
        sim.announce_new_resources(HUMAN);
        let viewer = sim.viewer();
        let Some(capital) = sim.cities.iter().find(|city| city.owner == viewer) else {
            return;
        };
        let (x, y) = (capital.x, capital.y);
        // The review capital stands alone on its island: make the next tile
        // land.
        if let Some((wine_x, wine_y)) = sim.map_wrap.offset(x, y, 1, 0) {
            let tile = sim.tile_mut(wine_x, wine_y);
            tile.terrain = crate::sim::Terrain::Grassland;
            tile.resource = Some(crate::sim::Resource::Wine);
            tile.road = true;
            tile.owner = Some(HUMAN);
        }
        sim.announce_new_resources(HUMAN);
    }

    /// A treasury that a few more turns of costs will empty:
    /// `SUMMARY_LOW_TREASURY`.
    pub fn low_treasury(&mut self) {
        let sim = &mut *self.0;
        sim.players[HUMAN].rates = [100, 0, 0];
        // Every improvement in every city of ours, to pay upkeep on.
        let improvements: Vec<Building> = Building::all()
            .filter(|building| building.data().genus == crate::rules::Genus::Improvement)
            .collect();
        let viewer = sim.viewer();
        for city in sim.cities.iter_mut().filter(|city| city.owner == viewer) {
            for &building in &improvements {
                if !city.buildings.contains(&building) {
                    city.buildings.push(building);
                }
            }
        }
        sim.players[HUMAN].gold = 0;
        sim.warn_of_low_treasury(HUMAN);
    }
}

impl ReviewFixture<'_> {
    /// Two rivals sign a military alliance against us:
    /// `MILITARYALLIANCEAGAINSTUS`.
    pub fn alliance_against_us(&mut self) {
        self.contacts();
        let sim = &mut *self.0;
        let deal = crate::sim::politics::diplomacy::deals::Deal {
            parties: (1, 2),
            alliance: vec![sim.viewer()],
            ..Default::default()
        };
        sim.report_deal_signed(&deal);
    }

    /// A rival completes the great wonder our capital is building:
    /// `WONDERPRODUCE`, then `WONDERCHANGE`.
    pub fn rival_wonder(&mut self) {
        self.contacts();
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        let Some(ours) = sim.cities.iter().position(|city| city.owner == viewer) else {
            return;
        };
        let Some(theirs) = sim
            .cities
            .iter()
            .find(|city| city.owner != viewer && city.owner != crate::sim::BARBARIANS)
            .map(|city| (city.id, city.owner))
        else {
            return;
        };
        let wonders: Vec<Building> = Building::all()
            .filter(|building| building.data().genus == crate::rules::Genus::GreatWonder)
            .filter(|&building| sim.can_produce(&sim.cities[ours], Production::Building(building)))
            .collect();
        let Some(&wonder) = wonders.first() else {
            return;
        };
        sim.cities[ours].production = Production::Building(wonder);
        sim.finish_building(theirs.0, theirs.1, wonder, 0);
    }

    /// We take the last of a rival's cities and units:
    /// `CIV_DESTROYED_BY_PLAYER`.
    pub fn civ_destroyed(&mut self) {
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        sim.announce_destroyed_civs(&[]);
        let Some(victim) = sim
            .cities
            .iter()
            .map(|city| city.owner)
            .find(|&owner| owner != viewer && owner != crate::sim::BARBARIANS)
        else {
            return;
        };
        sim.cities.retain(|city| city.owner != victim);
        sim.units.retain(|unit| unit.owner != victim);
        sim.announce_destroyed_civs(&[viewer, victim]);
    }
}

impl ReviewFixture<'_> {
    /// The Wine road into the capital is cut, after it was taken in:
    /// `LOSTGOOD`.
    pub fn lost_luxury(&mut self) {
        let first = self.0.last_notification_id();
        self.new_luxury();
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        let Some(capital) = sim.cities.iter().find(|city| city.owner == viewer) else {
            return;
        };
        if let Some((wine_x, wine_y)) = sim.map_wrap.offset(capital.x, capital.y, 1, 0) {
            let tile = sim.tile_mut(wine_x, wine_y);
            tile.road = false;
            tile.owner = None;
        }
        // Only the loss is news here, not the road that first brought it.
        let reached = sim.last_notification_id();
        sim.notifications
            .retain(|notice| notice.id <= first || notice.id > reached);
        sim.announce_new_resources(HUMAN);
    }

    /// One rival's nuke is shot down by another rival's SDI Defense, both
    /// known to us: `THEIRNUKEFAILEDBYOTHERS`.
    pub fn rival_nuke_shot_down(&mut self) {
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        let mut rivals = sim
            .cities
            .iter()
            .map(|city| city.owner)
            .filter(|&owner| owner != viewer && owner != crate::sim::BARBARIANS)
            .collect::<Vec<_>>();
        rivals.sort_unstable();
        rivals.dedup();
        let (Some(&attacker), Some(&defender)) = (rivals.first(), rivals.get(1)) else {
            return;
        };
        if attacker == defender {
            return;
        }
        for other in [attacker, defender] {
            let relation = sim
                .diplomacy
                .relations
                .entry(crate::sim::Simulation::relation_key(viewer, other))
                .or_default();
            relation.first_contact = Some(sim.turn - 15);
        }
        let Some(target) = sim.cities.iter().find(|city| city.owner == defender) else {
            return;
        };
        let (x, y) = (target.x, target.y);
        let index = sim.city_index_at(x, y).unwrap();
        sim.cities[index].buildings.push(Building::SDI_DEFENSE);
        let weapon = crate::sim::Unit::new(
            crate::sim::UnitId::new(9_999),
            attacker,
            crate::sim::UnitKind::TacticalNuke,
            x,
            y,
        );
        // Roll until the defence holds, as the review is about that outcome.
        sim.random.native = None;
        for roll in 0..64_u64 {
            let mut trial = sim.clone();
            trial.random.legacy = roll;
            trial.nuclear_strike(
                &weapon,
                crate::sim::military::nuclear::NuclearTarget::Origin,
                x,
                y,
            );
            if trial.notifications.last().is_some_and(|notice| {
                notice
                    .script
                    .as_ref()
                    .is_some_and(|line| line.tag == "THEIRNUKEFAILEDBYOTHERS")
            }) {
                sim.random.legacy = roll;
                break;
            }
        }
        sim.nuclear_strike(
            &weapon,
            crate::sim::military::nuclear::NuclearTarget::Origin,
            x,
            y,
        );
    }

    /// We take a large rival city whose people resist: `RESISTERS`.
    pub fn resisters(&mut self) {
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        let Some(index) = sim
            .cities
            .iter()
            .position(|city| city.owner != viewer && city.owner != crate::sim::BARBARIANS)
        else {
            return;
        };
        sim.cities[index].size = 12;
        let turn = sim.turn;
        // Only an enemy who still has a city makes them resist.
        let rival = sim.cities[index].owner;
        sim.sign_pact(viewer, rival, crate::sim::Pact::War);
        if sim.cities_owned_by(rival).count() == 1 {
            sim.create_city(rival, 34, 24);
        }
        sim.cities[index].transfer_citizens(viewer, turn);
        sim.start_resistance(index);
    }
}

impl ReviewFixture<'_> {
    /// We ask a leader out of touch for talks: `NODIPLOMACY`.
    pub fn envoy_refused(&mut self) {
        let sim = &mut *self.0;
        sim.diplomacy.relations.clear();
        sim.apply(crate::sim::Command::RequestTalks(1));
    }
}

impl ReviewFixture<'_> {
    /// Barbarians ransack our capital and carry off gold:
    /// `BARBARIAN_CAPTURE_CITY_GOLD`.
    pub fn barbarians_ransack(&mut self) {
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        let Some(index) = sim.cities.iter().position(|city| city.owner == viewer) else {
            return;
        };
        // Gold is all there is to take.
        sim.cities[index].size = 1;
        sim.cities[index].shields = 0;
        sim.players[viewer].gold = 240;
        let (x, y) = (sim.cities[index].x, sim.cities[index].y);
        let barbarian = sim.spawn_unit(crate::sim::BARBARIANS, crate::sim::UnitKind::Warrior, x, y);
        sim.capture_city_if_needed(barbarian, x, y);
    }
}

impl ReviewFixture<'_> {
    /// A source of Iron our cities draw on is exhausted: `GOODDISAPPEARED`.
    pub fn iron_exhausted(&mut self) {
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        let Some(capital) = sim.cities.iter().find(|city| city.owner == viewer) else {
            return;
        };
        let (cx, cy) = (capital.x, capital.y);
        let Some((x, y)) = sim.map_wrap.offset(cx, cy, 0, 2) else {
            return;
        };
        let tile = sim.tile_mut(x, y);
        tile.terrain = crate::sim::Terrain::Hills;
        tile.resource = Some(crate::sim::Resource::Iron);
        sim.exhaust_resource(x, y, crate::sim::Resource::Iron, true);
    }
}

impl ReviewFixture<'_> {
    /// A rival's border grows over our colony beside the capital: `COLONY_CIV`.
    pub fn colony_overrun(&mut self) {
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        let Some(capital) = sim.cities.iter().find(|city| city.owner == viewer) else {
            return;
        };
        let (cx, cy) = (capital.x, capital.y);
        let Some(rival) = sim
            .cities
            .iter()
            .map(|city| city.owner)
            .find(|&owner| owner != viewer && owner != crate::sim::BARBARIANS)
        else {
            return;
        };
        let Some((x, y)) = sim.map_wrap.offset(cx, cy, 0, 4) else {
            return;
        };
        let tile = sim.tile_mut(x, y);
        tile.terrain = crate::sim::Terrain::Plains;
        tile.resource = Some(crate::sim::Resource::Horses);
        tile.owner = None;
        sim.colonies.push(crate::sim::urban::colonies::Colony {
            x,
            y,
            owner: viewer,
        });
        // The rival's border has grown over it (the two are at peace here).
        sim.tile_mut(x, y).owner = Some(rival);
        sim.resolve_colonies();
    }
}

impl ReviewFixture<'_> {
    /// Our civilization's Golden Age begins: `SUMMARY_GOLDEN_AGE`.
    pub fn golden_age_begins(&mut self) {
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        sim.players[viewer].had_golden_age = false;
        sim.start_golden_age(viewer);
    }
}

impl ReviewFixture<'_> {
    /// Global warming turns some of our land, and rival paratroopers land
    /// in sight: `GLOBALWARMING` and `MADEAIRDROP` among the turn's messages.
    pub fn warming_and_airdrop(&mut self) {
        let sim = &mut *self.0;
        sim.enable_visual_events();
        let viewer = sim.viewer();
        let Some(capital) = sim.cities.iter().find(|city| city.owner == viewer) else {
            return;
        };
        let (x, y) = (capital.x, capital.y);
        // Warming strikes at random: here it takes a plain beside the capital.
        if let Some((px, py)) = sim.map_wrap.offset(x, y, 0, 2) {
            let tile = sim.tile_mut(px, py);
            tile.owner = Some(viewer);
            sim.alter_terrain(px, py, crate::sim::Terrain::Desert);
            sim.report_warmed_tile(
                (px, py),
                crate::sim::Terrain::Plains,
                crate::sim::Terrain::Desert,
            );
        }
        if let Some(rival) = sim
            .cities
            .iter()
            .map(|city| city.owner)
            .find(|&owner| owner != viewer && owner != crate::sim::BARBARIANS)
        {
            // The paratroopers come down on the plain west of the capital.
            if let Some((ax, ay)) = sim.map_wrap.offset(x, y, -1, 0) {
                let tile = sim.tile_mut(ax, ay);
                tile.terrain = crate::sim::Terrain::Grassland;
                sim.spawn_unit(rival, crate::sim::UnitKind::Paratrooper, ax, ay);
                sim.set_viewer_view_at(ax, ay, true, true);
                sim.report_airdrop(rival, ax, ay);
            }
        }
    }
}
