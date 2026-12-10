//! Read-only projections for client screens.

use super::movement::TransportAction;
use super::{
    Base, Building, CityGovernor, Contamination, Government, Pact, PillageTarget, Production,
    Resource, Tech, Terrain, TerrainBase, TreatyOffer, UnitKind, UnitState, WorkKind,
    notifications,
};
use crate::rules::TechEra;
mod culture;
mod demographics;
mod domestic;
mod foreign;
mod military;
mod standings;
mod trade;
#[cfg(feature = "desktop")]
pub use culture::{CultureCity, CultureView};
#[cfg(feature = "desktop")]
pub use demographics::{DemographicsView, Statistic};
#[cfg(feature = "desktop")]
pub use domestic::{Citizen, CityListRow, DomesticView};
#[cfg(feature = "desktop")]
pub use foreign::{ForeignLeader, ForeignView, TreatyKind, TreatyLink};
#[cfg(feature = "desktop")]
pub use military::{ArmyView, ListedUnit, MilitaryView, UnitGroup};
#[cfg(feature = "desktop")]
pub use standings::{BestCity, NationStanding, Race, StandingsView};
#[cfg(feature = "desktop")]
pub use trade::{TradeAdvice, TradePartner, TradeView};

/// A unit whose art differs from the usual one for its kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UnitLook {
    #[default]
    Plain,
    /// A Worker serving a civilization other than its own.
    Enslaved,
    /// A Scientific Great Leader.
    Scientist,
}

/// What picks a unit's art and sounds, besides its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnitDress {
    pub era: usize,
    pub look: UnitLook,
}

/// The values needed to draw the selected unit's context card, without
/// exposing player, tile, transport, or movement-rule lookups to that view.
#[derive(Clone)]
pub struct UnitContextView {
    pub kind: UnitKind,
    pub owner: usize,
    pub dress: UnitDress,
    pub hp: i32,
    pub max_hp: i32,
    pub terrain_name: &'static str,
    pub activity: UnitActivity,
    /// Range or fuel, for aircraft only.
    pub air: Option<AirStatus>,
    pub moves_left: i32,
    pub rank: &'static str,
    pub attack: i32,
    pub defense: i32,
    /// Movement as the info box shows it: points left and a full turn's.
    pub moves: MovePoints,
    /// Free to join a stack move.
    pub can_march: bool,
    /// Fortifying, fortified or on sentry duty.
    pub resting: bool,
}

/// What a unit is doing, as its context card describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitActivity {
    /// Building a terrain improvement; `work` is `None` when it is unknown.
    Working {
        work: Option<WorkKind>,
        turns_left: i32,
    },
    /// Carried by a transport; `carrier` is `None` when it cannot be seen.
    Aboard {
        carrier: Option<UnitKind>,
    },
    /// A transport with its cargo count and capacity.
    Carrying {
        cargo: usize,
        capacity: usize,
    },
    Automated,
    /// Not otherwise busy: idle, fortifying, fortified or on sentry.
    Standing(UnitState),
}

/// An aircraft's reach, shown beside its activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AirStatus {
    /// A fixed-wing aircraft's operational range, and whether it is flying
    /// an air-superiority patrol.
    Range { range: i32, air_superiority: bool },
    /// A helicopter or missile's fuel left and capacity.
    Fuel { left: u8, capacity: u8 },
}

/// Movement points left in a turn, counted in road fragments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovePoints {
    /// Fragments left this turn, never negative.
    pub left: i32,
    /// Fragments in one whole movement point.
    pub fragments: i32,
    /// Whole points in a full turn.
    pub full: i32,
}

/// Research progress and goal for a single player.
pub struct ResearchProgressView {
    pub goal: Tech,
    pub researching: Tech,
    pub points: i32,
    pub target_cost: i32,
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

pub struct DiplomacyRivalView {
    pub owner: usize,
    pub has_embassy: bool,
    pub vassal_status: Option<String>,
    pub treaty_offer: Option<TreatyOffer>,
}

pub struct DiplomacyMeetingView {
    pub can_negotiate: bool,
    pub ai_offer: Option<TreatyOffer>,
    pub pact: Pact,
    pub next_pact: Option<Pact>,
    /// A Military Alliance with the human is running.
    pub allied: bool,
    pub offer: TreatyOffer,
    pub sides: [TreatySideView; 2],
    pub vassal_offer: Result<TreatyOffer, String>,
    pub civilization_id: Option<String>,
    pub leader_name: String,
    pub civ_name: String,
    /// How they feel about us.
    pub attitude: Attitude,
    /// Their age, which dresses the leader: 0 ancient to 3 modern.
    pub era_index: usize,
    pub can_cancel_pact: bool,
    pub can_release: bool,
    /// Whether a Mutual Protection pact could be signed now.
    pub can_protect: bool,
    /// Whom the two could go to war with together.
    pub alliance_targets: Vec<(usize, String)>,
    /// Every leader the arrows step through, in order.
    pub others: Vec<usize>,
    pub deals: Vec<DealView>,
    pub them: Nation,
    pub us: Nation,
    /// Their army against ours: 0 weaker, 1 a match, 2 stronger.
    pub power: usize,
    /// A broken deal makes them refuse to rely on our promises.
    pub distrusts_us: bool,
    pub turn: i32,
}

/// How a civilization and its leader are named in speech.
#[derive(Debug, Clone, Default)]
pub struct Nation {
    pub leader: String,
    pub name: String,
    pub noun: String,
    pub adjective: String,
}

/// How a leader feels about the human, from their side of the relationship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attitude {
    Furious,
    Annoyed,
    Cautious,
    Polite,
    Gracious,
}

