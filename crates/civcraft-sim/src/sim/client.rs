//! What the desktop client imports from the simulation (`desktop` feature).
//!
//! The desktop crate reaches the simulation only through this module: the
//! [`ClientSimulation`] boundary, the read-only views it returns, and the
//! shared gameplay vocabulary those views and [`Command`]s are written in.
//! Desktop-only exports live here rather than at the crate root, so the root
//! carries no `desktop` gates.

pub use super::client_api::{ClientSimulation, CommandOutcome, CompletedTurn};
pub use super::client_views::{
    AirStatus, ArmyView, Attitude, BestCity, BuildChoice, BuildSection, Citizen, CityGrowth,
    CityListRow, CityManagerView, CityProduction, CultureCity, CultureView, DealItem,
    DemographicsView, DiplomacyMeetingView, DiplomacyRivalView, DomesticView, ForeignLeader,
    ForeignView, GovernmentView, LeaderRole, ListedUnit, MilitaryView, MinimapCityView,
    MinimapTileView, MovePoints, MusicCueView, Nation, NationStanding, Race, RenderTileView,
    RenderedCityView, RenderedUnitView, ResearchProgressView, ScienceStandingView,
    SelectableUnitView, SpaceshipAssemblyView, SpaceshipPartView, StandingsView, Statistic,
    TechnologyResearchView, TileFeature, TileInfoView, TopBarView, TradeAdvice, TradeBarrier,
    TradePartner, TradeView, TreatyKind, TreatyLink, TreatyWorker, UnitActionView, UnitActivity,
    UnitContextView, UnitDress, UnitFidgetView, UnitGroup, UnitLook,
};
pub use super::commands::CommandRefusal;
pub use super::diplomacy::borders::BorderDemand;
pub use super::diplomacy::deals::DealVerdict;
pub use super::diplomacy::{Concessions, EspionageAssets, EspionageRivalView, VassalTerms};
pub use super::movement::TransportAction;
pub use super::notifications::{Notification, NotificationPriority, ScriptLine};
pub use super::observed_map::ObservedCity;
pub use super::presentation::{
    AirMissionPresentationKind, AirMissionPresentationView, COMBAT_CLIP_SECONDS,
    COMBAT_IMPACT_SECONDS, CombatPresentationView, PresentationEventView, ShotPresentationView,
    Trajectory,
};
pub use super::raze::CaptureDecision;
pub use super::route_preview::{GotoPoint, GotoPreview};
pub use super::save::SaveSummary;
pub use super::united_nations::{Election, ElectionQuestion};
pub use super::urban::buildings::HurryRefusal;
pub use super::urban::conversion::ConversionOffer;
pub use super::verdict::VerdictView;
pub use super::worklist::WORKLIST_LIMIT;

// Shared gameplay vocabulary the views and commands are written in. The
// campaign model `Simulation` is deliberately absent: the client constructs,
// loads and saves campaigns through `ClientSimulation`, so a `pub fn` added to
// `Simulation` does not become desktop API by accident.
pub use super::{
    Base, BuiltUnit, BuiltWonder, CaptureResponse, CityGovernor, CityId, Command, Contamination,
    EspionageMission, EspionageRisk, Frequency, GainedAdvance, GeneralOrder, Government,
    GovernorScopes, GovernorSetting, GovernorSheet, HUMAN, HumanBuildPreferences, Pact,
    PillageTarget, PopulationLimit, Production, ProductionKind, Resource, Scope, Terrain,
    TreatyMap, TreatyOffer, UnitId, UnitKind, UnitState, VictoryKind, VisualEvent, WorkKind,
    WorklistEdit, year_label,
};
pub use crate::sim::economy::{EconomicRates, TradeAllocation};
pub use crate::sim::{DealId, PlayerSlot};
