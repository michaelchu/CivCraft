//! Sonata's tunable numbers, in one place.
//!
//! The first group comes from the Constants table of the design
//! (`docs/superpowers/specs/2026-12-12-sonata-ai-design.md`); only those the
//! skeleton uses are here, and later steps add the rest. The second group
//! belongs to the skeleton alone: stand-ins until the view queries the
//! design asks for exist, and limits on searches and saved memory. None comes
//! from a Civ III or Freeciv source. Tune them only with the owner.

use civcraft_sim::agent_api::Government;

// --- From the design's Constants table ---

/// Turns between strategy reviews.
pub(crate) const REVIEW_TURNS: u32 = 8;
/// The most plans kept in memory.
pub(crate) const MAX_PLANS: usize = 32;

/// E3 tile weights (food, shields, trade) in the Ancient era.
pub(crate) const WEIGHTS_ANCIENT: (f64, f64, f64) = (4.0, 2.0, 1.0);
/// E3 tile weights from the Middle Ages on.
pub(crate) const WEIGHTS_LATER: (f64, f64, f64) = (2.0, 2.0, 1.0);
/// E3 bonus for a site on a river or beside a lake.
pub(crate) const B_FRESH_WATER: f64 = 6.0;
/// E3 bonus for a coastal site.
pub(crate) const B_COAST: f64 = 4.0;
/// E3 bonus per luxury or strategic resource in the city's cross.
pub(crate) const B_RESOURCE: f64 = 3.0;
/// E3 penalty per cross tile already in one of our cities' crosses.
pub(crate) const P_OVERLAP: f64 = 2.0;
/// E3 penalty per tile of distance to the capital.
pub(crate) const P_DISTANCE: f64 = 0.5;
/// E3 penalty per turn of settler travel.
pub(crate) const P_TRAVEL: f64 = 1.0;
/// E3: tiles a new site keeps from our other cities.
pub(crate) const MIN_CITY_SPACING: i32 = 3;
/// E8: a site scoring at least this keeps the posture at Expand.
pub(crate) const SITE_MIN_SCORE: f64 = 40.0;
/// E17: what a hut is worth to an explorer, in revealed tiles.
pub(crate) const HUT_BONUS: f64 = 10.0;
/// E17: units an Explore plan holds (one early; one per ocean comes later).
pub(crate) const EXPLORERS: usize = 1;
/// E6: turns a plan may overrun its expected length before it expires.
pub(crate) const EXPIRY_SLACK: u32 = 10;
/// E7: defenders every city keeps.
pub(crate) const MIN_GARRISON: usize = 1;
/// E7: defenders a city on a border or the coast keeps.
pub(crate) const MIN_GARRISON_EXPOSED: usize = 2;
/// E10: turns a government switch must repay its anarchy over.
pub(crate) const HORIZON: f64 = 30.0;
/// E10: the share a switch must clear beyond repaying its anarchy.
pub(crate) const SWITCH_MARGIN: f64 = 0.10;
/// E10: turns after a switch before the government is reviewed again.
pub(crate) const GOV_COMMIT_TURNS: u32 = 24;
/// E11: what we get must exceed what we give by this share.
pub(crate) const DEAL_MARGIN: f64 = 0.10;

// --- Skeleton only ---

/// How many steps out settlers and explorers look.
pub(crate) const SEARCH_RADIUS: i32 = 12;
/// Reachable destinations a unit tries in one search (each costs a path).
pub(crate) const PATH_TRIES: usize = 8;
/// Expected anarchy turns of a revolution in E10, until the view gives them.
pub(crate) const ANARCHY_TURNS_GUESS: f64 = 3.0;
/// E10's `V` for each government, in percent of Despotism, until the view's
/// government estimates exist. `(government, value at peace, value at war)`.
pub(crate) const GOVERNMENT_VALUES: [(Government, f64, f64); 7] = [
    (Government::DESPOTISM, 100.0, 100.0),
    (Government::MONARCHY, 115.0, 115.0),
    (Government::FEUDALISM, 105.0, 112.0),
    (Government::COMMUNISM, 120.0, 120.0),
    (Government::FASCISM, 105.0, 115.0),
    (Government::REPUBLIC, 135.0, 105.0),
    (Government::DEMOCRACY, 140.0, 100.0),
];
/// Turns of income a per-turn gold clause is worth in a deal.
pub(crate) const GOLD_PER_TURN_TURNS: i32 = 10;
/// Settlers on the way at once: one, plus one per this many cities.
pub(crate) const CITIES_PER_EXTRA_SETTLER: usize = 2;
/// Explorers are built only before this turn.
pub(crate) const EXPLORE_BUILD_UNTIL: u32 = 80;

/// The most units listed in one plan.
pub(crate) const MAX_PLAN_UNITS: usize = 64;
/// The most unit assignments kept.
pub(crate) const MAX_ASSIGNMENTS: usize = 2048;
/// The most rivals remembered.
pub(crate) const MAX_RIVALS: usize = 32;