impl Attitude {
    /// The bucket for their side of the relationship, in tenths of attitude points.
    pub fn from_love(love: i32) -> Self {
        match love {
            ..-500 => Self::Furious,
            -500..-100 => Self::Annoyed,
            -100..=100 => Self::Cautious,
            101..=500 => Self::Polite,
            _ => Self::Gracious,
        }
    }
}

/// Which kind of Leader a nation has available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaderRole {
    Great,
    Scientific,
}

/// A worker one side could hand over in a treaty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreatyWorker {
    pub id: u32,
    pub kind: UnitKind,
    pub x: i32,
    pub y: i32,
}

/// One term of a running deal, as the client words it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DealItem {
    Resource(Resource),
    GoldPerTurn(i32),
    RightOfPassage,
    MutualProtection,
    /// A military alliance against this nation.
    AllianceAgainst(String),
    /// An embargo against this nation.
    EmbargoAgainst(String),
}

pub struct DealView {
    pub id: u32,
    pub ours: Vec<DealItem>,
    pub theirs: Vec<DealItem>,
    /// Turns until either side may cancel; 0 once it may.
    pub turns_left: i32,
}

pub struct TreatySideView {
    pub gold: i32,
    pub technologies: Vec<(Tech, String)>,
    pub cities: Vec<(u32, String)>,
    /// Gold per turn this side can still promise.
    pub spare_income: i32,
    /// Spare copies it could send; empty unless the capitals are connected.
    pub luxuries: Vec<Resource>,
    pub strategics: Vec<Resource>,
    /// Whether this side could grant Right of Passage now.
    pub can_grant_passage: bool,
    pub workers: Vec<TreatyWorker>,
    /// Civilizations this side could introduce to the other.
    pub contacts: Vec<(usize, String)>,
    /// Civilizations this side could promise to stop trading with.
    pub embargo_targets: Vec<(usize, String)>,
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

#[derive(Clone)]
pub struct UnitActionView {
    pub unit_kind: UnitKind,
    /// A Leader that rushes Great Wonders instead of fighting.
    pub scientific: bool,
    pub owner: usize,
    pub x: i32,
    pub y: i32,
    pub work_left: i32,
    pub upgrade: Option<(UnitKind, i32, bool)>,
    pub paradrop: bool,
    pub bombard: bool,
    pub precision_bombard: bool,
    pub air_superiority: bool,
    pub rebase: bool,
    pub recon: bool,
    pub has_order: bool,
    pub capture_units: bool,
    pub form_army: bool,
    pub cities: Vec<UnitCityActionView>,
    pub nuclear_weapon: bool,
    pub nuclear_strike: bool,
    pub transport_action: Option<TransportAction>,
    pub unload_all: bool,
    pub can_connect: bool,
    pub can_patrol: bool,
    pub found_city: Option<bool>,
    /// Offered with `road_work`; `true` when it can start now.
    pub road_action: Option<bool>,
    pub road_work: WorkKind,
    /// Offered with `irrigation_work`; `true` when it can start now.
    pub irrigation_action: Option<bool>,
    pub irrigation_work: WorkKind,
    /// Offered with `mine_work`; `true` when it can start now.
    pub mine_action: Option<bool>,
    pub mine_work: WorkKind,
    pub terrain_work: Vec<WorkKind>,
    pub clean_targets: Vec<Contamination>,
    pub base_work: Vec<Base>,
    pub pillage_targets: Vec<PillageTarget>,
    pub fortify: bool,
    pub set_home_city: bool,
    pub automate: bool,
    /// Automation explores rather than improving terrain.
    pub automate_explores: bool,
    pub can_disband: bool,
    pub disband_cities: Vec<(u32, String)>,
}

#[derive(Clone)]
pub struct UnitCityActionView {
    pub id: u32,
    pub name: String,
    pub can_airlift: bool,
    pub can_join: bool,
    pub can_complete_production: bool,
}

/// City identity needed by the minimap, with civilization color already resolved.
pub struct MinimapCityView {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub owner: usize,
}

pub struct MinimapTileView {
    pub terrain: Terrain,
    pub owner: Option<usize>,
    pub seen: bool,
    pub visible: bool,
}

/// Display-ready tile state for the map painter. Strategic resources are
/// filtered here so the renderer does not need to query campaign rules.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderTileView {
    pub terrain: Terrain,
    pub base_terrain: TerrainBase,
    pub resource: Option<Resource>,
    pub hut: bool,
    /// A burned city: 0, 1 or 2 by its size.
    pub ruins: Option<u8>,
    pub river_edges: u8,
    pub road: bool,
    pub railroad: bool,
    pub irrigation: bool,
    pub farmland: bool,
    pub pollution: bool,
    pub fallout: bool,
    pub craters: bool,
    /// A volcano in sight giving warning.
    pub smoking: bool,
    pub base: Option<Base>,
    pub mine: bool,
    pub oil_well: bool,
    pub oil_platform: bool,
    pub seen: bool,
    pub visible: bool,
}

