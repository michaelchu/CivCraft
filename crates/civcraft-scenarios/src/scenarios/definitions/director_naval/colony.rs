//! Positive crossing, a rival arriving mid-voyage and a domestic control.
//! Track the actual founder, its fellow passenger and the resulting city.

use super::{
    Chart, Check, GeneratedMap, HUMAN, PORT, ROME, SHORE, ScenarioRun, Simulation, UnitKind,
    WorldBuilder, at, islands,
};
use crate::sim::{CityId, Pact, UnitId, drive::Drive, lifecycle::CityRemoval};
use serde_json::{Value, json};

pub(super) fn settle(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    // No prebuilt ship or Settler, no queued expedition and no shield stock.
    (islands(map, Chart::Fertile), Box::<Voyage>::default())
}

pub(super) fn divert(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(islands(map, Chart::Fertile), Goal::Divert)
}

pub(super) fn escape(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(islands(map, Chart::Fertile), Goal::Escape)
}

pub(super) fn lost_port(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(islands(map, Chart::Fertile), Goal::LostPort)
}

pub(super) fn retarget(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(islands(map, Chart::Alternative), Goal::Retarget)
}

pub(super) fn domestic(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(islands(map, Chart::Barren), Goal::Domestic)
}

fn staged(mut game: Simulation, goal: Goal) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut world = WorldBuilder::new(&mut game);
    if goal.contested() {
        world.diplomacy(HUMAN, ROME, Pact::Peace, 1, [-30, -30]);
    }
    world.unit(ROME, UnitKind::Galley, PORT);
    let founder = Some(world.unit(ROME, UnitKind::Settler, PORT));
    world.finish();
    (
        game,
        Box::new(Voyage {
            goal,
            founder,
            ..Default::default()
        }),
    )
}

#[derive(Default, PartialEq, Eq)]
enum Goal {
    #[default]
    Settle,
    Divert,
    Escape,
    LostPort,
    Retarget,
    Domestic,
}

impl Goal {
    fn contested(&self) -> bool {
        matches!(
            self,
            Self::Divert | Self::Escape | Self::LostPort | Self::Retarget
        )
    }
}

#[derive(Default)]
struct Voyage {
    goal: Goal,
    founder: Option<UnitId>,
    guard: Option<UnitId>,
    sailed: Option<u32>,
    unescorted: Option<u32>,
    exposed_home: Option<u32>,
    rival: Option<CityId>,
    threat: Option<(u32, i32, UnitId)>,
    retreat: Option<u32>,
    lost_port: Option<CityId>,
    violated: Option<u32>,
    rerouted: Option<u32>,
    returned: Option<u32>,
    relaunched: Option<u32>,
    founded: Option<(CityId, u32)>,
    garrisoned: Option<u32>,
    retained: bool,
}

fn on_island(game: &Simulation, x: i32, y: i32, centre: (i32, i32)) -> bool {
    game.map_wrap().step_distance(x, y, centre.0, centre.1) <= 1
}

impl Voyage {
    fn observe_events(&mut self, game: &Simulation, turn: u32) {
        for event in game.trace().pending_events() {
            let p = &event.payload;
            // A real change of course is required in addition to reaching
            // the fallback. Sailing straight there would miss the regression.
            if event.kind == "agent.trace" && p["seat"] == ROME && p["kind"] == "colony_divert" {
                self.rerouted.get_or_insert(turn);
            }
            if event.kind != "lifecycle.changed" {
                continue;
            }
            if p["event"] == "unit_removed"
                && p["reason"] == "founded_city"
                && self.founder.is_some_and(|id| p["unit"]["id"] == id.get())
            {
                let x = p["unit"]["x"].as_i64().unwrap() as i32;
                let y = p["unit"]["y"].as_i64().unwrap() as i32;
                let correct_site = match self.goal {
                    Goal::Settle => on_island(game, x, y, at(SHORE + 1, 0)),
                    Goal::Divert | Goal::Escape | Goal::LostPort => false,
                    Goal::Retarget => on_island(game, x, y, at(SHORE + 3, 4)),
                    Goal::Domestic => !on_island(game, x, y, at(SHORE + 1, 0)),
                };
                if correct_site
                    && let Some(city) = game.city_at(x, y)
                    && city.owner == ROME
                {
                    self.founded = Some((city.id, turn));
                }
            }
        }
    }
}

