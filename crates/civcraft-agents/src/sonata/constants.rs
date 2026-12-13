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
/// E10's `V` for each government, in percent of Despotism, for E16's value
/// of a government not yet available (the view estimates only those the
/// seat may adopt now). `(government, value at peace, value at war)`.
/// Despotism's tile penalty holds a city's food at what its citizens eat,
/// so leaving it is worth more than its yields alone; the values are
/// guesses, set so that Monarchy is researched early.
pub(crate) const GOVERNMENT_VALUES: [(Government, f64, f64); 7] = [
    (Government::DESPOTISM, 100.0, 100.0),
    (Government::MONARCHY, 140.0, 140.0),
    (Government::FEUDALISM, 130.0, 137.0),
    (Government::COMMUNISM, 145.0, 145.0),
    (Government::FASCISM, 130.0, 140.0),
    (Government::REPUBLIC, 160.0, 130.0),
    (Government::DEMOCRACY, 165.0, 125.0),
];
/// Turns of income a per-turn gold clause is worth in a deal.
pub(crate) const GOLD_PER_TURN_TURNS: i32 = 10;
/// Settlers on the way at once: one, plus one per this many cities.
pub(crate) const CITIES_PER_EXTRA_SETTLER: usize = 3;
/// Explorers are built only before this turn.
pub(crate) const EXPLORE_BUILD_UNTIL: u32 = 80;

/// The most units listed in one plan.
pub(crate) const MAX_PLAN_UNITS: usize = 64;
/// The most unit assignments kept.
pub(crate) const MAX_ASSIGNMENTS: usize = 2048;
/// The most rivals remembered.
pub(crate) const MAX_RIVALS: usize = 32;

// --- Economy step (wave 2): E3, E8, E9, E10, E15, E16, E17 ---
//
// The first group is from the design's Constants table; the second is this
// step's own, where the design names a rule but no number (or a view query
// is missing). None comes from a Civ III or Freeciv source.

/// E15: the treasury keeps this many turns of upkeep.
pub(crate) const RESERVE_TURNS: i32 = 10;
/// E15: turns over which a short reserve is refilled.
pub(crate) const RESERVE_REFILL_TURNS: i32 = 10;
/// E16: the research goal lies at most this many unknown advances away.
pub(crate) const GOAL_DEPTH: usize = 4;

/// E15: the highest luxury share tried before entertainers take over, in
/// percent (also capped by the government's maximum rate). The design's
/// "luxury cap"; a whole empire's luxury is dear for one rioting city.
pub(crate) const LUXURY_CAP: i32 = 40;
/// E15: what an entertainer costs per turn in yield (the tile it leaves),
/// against the trade a luxury share takes.
pub(crate) const ENTERTAINER_COST: f64 = 3.0;
/// E15: buildings sold (or reserve units disbanded) at most in one turn to
/// keep the treasury out of debt.
pub(crate) const MAX_SALES_PER_TURN: usize = 3;
/// E9: the tax share new upkeep may count on, in percent (more if the tax
/// is already higher), so buildings do not crowd out science.
pub(crate) const BUILD_TAX_CAP: i32 = 70;
/// E15: gold kept in hand beyond the forecast before a building is sold to
/// avoid a forced loss.
pub(crate) const TREASURY_FLOOR: i32 = 3;
/// Gold above `TREASURY_FLOOR` the guard keeps, for the forecast's error
/// (about 20 gold short in seed 5's late war).
pub(crate) const GUARD_MARGIN: i32 = 20;
/// Units the treasury guard may disband in one turn, after its sales.
pub(crate) const MAX_DISBANDS_PER_TURN: usize = 6;
/// E15: the share of a turn's forecast error folded into the gold model's
/// residual (halves the error each turn).
pub(crate) const RESIDUAL_LEARN: f64 = 0.5;
/// E8: turns in a row with a city starting our turn in disorder that call
/// for the Recover posture.
pub(crate) const RECOVER_DISORDER_TURNS: u8 = 2;
/// E9: what one point of a city's yield is worth per turn, by category, in
/// the same units as food, shields and trade (a content face, a culture
/// point).
pub(crate) const CONTENT_VALUE: f64 = 3.0;
pub(crate) const CULTURE_VALUE: f64 = 0.5;
/// E9: what a Great Wonder is worth per turn beyond its culture.
pub(crate) const WONDER_VALUE: f64 = 6.0;
/// E9: per-turn value lost per gold of upkeep.
pub(crate) const UPKEEP_WEIGHT: f64 = 1.5;
/// E9: a build taking longer than this many turns is not started.
pub(crate) const MAX_BUILD_TURNS: f64 = 60.0;
/// E9: a Great Wonder is started only in a city making at least this many
/// shields, and in one city at a time.
pub(crate) const WONDER_MIN_SHIELDS: i32 = 6;
/// E16: what an advance on the posture's military ladder is worth in War.
pub(crate) const MILITARY_TECH_VALUE: f64 = 20.0;
/// E17: candidate frontier tiles whose travel time is planned exactly.
pub(crate) const FRONTIER_TRIES: usize = 6;
/// E10: governments whose war weariness rating (conquests.biq GOVT, as
/// AGENTS.md records it) makes a war cost content citizens.
pub(crate) const WEARY_GOVERNMENTS: [(Government, f64); 3] = [
    (Government::REPUBLIC, 1.0),
    (Government::FEUDALISM, 1.0),
    (Government::DEMOCRACY, 2.0),
];
/// E10: the share of `V` a war weariness rating point costs at war.
pub(crate) const WEARINESS_SHARE: f64 = 0.15;
/// E15/E10: each government's free unit support per town (size 1-6), city
/// (7-12) and metropolis (13+), and the gold each unit beyond it costs
/// (conquests.biq GOVT, as `crates/civcraft-rules/src/rules/native/governments.rs`
/// holds it). The view does not publish it; the residual absorbs anything
/// this misses, such as the difficulty's free support.
pub(crate) const UNIT_SUPPORT: [(Government, i32, i32, i32, i32); 8] = [
    (Government::ANARCHY, 0, 0, 0, 1),
    (Government::DESPOTISM, 4, 4, 4, 1),
    (Government::MONARCHY, 2, 4, 8, 1),
    (Government::COMMUNISM, 6, 6, 6, 1),
    (Government::REPUBLIC, 1, 3, 4, 2),
    (Government::DEMOCRACY, 0, 0, 0, 1),
    (Government::FASCISM, 4, 7, 10, 1),
    (Government::FEUDALISM, 5, 2, 1, 3),
];
/// E15's citizen arrangement: the weight of food while a city can grow
/// (shields 2, trade 1), the gain a move must make, and moves per city
/// per turn.
pub(crate) const ARRANGE_FOOD: f64 = 3.0;
pub(crate) const ARRANGE_MARGIN: f64 = 1.0;
pub(crate) const ARRANGE_MOVES: usize = 4;
/// E9: citizens a city keeps after paying for a settler, so expansion
/// does not hold the settling cities at size one; until the seat has
/// `SETTLER_LEAVES_FROM` cities, one is enough.
pub(crate) const SETTLER_LEAVES: i32 = 2;
pub(crate) const SETTLER_LEAVES_FROM: usize = 4;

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
/// Turns of a new defender's gold upkeep a treasury must hold, beyond
/// `RUSH_RESERVE_GOLD`, when the income has no room for it.
pub(crate) const UNIT_CARRY_TURNS: i32 = 20;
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