/// One luxury reaching a city.
#[derive(Clone)]
pub struct CityLuxury {
    pub resource: Resource,
    pub copies: i32,
    /// Citizens this one adds, which grows down the list with a Marketplace.
    pub faces: i32,
}

/// Something built on or affecting a tile that the Terrain Info panel lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileFeature {
    River,
    Road,
    Railroad,
    Irrigation,
    Farmland,
    Mine,
    OilWell,
    OilPlatform,
    Pollution,
    Fallout,
    Craters,
}

/// What the Terrain Info card says about a tile.
pub struct TileInfoView {
    pub terrain: Terrain,
    /// The resource, if the player can see it.
    pub resource: Option<Resource>,
    pub base: Option<Base>,
    pub features: Vec<TileFeature>,
    pub food: i32,
    pub shields: i32,
    pub gold: i32,
}

pub struct SelectableUnitView {
    pub id: u32,
    pub transported: bool,
}

pub struct UnitFidgetView {
    pub id: u32,
    pub kind: UnitKind,
    pub dress: UnitDress,
    pub state: UnitState,
    pub working: bool,
}

pub struct MusicCueView {
    pub era: TechEra,
    pub culture_group: i32,
}

/// Render-ready copy of a transient simulation event. It replaces campaign
/// entity records with the same projections used by the normal world painter.
#[derive(Clone)]
pub enum PresentationEventView {
    Eruption {
        x: i32,
        y: i32,
        duration: f64,
    },
    Celebration {
        x: i32,
        y: i32,
        city: String,
        ended: bool,
        duration: f64,
    },
    Move {
        unit: RenderedUnitView,
        from: (i32, i32),
        to: (i32, i32),
        duration: f64,
    },
    Capture {
        unit: RenderedUnitView,
        duration: f64,
    },
    FoundCity {
        unit: RenderedUnitView,
        duration: f64,
    },
    WorkStarted {
        unit: RenderedUnitView,
        kind: WorkKind,
        duration: f64,
    },
    Fortify {
        unit: RenderedUnitView,
        duration: f64,
    },
    EnterHut {
        unit: RenderedUnitView,
        duration: f64,
    },
    Combat(Box<CombatPresentationView>),
    Shot(Box<ShotPresentationView>),
    AirMission(Box<AirMissionPresentationView>),
}

#[derive(Clone)]
pub enum AirMissionPresentationKind {
    Bombard {
        defender: Option<(RenderedUnitView, i32, i32)>,
        city: Option<RenderedCityView>,
    },
    CruiseMissileStrike {
        defender: Option<(RenderedUnitView, i32, i32)>,
        city: Option<RenderedCityView>,
    },
    NuclearStrike {
        intercepted_by_sdi: bool,
    },
    Recon,
    Rebase,
    SamIntercept {
        shot_down: bool,
    },
    AaUnitIntercept {
        aa_unit: RenderedUnitView,
        shot_down: bool,
    },
}

#[derive(Clone)]
pub struct AirMissionPresentationView {
    pub aircraft: RenderedUnitView,
    pub from: (i32, i32),
    pub to: (i32, i32),
    pub outbound_facing: u8,
    pub return_facing: u8,
    pub kind: AirMissionPresentationKind,
    /// Duration of each flight leg (`from -> to` and, when applicable, `to -> from`).
    pub fly_duration: f64,
    /// Duration of the target-tile action (bombing run, SAM strike, AA fire).
    pub action_duration: f64,
    /// Duration of the post-action crash clip when shot down.
    pub outcome_duration: f64,
    pub duration: f64,
}

#[derive(Clone)]
pub struct CombatPresentationView {
    pub attacker: RenderedUnitView,
    pub defender: RenderedUnitView,
    pub hp: Vec<(i32, i32)>,
    pub battle_ended: bool,
    pub city: Option<RenderedCityView>,
    pub trajectory: Option<crate::sim::presentation::Trajectory>,
    /// Client may replace these defaults with the resolved source clip timings.
    pub round_durations: Vec<f64>,
    pub result_duration: f64,
    pub impact_duration: f64,
    pub duration: f64,
}

