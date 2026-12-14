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
/// E10: turns a government switch must repay its anarchy over. Wave 8A:
/// 60 (was 30). The gain lasts the rest of the game and the next review of
/// the government is `GOV_COMMIT_TURNS` away at the soonest; 30 turns
/// asked a gain the early governments rarely show in the view's estimate.
/// Wave 14: the gain counts over the turns left in the game
/// (`SeatView::turn_limit` less the turn), at least this many. At a fixed
/// 60 (100 was tried too) the gains the view showed for Monarchy (1 to 10%
/// of `V`, Sonata's many units eating the rest) rarely repaid a six- or
/// seven-turn anarchy, and 11 of 24 games stayed in Despotism for all 200
/// turns. Design choice.
pub(crate) const HORIZON_MIN: f64 = 30.0;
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
/// E9: the tax share new upkeep may count on, in percent, so buildings and
/// units do not crowd out science. Wave 8C: 60, the rest of
/// `SCIENCE_FLOOR` (was 70, and more when the tax was already higher: a
/// ratchet, since the units bought at a higher tax raised it again; seed 7
/// went from 9 units to 45 in 50 turns with seven cities, their upkeep
/// two thirds of the trade, and science at 0).
pub(crate) const BUILD_TAX_CAP: i32 = 100 - SCIENCE_FLOOR;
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

// Diplomacy and government (E8, E10–E14)
//
// The first group is from the design's Constants table; the second is this
// step's own, where the design names a rule but no number, or a view query
// is missing. None comes from a Civ III or Freeciv source.

/// E8 shares the campaigns' `STRENGTH_DECAY` above.
/// E11: the share of a given clause's military value added to its cost when
/// the rival is disliked (attitude below 0).
pub(crate) const RISK: f64 = 0.5;
/// E12: attitude kept from one turn to the next (half-life about 34 turns).
pub(crate) const ATT_DECAY: f64 = 0.98;
/// E12 events, in attitude points.
pub(crate) const ATT_WAR_DECLARED: f64 = -40.0;
pub(crate) const ATT_PACT_BROKEN: f64 = -30.0;
pub(crate) const ATT_CITY_TAKEN: f64 = -25.0;
pub(crate) const ATT_TRESPASS_PER_UNIT: f64 = -1.0;
pub(crate) const ATT_TRESPASS_MAX: f64 = -5.0;
pub(crate) const ATT_BORDER_TILE: f64 = -1.0;
pub(crate) const ATT_REFUSED: f64 = -2.0;
pub(crate) const ATT_DEAL_MADE: f64 = 5.0;
pub(crate) const ATT_COMMON_WAR: f64 = 2.0;
pub(crate) const ATT_COMMON_WAR_MAX: f64 = 10.0;
pub(crate) const ATT_PEACE_TURN: f64 = 0.2;
/// E13: attitude points per unit of desire.
pub(crate) const ATT_SCALE: f64 = 50.0;
/// E13: weight of the campaign opportunity.
pub(crate) const OPP_WEIGHT: f64 = 1.0;
/// E13: desire added for a civilization with the verified militaristic
/// trait.
pub(crate) const MILITARISTIC_TEMPER: f64 = 0.3;
/// E13: desire taken away per war with someone else.
pub(crate) const WARS_WEIGHT: f64 = 0.7;
/// E13: desire taken away by the share of cities weary of war.
pub(crate) const WEARINESS_WEIGHT: f64 = 1.0;
/// E13: desire taken away when declaring would break a pact or deal.
pub(crate) const PACT_COST: f64 = 0.5;
/// E13: declare war above this desire...
pub(crate) const DECLARE_AT: f64 = 1.0;
/// ... and seek peace below this one.
pub(crate) const PEACE_AT: f64 = 0.0;
/// E14: the share of a review's observation folded into an expectation.
pub(crate) const LEARN: f64 = 0.25;
/// E14: new cities per review that count as full expansion.
pub(crate) const EXPANSION_NORM: f64 = 2.0;
/// E14: warships and transports seen that count as full sea power.
pub(crate) const SEA_NORM: f64 = 6.0;
/// E13: a neighbour's expected aggression lowers its effective attitude by
/// this many points per unit.
pub(crate) const ATT_AGGRESSION: f64 = 10.0;

/// E14 prior changes by trait (aggression is in the defence block).
pub(crate) const EXPANSION_EXPANSIONIST: f64 = 0.3;
pub(crate) const TRADE_COMMERCIAL: f64 = 0.3;
pub(crate) const TRADE_SCIENTIFIC: f64 = 0.15;
pub(crate) const SEA_SEAFARING: f64 = 0.35;
pub(crate) const EXPANSION_SEAFARING: f64 = 0.1;
pub(crate) const EXPANSION_AGRICULTURAL: f64 = 0.1;
pub(crate) const EXPANSION_INDUSTRIOUS: f64 = 0.1;

// --- This step's own ---

