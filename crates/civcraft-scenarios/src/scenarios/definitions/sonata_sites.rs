//! Sonata's E3 site tie-break (wave 9; design
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`, E3 and
//! "Planning ahead in campaigns"), staged on desert with Sonata in seat 1
//! and the classic AI far away in seat 0.
//!
//! - `sonata-site-imagine`: two small grassland oases lie three steps west
//!   and east of Sonata's capital. The west one has Incense on the desert
//!   around it, which E3 counts (`B_RESOURCE` each) but a new city of one
//!   works none of; the east one has Cattle beside its centre, which a city
//!   of one works at once. E3 puts the best west site (67) ahead of the best
//!   east one (63), within `SITE_TIE_PERCENT`, so Sonata plays both forward
//!   in imagined games. Passes when the tie-break runs with E3's west site
//!   first, chooses the east oasis for its greater food and shields, and
//!   the settler founds there. With `--no-imagine` the tie-break cannot run
//!   and the settler founds in the west.
//!
//! The runner seats the agent, so this needs a binary that registers it.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::Tech,
    sim::{
        CityId, Simulation, UnitId, UnitKind,
        fixtures::{CivPreset, TileSurface, WorldBuilder, capture_known_tiles},
    },
    world::{
        GeneratedMap, Resource, Terrain,
        topology::{MapWrap, offset_native_by_map},
    },
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const RIVAL: usize = 0;
const HOME: (i32, i32) = (14, 20);
const AWAY: (i32, i32) = (32, 20);
/// Steps from the capital to each oasis.
const OASIS_STEPS: i32 = 3;
/// Incense tiles around the west oasis, as steps from its centre.
const INCENSE: [(i32, i32); 3] = [(0, 2), (0, -2), (-1, 2)];
const SITE_TURNS: u32 = 12;

pub(super) const SITE_IMAGINE: Scenario = Scenario::new(
    "sonata-site-imagine",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: site_imagine_setup,
    },
)
.turns(SITE_TURNS)
.agents(&[(SONATA, "sonata")]);

/// Every map tile within `radius` steps of `centre`.
fn disc(wrap: MapWrap, centre: (i32, i32), radius: i32) -> Vec<(i32, i32)> {
    (0..wrap.height())
        .flat_map(|y| (0..wrap.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| wrap.step_distance(centre.0, centre.1, x, y) <= radius)
        .collect()
}

fn surface(terrain: Terrain, resource: Option<Resource>) -> TileSurface {
    TileSurface {
        terrain: Some(terrain),
        resource: Some(resource),
        hut: Some(false),
        river: Some(false),
        ..Default::default()
    }
}

fn site_imagine_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "rome",
                technologies: None,
            },
            CivPreset {
                id: "korea",
                technologies: Some(&[Tech::BRONZE_WORKING]),
            },
        ],
    );
    let wrap = game.map_wrap();
    let west = offset_native_by_map(HOME.0, HOME.1, -OASIS_STEPS, 0);
    let east = offset_native_by_map(HOME.0, HOME.1, OASIS_STEPS, 0);
    let mut world = WorldBuilder::new(&mut game);
    for tile in disc(wrap, AWAY, 2) {
        world.tile_surface(tile, surface(Terrain::Grassland, None));
    }
    world.city(RIVAL, AWAY, 3);
    world.unit(RIVAL, UnitKind::Spearman, AWAY);
    let desert = disc(wrap, HOME, OASIS_STEPS + 4);
    for &tile in &desert {
        world.tile_surface(tile, surface(Terrain::Desert, None));
    }
    for oasis in [west, east] {
        for tile in disc(wrap, oasis, 1) {
            world.tile_surface(tile, surface(Terrain::Grassland, None));
        }
    }
    // West: Incense on the desert two steps out, across the line to the
    // capital, in the cross of every site of the oasis.
    for (dx, dy) in INCENSE {
        let tile = offset_native_by_map(west.0, west.1, dx, dy);
        world.tile_surface(tile, surface(Terrain::Desert, Some(Resource::Incense)));
    }
    // East: Cattle beside the centre, across the line to the capital.
    let cattle = offset_native_by_map(east.0, east.1, 0, 1);
    world.tile_surface(cattle, surface(Terrain::Grassland, Some(Resource::Cattle)));
    world.tile_surface(HOME, surface(Terrain::Grassland, None));
    let capital = world.city(SONATA, HOME, 3);
    world.city_workers(capital, 3);
    world.unit(SONATA, UnitKind::Spearman, HOME);
    let settler = world.unit(SONATA, UnitKind::Settler, HOME);
    for &tile in &desert {
        world.mark_known(SONATA, tile);
    }
    world.finish();
    // Sonata remembers the land around it as it is now.
    capture_known_tiles(&mut game, SONATA);
    (
        game,
        Box::new(SiteImagine {
            wrap,
            west,
            east,
            capital,
            settler,
            ties: Vec::new(),
            founded: None,
        }),
    )
}

/// Sonata's traces of `kind` this turn, by detail.
fn agent_traces(game: &Simulation, kind: &str) -> Vec<String> {
    game.trace()
        .pending_events()
        .iter()
        .filter(|event| {
            event.kind == "agent.trace"
                && event.payload["seat"] == SONATA
                && event.payload["kind"] == kind
        })
        .map(|event| event.payload["detail"].as_str().unwrap_or("").to_owned())
        .collect()
}

/// The site a tie-break trace chose: the pair after `chose `.
fn chosen(detail: &str) -> Option<(i32, i32)> {
    let rest = detail.split("chose (").nth(1)?;
    let (x, rest) = rest.split_once(", ")?;
    let (y, _) = rest.split_once(')')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// E3's choice in a tie-break trace: the first pair after `sites (`.
fn first_site(detail: &str) -> Option<(i32, i32)> {
    let rest = detail.split("sites (").nth(1)?;
    let (x, rest) = rest.split_once(", ")?;
    let (y, _) = rest.split_once(')')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

struct SiteImagine {
    wrap: MapWrap,
    west: (i32, i32),
    east: (i32, i32),
    capital: CityId,
    settler: UnitId,
    /// Tie-break traces, with their turn.
    ties: Vec<(u32, String)>,
    founded: Option<((i32, i32), u32)>,
}

impl SiteImagine {
    fn steps(&self, a: (i32, i32), b: (i32, i32)) -> i32 {
        self.wrap.step_distance(a.0, a.1, b.0, b.1)
    }
}

impl ScenarioRun for SiteImagine {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        for detail in agent_traces(game, "site_tie_break") {
            self.ties.push((turn, detail));
        }
        if self.founded.is_none()
            && let Some(city) = game
                .cities_owned_by(SONATA)
                .find(|city| city.id != self.capital)
        {
            self.founded = Some(((city.x, city.y), turn));
        }
        let at = game
            .units()
            .iter()
            .find(|unit| unit.id == self.settler)
            .map(|unit| (unit.x, unit.y));
        json!({
            "settler": at,
            "founded": self.founded.map(|(at, _)| at),
            "ties": self.ties.len(),
        })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let first = self.ties.first();
        let choice = first.and_then(|(_, detail)| chosen(detail));
        let from = first.and_then(|(_, detail)| first_site(detail));
        let founded = self.founded.map(|(at, _)| at);
        let near =
            |site: Option<(i32, i32)>, oasis| site.is_some_and(|at| self.steps(at, oasis) <= 1);
        // With the tie-break: it starts from E3's west site, chooses the
        // east one and the settler founds there. Without it (switched off,
        // or `--no-imagine`): E3's west site.
        let (rule, passed) = if first.is_some() {
            (
                "tie-break",
                near(from, self.west)
                    && near(choice, self.east)
                    && founded.zip(choice).is_some_and(|(at, site)| at == site),
            )
        } else {
            ("E3", near(founded, self.west))
        };
        vec![
            Check {
                name: "sonata_settler_founds_on_a_tied_oasis",
                passed: near(founded, self.west) || near(founded, self.east),
                detail: format!(
                    "founded {:?}, west oasis {:?}, east oasis {:?}",
                    self.founded, self.west, self.east
                ),
            },
            Check {
                name: "sonata_site_choice_follows_its_rule",
                passed,
                detail: format!(
                    "rule {rule}, tie-breaks {:?}, founded {founded:?}",
                    self.ties
                ),
            },
        ]
    }
}