#[derive(Clone)]
pub struct ShotPresentationView {
    pub attacker: RenderedUnitView,
    pub target: (i32, i32),
    pub city: Option<RenderedCityView>,
    pub trajectory: Option<crate::sim::presentation::Trajectory>,
    /// Client may replace these defaults with the resolved source clip timings.
    pub attack_duration: f64,
    pub impact_duration: f64,
    pub duration: f64,
}

impl PresentationEventView {
    pub fn duration(&self) -> f64 {
        match self {
            Self::Eruption { duration, .. }
            | Self::Celebration { duration, .. }
            | Self::Move { duration, .. }
            | Self::Capture { duration, .. }
            | Self::FoundCity { duration, .. }
            | Self::WorkStarted { duration, .. }
            | Self::Fortify { duration, .. }
            | Self::EnterHut { duration, .. } => *duration,
            Self::Combat(combat) => combat.duration,
            Self::Shot(shot) => shot.duration,
            Self::AirMission(mission) => mission.duration,
        }
    }

    pub fn actors(&self) -> impl Iterator<Item = &RenderedUnitView> {
        match self {
            Self::Eruption { .. } | Self::Celebration { .. } => [None, None],
            Self::Move { unit, .. }
            | Self::Capture { unit, .. }
            | Self::FoundCity { unit, .. }
            | Self::WorkStarted { unit, .. }
            | Self::Fortify { unit, .. }
            | Self::EnterHut { unit, .. } => [Some(unit), None],
            Self::Combat(combat) => [Some(&combat.attacker), Some(&combat.defender)],
            Self::Shot(shot) => [Some(&shot.attacker), None],
            Self::AirMission(mission) => match &mission.kind {
                AirMissionPresentationKind::Bombard {
                    defender: Some((defender, _, _)),
                    ..
                }
                | AirMissionPresentationKind::CruiseMissileStrike {
                    defender: Some((defender, _, _)),
                    ..
                } => [Some(&mission.aircraft), Some(defender)],
                AirMissionPresentationKind::AaUnitIntercept { aa_unit, .. } => {
                    [Some(&mission.aircraft), Some(aa_unit)]
                }
                _ => [Some(&mission.aircraft), None],
            },
        }
        .into_iter()
        .flatten()
    }
}

/// City management data with all model lookups and production rules resolved.
pub struct CityManagerView {
    pub id: u32,
    pub name: String,
    pub owner: usize,
    pub x: i32,
    pub y: i32,
    pub era_index: usize,
    /// 0 to 4: American, European, Roman, Mideast, Asian.
    pub culture_group: usize,
    pub size: i32,
    pub culture: i64,
    pub culture_per_turn: i64,
    pub next_border_threshold: Option<i64>,
    pub food: i32,
    pub shields: i32,
    pub production_name: String,
    pub production_cost: i32,
    pub bought_production: bool,
    pub governor: CityGovernor,
    /// The governor's orders.
    pub sheet: super::GovernorSheet,
    pub worklist: Vec<CityWorklistItemView>,
    pub food_net: i32,
    pub shield_net: i32,
    pub disorder: bool,
    pub growth_box: i32,
    pub growth_limited: bool,
    pub rush_cost: Option<i32>,
    pub pop_rush_cost: Option<i32>,
    pub can_draft: bool,
    pub treasury: i32,
    pub luxuries: Vec<CityLuxury>,
    pub buildings: Vec<BuildingProductionView>,
    pub units: Vec<UnitProductionView>,
    pub map_tiles: Vec<CityMapTileView>,
}

/// Displayable city identity and appearance, derived from the current or last
/// observed city state without exposing a campaign `City` record.
#[derive(Clone)]
pub struct RenderedCityView {
    pub id: u32,
    pub name: String,
    pub owner: usize,
    pub x: i32,
    pub y: i32,
    pub size: i32,
    pub civilization_id: Option<String>,
    pub art_style: u8,
    pub art_era: u8,
    pub disorder: bool,
    /// One of ours holding We Love the King Day.
    pub celebrating: bool,
    pub walled: bool,
    /// Buildings Civ III marks beside the city on the map.
    pub harbor: bool,
    pub barracks: bool,
    pub airport: bool,
    pub capital: bool,
    /// The city wears Civ III's espionage shield: our Intelligence Agency, or
    /// a rival's capital we have an embassy or a spy in.
    pub espionage: bool,
    /// Own cities only.
    pub growth: Option<CityGrowth>,
    pub production: Option<CityProduction>,
}

/// How an own city's food box is going, for its map banner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CityGrowth {
    /// Full, and the city may not grow.
    Blocked,
    Turns(i32),
    /// Turns until the city starves.
    Famine(i32),
    Stagnant,
}

/// What an own city is making, for its map banner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CityProduction {
    /// A conversion such as Coinage, which has no completion time.
    Converting(Production),
    /// `turns` is `None` when the item cannot be finished.
    Item {
        production: Production,
        turns: Option<i32>,
    },
}