/// E13: desire taken away while we are the weaker, per unit of `1 − M_r`
/// (`M_r < 1`). The design's desire only falls as opportunity falls to 0, so
/// a grudge (a war declared on us) would keep a losing war going for ever;
/// this term lets a beaten Sonata seek peace, and keeps a weaker one from
/// declaring out of anger alone.
pub(crate) const LOSING_WEIGHT: f64 = 1.5;
/// E13: each city a rival has taken from us in the war under way counts
/// this much towards losing (with `LOSING_WEIGHT`): it outweighs the
/// attitude the capture costs (`ATT_CITY_TAKEN / ATT_SCALE`), so a beaten
/// Sonata stops fighting a war it is visibly losing.
pub(crate) const CITY_LOSS_SHARE: f64 = 1.0;
/// E13: desire taken away by a long war, reaching `WAR_LENGTH_WEIGHT` after
/// `WAR_LENGTH_TURNS` at war, so a stalemate is re-decided towards peace
/// (the design's "every war is re-decided").
pub(crate) const WAR_LENGTH_WEIGHT: f64 = 0.5;
pub(crate) const WAR_LENGTH_TURNS: f64 = 50.0;
/// E12: a declaration Mutual Protection forced on a rival counts this share
/// of `ATT_WAR_DECLARED` (the obligation, not the rival, chose it).
pub(crate) const FORCED_WAR_SHARE: f64 = 0.5;
/// E12: border tiles lost to one rival count at most this many per turn.
pub(crate) const ATT_BORDER_MAX: f64 = -10.0;
/// E12: a gift's attitude (the news does not say what it was worth; the
/// design's `gold / 10`, at most 15, needs the value).
pub(crate) const ATT_GIFT: f64 = 5.0;
/// E11: gold per unit of E13 desire when peace is a clause.
pub(crate) const PEACE_GOLD: f64 = 100.0;
/// E11: gold per unit of E13 desire for the war an alliance joins.
pub(crate) const ALLIANCE_GOLD: f64 = 100.0;
/// E11: a map's worth per tile it would reveal to us, and the cost per tile
/// we reveal; a territory map is guessed at this many tiles per city.
pub(crate) const MAP_TILE_GOLD: f64 = 0.1;
pub(crate) const MAP_GIVE_TILE_GOLD: f64 = 0.02;
/// E11: the share of an advance's research cost we count as given away when
/// we hand over one we know. We keep the advance, so what we lose is the
/// rival's gain on us, not the research; the military part is still counted
/// in full by `RISK` for a disliked rival.
pub(crate) const GIVE_TECH_SHARE: f64 = 0.25;
pub(crate) const TERRITORY_TILES_PER_CITY: f64 = 15.0;
/// E11: an introduction received and given.
pub(crate) const CONTACT_GOLD: f64 = 30.0;
pub(crate) const CONTACT_GIVE_GOLD: f64 = 10.0;
/// E11: a resource delivered per turn, received and given.
pub(crate) const RESOURCE_GOLD: f64 = 3.0;
pub(crate) const RESOURCE_GIVE_GOLD: f64 = 2.0;
/// E11: Right of Passage received, and its base cost to give (plus the
/// threat of a disliked rival's army walking in).
pub(crate) const PASSAGE_GET_GOLD: f64 = 25.0;
pub(crate) const PASSAGE_GIVE_GOLD: f64 = 20.0;
/// E11: gold per attitude point above `PROTECT_TRUST` a Mutual Protection
/// pact is worth (below it, a cost).
pub(crate) const PROTECT_TRUST: f64 = 30.0;
pub(crate) const PROTECT_GOLD_PER_POINT: f64 = 2.0;
/// E11: an embargo on a disliked civilization received, and the cost of one
/// we give against a civilization we do not dislike.
pub(crate) const EMBARGO_GET_GOLD: f64 = 10.0;
pub(crate) const EMBARGO_GIVE_GOLD: f64 = 20.0;
/// E11: E4 points of a city in gold.
pub(crate) const CITY_GOLD_PER_POINT: f64 = 5.0;
/// E11: a proposal must be worth at least this much gold to us.
pub(crate) const MIN_PROPOSAL_GOLD: f64 = 20.0;
/// E11: our attitude below which a rival is taken as hostile and offered
/// nothing but peace.
pub(crate) const HOSTILE_AT: f64 = -30.0;
/// E11: our attitude needed before an alliance is proposed.
pub(crate) const ALLY_TRUST: f64 = 20.0;
/// E11: turns between two proposals to the same rival (the game's own wait
/// after asking a person is 12 turns; one review apart for the rest).
pub(crate) const ASK_COOLDOWN_TURNS: u32 = 8;
/// E11: the expected trade below which a rival is not offered a deal that
/// asks it to pay (E14's `P_accept`).
pub(crate) const MIN_TRADE_EXPECTATION: f64 = 0.15;
/// The most of our own cities and border tiles remembered for E12.
pub(crate) const MAX_OWN_CITIES: usize = 256;
pub(crate) const MAX_BORDER_BYTES: usize = 1024;

// --- Peacetime strike force (wave 4A) ---
//
// Design choices of this step, where the design asks for a force built in
// peace so that E13's opportunity can rise, but names no number. None comes
// from a Civ III or Freeciv source. Tune them only with the owner.

/// Strike forces are planned only once the seat holds this many cities, so
/// the first cities grow and settle before soldiers are built.
pub(crate) const STRIKE_MIN_CITIES: usize = 3;
/// E5's launch test plus this many kills to spare sizes a strike force.
pub(crate) const STRIKE_SPARE_KILLS: f64 = 1.0;
/// The most attackers built in peace for one strike force.
pub(crate) const STRIKE_MAX_BUILD: usize = 6;
/// A target is worth a strike force when the force would lift E13's desire
/// for war past `DECLARE_AT` by at least this much.
pub(crate) const STRIKE_DESIRE_MARGIN: f64 = 0.1;
/// The share of E9's spare gold a strike force's upkeep may take, so
/// buildings keep the rest.
pub(crate) const STRIKE_GOLD_SHARE: f64 = 0.5;
/// The share of our cities (at least one) building for a strike force at
/// once, so growth and expansion keep the rest of the production.
pub(crate) const STRIKE_CITY_SHARE: f64 = 0.34;
/// A city builds for a strike force only with at least this shield
/// surplus, and only units it finishes within `STRIKE_MAX_BUILD_TURNS`.
pub(crate) const STRIKE_MIN_SHIELDS: i32 = 3;
pub(crate) const STRIKE_MAX_BUILD_TURNS: i32 = 12;
/// E16: what an advance that unlocks a stronger attacker is worth while a
/// strike target exists and our best attacker is outmatched (half of the
/// War posture's `MILITARY_TECH_VALUE`).
pub(crate) const STRIKE_TECH_VALUE: f64 = 10.0;

// --- Wave 4B: deals the other side can accept, and fewer avoidable wars ---

