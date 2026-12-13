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

// --- Defence (E7, E14 as it feeds E7, E19) ---
// The first group is from the design's Constants table; the second belongs
// to the defence step alone.

/// E7: turns ahead a seen enemy unit counts as a threat to a city.
pub(crate) const THREAT_TURNS: i32 = 2;
/// E7: units in a campaign come back when a city's threat exceeds its
/// defenders by this many.
pub(crate) const RECALL_MARGIN: f64 = 1.0;
/// E14: a seen enemy unit counts `1 + THREAT_AGGRESSION · aggression` times.
pub(crate) const THREAT_AGGRESSION: f64 = 0.5;
/// E5, E8: tiles within which an aggressive neighbour raises a garrison.
pub(crate) const HOLD_DISTANCE: i32 = 8;
/// E4 city value: per citizen, and for a capital (`K_WONDER` waits for a
/// way to tell great wonders from the view).
pub(crate) const K_SIZE: f64 = 10.0;
pub(crate) const K_CAPITAL: f64 = 50.0;
/// E19: a unit below this share of its hit points heals...
pub(crate) const HEAL_AT: f64 = 0.5;
/// ... and rejoins at this share.
pub(crate) const HEAL_DONE: f64 = 0.9;

/// E14: the expectation every rival starts from, before its traits.
pub(crate) const PRIOR_BASE: f64 = 0.3;
/// E14 aggression changes by trait: Militaristic, Expansionist, Religious.
pub(crate) const AGGRESSION_MILITARISTIC: f64 = 0.25;
pub(crate) const AGGRESSION_EXPANSIONIST: f64 = 0.05;
pub(crate) const AGGRESSION_RELIGIOUS: f64 = -0.05;
/// E8: a neighbour expected at least this aggressive raises the garrison of
/// our cities within `HOLD_DISTANCE` of its cities (only the Militaristic
/// prior reaches it before learning).
pub(crate) const AGGRESSIVE_AT: f64 = 0.5;
/// E7: gold a rush must leave in the treasury.
pub(crate) const RUSH_RESERVE_GOLD: i32 = 30;
/// E7: a city is hurried only while at most this many of its defenders are
/// missing in time; one shorter of more is taken as lost, and kept from
/// draining the treasury.
pub(crate) const RUSH_MAX_GAP: usize = 2;
/// E7: Civ III's gold per missing shield (`RULE` `shieldCostInGold`),
/// doubled for an empty box, until the view gives the rush price.
pub(crate) const RUSH_GOLD_PER_SHIELD: i32 = 4;
/// E7: under a government that hurries with citizens, only a city at least
/// this big is hurried against a war threat.
pub(crate) const POP_RUSH_MIN_SIZE: i32 = 3;
/// E7: an enemy unit is looked at only within this many of its moves of a
/// city (roads move three times as far), before a route is searched.
pub(crate) const THREAT_SEARCH_FACTOR: i32 = 3;
/// E19: the most turns a wounded unit travels to a city to heal; farther, it
/// heals where it stands.
pub(crate) const HEAL_TRAVEL_MAX: i32 = 4;