impl ScenarioRun for Voyage {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["lifecycle.changed", "agent.trace"]
    }

    fn before_turn(&mut self, game: &mut Simulation, completed: u32) {
        if !self.goal.contested() || self.sailed.is_none() || self.rival.is_some() {
            return;
        }
        if self.goal == Goal::Escape {
            // Once clear of the home coast, a Frigate enters sight just
            // ahead. Every first step is threatened, but home is not.
            let Some(u) = self.founder.and_then(|id| game.unit_by_id(id)) else {
                return;
            };
            let distance = game.map_distance(PORT.0, PORT.1, u.x, u.y);
            let ahead = game
                .map_wrap()
                .eight_way_neighbors(u.x, u.y)
                .find(|&(x, y)| {
                    game.tile(x, y).terrain.is_water()
                        && game.map_distance(PORT.0, PORT.1, x, y) > distance
                });
            if self.threat.is_none()
                && distance >= 5
                && let (Some(ship), Some(ahead)) = (u.transport, ahead)
            {
                self.threat = Some((completed + 1, distance, ship));
                let mut world = WorldBuilder::new(game);
                world.diplomacy(HUMAN, ROME, Pact::War, 1, [20, 20]);
                world.unit(HUMAN, UnitKind::Frigate, ahead);
                world.finish();
            }
            return;
        }
        if self.goal == Goal::LostPort
            && let Some(port) = game.city_at(PORT.0, PORT.1)
        {
            self.lost_port = Some(port.id);
            game.remove_city_because(port.id, CityRemoval::Disaster, None);
        }
        // Egypt claims the entire three-by-three island. Rome learns of the
        // obstruction only when its own units see it.
        let mut world = WorldBuilder::new(game);
        let centre = at(SHORE + 1, 0);
        self.rival = Some(world.city(HUMAN, centre, 2));
        world.unit(HUMAN, UnitKind::Spearman, centre);
        world.settle_borders();
        world.finish();
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let own = || game.units().iter().filter(|u| u.owner == ROME);
        let soldier = |kind: UnitKind| kind.is_military() && !kind.is_naval();
        for settler in own().filter(|u| u.kind == UnitKind::Settler) {
            let Some(ship) = settler.transport else {
                continue;
            };
            if self.returned.is_some() {
                self.relaunched.get_or_insert(turn);
            }
            if !game.tile(settler.x, settler.y).terrain.is_water() {
                continue;
            }
            self.sailed.get_or_insert(turn);
            let founder = *self.founder.get_or_insert(settler.id);
            let companion = own().find(|u| soldier(u.kind) && u.transport == Some(ship));
            if let Some(guard) = companion {
                if founder == settler.id {
                    self.guard.get_or_insert(guard.id);
                }
            } else {
                self.unescorted.get_or_insert(turn);
            }
        }
        let home = if self.lost_port.is_some() {
            at(-3, 0)
        } else {
            PORT
        };
        if !own().any(|u| soldier(u.kind) && u.transport.is_none() && (u.x, u.y) == home) {
            self.exposed_home.get_or_insert(turn);
        }
        let founder = self.founder.and_then(|id| game.unit_by_id(id));
        let guard = self.guard.and_then(|id| game.unit_by_id(id));
        if let Some(rival) = self.rival {
            if game.at_war(HUMAN, ROME)
                || game.city_by_id(rival).is_none_or(|c| c.owner != HUMAN)
                || own()
                    .any(|u| u.transport.is_none() && on_island(game, u.x, u.y, at(SHORE + 1, 0)))
            {
                self.violated.get_or_insert(turn);
            }
            if self.goal == Goal::LostPort && self.returned.is_none() {
                // Reject a false positive from a replacement harbour. The
                // party must reach land while Rome has only an inland town.
                let mut towns = game.cities().iter().filter(|city| city.owner == ROME);
                let inland = towns.next().is_some_and(|city| {
                    (city.x, city.y) == home
                        && game
                            .map_wrap()
                            .eight_way_neighbors(city.x, city.y)
                            .all(|(x, y)| !game.tile(x, y).terrain.is_water())
                });
                if !inland || towns.next().is_some() {
                    self.violated.get_or_insert(turn);
                }
            }
        }
        if let Some((_, distance, ship)) = self.threat
            && let Some(u) = founder
            && u.transport == Some(ship)
            && guard.is_some_and(|g| g.transport == Some(ship))
            && game.map_distance(PORT.0, PORT.1, u.x, u.y) < distance
        {
            self.retreat.get_or_insert(turn);
        }
        if self.rival.is_some() || self.threat.is_some() {
            let at_home = |x, y| {
                if self.goal == Goal::LostPort {
                    // The complete home island is this contiguous, walkable
                    // patch. A landing on the remote refuge cannot qualify.
                    (-4..=0).any(|dx| (-1..=1).any(|dy| at(dx, dy) == (x, y)))
                } else {
                    (x, y) == PORT || (x, y) == at(-3, 0)
                }
            };
            if [founder, guard]
                .iter()
                .all(|u| u.is_some_and(|u| u.transport.is_none() && at_home(u.x, u.y)))
            {
                self.returned.get_or_insert(turn);
            }
        }
        self.observe_events(game, turn);
        let colony = self
            .founded
            .and_then(|(id, _)| game.city_by_id(id))
            .filter(|c| c.owner == ROME);
        self.retained = colony.is_some();
        if let (Some(city), Some(unit)) = (colony, guard)
            && unit.transport.is_none()
            && (unit.x, unit.y) == (city.x, city.y)
        {
            self.garrisoned.get_or_insert(turn);
        }
        json!({
            "turn": turn,
            "founder": self.founder,
            "position": founder.map(|u| (u.x,u.y)),
            "transport": founder.and_then(|u| u.transport),
            "guard": guard.map(|u| (u.id, u.x, u.y, u.transport)),
            "rival": self.rival,
            "lost_port": self.lost_port,
            "threat": self.threat,
            "retreat": self.retreat,
            "founded": self.founded,
            "rerouted": self.rerouted,
            "returned": self.returned,
            "relaunched": self.relaunched,
            "production": game.cities().iter().filter(|c| c.owner == ROME).map(|c| c.production.name()).collect::<Vec<_>>(),
        })
    }

    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        if self.goal == Goal::Domestic {
            return vec![Check {
                name: "director_founder_prefers_domestic_site_to_desert_islet",
                passed: self.sailed.is_none() && self.retained,
                detail: format!(
                    "founder {:?}, founded {:?}, sailed {:?}",
                    self.founder, self.founded, self.sailed
                ),
            }];
        }
        let mut checks = vec![
            Check {
                name: "director_founder_crosses_with_land_guard",
                passed: self.sailed.is_some() && self.guard.is_some() && self.unescorted.is_none(),
                detail: format!(
                    "founder {:?}, guard {:?}, sailed {:?}, first unescorted {:?}",
                    self.founder, self.guard, self.sailed, self.unescorted
                ),
            },
            Check {
                name: if self.goal == Goal::LostPort {
                    "director_colony_keeps_surviving_town_defended"
                } else {
                    "director_colony_keeps_port_defended"
                },
                passed: self.exposed_home.is_none(),
                detail: format!("first exposed turn {:?}", self.exposed_home),
            },
        ];
        if self.goal == Goal::Retarget {
            checks.push(Check {
                name: "director_redirects_without_a_second_launch",
                passed: self.rival.is_some()
                    && self.rerouted.is_some()
                    && self.returned.is_none()
                    && self.violated.is_none(),
                detail: format!(
                    "rival {:?}, reroute {:?}, landed or attacked {:?}, returned {:?}",
                    self.rival, self.rerouted, self.violated, self.returned
                ),
            });
        }
        if self.goal == Goal::LostPort {
            checks.push(Check {
                name: "director_returns_settler_and_guard_to_portless_home_island",
                passed: self.lost_port.is_some()
                    && self.returned.is_some()
                    && self.violated.is_none(),
                detail: format!(
                    "lost port {:?}, party ashore {:?}, invalid return or conflict {:?}",
                    self.lost_port, self.returned, self.violated
                ),
            });
        } else if self.goal == Goal::Escape {
            checks.push(Check {
                name: "director_escapes_immediate_threat_and_unloads_party_at_home",
                passed: self
                    .threat
                    .is_some_and(|(turn, _, _)| self.retreat == Some(turn))
                    && self.returned.is_some(),
                detail: format!(
                    "threat (turn, distance, ship) {:?}, retreat {:?}, party ashore {:?}",
                    self.threat, self.retreat, self.returned
                ),
            });
        } else if self.goal == Goal::Divert {
            checks.push(Check {
                name: "director_abandons_claimed_site_and_recovers_party",
                passed: self.rival.is_some()
                    && self.returned.is_some()
                    && self.violated.is_none()
                    && self.relaunched.is_none(),
                detail: format!(
                    "rival {:?}, landed or attacked {:?}, safe return {:?}, new embarkation {:?}",
                    self.rival, self.violated, self.returned, self.relaunched
                ),
            });
        } else {
            checks.push(Check {
                name: "director_founds_and_holds_overseas_city",
                passed: self.retained && self.founded.is_some_and(|(_,turn)| turn < completed)
                    && self.garrisoned.is_some(),
                detail: format!(
                    "city and founding turn {:?}, guard in city {:?}, retained through turn {completed} {}",
                    self.founded, self.garrisoned, self.retained
                ),
            });
        }
        checks
    }
}