/// E11: an advance we receive is worth this share of its research cost to
/// us. The design's 100% made every market price a loss (a seller asks
/// more than the bulbs, as the classic AI does: `(3 · bulbs) / 2 · 75%`),
/// so Sonata bought nothing and fell behind the nations trading among
/// themselves. An advance received now is used for every turn its research
/// would have taken, and it does not displace the research under way;
/// 1.5 is the bulbs-to-gold rate the game's own AI uses
/// (`daidiplomacy.c`: `3 · bulbs / 2`).
pub(crate) const GET_TECH_SHARE: f64 = 1.5;
/// E11: what a rival is expected to pay for an advance it lacks, as a share
/// of the advance's research cost (the published `3 · bulbs / 2`).
pub(crate) const RIVAL_BID_SHARE: f64 = 1.5;
/// Civ III's research cost falls by `knowers / (nations x 1.75)` of the
/// nations met that know an advance (the engine's Conquests cost formula).
pub(crate) const CONTACT_COST_DIVISOR: f64 = 1.75;
/// E11: what a rival is expected to ask for one of its advances: the same
/// worth at its seller's share (75%) ...
pub(crate) const RIVAL_ASK_SHARE: f64 = 1.125;
/// ... and more for a Commercial seller (a verified trait).
pub(crate) const RIVAL_COMMERCIAL_ASK: f64 = 0.1;
/// E11: a proposal clears the rival's expected price by this share, as our
/// research cost only estimates the rival's (costs differ by nation).
pub(crate) const ACCEPT_SLACK: f64 = 0.15;
/// E11: the share of its treasury a rival is expected to spend on one
/// purchase (a nation keeps a reserve we cannot see).
pub(crate) const RIVAL_SPEND_SHARE: f64 = 0.5;
/// E11: an advance is sold for at least this share of its research cost,
/// so a sale does not hand away our lead for little.
pub(crate) const SALE_MIN_SHARE: f64 = 0.5;
/// E11: advances it holds that are considered for one rival, dearest first.
pub(crate) const WANTED_CONSIDERED: usize = 3;
/// E11: gold we expect an embassy to cost, at most (20 plus distance and
/// size, by the published espionage price), and the turns before a failed
/// try is repeated. An embassy shows the trade table.
pub(crate) const EMBASSY_GOLD: i32 = 60;
pub(crate) const EMBASSY_RETRY_TURNS: u32 = 16;
/// E11: turns after a rival warns it is preparing war on us during which it
/// is offered nothing (a nation preparing war refuses every exchange).
pub(crate) const WARNING_TURNS: u32 = 40;
/// E13: turns after peace is made during which declaring on the same rival
/// counts as breaking a pact (`PACT_COST`). Without it the war-length term
/// vanishes the moment peace is signed and a grudge could restart the war
/// two turns later.
pub(crate) const PEACE_HOLD_TURNS: u32 = 20;
/// E11: a rival is expected to pay for a map one gold per
/// `MAP_TILES_PER_GOLD` tiles new to it, at most `MAP_MAX_GOLD` (the
/// published map rule), and the share of our known tiles taken as new to
/// it, as we cannot see what it knows.
pub(crate) const MAP_TILES_PER_GOLD: f64 = 2.0;
pub(crate) const MAP_MAX_GOLD: f64 = 300.0;
pub(crate) const MAP_NEW_SHARE: f64 = 0.3;

// --- Wave 5B: hard to attack ---
//
// Design choices of this step, where the design asks for a defence that
// holds against the classic AI's prepared wars but names no number. None
// comes from a Civ III or Freeciv source. Tune them only with the owner.

/// E8: defenders a city keeps beyond its minimum on the front of a rival
/// that menaces us (Annoyed or Furious with us, or expected aggressive)...
pub(crate) const FRONT_MENACED_EXTRA: usize = 1;
/// ... and more again while that rival is at war with us or has warned it
/// prepares war on us (`WARNING_TURNS`).
pub(crate) const FRONT_WARNED_EXTRA: usize = 1;
/// E9: what City Walls are worth per turn to a city on a menacing rival's
/// front, and on the front of a rival at war with us or preparing war.
/// Walls cost no upkeep and add half to every defender against land units
/// at any city size (Civ III), and the classic AI's readiness test counts
/// them in the defence of the city it means to take.
pub(crate) const WALLS_FRONT_VALUE: f64 = 4.0;
pub(crate) const WALLS_WARNED_VALUE: f64 = 8.0;
/// E9: what Barracks are worth per turn to a front city warned of a war
/// (veteran defenders have a third more hit points).
pub(crate) const BARRACKS_WARNED_VALUE: f64 = 2.0;
/// E9's posture weight of the defensive category (walls, barracks on the
/// front) outside the War posture, and in it.
pub(crate) const DEFENCE_WEIGHT: f64 = 1.0;
pub(crate) const DEFENCE_WAR_WEIGHT: f64 = 1.5;
/// Gold a purchase of walls must leave beyond the purchase floor.
pub(crate) const WALLS_RUSH_KEEP: i32 = 20;
/// Turns of upkeep the treasury keeps through an upgrade or a bought wall,
/// beyond `RUSH_RESERVE_GOLD`.
pub(crate) const UPGRADE_RESERVE_TURNS: i32 = 5;
/// Upgrades bought in one turn.
pub(crate) const MAX_UPGRADES_PER_TURN: usize = 2;
/// E2 for a garrison: the least chance a counterattack is made with, the
/// defenders the city keeps without the attacker, and attacks tried per
/// city per turn.
pub(crate) const COUNTER_MIN_ODDS: f64 = 0.65;
pub(crate) const COUNTER_KEEP: usize = 2;
pub(crate) const COUNTER_TRIES: usize = 6;
/// E16: what the next advance unlocking a better city defender is worth
/// while a rival menaces us, and Masonry (City Walls) while it is unknown;
/// a share of each in peace with nobody menacing, so the defenders do not
/// fall behind.
pub(crate) const DEFENCE_TECH_VALUE: f64 = 16.0;
pub(crate) const WALLS_TECH_VALUE: f64 = 8.0;
pub(crate) const DEFENCE_TECH_CALM_SHARE: f64 = 0.25;
/// E16: what an advance is worth for each met rival that knows it, as a
/// share of the rivals met (keeping up with the neighbours: the classic AI
/// fears a nation for each advance it leads by and takes one it outpaces
/// for a weak target).
pub(crate) const CATCH_UP_VALUE: f64 = 6.0;
/// A front city warned of a war changes its build for a defender or walls
/// when its box holds at most this many shields (the change across
/// categories loses half of them).
pub(crate) const PREPARE_SWITCH_SHIELDS: i32 = 10;