/// Unit data consumed by world rendering and animation selection.
#[derive(Clone)]
pub struct RenderedUnitView {
    pub id: u32,
    pub kind: UnitKind,
    pub owner: usize,
    pub dress: UnitDress,
    pub x: i32,
    pub y: i32,
    pub facing: u8,
    pub transport: Option<u32>,
    pub is_transporter: bool,
    pub work_kind: Option<WorkKind>,
    pub state: UnitState,
    pub moves_left: i32,
    pub movement_rate: i32,
    pub hp: i32,
    pub max_hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub visible: bool,
    pub context: Option<UnitContextView>,
}

pub struct CityWorklistItemView {
    pub production: Production,
    pub name: String,
    pub target: Production,
    pub target_name: String,
    pub available: bool,
}

pub struct BuildingProductionView {
    pub building: Building,
    pub name: &'static str,
    /// Shields this city's owner pays, after trait and difficulty discounts.
    pub cost: i32,
    pub blocker: Option<String>,
    pub built: bool,
    pub can_change: bool,
    pub can_queue: bool,
    pub sale_price: Option<i32>,
}

pub struct UnitProductionView {
    pub kind: UnitKind,
    pub cost: i32,
    pub available: bool,
    pub can_change: bool,
    pub can_queue: bool,
}

pub struct CityMapTileView {
    pub dx: i32,
    pub dy: i32,
    pub x: i32,
    pub y: i32,
    pub is_city: bool,
    pub seen: bool,
    pub worked: bool,
    pub can_assign: bool,
    pub yields: (i32, i32, i32),
}

mod city;
mod diplomacy;
mod map;
mod navigation;
mod panels;
mod units;

#[cfg(test)]
mod tests {
    use super::super::{Command, HUMAN, Simulation, UnitOrder};
    use super::*;

    #[test]
    fn unit_context_projection_includes_rule_and_map_values() {
        let sim = Simulation::new(crate::test_support::seeded_map());
        let unit = sim.units_owned_by(HUMAN).next().unwrap();
        let view = sim.unit_context_view(unit);
        assert_eq!(view.kind, unit.kind);
        assert_eq!(view.owner, unit.owner);
        assert_eq!(view.moves_left, unit.moves_left);
        assert_eq!(view.terrain_name, sim.tile(unit.x, unit.y).terrain.name());
    }

    #[test]
    fn selectable_units_skip_automated_sentry_and_fortifying_or_fortified_units() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        for unit in &mut sim.units {
            if unit.owner == HUMAN {
                unit.moves_left = 0;
            }
        }