// Campaigns (E2, E4–E6, E18)
// The first group is from the design's Constants table; the second belongs
// to the campaign step alone, where the design names a rule but no number.

/// E2: a veteran rank adds this share of a unit's cost to its value.
pub(crate) const VETERAN_BONUS: f64 = 0.25;
/// E2: the least chance an attack is made with...
pub(crate) const ATTACK_MIN_ODDS: f64 = 0.60;
/// ... and in a campaign's siege phase.
pub(crate) const SIEGE_MIN_ODDS: f64 = 0.40;
/// E4 city value per resource in the cross (`K_WONDER` waits for a way to
/// tell a rival city's great wonders from the view).
pub(crate) const K_RESOURCE: f64 = 10.0;
/// E5: turns of travel that halve a target's score.
pub(crate) const ETA_SCALE: f64 = 10.0;
/// E5: a target farther than `HOLD_DISTANCE` from our cities counts this
/// share of its score.
pub(crate) const FAR_HOLD_FACTOR: f64 = 0.5;
/// E5: expected kills must exceed the defenders assumed by this factor.
pub(crate) const UNSEEN_MARGIN: f64 = 1.3;
/// E5: a city not in sight is assumed to hold one defender, plus one per
/// this many citizens.
pub(crate) const GARRISON_PER_SIZE: i32 = 4;
/// E8: a rival's remembered strength fades by this factor a turn.
pub(crate) const STRENGTH_DECAY: f64 = 0.95;
/// Siege planning: imagined copies per option, and sieges imagined a turn.
pub(crate) const SIEGE_SAMPLES: u64 = 3;
pub(crate) const SIEGES_IMAGINED: usize = 2;
/// E6: a campaign that has lost more than this share of its committed
/// strength aborts.
pub(crate) const ABORT_LOSS_SHARE: f64 = 0.5;
/// E13: the strength ratio at which a war counts fully, and the target score
/// that makes one worthwhile.
pub(crate) const WAR_RATIO: f64 = 1.5;
pub(crate) const WAR_MIN_SCORE: f64 = 30.0;

/// Campaigns running at once.
pub(crate) const MAX_CAMPAIGNS: usize = 2;
/// Rival cities (the nearest first) whose travel time is planned exactly.
pub(crate) const TARGET_TRIES: usize = 6;
/// Turns a campaign waits for its units to gather before marching anyway.
pub(crate) const MUSTER_WAIT: u32 = 4;
/// The most attackers built for a campaign not yet in reach.
pub(crate) const MUSTER_MAX_BUILD: usize = 4;
/// E18: tiles from a target a bombard unit tries to fire from (the game
/// refuses a shot out of range).
pub(crate) const BOMBARD_REACH: i32 = 2;
/// E5 for a defender not seen: percent added for fortifying, and for a
/// city of 7 to 12 and of 13 or more citizens (conquests.biq RULE, as
/// AGENTS.md records it for bombardment).
pub(crate) const FORTIFY_PERCENT: i32 = 25;
pub(crate) const CITY_SIZE_PERCENT: [i32; 3] = [0, 50, 100];
/// E5: a city seen empty counts as empty only when the force arrives within
/// this many turns; farther away it gets the unseen estimate.
pub(crate) const TRUST_EMPTY_ETA: i32 = 2;
/// Turns a target stays barred after a campaign against it ended without
/// taking it (aborted, expired or wiped out).
pub(crate) const BAR_TURNS: u32 = 16;