/// Wave 5B: a war on a rival we outmatch by this much (E8's `M_r`), with no
/// city lost to it, does not put our border cities on the front.
pub(crate) const FRONT_WAR_SAFE_RATIO: f64 = 2.0;

// --- Wave 5A: siege units ---
//
// Bombard units (Catapult, Cannon, Artillery) in campaigns and strike
// forces (E5, E18).

/// E18: the share of bombard runs against a city that fall on its units,
/// shared evenly among them; the rest fall on citizens and buildings
/// (`choose_city_bombard_target` in the game's bombard rules). Used for
/// defenders the view cannot forecast (unseen, or a unit still to build).
pub(crate) const CITY_UNIT_SHOT_SHARE: f64 = 0.5;
/// The most siege units built for one campaign or strike force; a design
/// choice, as each further gun adds less (a defender cannot be bombarded
/// below one hit point) and guns cannot take a city.
pub(crate) const MAX_SIEGE_BUILD: usize = 4;
/// E18: a city smaller than this is not bombarded unless the shots fall on
/// its Walls: a shot may take a citizen instead, and taking a city of one
/// destroys it, so the prize would be lost. Checked before every shot. A
/// city of one is the exception (wave 6A): the game never takes its last
/// citizen by bombardment.
pub(crate) const BOMBARD_MIN_CITY_SIZE: i32 = 3;

// --- Wave 6B: closing the defence gaps ---
//
// Design choices of this step, from the 12-seed evidence (cities walked into
// while empty, last defenders that were Warriors or Archers, science starved
// by the upkeep of oversized garrisons). None comes from a Civ III or
// Freeciv source. Tune them only with the owner.

/// E3: no site within this many tiles of a city of a rival at war with us or
/// warned to prepare war (menace 2): a new city there starts empty and size
/// 1, and fell in every such case seen.
pub(crate) const FRONT_SITE_RADIUS: i32 = 5;
/// E3: a site within `FRONT_SITE_RADIUS` of a city of a rival that menaces
/// us at level 1 loses this much.
pub(crate) const P_MENACE_SITE: f64 = 10.0;
/// E3: no site within this many tiles of a seen enemy attacker of a nation
/// at war with us.
pub(crate) const HOSTILE_SITE_RADIUS: i32 = 3;
/// E7: the most outdated units (a buildable defender is stronger and attacks
/// as well) retired from the reserve each turn, upgraded where the treasury
/// allows, else disbanded in a city for shields.
pub(crate) const MAX_RETIRES_PER_TURN: usize = 2;
/// E16: the defensive advance's value is multiplied by this while a
/// menacing rival fields an attacker stronger than our best defender
/// (outclassed).
pub(crate) const OUTCLASSED_TECH_FACTOR: f64 = 2.5;

/// Citizens a city on a front, or within a seen enemy's reach, keeps when it
/// builds a Worker (wave 6B; elsewhere 1).
pub(crate) const FRONT_WORKER_KEEPS: i32 = 2;

// --- Wave 6A: campaigns that launch and take cities ---
//
// The game's rules the campaign estimates read (Civ III Conquests, as the
// engine has them; the agent cannot ask the rules for a city it does not
// own, so the values are written here and cited).

/// RULE `maxCity1Size`: a city up to this size is a town; Walls stand in
/// front of a land bombard run only in a town (`city_bombard_fortification`).
pub(crate) const TOWN_MAX_SIZE: i32 = 6;
/// RULE `riverDefensiveBonus`: a river adds this percent to a defender.
pub(crate) const RIVER_PERCENT: i32 = 25;
/// conquests.biq BLDG Walls `defence_bonus` 50: City Walls add this percent
/// against land attackers, beside the city-size bonus (`city_walls_0`).
pub(crate) const WALLS_PERCENT: i32 = 50;
/// conquests.biq BLDG Walls `bombardDefence` 8: the Walls' own defence
/// against a bombard shot; one hit brings them down.
pub(crate) const WALLS_BOMBARD_DEFENCE: f64 = 8.0;

// Design choices of this step (owner decisions 2026-12-13: "do what you
// think is best"). None comes from a Civ III or Freeciv source. Tune them
// only with the owner.

/// E5 and the siege: an attacker whose chance against the city's best
/// defender is below this is not sent in an assault and adds nothing to
/// `K`. The assault walk carries the damage a losing attacker does, so
/// attackers below `SIEGE_MIN_ODDS` alone now count; this floor keeps a
/// force from being thrown at a defender it can barely scratch. Since wave
/// 7A it holds for launching and for what to build; a running campaign uses
/// `COMMITTED_FLOOR_ODDS`.
pub(crate) const ASSAULT_FLOOR_ODDS: f64 = 0.15;
/// The siege's assault: when no single attack passes E2, the attackers
/// present still attack, best chance first, while the walk gives the
/// remaining ones at least this chance of taking the city this turn and a
/// positive expected value (city value and rival units killed against our
/// units lost).
pub(crate) const ASSAULT_CAPTURE_ODDS: f64 = 0.5;
/// E9 and E18: a siege unit is charged this share of its shields when a
/// force's units to build are compared by cost. It is not spent by its
/// shots: escorted, it survives the campaign and serves the next, where an
/// attacker that loses is gone.
pub(crate) const SIEGE_COST_SHARE: f64 = 0.5;
/// E16: what the next advance unlocking a better siege unit is worth while
/// a campaign or strike target exists (bounded like the wave 4A attack
/// lean: only the next step, and only once no better government is left to
/// research).
pub(crate) const SIEGE_TECH_VALUE: f64 = 10.0;