        let automated = sim.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == automated)
            .unwrap()
            .automated = true;

        let sentry = sim.spawn_unit(HUMAN, UnitKind::Warrior, 11, 20);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == sentry)
            .unwrap()
            .state = UnitState::Sentry;

        let fortified_military = sim.spawn_unit(HUMAN, UnitKind::Warrior, 12, 20);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == fortified_military)
            .unwrap()
            .state = UnitState::Fortified;

        let fortifying_worker = sim.spawn_unit(HUMAN, UnitKind::Worker, 15, 20);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == fortifying_worker)
            .unwrap()
            .state = UnitState::Fortifying;

        let worker = sim.spawn_unit(HUMAN, UnitKind::Worker, 13, 20);

        let ordinary_military = sim.spawn_unit(HUMAN, UnitKind::Warrior, 14, 20);

        let selectable: Vec<u32> = sim
            .selectable_units_view()
            .into_iter()
            .map(|unit| unit.id)
            .collect();

        assert!(!selectable.contains(&automated));
        assert!(!selectable.contains(&sentry));
        assert!(!selectable.contains(&fortified_military));
        assert!(!selectable.contains(&fortifying_worker));
        assert!(selectable.contains(&worker));
        assert!(selectable.contains(&ordinary_military));
    }

    #[test]
    fn selectable_units_skip_units_with_active_goto_orders() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let unit_id = sim.units_owned_by(HUMAN).next().unwrap().id;
        let unit = sim
            .units
            .iter_mut()
            .find(|unit| unit.id == unit_id)
            .unwrap();
        unit.moves_left = 1;
        unit.work_left = 0;
        unit.automated = false;
        unit.state = UnitState::Idle;
        sim.goto_orders.set(unit_id, (0, 0));

        assert!(
            !sim.selectable_units_view()
                .iter()
                .any(|unit| unit.id == unit_id)
        );

        sim.goto_orders.cancel(unit_id);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == unit_id)
            .unwrap()
            .order = Some(UnitOrder::Patrol {
            origin: (1, 1),
            destination: (2, 2),
            returning: false,
        });
        assert!(
            !sim.selectable_units_view()
                .iter()
                .any(|unit| unit.id == unit_id)
        );
    }

    #[test]
    fn settlers_found_and_explore_while_workers_keep_terrain_work() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.visible = true;
        }
        let settler = sim.spawn_unit(HUMAN, UnitKind::Settler, 12, 24);
        let worker = sim.spawn_unit(HUMAN, UnitKind::Worker, 14, 24);

        let view = sim.unit_action_view(settler).unwrap();
        assert!(view.found_city.is_some());
        assert!(
            view.automate && view.automate_explores,
            "Settlers explore, not work"
        );
        assert!(view.road_action.is_none());
        assert!(view.irrigation_action.is_none());
        assert!(view.mine_action.is_none());
        assert!(view.terrain_work.is_empty());

        let view = sim.unit_action_view(worker).unwrap();
        assert!(view.found_city.is_none());
        assert!(!view.automate_explores);
        assert!(view.road_action.is_some());
        assert!(view.irrigation_action.is_some());
        assert!(view.mine_action.is_some());

        // Exploring never founds a city.
        sim.units
            .iter_mut()
            .find(|u| u.id == settler)
            .unwrap()
            .automated = true;
        sim.run_automated_unit(settler);
        assert!(sim.cities.is_empty());
    }

    #[test]
    fn government_projection_carries_rates_cap_and_lock() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let player = &sim.players[HUMAN];
        let max = player.government.max_rate();
        let view = sim.government_view(HUMAN).unwrap();
        assert_eq!(view.rates, player.rates);
        assert_eq!(view.max_rate, max);
        assert!(!view.rates_locked);

        sim.players[HUMAN].government = Government::during_revolution();
        let view = sim.government_view(HUMAN).unwrap();
        assert_eq!(view.rates, [0, 0, 100]);
        assert!(view.rates_locked);
    }

    #[test]
    fn top_bar_projection_contains_display_values_and_control_state() {
        let sim = Simulation::new(crate::test_support::seeded_map());
        let player = &sim.players[HUMAN];
        let view = sim.top_bar_view(HUMAN).unwrap();
        assert_eq!(view.year, sim.year);
        assert_eq!(view.gold, player.gold);
        assert_eq!(view.government_name, player.government.name());
        assert_eq!(view.research_name, player.researching.name());
        assert_eq!(view.spaceship_status, sim.spaceship_status(HUMAN));
        assert!(sim.top_bar_view(usize::MAX).is_none());
    }

    #[test]
    fn leader_action_view_offers_complete_production_only_where_legal() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.players[HUMAN].known = Tech::all().collect();
        game.create_city(HUMAN, 20, 24);
        let city = game.cities[0].id;
        let leader = game.spawn_unit(HUMAN, UnitKind::Leader, 20, 24);
        game.units
            .iter_mut()
            .find(|unit| unit.id == leader)
            .unwrap()
            .scientific = true;
        game.refresh_visibility();
        let offered = |game: &Simulation| {
            game.unit_action_view(leader)
                .unwrap()
                .cities
                .iter()
                .any(|entry| entry.id == city && entry.can_complete_production)
        };

        game.cities[0].production = Production::Building(Building::PYRAMIDS);
        game.cities[0].shields = 0;
        assert!(offered(&game), "a wonder in the Leader's own city");

        game.units
            .iter_mut()
            .find(|unit| unit.id == leader)
            .unwrap()
            .scientific = false;
        assert!(
            !offered(&game),
            "a military Leader is not offered a Great Wonder"
        );
        game.cities[0].production = Production::Building(Building::TEMPLE);
        assert!(
            offered(&game),
            "a military Leader is offered an improvement"
        );
        game.units
            .iter_mut()
            .find(|unit| unit.id == leader)
            .unwrap()
            .scientific = true;
        game.cities[0].production = Production::Building(Building::PYRAMIDS);

        game.cities[0].production = Production::Building(Building::COINAGE);
        assert!(!offered(&game), "Coinage is never offered");

        game.cities[0].production = Production::Unit(UnitKind::Warrior);
        assert!(!offered(&game), "units are never offered");

        game.cities[0].production = Production::Building(Building::PYRAMIDS);
        game.tile_mut(20, 24).visible = false;
        assert!(!offered(&game), "a city hidden by fog is not offered");
        game.tile_mut(20, 24).visible = true;

        assert!(game.apply(Command::CompleteProduction {
            unit_id: leader,
            city_id: city,
        }));
        assert!(
            game.unit_action_view(leader).is_none(),
            "the Leader is used up"
        );
    }

    #[test]
    fn minimap_city_projection_resolves_owner_civilization_identity() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        let city = sim.cities.last().unwrap();
        let view = sim
            .minimap_city_views()
            .into_iter()
            .find(|view| view.id == city.id)
            .unwrap();
        assert_eq!((view.x, view.y, view.owner), (city.x, city.y, city.owner));
        assert_eq!(sim.player_team_palette_view(view.owner), Some(1));
    }

    #[test]
    fn city_manager_projection_resolves_forecast_and_production_controls() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        let city = sim.cities.last().unwrap();
        let city_id = city.id;
        let forecast = sim.city_forecast(city);
        let view = sim.city_manager_view(city_id).unwrap();
        assert_eq!(view.name, city.name);
        assert_eq!(view.size, city.size);
        assert_eq!(view.food, city.food);
        assert_eq!(view.shields, city.shields);
        assert_eq!(view.production_name, city.production.name());
        assert_eq!(view.production_cost, city.production.cost());
        assert_eq!(
            view.food_net,
            forecast.food_surplus(city.size, forecast.support.food)
        );
        assert_eq!(view.shield_net, forecast.shield_surplus());
        assert_eq!(view.growth_box, Simulation::growth_box(city.size));
        assert_eq!(view.growth_limited, city.size >= sim.city_size_limit(city));
        assert_eq!(view.map_tiles.len(), sim.map_city_radius(city).count());
        assert!(view.units.iter().any(|unit| unit.kind == UnitKind::Settler));
        assert!(sim.city_manager_view(u32::MAX).is_none());
    }

    #[test]
    fn city_map_labels_use_the_worked_tile_rules() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        sim.players[HUMAN].government = Government::DESPOTISM;
        let city_id = sim.cities.last().unwrap().id;
        let positions: Vec<_> = sim
            .map_city_radius(sim.city_by_id(city_id).unwrap())
            .filter(|&(dx, dy, _, _)| (dx, dy) != (0, 0))
            .take(4)
            .map(|(_, _, x, y)| (x, y))
            .collect();
        for (index, &(x, y)) in positions.iter().enumerate() {
            let tile = sim.tile_mut(x, y);
            tile.seen = index != 3;
            tile.visible = tile.seen;
            tile.terrain = if index == 0 {
                Terrain::Coast
            } else {
                Terrain::Plains
            };
            tile.resource = if index == 1 {
                Some(Resource::Wheat)
            } else {
                None
            };
            tile.road = index == 2;
            tile.irrigation = index == 2;
        }
        let city = sim.city_by_id(city_id).unwrap();
        let view = sim.city_manager_view(city_id).unwrap();
        let shown_yields = |(x, y)| {
            view.map_tiles
                .iter()
                .find(|tile| (tile.x, tile.y) == (x, y))
                .unwrap()
                .yields
        };
        for &(x, y) in &positions[..3] {
            assert_eq!(
                shown_yields((x, y)),
                sim.city_tile_yields(city, x, y, false, None)
            );
        }
        // Despotism cuts the Wheat Plains' three food to two; the raw tile
        // yield does not.
        let (x, y) = positions[1];
        assert_ne!(shown_yields((x, y)), sim.tile(x, y).yields());
        assert_eq!(shown_yields(positions[3]), (0, 0, 0));
    }

    #[test]
    fn movement_order_buttons_and_commands_share_actor_eligibility() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        let start = (10, 24);
        let target = game
            .map_wrap
            .eight_way_neighbor(start.0, start.1, 1)
            .unwrap();
        for (x, y) in [start, target] {
            let tile = game.tile_mut(x, y);
            tile.terrain = Terrain::Grassland;
            tile.road = false;
        }
        let id = game.spawn_unit(HUMAN, UnitKind::Worker, start.0, start.1);
        game.refresh_visibility();

        assert!(!game.unit_action_view(id).unwrap().can_patrol);
        assert!(!game.apply(Command::Patrol(id, target.0, target.1)));
        assert!(game.unit_action_view(id).unwrap().can_connect);
        assert!(game.apply(Command::Work(id, WorkKind::Road)));
        assert!(!game.unit_action_view(id).unwrap().can_connect);
        assert!(!game.apply(Command::Connect(id, target.0, target.1)));
        assert_eq!(game.unit_by_id(id).unwrap().work_kind, Some(WorkKind::Road));

        game.units.clear();
        let guard = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
        game.refresh_visibility();
        assert!(game.unit_action_view(guard).unwrap().can_patrol);
        assert!(game.apply(Command::Patrol(guard, target.0, target.1)));
        assert!(!game.unit_action_view(guard).unwrap().can_patrol);
    }

    #[test]
    fn found_city_button_and_command_share_movement_and_treaty_checks() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.tile_mut(20, 24).terrain = Terrain::Grassland;
        let id = sim.spawn_unit(HUMAN, UnitKind::Settler, 20, 24);
        let moves = sim.units[0].moves_left;
        sim.units[0].moves_left = 0;
        assert_eq!(sim.unit_action_view(id).unwrap().found_city, Some(false));
        assert!(!sim.apply(Command::FoundCity(id)));

        sim.units[0].moves_left = moves;
        sim.sign_pact(HUMAN, 1, Pact::Peace);
        sim.tile_mut(20, 24).owner = Some(1);
        assert_eq!(sim.unit_action_view(id).unwrap().found_city, Some(false));
        assert!(!sim.apply(Command::FoundCity(id)));

        sim.tile_mut(20, 24).owner = None;
        assert_eq!(sim.unit_action_view(id).unwrap().found_city, Some(true));
        assert!(sim.apply(Command::FoundCity(id)));
    }

    #[test]
    fn city_map_updates_on_discovery_and_remembers_tiles_until_seen_again() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        let id = sim.cities.last().unwrap().id;
        let (_, _, x, y) = sim
            .map_city_radius(sim.city_by_id(id).unwrap())
            .find(|&(dx, dy, _, _)| (dx, dy) != (0, 0))
            .unwrap();
        let tile = sim.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.resource = None;
        tile.river = false;
        tile.seen = false;
        tile.visible = false;
        let city_tile = |sim: &Simulation| {
            sim.city_manager_view(id)
                .unwrap()
                .map_tiles
                .into_iter()
                .find(|tile| (tile.x, tile.y) == (x, y))
                .unwrap()
        };
        assert!(!city_tile(&sim).seen);
        assert!(!sim.render_tile_view(x, y).seen);
        let tile = sim.tile_mut(x, y);
        tile.seen = true;
        tile.visible = true;
        sim.remember_visible_human_tiles();
        let discovered = city_tile(&sim);
        assert!(discovered.seen);
        assert!(sim.render_tile_view(x, y).visible);
        let tile = sim.tile_mut(x, y);
        tile.visible = false;
        tile.terrain = Terrain::Mountains;
        assert_eq!(sim.render_tile_view(x, y).terrain, Terrain::Grassland);
        let remembered = city_tile(&sim);
        assert!(remembered.seen);
        assert_eq!(remembered.yields, discovered.yields);
        sim.tile_mut(x, y).visible = true;
        assert_eq!(sim.render_tile_view(x, y).terrain, Terrain::Mountains);
        assert_ne!(city_tile(&sim).yields, discovered.yields);
    }

    #[test]
    fn map_painter_projection_filters_undiscovered_strategic_resources() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.players[HUMAN].known.clear();
        let tile = sim.tile_mut(20, 20);
        tile.terrain = Terrain::Plains;
        tile.resource = Some(Resource::Iron);
        tile.road = true;
        tile.seen = true;
        tile.visible = true;

        let hidden = sim.render_tile_view(20, 20);
        assert_eq!(hidden.resource, None);
        assert!(hidden.road);
        assert_eq!(hidden.terrain, Terrain::Plains);

        sim.players[HUMAN].known.push(Tech::IRON_WORKING);
        assert_eq!(sim.render_tile_view(20, 20).resource, Some(Resource::Iron));
    }

    /// Manual timing probe: `cargo test --release -- --ignored --nocapture projection_timing`.
    #[test]
    #[ignore]
    fn projection_timing_probe() {
        use std::time::Instant;
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let w = sim.map_wrap.width();
        let h = sim.map_wrap.height();
        let players = sim.players.len().max(1);
        let mut n = 0;
        for y in (2..h - 2).step_by(3) {
            for x in (0..w).step_by(3) {
                if sim.tile(x, y).terrain.is_water() {
                    continue;
                }
                sim.create_city(n % players, x, y);
                sim.spawn_unit(n % players, UnitKind::all_slice()[n % 20], x, y);
                sim.spawn_unit(n % players, UnitKind::all_slice()[(n + 7) % 20], x + 1, y);
                n += 1;
            }
        }
        crate::sim::ui_review::ReviewFixture::new(&mut sim).reveal_all_tiles();
        println!(
            "map {w}x{h}, cities {}, units {}",
            sim.cities.len(),
            sim.units.len()
        );
        let reps = 200u32;
        let time = |name: &str, f: &dyn Fn()| {
            let t = Instant::now();
            for _ in 0..reps {
                f();
            }
            println!(
                "{name:32} {:>9.1} us/call",
                t.elapsed().as_secs_f64() * 1e6 / reps as f64
            );
        };
        let id = sim.cities[0].id;
        time("city_manager_view", &|| {
            std::hint::black_box(sim.city_manager_view(id));
        });
        time("minimap_city_views", &|| {
            std::hint::black_box(sim.minimap_city_views());
        });
        time("render_cities", &|| {
            std::hint::black_box(sim.render_cities());
        });
        let tiles: std::collections::HashSet<(i32, i32)> = (0..40)
            .flat_map(|y| (0..60).map(move |x| (x % w, y % h)))
            .collect();
        let view: std::collections::HashSet<(i32, i32)> = (10..24)
            .flat_map(|y| (4..24).map(move |x| (x, y)))
            .collect();
        time("render_city_markers (sources)", &|| {
            std::hint::black_box(sim.render_city_markers());
        });
        time("rendered_city_views_in (20x14)", &|| {
            std::hint::black_box(sim.rendered_city_views_in(&view));
        });
        time("rendered_unit_views_in (20x14)", &|| {
            std::hint::black_box(sim.rendered_unit_views_in(&view));
        });
        time("rendered_unit_views_in (60x40)", &|| {
            std::hint::black_box(sim.rendered_unit_views_in(&tiles));
        });
        time("render_tile_view x(60x40)", &|| {
            for &(x, y) in &tiles {
                std::hint::black_box(sim.render_tile_view(x, y));
            }
        });
    }
}