// --- Wave 7B: hold the home front and keep growing while campaigns run ---
// Design choices of this step (the lead's choices under the owner's
// autonomy, 2026-12-13). None comes from a Civ III or Freeciv source.

/// Wave 7B, Workers: a seen enemy land attacker at war with us threatens a
/// Worker within its moves plus this many tiles: one for the roads in our
/// land, which carry it further than its moves, and one because the enemy
/// moves before the Worker can walk away.
pub(crate) const WORKER_DANGER_STEPS: i32 = 2;
/// Wave 7B, memory: the most cities the home guard block keeps (the
/// neediest first; a byte count).
pub(crate) const MAX_HOME_GUARDS: usize = 64;
/// Wave 7B, E15's citizen arrangement: the weight of food while a city is
/// starving (shields 2, trade 1), so a citizen moves to a food tile first.
pub(crate) const ARRANGE_STARVING_FOOD: f64 = 6.0;

// --- Wave 7A: campaigns with real attackers, and siege units that fire ---
//
// Design choices of this step, from the 12-seed evidence (campaigns of
// Spearmen that aborted on sight of veteran defenders, siege units that
// never fired). None comes from a Civ III or Freeciv source. Tune them only
// with the owner.

/// E5 and E18: the bombard rounds a siege is expected to spend on a town's
/// Walls before the round whose shots fall on its units (the siege waits
/// beside the city while the Walls stand: a defender heals its hit points,
/// but fallen Walls stay down). The last round's shots alone soften the
/// defenders.
pub(crate) const SIEGE_WALL_ROUNDS: i32 = 2;
/// E16: the share of the attack and siege leans kept while a better
/// government is still to research. Wave 6A gated both leans behind every
/// such government, so on most seeds they never applied; this lets them
/// work under any government while the government stays first.
pub(crate) const LEAN_GOVERNMENT_SHARE: f64 = 0.5;
/// E5, E6 and the siege's assault: the floor of `ASSAULT_FLOOR_ODDS` for a
/// campaign already under way (the abort check once the city is in sight,
/// and the assault). An Archer against a veteran Pikeman fortified on Hills
/// behind Walls wins about one fight in nine yet takes more than one of its
/// hit points on average; under the launch floor such a force read `K = 0`
/// and every campaign that met one aborted on sight. Launching keeps the
/// higher floor, so a force is not raised on such odds.
pub(crate) const COMMITTED_FLOOR_ODDS: f64 = 0.06;
/// E9's campaign demand: a target whose needs pass `MUSTER_MAX_BUILD`
/// attackers is still built for, one batch at a time, while this many
/// batches would reach its launch margin. With one, as before wave 7A, a
/// target held by two seen Spearmen left the cities building nothing.
pub(crate) const DEMAND_STAGES: usize = 2;
/// A marching campaign's leader waits for members on their way within this
/// many tiles of it; members farther behind walk on alone and catch up, so a
/// straggler does not hold the whole force (wave 7A).
pub(crate) const MARCH_GATHER_RADIUS: i32 = 2;
/// E5: the most defenders assumed, beside `1 + size / GARRISON_PER_SIZE`,
/// in a rival city of size 2 or more not in sight from the average seen in
/// the rival's other cities. Most cities first seen on a force's arrival in
/// the 12-seed games held two.
pub(crate) const MIN_ASSUMED_DEFENDERS: usize = 2;
/// E6: a campaign whose target is in sight aborts for its odds only when
/// `K` falls below this share of the defenders it sees; between it and the
/// defenders' number it holds and the reserve reinforces it (wave 7A). In
/// the 12-seed games most aborts on sight read `K` between 0.75 and 1.0 of
/// the defenders.
pub(crate) const CAMPAIGN_HOLD_SHARE: f64 = 0.6;

// --- Wave 8B: aircraft missions (E18) ---
//
// The game values below come from AGENTS.md ("Recorded exception: aircraft
// (Civ III Conquests)") and the rules in `mobility/aviation.rs`; the rest
// are design choices of this step (the lead's, under the owner's autonomy,
// 2026-12-13), to tune only with the owner.

/// Game value (AGENTS.md aircraft exception): the chance a fighter flying
/// air superiority detects a normal aircraft's mission over its cover.
/// Any interception aborts the mission.
pub(crate) const CAP_DETECT_CHANCE: f64 = 0.5;
/// Game value (AGENTS.md aircraft exception): the same against a stealth
/// aircraft.
pub(crate) const CAP_DETECT_STEALTH_CHANCE: f64 = 0.05;
/// Game value (AGENTS.md aircraft exception, `SAM_BATTERY_FIRE_PERCENT`):
/// the chance a SAM Battery fires at a normal bombing run; firing aborts the
/// run even when it misses.
pub(crate) const SAM_FIRE_CHANCE: f64 = 0.5;
/// Game value: the same against a stealth aircraft.
pub(crate) const SAM_FIRE_STEALTH_CHANCE: f64 = 0.05;
/// Game value (conquests.biq SAM Battery airPower 8, `SAM_BATTERY_AA`): a
/// SAM Battery's shot kills with `SAM_POWER / (SAM_POWER + defence)`.
pub(crate) const SAM_POWER: f64 = 8.0;
/// Game value (AGENTS.md aircraft exception): an anti-air unit's shot kills
/// with `air_defence / (air_defence + AA_DEFENCE_FACTOR · defence)`.
pub(crate) const AA_DEFENCE_FACTOR: f64 = 10.0;
/// Game value (AGENTS.md aircraft exception): at most this many of the
/// strongest anti-air units on a tile fire at a run.
pub(crate) const AA_SHOOTERS: usize = 4;
/// E18: a strike on a campaign target in its siege (or a force within
/// `STRIKE_IMMINENT_STEPS` of it) counts its expected damage this many
/// times: every hit point taken off a defender raises the assault's chance
/// of taking the city, which is worth more than the defender's cost.
pub(crate) const CAMPAIGN_STRIKE_WEIGHT: f64 = 1.5;
/// E18: a campaign force this close to its target (tiles) attacks within a
/// turn or two, before the defenders heal what a strike takes off.
pub(crate) const STRIKE_IMMINENT_STEPS: i32 = 2;
/// E18: a strike on an enemy unit that can reach one of our cities or our
/// campaign force within E7's `THREAT_TURNS` counts its damage at full
/// worth (a hurt attacker wins fewer fights).
pub(crate) const THREAT_STRIKE_WEIGHT: f64 = 1.0;
/// E18: a strike on any other enemy unit at war in reach counts this share
/// of its damage: bombardment rarely kills, and the unit heals before it
/// matters.
pub(crate) const OPPORTUNITY_STRIKE_WEIGHT: f64 = 0.3;
/// E18: a strike on the Walls of an enemy city at war within
/// `HOLD_DISTANCE` of our cities that no campaign targets yet counts this
/// share of their worth: they stay down (a city rebuilds them slowly) and E5's
/// launch reads them, so bombers prepare a campaign. Its units are not
/// bombed until a campaign is near: they heal first.
pub(crate) const SOFTEN_STRIKE_WEIGHT: f64 = 0.5;
/// E18: shields a town's Walls are worth knocked down before an assault
/// (half the 60 shields they cost, conquests.biq City Walls cost 6 × 10,
/// since a city can rebuild them; a design choice).
pub(crate) const WALLS_STRIKE_VALUE: f64 = 30.0;
/// E18: an air raid on us (a bombing run or an interception) counts as a
/// live air threat for this many turns, beside the enemy aircraft in sight.
pub(crate) const AIR_RAID_TURNS: u32 = 8;
/// E18: fighters flying air superiority over each threatened place.
pub(crate) const CAP_PER_PLACE: usize = 1;
/// E18: the worth of a recon flight over a campaign target out of sight
/// (shields of strike value it outweighs): it turns E5's estimate into seen
/// defenders, on which a launch or an abort depends.
pub(crate) const RECON_TARGET_VALUE: f64 = 20.0;
/// E18: the worth of a recon flight over an enemy city at war, or the
/// approaches of one of our front cities, out of sight.
pub(crate) const RECON_FRONT_VALUE: f64 = 4.0;
/// E18: SAM suspicions older than this many turns are forgotten.
pub(crate) const SAM_MEMORY_TURNS: u32 = 120;
/// Memory: the most SAM suspicions kept (a byte count).
pub(crate) const MAX_SAM_SUSPECTS: usize = 16;
/// E9 for aircraft: at most one aircraft per this many of our cities is
/// built for offence (at least one), up to `MAX_STRIKE_AIRCRAFT`.
pub(crate) const CITIES_PER_AIRCRAFT: usize = 3;
/// E9 for aircraft: the most aircraft built for offence.
pub(crate) const MAX_STRIKE_AIRCRAFT: usize = 6;
/// E9 for aircraft: a city builds an aircraft only when its shield surplus
/// finishes it within this many turns.
pub(crate) const AIR_BUILD_TURNS: i32 = 15;
/// E9 for counter-air: the most fighters built for air superiority, one per
/// threatened city up to this.
pub(crate) const MAX_CAP_FIGHTERS: usize = 4;

// --- Wave 10: amphibious campaigns (E20) ---

/// E20: a rival city our land reaches only in this many turns or more is
/// also appraised by sea (a design choice: a march past this length is long
/// enough for a voyage to beat it).
pub(crate) const SEA_SHORTCUT_ETA: i32 = 12;
/// E20: our ports tried for each amphibious target, the nearest it first
/// (a bound on the search, a design choice).
pub(crate) const PORT_TRIES: usize = 3;
/// E20: a fleet sails (and an amphibious campaign launches) only while the
/// chance that the seen enemy warships in reach of its route sink a ship
/// stays at most this (a design choice, below E2's `ATTACK_MIN_ODDS` read
/// from the other side: a lost transport takes its cargo down with it).
pub(crate) const VOYAGE_MAX_RISK: f64 = 0.25;
/// E6 at sea: a fleet turns back when the chance of losing a ship where it
/// stands passes this (a design choice, as `ABORT_LOSS_SHARE` for losses).
pub(crate) const FLEET_ABORT_RISK: f64 = 0.5;
/// E6 at sea: an amphibious force turns back, before landing, when its
/// expected kills fall below this share of the defenders it sees (a design
/// choice: no reinforcement can join it across the sea, so it does not hold
/// at `CAMPAIGN_HOLD_SHARE` as a land campaign does).
pub(crate) const AMPHIBIOUS_HOLD_SHARE: f64 = 1.0;
/// E20: a seen enemy warship counts as able to strike a fleet within its
/// moves plus this many tiles (one turn's sailing and the step to attack).
pub(crate) const SHIP_DANGER_REACH: i32 = 1;
/// E20: each seen enemy unit beside a landing tile weighs as this many
/// turns at sea when the landing is chosen (a design choice: a unit
/// beside the beach attacks the force before it can fortify).
pub(crate) const LANDING_ENEMY_WEIGHT: i32 = 2;
/// E20: the most warships escorting one fleet.
pub(crate) const MAX_FLEET_ESCORTS: usize = 2;
/// E20: the most soldiers one fleet carries (a bound, a design choice: two
/// Galleons' worth, about the largest land campaign of the 12-seed games).
pub(crate) const MAX_FLEET_CARGO: usize = 8;
/// E9 for ships: the most transports asked for at a time.
pub(crate) const NAVAL_MAX_BUILD: usize = 2;
/// E20: turns a fleet waits off the landing for the units still ashore to
/// board after their campaign ended.
pub(crate) const GATHER_WAIT: u32 = 3;
/// E20: a fleet bringing a campaign home is released after this many turns
/// wherever it is (a bound; a voyage home is never this long).
pub(crate) const RETURN_MAX_TURNS: u32 = 30;
/// Memory: the most voyages kept (running campaigns and fleets coming
/// home).
pub(crate) const MAX_VOYAGES: usize = 6;
/// Memory: the most ships in one voyage.
pub(crate) const MAX_VOYAGE_SHIPS: usize = 12;
// --- Wave 8A: leave Despotism sensibly, and make peace when a war goes badly ---
//
// Design choices of this step, under the owner's autonomy; none comes from
// a Civ III or Freeciv source unless its comment names one.

/// E10: governments that hurry production with gold (conquests.biq GOVT
/// `hurrying`, as `crates/civcraft-rules/src/rules/native/governments.rs`
/// holds it: Monarchy, Republic, Democracy).
pub(crate) const GOLD_HURRY_GOVERNMENTS: [Government; 3] = [
    Government::MONARCHY,
    Government::REPUBLIC,
    Government::DEMOCRACY,
];
/// E10: the share of a government's shields added to its `V` where gold may
/// hurry production: the treasury then buys defenders and walls, where
/// under Despotism the tax beyond upkeep only piles up (Sonata held 100 to
/// 400 gold through wars it lost). At a tenth of the trade Monarchy stood 2
/// to 10% above Despotism in the 12-seed games and was rarely adopted.
/// Design choice.
pub(crate) const GOLD_HURRY_SHARE: f64 = 0.25;
/// E10: how many times the anarchy's loss counts at war (wave 14: at war
/// with a nation, not on E8's war footing after a lost war, which in the
/// wave-13 games turned every Monarchy down for 40 turns after a peace).
/// Design choice.
pub(crate) const WAR_ANARCHY_FACTOR: f64 = 2.0;
/// E10: the least gain, as a share of `V_now`, that may call a revolution,
/// so the estimate's noise does not (the anarchy's cost is now what it
/// loses, which can be small). Design choice.
pub(crate) const GOV_MIN_GAIN: f64 = 0.03;
/// E10: gold beyond the anarchy's unit upkeep a revolution waits for, for
/// the forecast's error (`GUARD_MARGIN`'s size). Design choice.
pub(crate) const ANARCHY_BILL_MARGIN: i32 = 20;
/// E16: a government's research value is its gain in E10's `V` (the
/// view's estimate for our cities now) times this. A building's value
/// counts only the cities we have and their present needs; a government
/// lifts every city, those founded later too, for the rest of the game. At
/// 3, Monarchy was not a research goal before turn 80 in most of the 12
/// games. Design choice.
pub(crate) const GOVERNMENT_TECH_FACTOR: f64 = 6.0;
/// E16: the longest path (unknown advances) to a goal that allows a better
/// government; `GOAL_DEPTH` for other goals. Design choice.
pub(crate) const GOVERNMENT_GOAL_DEPTH: usize = 5;
/// E13: tiles from our cities within which a rival's soldiers in sight
/// count as pressing them (two turns of an ancient army's march, about the
/// reach of E7's threat). Design choice.
pub(crate) const PRESSURE_RADIUS: i32 = 3;
/// E13: the most `pressure_r` counts (three times our nearby defence).
/// Design choice.
pub(crate) const PRESSURE_CAP: f64 = 2.0;
/// E13: the weight of `pressure_r` inside `losing_r`: at its cap, as much
/// as one city lost. Design choice.
pub(crate) const PRESSURE_SHARE: f64 = 0.5;
/// E13: the most of the treasury offered with a peace the rival refused
/// bare. Design choice.
pub(crate) const TRIBUTE_TREASURY_SHARE: f64 = 0.5;
/// E13: the least gold worth offering with a peace. Design choice.
pub(crate) const MIN_TRIBUTE: i32 = 10;

// --- Wave 8C: fewer cities lost, cities that grow ---
//
// Design choices of this step, under the owner's autonomy; none comes from
// a Civ III or Freeciv source unless its comment names one.

/// E15: the least science share, in percent, the tax leaves while the
/// treasury can carry the deficit (`DEFICIT_COVER_TURNS`). In the wave-8
/// games the reserve's need (`RESERVE_TURNS` of an upkeep that doubled
/// under Monarchy's smaller free support) held science at 0 to 10% for 50
/// to 90 turns in seeds 5, 7 and 31 while 300 to 450 gold sat in the
/// treasury, and their Spearmen met Legionaries and Medieval Infantry.
/// Design choice.
pub(crate) const SCIENCE_FLOOR: i32 = 40;
/// E15: turns the treasury must be able to pay the net loss at the science
/// floor (above `TREASURY_FLOOR` and `RUSH_RESERVE_GOLD`) for the floor to
/// hold. Design choice.
pub(crate) const DEFICIT_COVER_TURNS: i32 = 20;

// --- Wave 9: E3's site tie-break, and imagining that earns its cost ---
//
// Design choices of this step, under the owner's autonomy; none comes from
// a Civ III or Freeciv source unless its comment names one.

/// E3: two sites whose scores (less travel) are within this share of the
/// better one's are a near-tie, settled by imagined games. Spec value.
pub(crate) const SITE_TIE_PERCENT: f64 = 0.10;
/// E3: imagined turns each of the two sites is played, when the turn's
/// budget has them after the sieges. Spec value.
pub(crate) const SITE_IMAGINE_TURNS: u32 = 5;
/// E3: the fewest imagined turns a site is played when sieges keep part of
/// the budget; with fewer left the higher E3 score is taken. Design choice
/// (the cheaper form of the spec's tie-break).
pub(crate) const SITE_IMAGINE_MIN_TURNS: u32 = 2;
/// E3: the least distance between the two sites of a tie-break. Next-door
/// tiles share nearly all of their cross and tie most of the time; the
/// tie-break is for two different places. Design choice.
pub(crate) const SITE_TIE_MIN_APART: i32 = 2;
/// E3: whether near-ties are settled by imagined games at all. Switched
/// off by the on/off comparison (spec, "Planning ahead earns its cost"):
/// over 24 seeds the tie-break changed 8 games, 4 for the better and 4 for
/// the worse, Sonata's score fell 83 in total, and one more growth check
/// failed (seed 3). The code stays for a better measure. Design choice.
pub(crate) const SITE_TIE_BREAK: bool = false;
/// Siege planning: whether a siege compares attacking now with waiting in
/// imagined games at all. Kept on. Over 24 seeds it changed 6 games, 3
/// for the better and 3 for the worse (score +5 in total, no check
/// changed), but `sonata-strike-force` needs it: there, without it, three
/// Archers assault at once and are lost, while waiting a turn (as the
/// imagined games advise) takes the town. With 5 samples a siege it changed
/// 8 games and helped one, so the samples stay at 3. Design choice.
pub(crate) const SIEGE_IMAGINING: bool = true;

// --- Wave 11: keep founding cities while sites remain ---

/// E8: while the seat holds fewer cities than this and unexplored land lies
/// near them, the posture stays Expand even when no known site passes E3
/// yet: in the wave-9 games the first review (turn 10) often found no site
/// in the little land seen, chose Build, and the capital spent 20 turns on
/// a Granary before its first Settler (second city at turns 34 to 49,
/// against 25 to 37 for the classic seats). Design choice.
pub(crate) const OPENING_CITIES: usize = 3;
/// E9: the most shields a city may lose (half its box, when it leaves an
/// improvement for a unit) to switch to a Settler while Sonata expands with
/// none alive or in production. Design choice.
pub(crate) const SETTLER_SWITCH_LOSS: i32 = 10;
/// E6: a campaign reduced to one member aborts unless it stands at its
/// siege. The losses check (more than `ABORT_LOSS_SHARE` lost) never fires
/// for a force of two that lost one, and in the wave-11 games such a lone
/// Archer marched on through enemy land until it fell too. Aborting at half
/// lost for every force was tried instead and, with a Settler wait tried in
/// the same run, cut captures from 8 to 2 over the 12 seeds. Design choice.
pub(crate) const LONE_MEMBER_ABORTS: bool = true;

// --- Wave 13: young cities grow ---

/// E15: a city below its size limit making less food than this trades its
/// least-fed worked tile for the best-fed free one (keeping a shield)
/// before the usual rearrangement. In the wave-12 games Sonata's cities of
/// size 4 or less averaged 1.1 food a turn against 1.5 to 2.0 for the
/// classic seats, a fifth of them at 0, as the game's arrangement and E15's
/// weights took a mined hill over grassland. Design choice.
pub(crate) const GROW_FOOD_FLOOR: i32 = 2;
/// E9: once the seat holds `SETTLER_LEAVES_FROM` cities, a city held fewer
/// turns than this is growing: it pays citizens for a Worker or Settler at
/// most once every `CITIZEN_REST_TURNS`, and builds a Worker only if it
/// keeps `FRONT_WORKER_KEEPS` citizens. The Evaluation's `GROWTH_TURNS`.
/// Design choice.
pub(crate) const GROWING_CITY_TURNS: u32 = 60;
/// E9: turns a growing city that lost citizens (a Worker or Settler paid, a
/// citizen hurried, starved or killed) pays no more for Workers or
/// Settlers. Design choice.
pub(crate) const CITIZEN_REST_TURNS: u32 = 20;
/// Memory: the most city notes kept (E9's growing cities). A city beyond
/// them counts as old. Half of `MAX_OWN_CITIES`, so a full memory stays
/// within half the budget.
pub(crate) const MAX_CITY_NOTES: usize = 128;

// --- Wave 14: the Despotism trap ---

/// E10, E15: a taxman's gold (the rules' `taxman` SpecialistOutput row,
/// `engine_rules/effect_table.rs`). Anarchy wastes every shield and all
/// trade (`wastes_everything`, so Coinage makes nothing) but not a
/// taxman's gold, and charges every unit a gold: taxmen pay the units
/// through it (wave 14).
pub(crate) const TAXMAN_GOLD: i32 = 2;
/// E10: food a taxman's tile gave, for the bill's estimate of the taxmen a
/// city could keep through the anarchy without starving (wave 14). Design
/// choice.
pub(crate) const TAXMAN_FOOD: i32 = 2;
/// E10: the share of the taxmen's estimated gold the anarchy bill counts
/// on (wave 14: in the `sonata-anarchy-taxmen` scenario the cities kept
/// half the taxmen the estimate gave, their worked tiles feeding more than
/// `TAXMAN_FOOD`; at three quarters, with no spare turn, a seven-turn
/// anarchy emptied the treasury and the guard disbanded 11 of 23 units).
/// Design choice.
pub(crate) const ANARCHY_TAXMAN_SHARE: f64 = 0.5;
/// E10, E15: turns beyond the expected anarchy the bill and the taxmen pay for (the
/// anarchy's length is random, the view gives its mean). Design choice.
pub(crate) const ANARCHY_SPARE_TURNS: i32 = 1;
/// E10: a strike force wanting at most this many more attackers is all
/// but built, and holds a revolution back (wave 14). Design choice.
pub(crate) const REVOLT_STRIKE_WANTED: u8 = 2;
/// Wave 14, E16: in Despotism, the least research value of an advance that
/// allows a government with any gain in E10's `V` (above
/// `MILITARY_TECH_VALUE`). Seeds 13 and 99 never researched Monarchy in
/// 200 turns: its gain of 0 to 4 in `V`, times `GOVERNMENT_TECH_FACTOR`,
/// weighed less than the military leans. Design choice.
pub(crate) const DESPOTISM_EXIT_TECH_VALUE: f64 = 30.0;
