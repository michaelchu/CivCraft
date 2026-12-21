//! What Sonata saves between turns, in a versioned compact binary layout.
//!
//! Layout, version [`VERSION`] (integers little-endian):
//!
//! | Field | Bytes |
//! | --- | --- |
//! | version | u8 |
//! | posture, its start turn, next review turn | u8, u32, u32 |
//! | review asked early (a trigger), city lost since the last review | u8, u8 |
//! | cities held last turn, governments available last turn (bit mask) | u16, u16 |
//! | turn of the last government switch, government asked for (index + 1, 0 none), governments overthrown (bit mask) | u32, u8, u16 |
//! | research goal (index + 1, 0 none) | u16 |
//! | next plan id | u16 |
//! | last turn's commands, refused, refused in all turns | u32, u32, u32 |
//! | plans: count, then each plan | u8, [`Plan`] |
//! | assignments: count, then each | u16, [`Assignment`] |
//! | rivals: count, then each | u8, [`RivalNote`] |
//! | economy block | [`EconomyNotes`] |
//! | campaign block | [`CampaignBook`] |
//! | diplomacy block | [`DiplomacyNotes`] |
//! | strike block (wave 4A) | [`StrikeNote`] |
//! | trade block (wave 4B): count, then each | u8, [`RivalClock`] |
//! | siege block (wave 5A) | [`SiegeNotes`] |
//! | home guard block (wave 7B): count, then each | u8, [`HomeGuard`] |
//! | air block (wave 8B): count, then each | u8, [`SamSuspect`] |
//! | naval block (wave 10) | [`NavalNotes`] |
//! | city block (wave 13): count, then each | u16, [`CityNote`] |
//! | refused sites (version 13): count, then each tile | u8, two i32 |
//! | director only (v15+): strategy, maritime (v16+), optional muster (v17+) and whether wartime follows | u16 length per record (zero for absent muster), u8 |
//! | resolved tuning profile | fixed-width bincode fields, name length and UTF-8 name |
//!
//! A plan is its id (u16), kind (u8), goal (tag u8, two i32), phase (u8),
//! expiry turn (u32) and its units (count u8, then u32 ids). An assignment is
//! a unit id (u32), role (u8), plan id (u16, 0 none) and status (u8). A rival
//! note is the seat (u8), last seen strength in hundredths (u32), the turn it
//! was seen (u32), attitude in hundredths (i16, -10000..=10000) and the four
//! E14 expectations (aggression, expansion, trade, sea power) in 255ths (u8
//! each).
//!
//! The economy block is the turn the gold forecast was made (u32), the
//! treasury then (i32), the net change
//! predicted for this turn (i32), the smoothed gap between predicted and real
//! net change (i32), turns in a row a city began our turn in disorder (u8),
//! and the exploration log flags (u8).
//!
//! The campaign block is the count of campaign notes (u8), then each note:
//! its plan id (u16), the rival (u8), the target, staging and assault tiles
//! (two i32 each), the launch turn (u32), the strength committed at launch
//! in hundredths (u32), the defenders estimated at launch (u8) and the kind
//! assumed for them (u16); then the attackers wanted for a target not yet in
//! reach (tag u8, city id u32, count u8); then the defenders last seen in
//! rival cities (count u8, then each city id u32 and defenders u8); then the
//! barred targets (count u8, then each city id u32 and turn u32); then the
//! best defender seen of each rival (count u8, then each seat u8 and unit
//! kind u16).
//!
//! The diplomacy block (E8, E10–E14) is the government wanted at the last
//! review (index + 1, 0 none, u8), our cities' ids (count u16, then u32
//! each), the tiles inside our borders last turn as a bit set over the map
//! (width u16, height u16, byte count u16, then the bytes) and one
//! [`RivalBook`] per rival (count u8): the seat (u8), flags since the last
//! review (u8: bit 0 it declared war on us, bit 1 it took a city of ours,
//! bit 2 it made peace with us), its cities known at the last review (u16),
//! the most of its ships seen since then (u8), our proposals to it and those
//! it accepted since then (u8, u8), the attitude credit earned from common
//! wars (u8), the turn we last asked it for a deal (u32), the turn our war
//! with it began (u32, 0 none) and our cities it took in that war (u8).
//!
//! The strike block (wave 4A, the peacetime strike force) is a tag (u8, 0
//! none), then the rival (u8), the target city id (u32), the staging tile
//! (two i32), the attackers still wanted (u8), how many more units the
//! treasury carries (u8) and whether our best attacker is outmatched (u8).
//!
//! The trade block (wave 4B, appended last) is one [`RivalClock`] per rival
//! (count u8): the seat (u8), the turn we last made peace with it (u32, 0
//! none), the turn it last warned it was preparing war on us (u32, 0 none)
//! and the turn we last tried to open an embassy with it (u32, 0 none).
//!
//! The siege block (wave 5A, appended last) is the siege units wanted for
//! the campaign demand (u8) and for the strike force (u8).
//!
//! The home guard block (wave 7B, appended last) is one [`HomeGuard`] per
//! city short of the defenders E7 keeps there (count u8, at most
//! `MAX_HOME_GUARDS`): the city's tile (two i32) and the defenders missing
//! (u8), the most urgent first.
//!
//! The air block (wave 8B, appended last) is one [`SamSuspect`] per rival
//! city over which one of our aircraft was shot down with no anti-air unit
//! or fighter of the rival in sight (count u8, at most `MAX_SAM_SUSPECTS`):
//! the city id (u32) and the turn (u32).
//!
//! The naval block (wave 10, appended last) is one [`Voyage`] per fleet at
//! work (count u8, at most `MAX_VOYAGES`): the campaign plan it serves (u16,
//! 0 once the campaign has ended and the fleet brings it home), its stage
//! (u8), the port, anchorage and landing tiles (two i32 each), the turn
//! the stage began (u32), its ships (count u8, then u32 ids) and the land
//! units it brings home (count u8, then u32 ids); then the transports and
//! escorts the cities are asked to build for an amphibious target (u8,
//! u8).
//!
//! The city block (wave 13, appended last) is one [`CityNote`] per city we
//! hold (count u16, at most `MAX_CITY_NOTES`): the city id (u32), the turn
//! we first held it (u16), its size at our last turn (u8) and the last turn
//! it lost citizens (u16, 0 never); turns past `u16::MAX` are saved as
//! `u16::MAX`. A version-8 buffer (the same layout
//! without this block) still decodes, with no city notes. Versions 8 and 9
//! use the baseline profile. Version 10 stores the original five policy groups.
//! Version 11 adds planning. Version 12 adds flexible science. Version 13
//! adds the refused sites (at most `MAX_REFUSED_SITES`, the newest kept)
//! between the city block and the profile. Version 14 includes the optional
//! wartime assessment. Version 15 stores a bounded Director before that
//! assessment and explicitly signals its presence. Older saves
//! keep their existing settings and use defaults for later additions.
//!
//! Anything that does not decode exactly (an unknown version, a short or long
//! buffer, an unknown tag) reads as empty state, so the agent starts fresh
//! rather than misreading. Bump [`VERSION`] whenever the layout changes.

use super::constants::{
    MAX_ASSIGNMENTS, MAX_BORDER_BYTES, MAX_CITY_NOTES, MAX_GARRISONS, MAX_HOME_GUARDS,
    MAX_OWN_CITIES, MAX_PLAN_UNITS, MAX_PLANS, MAX_REFUSED_SITES, MAX_RIVALS, MAX_SAM_SUSPECTS,
    MAX_VOYAGE_SHIPS, MAX_VOYAGES,
};
use super::profile::Profile;
use civcraft_sim::agent_api::Turn;
use civcraft_sim::agent_api::{CityId, Government, Tech, UnitId};
use std::collections::BTreeSet;
use std::num::NonZeroU16;

/// The layout version written as the first byte.
pub(crate) const VERSION: u8 = 13;
// Only the wartime profile writes this extension, after refused sites.
// Two flags, then strike, siege and city counts for each recent turn.
const WARTIME_VERSION: u8 = 14;
const VERSION_WITHOUT_MARITIME: u8 = 15;
const VERSION_WITHOUT_DELIVERY: u8 = 16;
const DIRECTOR_VERSION: u8 = 17;
/// The layout before the refused sites, still read.
const VERSION_WITHOUT_REFUSED_SITES: u8 = 12;
const VERSION_WITHOUT_FLEXIBLE_SCIENCE: u8 = 11;
const VERSION_WITHOUT_PLANNING: u8 = 10;
const VERSION_WITHOUT_PROFILE: u8 = 9;
/// The layout before the city block (wave 13), still read.
const VERSION_WITHOUT_CITIES: u8 = 8;

/// The strategy layer's stance (E8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Posture {
    #[default]
    Expand,
    Build,
    War,
    Recover,
}

impl Posture {
    fn code(self) -> u8 {
        self as u8
    }

    fn from_code(code: u8) -> Option<Self> {
        [Self::Expand, Self::Build, Self::War, Self::Recover]
            .get(usize::from(code))
            .copied()
    }
}

/// What a plan is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlanKind {
    /// A settler on its way to found a city.
    Settle,
    /// The defenders of one of our cities.
    Garrison,
    /// Units uncovering the map (E17).
    Explore,
    /// Units guarding another plan's units on the move.
    Escort,
    /// A force taking a rival city (E5, E6).
    Campaign,
}

impl PlanKind {
    fn code(self) -> u8 {
        self as u8
    }

    fn from_code(code: u8) -> Option<Self> {
        [
            Self::Settle,
            Self::Garrison,
            Self::Explore,
            Self::Escort,
            Self::Campaign,
        ]
        .get(usize::from(code))
        .copied()
    }
}

/// Where a plan is headed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Goal {
    None,
    Tile(i32, i32),
    City(CityId),
}

/// Zero belongs only to the saved representation of a missing link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PlanId(NonZeroU16);

impl PlanId {
    fn new(raw: u16) -> Option<Self> {
        NonZeroU16::new(raw).map(Self)
    }
    pub(crate) fn get(self) -> u16 {
        self.0.get()
    }
    fn next(self) -> Self {
        Self(self.0.checked_add(1).unwrap_or(NonZeroU16::MIN))
    }
}

impl std::fmt::Display for PlanId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A plan: a job for some units that lasts many turns and ends by its expiry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) id: PlanId,
    pub(crate) kind: PlanKind,
    pub(crate) goal: Goal,
    pub(crate) phase: u8,
    /// The last turn the plan is in force; it is dropped after it.
    pub(crate) expiry: Turn,
    pub(crate) units: Vec<UnitId>,
}

/// A military unit's job (the design's "every military unit is assigned").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Garrison,
    Escort,
    Explore,
    Campaign,
    Reserve,
}

impl Role {
    fn code(self) -> u8 {
        self as u8
    }

    fn from_code(code: u8) -> Option<Self> {
        [
            Self::Garrison,
            Self::Escort,
            Self::Explore,
            Self::Campaign,
            Self::Reserve,
        ]
        .get(usize::from(code))
        .copied()
    }
}

/// What an assigned unit was last told to do, so a turn does not repeat an
/// order the game would refuse (fortifying a unit already fortified).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Status {
    #[default]
    Idle,
    Fortified,
    Moving,
    Healing,
}

impl Status {
    fn code(self) -> u8 {
        self as u8
    }

    fn from_code(code: u8) -> Option<Self> {
        [Self::Idle, Self::Fortified, Self::Moving, Self::Healing]
            .get(usize::from(code))
            .copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Assignment {
    pub(crate) unit: UnitId,
    pub(crate) role: Role,
    /// The plan the unit serves; None for the reserve.
    pub(crate) plan: Option<PlanId>,
    pub(crate) status: Status,
}

/// What Sonata remembers of a rival. Later steps fill it (E8, E12, E14);
/// the layout already holds it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RivalNote {
    pub(crate) seat: u8,
    /// Last seen military strength (E6's Σ attack × hp / max hp), in
    /// hundredths.
    pub(crate) strength: u32,
    pub(crate) seen_turn: u32,
    /// E12 attitude in hundredths, -10000..=10000.
    pub(crate) attitude: i16,
    /// E14 aggression, expansion, trade and sea power, in 255ths.
    pub(crate) expectations: [u8; 4],
}

/// What the economy step (E8, E15, E17) carries from turn to turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EconomyNotes {
    /// The turn the forecast below was made.
    pub(crate) ledger_turn: u32,
    /// The treasury when our last turn ended.
    pub(crate) last_treasury: i32,
    /// The treasury change E15 predicted for the turn after it.
    pub(crate) predicted_net: i32,
    /// Smoothed predicted minus real treasury change: upkeep and income the
    /// gold model does not see (units' gold upkeep, rounding).
    pub(crate) gold_residual: i32,
    /// Turns in a row some city began our turn in disorder (E8's Recover).
    pub(crate) disorder_turns: u8,
    /// E17's log for the harness: bit 0 a rival met, 1 a coast found, 2 a
    /// hut found.
    pub(crate) explore_log: u8,
}

/// What a running campaign remembers beyond its plan (E5, E6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CampaignNote {
    /// The Campaign plan this note belongs to.
    pub(crate) plan: PlanId,
    /// The rival whose city is the target.
    pub(crate) rival: u8,
    /// The target city's tile.
    pub(crate) target: (i32, i32),
    /// Our city where the force gathers.
    pub(crate) staging: (i32, i32),
    /// The tile beside the target the force attacks from.
    pub(crate) assault: (i32, i32),
    pub(crate) launched: u32,
    /// E6's `committed_strength` (Σ attack of the units committed; wave 7A
    /// dropped the hit point factor), in hundredths.
    pub(crate) committed: u32,
    /// E5's `defenders_est` at launch, used until the force sees the city.
    pub(crate) defenders_est: u8,
    /// The unit kind assumed for unseen defenders at launch: its index in
    /// `UnitKind::all()` plus one, or 0 for none.
    pub(crate) defender: u16,
}

/// The campaign layer's memory: running campaigns' notes and the force a
/// worthwhile target still needs (E9's campaign demand).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CampaignBook {
    pub(crate) notes: Vec<CampaignNote>,
    /// The target the extra attackers are for, and how many it needs.
    pub(crate) demand: Option<(CityId, u8)>,
    /// E5's `defenders_last_seen` for rival cities, the latest last (at
    /// most `MAX_SEEN_CITIES`).
    pub(crate) seen_defenders: Vec<(CityId, u8)>,
    /// Targets not to be chosen again until the given turn, after a
    /// campaign against them ended without taking them (at most
    /// `MAX_SEEN_CITIES`).
    pub(crate) barred: Vec<(CityId, u32)>,
    /// The best defender each rival has been seen with (rival seat, index
    /// in `UnitKind::all()`), E5's guess at an unseen garrison.
    pub(crate) rival_defenders: Vec<(u8, u16)>,
}

/// The most rival cities whose defenders are remembered.
pub(crate) const MAX_SEEN_CITIES: usize = 64;

// --- Wave 4A: the peacetime strike force ---

/// The strike force planned while at peace with everyone (wave 4A): the
/// rival city it is for, where it waits, and what the cities still build
/// for it. Re-decided every turn by `campaigns::prepare`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StrikeNote {
    pub(crate) rival: u8,
    pub(crate) target: CityId,
    /// Our city nearest the target, where the reserve's attackers wait.
    pub(crate) staging: (i32, i32),
    /// Attackers still to build beyond the reserve's.
    pub(crate) wanted: u8,
    /// How many more units the treasury carries now (the cities build at
    /// most this many of the wanted at once).
    pub(crate) afford: u8,
    /// Our best attacker cannot reach `SIEGE_MIN_ODDS` against the target's
    /// defenders: research leans towards the next attacker.
    pub(crate) outmatched: bool,
}

// --- Wave 5A: siege units ---

/// The siege units (bombard units that cannot take a city) the cities are
/// asked to build beside the attackers (E5, E18). Re-decided every turn
/// with the campaign demand and the strike note they go with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SiegeNotes {
    /// For the campaign demand (`CampaignBook::demand`).
    pub(crate) demand: u8,
    /// For the strike force (`StrikeNote`).
    pub(crate) strike: u8,
}

// --- Wave 7B: the home guard ---

/// A city short of the defenders E7 keeps in it (wave 7B): that many of the
/// free units nearest it stay out of campaigns (`campaigns::free_force`),
/// so the garrisons fill before a force leaves. Re-decided every turn by the
/// plan layer (`defense::home_guard`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HomeGuard {
    pub(crate) tile: (i32, i32),
    pub(crate) missing: u8,
}

// --- Wave 8B: aircraft ---

/// A rival city whose SAM Battery is suspected (wave 8B, E18): one of our
/// aircraft was shot down bombing it with no anti-air unit on the tile or
/// enemy fighter in reach in sight. The game shows no SAM Battery on the
/// map, so this loss is how the seat learns of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SamSuspect {
    pub(crate) city: CityId,
    pub(crate) turn: u32,
}

// --- Wave 10: amphibious campaigns ---

/// A fleet at work (wave 10, E20): the ships of an amphibious campaign on
/// their way out, waiting off the landing, or bringing the force home after
/// the campaign ended. Its ships, and the land units it brings home, are
/// assigned to no plan (`Role::Campaign` without a plan) so that no other layer
/// moves them; `naval::review` releases them when the voyage ends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Voyage {
    /// The campaign plan served; None once the campaign has ended.
    pub(crate) plan: Option<PlanId>,
    /// `naval::OUTBOUND`, `LANDED`, `GATHER` or `HOMEWARD`.
    pub(crate) stage: u8,
    /// Our city the force boards in, and the fleet comes back to.
    pub(crate) port: (i32, i32),
    /// The water tile beside the landing where the fleet stops.
    pub(crate) anchorage: (i32, i32),
    /// The land tile beside the target the force lands on.
    pub(crate) landing: (i32, i32),
    /// The turn the stage began.
    pub(crate) since: u32,
    /// Transports and escorts.
    pub(crate) ships: Vec<UnitId>,
    /// Land units brought home (after the campaign ended).
    pub(crate) cargo: Vec<UnitId>,
}

/// The naval block (wave 10).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NavalNotes {
    pub(crate) voyages: Vec<Voyage>,
    /// Transports the cities are asked to build for the amphibious target
    /// of the campaign demand.
    pub(crate) transports: u8,
    /// Warships asked for to escort that fleet.
    pub(crate) escorts: u8,
}

impl NavalNotes {
    pub(crate) fn voyage(&self, plan: PlanId) -> Option<&Voyage> {
        self.voyages.iter().find(|voyage| voyage.plan == Some(plan))
    }

    pub(crate) fn voyage_mut(&mut self, plan: PlanId) -> Option<&mut Voyage> {
        self.voyages
            .iter_mut()
            .find(|voyage| voyage.plan == Some(plan))
    }
}

/// What a diplomacy step (E12–E14) keeps of one rival, beside its
/// [`RivalNote`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RivalBook {
    pub(crate) seat: u8,
    /// Since the last review: bit 0 it declared war on us, bit 1 it took a
    /// city of ours, bit 2 it made peace with us.
    pub(crate) flags: u8,
    /// Its cities known at the last review (E14 expansion).
    pub(crate) cities_known: u16,
    /// The most of its warships and transports seen since the last review.
    pub(crate) ships_seen: u8,
    /// Our proposals to it since the last review, and those it accepted.
    pub(crate) proposals: u8,
    pub(crate) accepted: u8,
    /// Attitude points earned from wars we share (E12's at most 10 a war).
    pub(crate) war_credit: u8,
    /// The turn we last asked it for a deal.
    pub(crate) asked_turn: u32,
    /// The turn our war with it began; 0 while at peace.
    pub(crate) war_since: u32,
    /// Our cities it took in the war under way, or in the last one (halved
    /// at each review in peace).
    pub(crate) lost_in_war: u8,
}

impl RivalBook {
    pub(crate) const DECLARED: u8 = 1;
    pub(crate) const TOOK_CITY: u8 = 2;
    pub(crate) const MADE_PEACE: u8 = 4;
}

/// Wave 4B: when things last happened with one rival, for E11 and E13.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RivalClock {
    pub(crate) seat: u8,
    /// The turn we last made peace with it; 0 never.
    pub(crate) peace_turn: u32,
    /// The turn it last warned it was preparing war on us; 0 never.
    pub(crate) warned_turn: u32,
    /// The turn we last tried to open an embassy with it; 0 never.
    pub(crate) embassy_turn: u32,
}

impl Memory {
    pub(crate) fn clock(&self, seat: usize) -> Option<&RivalClock> {
        self.clocks
            .iter()
            .find(|clock| usize::from(clock.seat) == seat)
    }

    /// The rival's clock, opened when missing (`None` past `MAX_RIVALS`).
    pub(crate) fn clock_mut(&mut self, seat: usize) -> Option<&mut RivalClock> {
        let seat = u8::try_from(seat).ok()?;
        if let Some(place) = self.clocks.iter().position(|clock| clock.seat == seat) {
            return self.clocks.get_mut(place);
        }
        if self.clocks.len() >= MAX_RIVALS {
            return None;
        }
        self.clocks.push(RivalClock {
            seat,
            ..RivalClock::default()
        });
        self.clocks.last_mut()
    }
}

/// What the diplomacy and government step carries from turn to turn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DiplomacyNotes {
    /// The government E10 wanted at the last review, if any: a revolution
    /// waits for its anarchy's gold only for that one.
    pub(crate) government_wanted: Option<Government>,
    /// Our cities last turn.
    pub(crate) own_cities: Vec<CityId>,
    /// The tiles inside our borders last turn: map width and height, then
    /// one bit per tile, row by row.
    pub(crate) border_size: (u16, u16),
    pub(crate) border: Vec<u8>,
    pub(crate) books: Vec<RivalBook>,
}

impl DiplomacyNotes {
    pub(crate) fn book(&self, seat: usize) -> Option<&RivalBook> {
        self.books
            .iter()
            .find(|book| usize::from(book.seat) == seat)
    }

    /// The rival's book, opened when missing (`None` past `MAX_RIVALS`).
    pub(crate) fn book_mut(&mut self, seat: usize) -> Option<&mut RivalBook> {
        let seat = u8::try_from(seat).ok()?;
        if let Some(place) = self.books.iter().position(|book| book.seat == seat) {
            return self.books.get_mut(place);
        }
        if self.books.len() >= MAX_RIVALS {
            return None;
        }
        self.books.push(RivalBook {
            seat,
            ..RivalBook::default()
        });
        self.books.last_mut()
    }
}

/// Commands sent and refused, for the harness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TurnStats {
    /// Commands sent in the seat's last turn.
    pub commands: u32,
    /// Of those, refused.
    pub refused: u32,
    /// Refused in every turn so far.
    pub refused_total: u32,
}

/// Wave 13: one of our cities, for E9's citizen rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CityNote {
    pub(crate) city: CityId,
    /// The turn we first held it (0: held before the notes were kept).
    pub(crate) since: u32,
    /// Its size at our last turn.
    pub(crate) size: u8,
    /// The last turn it lost citizens (0 never).
    pub(crate) paid: u32,
}

/// Everything Sonata saves.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Memory {
    /// Intraturn only. Strategy proposes a rival, a city and a desire.
    /// Campaign review consumes the proposal after home forces are reserved.
    pub(crate) proposed_war: Option<(usize, CityId, f64)>,
    /// Rebuilt from this turn's public standings. Never serialized.
    pub(crate) victory: super::victory::Plan,
    /// A currently reachable wartime city lacks timely defenders. Rebuilt
    /// alongside the home guard every turn, never serialized.
    pub(crate) relief_due: bool,
    pub(super) profile: Profile,
    pub(super) director: super::director::Director,
    pub(super) maritime: super::naval::Maritime,
    /// The open request survives production prompts between two turns.
    /// Routes themselves are always rebuilt from current seat knowledge.
    pub(crate) muster: Option<super::campaigns::Muster>,
    pub(super) wartime: super::wartime::Assessment,
    pub(crate) posture: Posture,
    pub(crate) posture_since: u32,
    pub(crate) next_review: u32,
    /// A trigger asks the strategy layer to review on its next run.
    pub(crate) review_due: bool,
    /// A city was lost since the last review (a Recover condition).
    pub(crate) city_lost: bool,
    pub(crate) city_count: u16,
    pub(crate) governments_seen: u16,
    pub(crate) government_since: u32,
    pub(crate) asked_government: Option<Government>,
    pub(crate) overthrown: u16,
    pub(crate) research_goal: Option<Tech>,
    pub(crate) next_plan_id: Option<PlanId>,
    pub(crate) stats: TurnStats,
    pub(crate) plans: Vec<Plan>,
    pub(crate) assignments: Vec<Assignment>,
    pub(crate) rivals: Vec<RivalNote>,
    pub(crate) economy: EconomyNotes,
    pub(crate) campaigns: CampaignBook,
    pub(crate) diplomacy: DiplomacyNotes,
    /// Wave 4A: the strike force planned at peace, if any.
    pub(crate) strike: Option<StrikeNote>,
    /// The trade block (wave 4B): per-rival clocks.
    pub(crate) clocks: Vec<RivalClock>,
    /// The siege block (wave 5A).
    pub(crate) siege: SiegeNotes,
    /// The home guard block (wave 7B).
    pub(crate) home_guard: Vec<HomeGuard>,
    /// The air block (wave 8B): rival cities suspected of a SAM Battery.
    pub(crate) sam_suspects: Vec<SamSuspect>,
    /// The naval block (wave 10): fleets at work and the ships wanted.
    pub(crate) naval: NavalNotes,
    /// The city block (wave 13): our cities' age, size and citizens paid.
    pub(crate) cities: Vec<CityNote>,
    /// Where a city we cannot see is suspected, after the game refused a
    /// founding our own check allowed (`sites::suspect_cities`). The newest
    /// `MAX_REFUSED_SITES` are kept.
    pub(crate) refused_sites: Vec<(i32, i32)>,
    /// Allocation failures for the current turn's trace only.
    pub(crate) refused_plans: Vec<(PlanKind, Goal)>,
    /// Wave 11: campaign members given another job this turn, by plan, for
    /// the harness (`audit::released`). Not saved.
    pub(crate) released: Vec<(PlanId, UnitId)>,
    /// Wave 11: members each campaign lost since its last turn, found when
    /// the memory was read (`prune`), for the harness. Not saved.
    pub(crate) campaign_losses: Vec<(PlanId, usize)>,
}

impl Memory {
    pub(crate) fn rival(&self, seat: usize) -> Option<&RivalNote> {
        self.rivals
            .iter()
            .find(|note| usize::from(note.seat) == seat)
    }

    pub(crate) fn rival_mut(&mut self, seat: usize) -> Option<&mut RivalNote> {
        self.rivals
            .iter_mut()
            .find(|note| usize::from(note.seat) == seat)
    }
}

/// What reading memory dropped, for the strategy layer's triggers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Dropped {
    pub(crate) plans: usize,
    pub(crate) campaigns: usize,
}

impl Memory {
    /// The saved memory, or fresh state when it does not decode.
    pub(crate) fn read(bytes: &[u8]) -> Self {
        Self::decode(bytes).unwrap_or_default()
    }

    /// The saved memory with plans past their expiry or without a living unit
    /// dropped, and assignments of units that are gone forgotten. `living` is
    /// every unit the seat holds.
    pub(crate) fn load(bytes: &[u8], turn: u32, living: &BTreeSet<UnitId>) -> (Self, Dropped) {
        let mut memory = Self::read(bytes);
        let dropped = memory.prune(turn, living);
        (memory, dropped)
    }

    pub(crate) fn prune(&mut self, turn: u32, living: &BTreeSet<UnitId>) -> Dropped {
        self.assignments
            .retain(|assignment| living.contains(&assignment.unit));
        let mut dropped = Dropped::default();
        let mut losses = Vec::new();
        self.plans.retain_mut(|plan| {
            let before = plan.units.len();
            plan.units.retain(|unit| living.contains(unit));
            // Wave 11: members a campaign lost since its last turn.
            if plan.kind == PlanKind::Campaign && plan.units.len() < before {
                losses.push((plan.id, before - plan.units.len()));
            }
            let keep = plan.expiry >= Turn::new(turn) && !plan.units.is_empty();
            if !keep {
                dropped.plans += 1;
                dropped.campaigns += usize::from(plan.kind == PlanKind::Campaign);
            }
            keep
        });
        self.campaign_losses = losses;
        let plans: BTreeSet<PlanId> = self.plans.iter().map(|plan| plan.id).collect();
        // A unit whose plan ended waits for a new job.
        self.assignments
            .retain(|assignment| assignment.plan.is_none_or(|id| plans.contains(&id)));
        dropped
    }

    pub(crate) fn plan(&self, id: PlanId) -> Option<&Plan> {
        self.plans.iter().find(|plan| plan.id == id)
    }

    pub(crate) fn plan_mut(&mut self, id: PlanId) -> Option<&mut Plan> {
        self.plans.iter_mut().find(|plan| plan.id == id)
    }

    /// Garrison and strategic plans share the wire format but never compete for slots.
    pub(crate) fn open_plan(&mut self, kind: PlanKind, goal: Goal, expiry: Turn) -> Option<PlanId> {
        let garrison = kind == PlanKind::Garrison;
        let limit = if garrison { MAX_GARRISONS } else { MAX_PLANS };
        if self
            .plans
            .iter()
            .filter(|plan| (plan.kind == PlanKind::Garrison) == garrison)
            .count()
            >= limit
        {
            self.refused_plans.push((kind, goal));
            return None;
        }
        let mut id = self.next_plan_id.unwrap_or(PlanId(NonZeroU16::MIN));
        while self.plan(id).is_some() {
            id = id.next();
        }
        self.next_plan_id = Some(id.next());
        self.plans.push(Plan {
            id,
            kind,
            goal,
            phase: 0,
            expiry,
            units: Vec::new(),
        });
        Some(id)
    }

    /// Ends a plan at once; its units wait for new jobs.
    pub(crate) fn close_plan(&mut self, id: PlanId) {
        self.plans.retain(|plan| plan.id != id);
        self.assignments
            .retain(|assignment| assignment.plan != Some(id));
    }

    pub(crate) fn assignment(&self, unit: UnitId) -> Option<&Assignment> {
        self.assignments
            .iter()
            .find(|assignment| assignment.unit == unit)
    }

    pub(crate) fn assignment_mut(&mut self, unit: UnitId) -> Option<&mut Assignment> {
        self.assignments
            .iter_mut()
            .find(|assignment| assignment.unit == unit)
    }

    /// Gives `unit` a role, optionally in a plan, keeping the plan's
    /// unit list and the assignments in step. A unit keeps its status when
    /// its job does not change.
    pub(crate) fn assign(&mut self, unit: UnitId, role: Role, plan: Option<PlanId>) {
        let previous = self.assignment(unit).copied();
        if previous.is_some_and(|old| old.role == role && old.plan == plan) {
            return;
        }
        if previous.is_none() && self.assignments.len() >= MAX_ASSIGNMENTS {
            return;
        }
        self.unassign(unit);
        if let Some(plan) = plan {
            match self.plan_mut(plan) {
                Some(open) if open.units.len() < MAX_PLAN_UNITS => open.units.push(unit),
                // No room: the unit joins the reserve instead.
                _ => return self.assign(unit, Role::Reserve, None),
            }
        }
        self.assignments.push(Assignment {
            unit,
            role,
            plan,
            status: Status::Idle,
        });
    }

    /// Lists `unit` in a plan without a military role (a settler in its
    /// Settle plan).
    pub(crate) fn enlist(&mut self, unit: UnitId, plan: PlanId) {
        if let Some(open) = self.plan_mut(plan)
            && !open.units.contains(&unit)
            && open.units.len() < MAX_PLAN_UNITS
        {
            open.units.push(unit);
        }
    }

    /// Takes `unit` out of its role and plan.
    pub(crate) fn unassign(&mut self, unit: UnitId) {
        // Wave 11: a campaign member taken for another job while its
        // campaign runs (E7's recall, the home guard) is noted for the
        // harness, which counts it as brought home.
        if let Some(job) = self.assignment(unit).copied()
            && job.role == Role::Campaign
            && let Some(plan) = job.plan
            && self.plan(plan).is_some()
        {
            self.released.push((plan, unit));
        }
        self.assignments
            .retain(|assignment| assignment.unit != unit);
        for plan in &mut self.plans {
            plan.units.retain(|&member| member != unit);
        }
    }

    /// The plan `unit` is listed in, of any kind.
    pub(crate) fn plan_of(&self, unit: UnitId) -> Option<&Plan> {
        self.plans.iter().find(|plan| plan.units.contains(&unit))
    }

    pub(crate) fn set_status(&mut self, unit: UnitId, status: Status) {
        if let Some(assignment) = self.assignment_mut(unit) {
            assignment.status = status;
        }
    }

    /// The bytes to save. Lists past their limits are cut, so the result
    /// always fits [`civcraft_sim::agent_api::MAX_MEMORY_BYTES`].
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Writer::default();
        out.u8(if self.director.enabled {
            DIRECTOR_VERSION
        } else if self.profile.planning.wartime {
            WARTIME_VERSION
        } else {
            VERSION
        });
        out.u8(self.posture.code());
        out.u32(self.posture_since);
        out.u32(self.next_review);
        out.u8(u8::from(self.review_due));
        out.u8(u8::from(self.city_lost));
        out.u16(self.city_count);
        out.u16(self.governments_seen);
        out.u32(self.government_since);
        out.u8(self
            .asked_government
            .and_then(|government| u8::try_from(government.index() + 1).ok())
            .unwrap_or(0));
        out.u16(self.overthrown);
        out.u16(
            self.research_goal
                .and_then(|tech| u16::try_from(tech.0 + 1).ok())
                .unwrap_or(0),
        );
        out.u16(self.next_plan_id.map_or(0, PlanId::get));
        out.u32(self.stats.commands);
        out.u32(self.stats.refused);
        out.u32(self.stats.refused_total);
        let plans = &self.plans[..self.plans.len().min(MAX_PLANS + MAX_GARRISONS)];
        out.u8(plans.len() as u8);
        for plan in plans {
            out.u16(plan.id.get());
            out.u8(plan.kind.code());
            let (tag, x, y) = match plan.goal {
                Goal::None => (0, 0, 0),
                Goal::Tile(x, y) => (1, x, y),
                Goal::City(city) => (2, city.get() as i32, 0), // the bits, read back as u32
            };
            out.u8(tag);
            out.i32(x);
            out.i32(y);
            out.u8(plan.phase);
            out.u32(plan.expiry.get());
            let units = &plan.units[..plan.units.len().min(MAX_PLAN_UNITS)];
            out.u8(units.len() as u8);
            for unit in units {
                out.u32(unit.get());
            }
        }
        let assignments = &self.assignments[..self.assignments.len().min(MAX_ASSIGNMENTS)];
        out.u16(assignments.len() as u16);
        for assignment in assignments {
            out.u32(assignment.unit.get());
            out.u8(assignment.role.code());
            out.u16(assignment.plan.map_or(0, PlanId::get));
            out.u8(assignment.status.code());
        }
        let rivals = &self.rivals[..self.rivals.len().min(MAX_RIVALS)];
        out.u8(rivals.len() as u8);
        for rival in rivals {
            out.u8(rival.seat);
            out.u32(rival.strength);
            out.u32(rival.seen_turn);
            out.i16(rival.attitude.clamp(-10_000, 10_000));
            for expectation in rival.expectations {
                out.u8(expectation);
            }
        }
        out.u32(self.economy.ledger_turn);
        out.i32(self.economy.last_treasury);
        out.i32(self.economy.predicted_net);
        out.i32(self.economy.gold_residual);
        out.u8(self.economy.disorder_turns);
        out.u8(self.economy.explore_log);
        let notes = &self.campaigns.notes[..self.campaigns.notes.len().min(MAX_PLANS)];
        out.u8(notes.len() as u8);
        for note in notes {
            out.u16(note.plan.get());
            out.u8(note.rival);
            for (x, y) in [note.target, note.staging, note.assault] {
                out.i32(x);
                out.i32(y);
            }
            out.u32(note.launched);
            out.u32(note.committed);
            out.u8(note.defenders_est);
            out.u16(note.defender);
        }
        match self.campaigns.demand {
            Some((city, count)) => {
                out.u8(1);
                out.u32(city.get());
                out.u8(count);
            }
            None => {
                out.u8(0);
                out.u32(0);
                out.u8(0);
            }
        }
        let seen = &self.campaigns.seen_defenders;
        let seen = &seen[seen.len().saturating_sub(MAX_SEEN_CITIES)..];
        out.u8(seen.len() as u8);
        for (city, count) in seen {
            out.u32(city.get());
            out.u8(*count);
        }
        let barred = &self.campaigns.barred;
        let barred = &barred[barred.len().saturating_sub(MAX_SEEN_CITIES)..];
        out.u8(barred.len() as u8);
        for (city, until) in barred {
            out.u32(city.get());
            out.u32(*until);
        }
        let kinds = &self.campaigns.rival_defenders;
        let kinds = &kinds[..kinds.len().min(usize::from(u8::MAX))];
        out.u8(kinds.len() as u8);
        for (seat, kind) in kinds {
            out.u8(*seat);
            out.u16(*kind);
        }
        let diplomacy = &self.diplomacy;
        out.u8(diplomacy
            .government_wanted
            .and_then(|government| u8::try_from(government.index() + 1).ok())
            .unwrap_or(0));
        let cities = &diplomacy.own_cities[..diplomacy.own_cities.len().min(MAX_OWN_CITIES)];
        out.u16(cities.len() as u16);
        for city in cities {
            out.u32(city.get());
        }
        out.u16(diplomacy.border_size.0);
        out.u16(diplomacy.border_size.1);
        let border = &diplomacy.border[..diplomacy.border.len().min(MAX_BORDER_BYTES)];
        out.u16(border.len() as u16);
        out.0.extend_from_slice(border);
        let books = &diplomacy.books[..diplomacy.books.len().min(MAX_RIVALS)];
        out.u8(books.len() as u8);
        for book in books {
            out.u8(book.seat);
            out.u8(book.flags);
            out.u16(book.cities_known);
            out.u8(book.ships_seen);
            out.u8(book.proposals);
            out.u8(book.accepted);
            out.u8(book.war_credit);
            out.u32(book.asked_turn);
            out.u32(book.war_since);
            out.u8(book.lost_in_war);
        }
        match self.strike {
            Some(note) => {
                out.u8(1);
                out.u8(note.rival);
                out.u32(note.target.get());
                out.i32(note.staging.0);
                out.i32(note.staging.1);
                out.u8(note.wanted);
                out.u8(note.afford);
                out.u8(u8::from(note.outmatched));
            }
            None => out.u8(0),
        }
        let clocks = &self.clocks[..self.clocks.len().min(MAX_RIVALS)];
        out.u8(clocks.len() as u8);
        for clock in clocks {
            out.u8(clock.seat);
            out.u32(clock.peace_turn);
            out.u32(clock.warned_turn);
            out.u32(clock.embassy_turn);
        }
        out.u8(self.siege.demand);
        out.u8(self.siege.strike);
        let guards = &self.home_guard[..self.home_guard.len().min(MAX_HOME_GUARDS)];
        out.u8(guards.len() as u8);
        for guard in guards {
            out.i32(guard.tile.0);
            out.i32(guard.tile.1);
            out.u8(guard.missing);
        }
        let suspects = &self.sam_suspects[..self.sam_suspects.len().min(MAX_SAM_SUSPECTS)];
        out.u8(suspects.len() as u8);
        for suspect in suspects {
            out.u32(suspect.city.get());
            out.u32(suspect.turn);
        }
        let voyages = &self.naval.voyages[..self.naval.voyages.len().min(MAX_VOYAGES)];
        out.u8(voyages.len() as u8);
        for voyage in voyages {
            out.u16(voyage.plan.map_or(0, PlanId::get));
            out.u8(voyage.stage);
            for (x, y) in [voyage.port, voyage.anchorage, voyage.landing] {
                out.i32(x);
                out.i32(y);
            }
            out.u32(voyage.since);
            let ships = &voyage.ships[..voyage.ships.len().min(MAX_VOYAGE_SHIPS)];
            out.u8(ships.len() as u8);
            for ship in ships {
                out.u32(ship.get());
            }
            let cargo = &voyage.cargo[..voyage.cargo.len().min(MAX_PLAN_UNITS)];
            out.u8(cargo.len() as u8);
            for unit in cargo {
                out.u32(unit.get());
            }
        }
        out.u8(self.naval.transports);
        out.u8(self.naval.escorts);
        let cities = &self.cities[..self.cities.len().min(MAX_CITY_NOTES)];
        out.u16(cities.len() as u16);
        let turn = |turn: u32| u16::try_from(turn).unwrap_or(u16::MAX);
        for note in cities {
            out.u32(note.city.get());
            out.u16(turn(note.since));
            out.u8(note.size);
            out.u16(turn(note.paid));
        }
        let refused = &self.refused_sites;
        let refused = &refused[refused.len().saturating_sub(MAX_REFUSED_SITES)..];
        out.u8(refused.len() as u8);
        for &(x, y) in refused {
            out.i32(x);
            out.i32(y);
        }
        if self.director.enabled {
            out.record(&self.director.save());
            out.record(&self.maritime.save());
            out.record(&self.muster.map(|m| m.save()).unwrap_or_default());
            out.u8(u8::from(self.profile.planning.wartime));
        }
        if self.profile.planning.wartime {
            out.u8(u8::from(self.wartime.critical));
            out.u8(u8::from(self.wartime.recovering));
            for sample in self.wartime.history {
                for count in sample {
                    out.u16(count);
                }
            }
        }
        self.profile.append(&mut out.0);
        out.0
    }

    /// The memory in `bytes`, or `None` unless they decode exactly.
    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let mut input = Reader { bytes, at: 0 };
        let version = input.u8()?;
        if !(VERSION_WITHOUT_CITIES..=DIRECTOR_VERSION).contains(&version) {
            return None;
        }
        let mut memory = Self {
            posture: Posture::from_code(input.u8()?)?,
            posture_since: input.u32()?,
            next_review: input.u32()?,
            review_due: input.flag()?,
            city_lost: input.flag()?,
            city_count: input.u16()?,
            governments_seen: input.u16()?,
            government_since: input.u32()?,
            asked_government: match input.u8()? {
                0 => None,
                index => Some(Government(usize::from(index) - 1)),
            },
            overthrown: input.u16()?,
            research_goal: match input.u16()? {
                0 => None,
                index => Some(Tech::from_index(usize::from(index) - 1)?),
            },
            next_plan_id: PlanId::new(input.u16()?),
            stats: TurnStats {
                commands: input.u32()?,
                refused: input.u32()?,
                refused_total: input.u32()?,
            },
            ..Self::default()
        };
        for _ in 0..input.u8()? {
            let id = PlanId::new(input.u16()?)?;
            if memory.plan(id).is_some() {
                return None;
            }
            let kind = PlanKind::from_code(input.u8()?)?;
            let (tag, x, y) = (input.u8()?, input.i32()?, input.i32()?);
            let goal = match tag {
                0 => Goal::None,
                1 => Goal::Tile(x, y),
                2 => Goal::City(CityId::new(x as u32)),
                _ => return None,
            };
            let phase = input.u8()?;
            let expiry = Turn::new(input.u32()?);
            let units = (0..input.u8()?)
                .map(|_| input.u32().map(UnitId::new))
                .collect::<Option<Vec<_>>>()?;
            memory.plans.push(Plan {
                id,
                kind,
                goal,
                phase,
                expiry,
                units,
            });
        }
        for _ in 0..input.u16()? {
            memory.assignments.push(Assignment {
                unit: UnitId::new(input.u32()?),
                role: Role::from_code(input.u8()?)?,
                plan: PlanId::new(input.u16()?),
                status: Status::from_code(input.u8()?)?,
            });
        }
        for _ in 0..input.u8()? {
            memory.rivals.push(RivalNote {
                seat: input.u8()?,
                strength: input.u32()?,
                seen_turn: input.u32()?,
                attitude: input.i16()?,
                expectations: [input.u8()?, input.u8()?, input.u8()?, input.u8()?],
            });
        }
        memory.economy = EconomyNotes {
            ledger_turn: input.u32()?,
            last_treasury: input.i32()?,
            predicted_net: input.i32()?,
            gold_residual: input.i32()?,
            disorder_turns: input.u8()?,
            explore_log: input.u8()?,
        };
        for _ in 0..input.u8()? {
            let plan = PlanId::new(input.u16()?)?;
            let rival = input.u8()?;
            let mut tiles = [(0, 0); 3];
            for tile in &mut tiles {
                *tile = (input.i32()?, input.i32()?);
            }
            memory.campaigns.notes.push(CampaignNote {
                plan,
                rival,
                target: tiles[0],
                staging: tiles[1],
                assault: tiles[2],
                launched: input.u32()?,
                committed: input.u32()?,
                defenders_est: input.u8()?,
                defender: input.u16()?,
            });
        }
        let (tag, city, count) = (input.u8()?, input.u32()?, input.u8()?);
        memory.campaigns.demand = match tag {
            0 => None,
            1 => Some((CityId::new(city), count)),
            _ => return None,
        };
        for _ in 0..input.u8()? {
            let city = CityId::new(input.u32()?);
            memory.campaigns.seen_defenders.push((city, input.u8()?));
        }
        for _ in 0..input.u8()? {
            let city = CityId::new(input.u32()?);
            memory.campaigns.barred.push((city, input.u32()?));
        }
        for _ in 0..input.u8()? {
            let seat = input.u8()?;
            memory.campaigns.rival_defenders.push((seat, input.u16()?));
        }
        memory.diplomacy.government_wanted = match input.u8()? {
            0 => None,
            index => Some(Government(usize::from(index) - 1)),
        };
        for _ in 0..input.u16()? {
            memory.diplomacy.own_cities.push(CityId::new(input.u32()?));
        }
        memory.diplomacy.border_size = (input.u16()?, input.u16()?);
        for _ in 0..input.u16()? {
            memory.diplomacy.border.push(input.u8()?);
        }
        for _ in 0..input.u8()? {
            memory.diplomacy.books.push(RivalBook {
                seat: input.u8()?,
                flags: input.u8()?,
                cities_known: input.u16()?,
                ships_seen: input.u8()?,
                proposals: input.u8()?,
                accepted: input.u8()?,
                war_credit: input.u8()?,
                asked_turn: input.u32()?,
                war_since: input.u32()?,
                lost_in_war: input.u8()?,
            });
        }
        memory.strike = match input.u8()? {
            0 => None,
            1 => Some(StrikeNote {
                rival: input.u8()?,
                target: CityId::new(input.u32()?),
                staging: (input.i32()?, input.i32()?),
                wanted: input.u8()?,
                afford: input.u8()?,
                outmatched: input.flag()?,
            }),
            _ => return None,
        };
        for _ in 0..input.u8()? {
            memory.clocks.push(RivalClock {
                seat: input.u8()?,
                peace_turn: input.u32()?,
                warned_turn: input.u32()?,
                embassy_turn: input.u32()?,
            });
        }
        memory.siege = SiegeNotes {
            demand: input.u8()?,
            strike: input.u8()?,
        };
        for _ in 0..input.u8()? {
            memory.home_guard.push(HomeGuard {
                tile: (input.i32()?, input.i32()?),
                missing: input.u8()?,
            });
        }
        for _ in 0..input.u8()? {
            memory.sam_suspects.push(SamSuspect {
                city: CityId::new(input.u32()?),
                turn: input.u32()?,
            });
        }
        for _ in 0..input.u8()? {
            let plan = PlanId::new(input.u16()?);
            let stage = input.u8()?;
            let mut tiles = [(0, 0); 3];
            for tile in &mut tiles {
                *tile = (input.i32()?, input.i32()?);
            }
            let since = input.u32()?;
            let ships = (0..input.u8()?)
                .map(|_| input.u32().map(UnitId::new))
                .collect::<Option<Vec<_>>>()?;
            let cargo = (0..input.u8()?)
                .map(|_| input.u32().map(UnitId::new))
                .collect::<Option<Vec<_>>>()?;
            memory.naval.voyages.push(Voyage {
                plan,
                stage,
                port: tiles[0],
                anchorage: tiles[1],
                landing: tiles[2],
                since,
                ships,
                cargo,
            });
        }
        memory.naval.transports = input.u8()?;
        memory.naval.escorts = input.u8()?;
        if version >= VERSION_WITHOUT_PROFILE {
            for _ in 0..input.u16()? {
                memory.cities.push(CityNote {
                    city: CityId::new(input.u32()?),
                    since: u32::from(input.u16()?),
                    size: input.u8()?,
                    paid: u32::from(input.u16()?),
                });
            }
        }
        if version >= VERSION {
            for _ in 0..input.u8()? {
                memory.refused_sites.push((input.i32()?, input.i32()?));
            }
        }
        let wartime = if version >= VERSION_WITHOUT_MARITIME {
            memory.director = super::director::Director::restore(input.record()?)?;
            if version >= DIRECTOR_VERSION {
                memory.maritime = super::naval::Maritime::restore(input.record()?)?;
                let muster = input.record()?;
                if !muster.is_empty() {
                    memory.muster = Some(super::campaigns::Muster::restore(muster)?);
                }
            } else if version == VERSION_WITHOUT_DELIVERY {
                memory.maritime = super::naval::Maritime::restore_v16(input.record()?)?;
            }
            input.flag()?
        } else {
            version == WARTIME_VERSION
        };
        if wartime {
            memory.wartime.critical = input.flag()?;
            memory.wartime.recovering = input.flag()?;
            for sample in &mut memory.wartime.history {
                for count in sample {
                    *count = input.u16()?;
                }
            }
            memory.wartime.demand();
        }
        if version >= VERSION_WITHOUT_REFUSED_SITES {
            memory.profile = Profile::decode(&bytes[input.at..])?;
            if wartime {
                if !memory.profile.planning.timely_relief {
                    return None;
                }
                memory.profile.planning.wartime = true;
            }
        } else if version == VERSION_WITHOUT_FLEXIBLE_SCIENCE {
            memory.profile = Profile::decode_v11(&bytes[input.at..])?;
        } else if version == VERSION_WITHOUT_PLANNING {
            memory.profile = Profile::decode_v10(&bytes[input.at..])?;
        } else if input.at != bytes.len() {
            return None;
        }
        Some(memory)
    }
}

impl Memory {
    /// Records a tile where a city we cannot see is suspected, dropping
    /// the oldest past `MAX_REFUSED_SITES`.
    pub(crate) fn note_refused_site(&mut self, site: (i32, i32)) {
        self.refused_sites.retain(|&old| old != site);
        self.refused_sites.push(site);
        let extra = self.refused_sites.len().saturating_sub(MAX_REFUSED_SITES);
        self.refused_sites.drain(..extra);
    }
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn record(&mut self, bytes: &[u8]) {
        self.u16(u16::try_from(bytes.len()).expect("bounded strategy record"));
        self.0.extend_from_slice(bytes);
    }

    fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    fn u16(&mut self, value: u16) {
        self.0.extend(value.to_le_bytes());
    }

    fn i16(&mut self, value: i16) {
        self.0.extend(value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.0.extend(value.to_le_bytes());
    }

    fn i32(&mut self, value: i32) {
        self.0.extend(value.to_le_bytes());
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn record(&mut self) -> Option<&'a [u8]> {
        let len = usize::from(self.u16()?);
        let end = self.at.checked_add(len)?;
        let record = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(record)
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let slice = self.bytes.get(self.at..self.at + N)?;
        self.at += N;
        slice.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|[byte]| byte)
    }

    fn flag(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    fn i16(&mut self) -> Option<i16> {
        self.take().map(i16::from_le_bytes)
    }

    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn i32(&mut self) -> Option<i32> {
        self.take().map(i32::from_le_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::MAX_MEMORY_BYTES;

    fn sample() -> Memory {
        let mut memory = Memory {
            posture: Posture::War,
            posture_since: 17,
            next_review: 25,
            review_due: true,
            city_lost: true,
            city_count: 6,
            governments_seen: 0b1010_0110,
            government_since: 12,
            asked_government: Some(Government::MONARCHY),
            overthrown: 0b100,
            research_goal: Some(Tech::MONARCHY),
            next_plan_id: PlanId::new(9),
            stats: TurnStats {
                commands: 40,
                refused: 2,
                refused_total: 31,
            },
            rivals: vec![RivalNote {
                seat: 3,
                strength: 1250,
                seen_turn: 20,
                attitude: -4000,
                expectations: [80, 120, 40, 200],
            }],
            economy: EconomyNotes {
                ledger_turn: 16,
                last_treasury: -12,
                predicted_net: 7,
                gold_residual: -3,
                disorder_turns: 2,
                explore_log: 0b101,
            },
            diplomacy: DiplomacyNotes {
                government_wanted: Some(Government::REPUBLIC),
                own_cities: vec![CityId::new(4), CityId::new(91)],
                border_size: (4, 2),
                border: vec![0b1010_0101],
                books: vec![RivalBook {
                    seat: 3,
                    flags: RivalBook::DECLARED | RivalBook::MADE_PEACE,
                    cities_known: 5,
                    ships_seen: 2,
                    proposals: 3,
                    accepted: 1,
                    war_credit: 6,
                    asked_turn: 18,
                    war_since: 11,
                    lost_in_war: 2,
                }],
            },
            clocks: vec![RivalClock {
                seat: 3,
                peace_turn: 14,
                warned_turn: 19,
                embassy_turn: 9,
            }],
            ..Memory::default()
        };
        let settle = memory
            .open_plan(PlanKind::Settle, Goal::Tile(-3, 14), Turn::new(30))
            .unwrap();
        memory.enlist(UnitId::new(5), settle);
        let garrison = memory
            .open_plan(
                PlanKind::Garrison,
                Goal::City(CityId::new(77)),
                Turn::new(26),
            )
            .unwrap();
        memory.assign(UnitId::new(6), Role::Garrison, Some(garrison));
        memory.assign(UnitId::new(7), Role::Escort, Some(settle));
        memory.assign(UnitId::new(8), Role::Reserve, None);
        memory.set_status(UnitId::new(6), Status::Fortified);
        memory.plan_mut(garrison).unwrap().phase = 2;
        memory.campaigns = CampaignBook {
            notes: vec![CampaignNote {
                plan: PlanId::new(4).unwrap(),
                rival: 2,
                target: (11, -3),
                staging: (5, 6),
                assault: (10, -2),
                launched: 15,
                committed: 900,
                defenders_est: 2,
                defender: 7,
            }],
            demand: Some((CityId::new(12), 3)),
            seen_defenders: vec![(CityId::new(12), 2), (CityId::new(30), 0)],
            barred: vec![(CityId::new(30), 40)],
            rival_defenders: vec![(2, 11)],
        };
        memory.strike = Some(StrikeNote {
            rival: 2,
            target: CityId::new(12),
            staging: (5, 6),
            wanted: 3,
            afford: 2,
            outmatched: true,
        });
        memory.siege = SiegeNotes {
            demand: 2,
            strike: 1,
        };
        memory.home_guard = vec![HomeGuard {
            tile: (3, -4),
            missing: 2,
        }];
        memory.sam_suspects = vec![SamSuspect {
            city: CityId::new(12),
            turn: 33,
        }];
        memory.naval = NavalNotes {
            voyages: vec![Voyage {
                plan: PlanId::new(4),
                stage: 1,
                port: (5, 6),
                anchorage: (9, -2),
                landing: (10, -2),
                since: 18,
                ships: vec![UnitId::new(40), UnitId::new(41)],
                cargo: vec![UnitId::new(42)],
            }],
            transports: 2,
            escorts: 1,
        };
        memory.cities = vec![CityNote {
            city: CityId::new(7),
            since: 12,
            size: 3,
            paid: 40,
        }];
        memory.refused_sites = vec![(35, 47)];
        memory
    }

    #[test]
    fn memory_survives_a_round_trip() {
        let memory = sample();
        let bytes = memory.encode();
        assert_eq!(bytes[0], VERSION);
        assert_eq!(Memory::decode(&bytes), Some(memory));
        assert_eq!(
            Memory::decode(&Memory::default().encode()),
            Some(Memory::default())
        );
    }

    #[test]
    fn plan_ids_wrap_past_zero_and_occupied_ids() {
        let mut memory = Memory::default();
        let open = |m: &mut Memory| {
            m.open_plan(PlanKind::Explore, Goal::None, Turn::new(10))
                .unwrap()
        };
        let first = open(&mut memory);
        memory.next_plan_id = PlanId::new(u16::MAX);
        let last = open(&mut memory);
        let after = open(&mut memory);
        assert_eq!((first.get(), last.get(), after.get()), (1, u16::MAX, 2));
        assert!(PlanId::new(0).is_none());
        memory.assign(UnitId::new(1), Role::Reserve, None);
        assert_eq!(Memory::decode(&memory.encode()), Some(memory.clone()));
        memory.plans.push(memory.plans[0].clone());
        assert!(Memory::decode(&memory.encode()).is_none());
    }

    #[test]
    fn anything_that_does_not_decode_reads_as_fresh_state() {
        let bytes = sample().encode();
        assert_eq!(Memory::read(&[]), Memory::default());
        let mut other_version = bytes.clone();
        other_version[0] = VERSION + 1;
        assert_eq!(Memory::read(&other_version), Memory::default());
        assert_eq!(Memory::read(&bytes[..bytes.len() - 1]), Memory::default());
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(Memory::read(&longer), Memory::default());
        // An unknown posture.
        let mut bad = bytes;
        bad[1] = 200;
        assert_eq!(Memory::read(&bad), Memory::default());
        // The scripted agent's layout is not mistaken for this one.
        assert_eq!(Memory::read(&[3, 4, 0, 0, 0, 0, 0]), Memory::default());
    }

    #[test]
    fn director_round_trip_is_distinct_from_both_older_encodings() {
        for wartime in [false, true] {
            let mut notes = sample();
            notes.profile.planning.timely_relief = wartime;
            notes.profile.planning.wartime = wartime;
            let old = notes.encode();
            let before = Memory::decode(&old).unwrap();
            assert!(!before.director.enabled);
            assert_eq!(before.encode(), old);
            notes.director.enabled = true;
            notes.director.aggression = 3;
            notes.director.signature = Some(civcraft_sim::agent_api::UnitKind::Bowman);
            notes.director.priorities.defense = 92;
            let bytes = notes.encode();
            assert_eq!(bytes[0], DIRECTOR_VERSION);
            // Versions 15 and 16 predate delivery planning. Neither should
            // lose its existing priorities, profile or wartime observations.
            let prefix = notes.director.save();
            let at = bytes
                .windows(prefix.len())
                .position(|w| w == prefix)
                .unwrap()
                + prefix.len();
            let muster_at = at + 2 + notes.maritime.save().len();
            let mut v15 = bytes.clone();
            v15[0] = VERSION_WITHOUT_MARITIME;
            v15.drain(at..muster_at + 2);
            assert_eq!(Memory::decode(&v15), Some(notes.clone()));
            // Real encoding of default Maritime from 09683176, independent
            // of changes to the current bincode representation.
            let mut v16 = v15;
            v16[0] = 16;
            v16.splice(at..at, 40u16.to_le_bytes().into_iter().chain([0; 40]));
            let restored = Memory::decode(&v16).unwrap();
            assert_eq!(restored, notes);
            assert_eq!(restored.encode(), bytes);
            assert!(Memory::decode(&v16[..at + 41]).is_none());
            let mut broken = bytes.clone();
            broken[muster_at..muster_at + 2].copy_from_slice(&u16::MAX.to_le_bytes());
            assert!(Memory::decode(&broken).is_none());
            let mut bad = bytes.clone();
            bad[at..at + 2].copy_from_slice(&u16::MAX.to_le_bytes());
            assert!(Memory::decode(&bad).is_none());
            assert_eq!(Memory::decode(&bytes), Some(notes.clone()));
            assert!(Memory::decode(&bytes[..bytes.len() - 1]).is_none());
            notes.director.window = 101;
            assert!(Memory::decode(&notes.encode()).is_none());
            notes.director.window = 80;
            notes.director.signature = Some(civcraft_sim::agent_api::UnitKind(usize::MAX));
            assert!(Memory::decode(&notes.encode()).is_none());
        }
    }

    #[test]
    fn refused_sites_keep_the_newest_and_no_tile_twice() {
        let mut memory = Memory::default();
        for x in 0..MAX_REFUSED_SITES as i32 + 3 {
            memory.note_refused_site((x, 0));
        }
        assert_eq!(memory.refused_sites.len(), MAX_REFUSED_SITES);
        assert_eq!(memory.refused_sites[0], (3, 0));
        memory.note_refused_site((5, 0));
        assert_eq!(memory.refused_sites.len(), MAX_REFUSED_SITES);
        assert_eq!(memory.refused_sites.last(), Some(&(5, 0)));
        assert_eq!(Memory::decode(&memory.encode()), Some(memory));
    }

    #[test]
    fn old_memories_use_the_baseline_and_version_8_has_no_city_notes() {
        let memory = sample();
        let mut bytes = memory.encode();
        let mut profile = Vec::new();
        memory.profile.append(&mut profile);
        bytes.truncate(bytes.len() - profile.len());
        assert_eq!(Memory::decode(&bytes), None);
        // Drop the refused sites (a u8 count and one 8-byte tile).
        bytes.truncate(bytes.len() - 1 - 8);
        bytes[0] = VERSION_WITHOUT_PROFILE;
        let memory = Memory {
            refused_sites: Vec::new(),
            ..memory
        };
        assert_eq!(Memory::decode(&bytes), Some(memory.clone()));
        // Drop the city block (a u16 count and one 9-byte note).
        bytes.truncate(bytes.len() - 2 - 9);
        bytes[0] = VERSION_WITHOUT_CITIES;
        let decoded = Memory::decode(&bytes).expect("version 8 decodes");
        assert!(decoded.cities.is_empty());
        assert_eq!(decoded.naval, memory.naval);
        assert_eq!(decoded.plans, memory.plans);
        // A version-9 buffer without its block is short, not version 8.
        bytes[0] = VERSION_WITHOUT_PROFILE;
        assert_eq!(Memory::decode(&bytes), None);
    }

    #[test]
    fn a_full_memory_fits_the_budget() {
        let mut memory = sample();
        for plan in 0..MAX_PLANS + 5 {
            let id = memory.open_plan(PlanKind::Campaign, Goal::Tile(1, 2), Turn::new(99));
            for unit in 0..MAX_PLAN_UNITS + 3 {
                let unit = UnitId::new(1000 + (plan * 100 + unit) as u32);
                if let Some(id) = id {
                    memory.assign(unit, Role::Campaign, Some(id));
                } else {
                    memory.assign(unit, Role::Reserve, None);
                }
            }
        }
        for unit in 0..MAX_ASSIGNMENTS as u32 {
            memory.assign(UnitId::new(100_000 + unit), Role::Reserve, None);
        }
        memory.rivals = vec![RivalNote::default(); MAX_RIVALS + 10];
        memory.diplomacy.books = vec![RivalBook::default(); MAX_RIVALS + 10];
        memory.clocks = vec![RivalClock::default(); MAX_RIVALS + 10];
        memory.diplomacy.own_cities = (0..MAX_OWN_CITIES as u32 + 9).map(CityId::new).collect();
        memory.diplomacy.border_size = (u16::MAX, u16::MAX);
        memory.cities = vec![
            CityNote {
                city: CityId::new(1),
                since: 1,
                size: 1,
                paid: 0,
            };
            MAX_CITY_NOTES + 9
        ];
        memory.diplomacy.border = vec![0xff; MAX_BORDER_BYTES + 100];
        memory.home_guard = vec![HomeGuard::default(); MAX_HOME_GUARDS + 10];
        memory.sam_suspects = vec![
            SamSuspect {
                city: CityId::new(1),
                turn: 1,
            };
            MAX_SAM_SUSPECTS + 10
        ];
        memory.naval.voyages = vec![
            Voyage {
                ships: (0..MAX_VOYAGE_SHIPS as u32 + 4).map(UnitId::new).collect(),
                cargo: (0..MAX_PLAN_UNITS as u32 + 4).map(UnitId::new).collect(),
                ..Voyage::default()
            };
            MAX_VOYAGES + 3
        ];
        for city in 1..MAX_GARRISONS {
            memory
                .open_plan(
                    PlanKind::Garrison,
                    Goal::City(CityId::new(1000 + city as u32)),
                    Turn::new(99),
                )
                .unwrap();
        }
        assert!(
            memory
                .open_plan(
                    PlanKind::Garrison,
                    Goal::City(CityId::new(999)),
                    Turn::new(99)
                )
                .is_none()
        );
        assert_eq!(memory.plans.len(), MAX_PLANS + MAX_GARRISONS);
        assert!(
            memory
                .plans
                .iter()
                .all(|plan| plan.units.len() <= MAX_PLAN_UNITS)
        );
        let bytes = memory.encode();
        assert!(
            bytes.len() <= MAX_MEMORY_BYTES,
            "{} bytes exceeds the budget",
            bytes.len()
        );
        let decoded = Memory::decode(&bytes).unwrap();
        let mut directed = memory.clone();
        directed.director.enabled = true;
        directed.profile.planning.timely_relief = true;
        directed.profile.planning.wartime = true;
        let new_bytes = directed.encode();
        let upper_bound = new_bytes.len() - directed.director.save().len()
            + crate::sonata::director::Director::MAX_BYTES
            - directed.maritime.save().len()
            + crate::sonata::naval::Maritime::MAX_BYTES
            + crate::sonata::campaigns::Muster::MAX_BYTES
            + 64;
        assert!(
            upper_bound <= MAX_MEMORY_BYTES,
            "strategy budget {upper_bound}"
        );
        assert_eq!(
            Memory::decode(&new_bytes).unwrap().director,
            directed.director
        );
        assert_eq!(decoded.plans, memory.plans);
        assert_eq!(decoded.assignments.len(), MAX_ASSIGNMENTS);
        assert_eq!(decoded.rivals.len(), MAX_RIVALS);
        assert_eq!(decoded.diplomacy.books.len(), MAX_RIVALS);
        assert_eq!(decoded.clocks.len(), MAX_RIVALS);
        assert_eq!(decoded.diplomacy.own_cities.len(), MAX_OWN_CITIES);
        assert_eq!(decoded.home_guard.len(), MAX_HOME_GUARDS);
        assert_eq!(decoded.sam_suspects.len(), MAX_SAM_SUSPECTS);
        assert_eq!(decoded.naval.voyages.len(), MAX_VOYAGES);
        assert_eq!(decoded.cities.len(), MAX_CITY_NOTES);
        assert!(decoded.naval.voyages.iter().all(|voyage| {
            voyage.ships.len() == MAX_VOYAGE_SHIPS && voyage.cargo.len() == MAX_PLAN_UNITS
        }));
        assert_eq!(decoded.diplomacy.border.len(), MAX_BORDER_BYTES);
    }

    #[test]
    fn plans_past_expiry_or_without_living_units_are_dropped_on_load() {
        let mut memory = sample();
        let campaign = memory
            .open_plan(
                PlanKind::Campaign,
                Goal::City(CityId::new(3)),
                Turn::new(40),
            )
            .unwrap();
        memory.assign(UnitId::new(9), Role::Campaign, Some(campaign));
        let bytes = memory.encode();
        // Turn 27: the garrison plan (expiry 26) has passed; unit 9 is dead,
        // so the campaign has no one left.
        let living: BTreeSet<UnitId> = [5, 6, 7, 8].map(UnitId::new).into();
        let (loaded, dropped) = Memory::load(&bytes, 27, &living);
        assert_eq!(
            dropped,
            Dropped {
                plans: 2,
                campaigns: 1
            }
        );
        let kinds: Vec<PlanKind> = loaded.plans.iter().map(|plan| plan.kind).collect();
        assert_eq!(kinds, [PlanKind::Settle]);
        // The garrison's unit waits for a job; the escort and reserve keep
        // theirs.
        assert!(loaded.assignment(UnitId::new(6)).is_none());
        assert!(loaded.assignment(UnitId::new(9)).is_none());
        assert_eq!(
            loaded.assignment(UnitId::new(7)).unwrap().role,
            Role::Escort
        );
        assert_eq!(
            loaded.assignment(UnitId::new(8)).unwrap().role,
            Role::Reserve
        );
        // On its expiry turn a plan is still in force.
        let (still, _) = Memory::load(&bytes, 26, &living);
        assert!(
            still
                .plans
                .iter()
                .any(|plan| plan.kind == PlanKind::Garrison)
        );
    }

    #[test]
    fn reassigning_a_unit_moves_it_between_plans() {
        let mut memory = sample();
        let explore = memory
            .open_plan(PlanKind::Explore, Goal::None, Turn::new(30))
            .unwrap();
        memory.assign(UnitId::new(6), Role::Explore, Some(explore));
        assert_eq!(memory.plan_of(UnitId::new(6)).unwrap().id, explore);
        assert_eq!(
            memory
                .plans
                .iter()
                .filter(|plan| plan.units.contains(&UnitId::new(6)))
                .count(),
            1
        );
        assert_eq!(
            memory.assignment(UnitId::new(6)).unwrap().status,
            Status::Idle
        );
        memory.close_plan(explore);
        assert!(memory.assignment(UnitId::new(6)).is_none());
    }

    #[test]
    fn campaign_members_taken_or_lost_are_noted_for_the_harness_and_not_saved() {
        let mut memory = Memory::default();
        let campaign = memory
            .open_plan(
                PlanKind::Campaign,
                Goal::City(CityId::new(3)),
                Turn::new(40),
            )
            .unwrap();
        let garrison = memory
            .open_plan(
                PlanKind::Garrison,
                Goal::City(CityId::new(1)),
                Turn::new(40),
            )
            .unwrap();
        for unit in [1, 2, 3] {
            memory.assign(UnitId::new(unit), Role::Campaign, Some(campaign));
        }
        // E7 takes unit 1 home: noted.
        memory.assign(UnitId::new(1), Role::Garrison, Some(garrison));
        assert_eq!(memory.released, vec![(campaign, UnitId::new(1))]);
        // Unit 2 dies: the next load notes one loss.
        let living: BTreeSet<UnitId> = [1, 3].map(UnitId::new).into();
        memory.prune(10, &living);
        assert_eq!(memory.campaign_losses, vec![(campaign, 1)]);
        // Closing the campaign releases nobody: its units go to the reserve.
        memory.released.clear();
        memory.close_plan(campaign);
        memory.assign(UnitId::new(3), Role::Reserve, None);
        assert!(memory.released.is_empty());
        // Neither note is saved.
        memory.released.push((campaign, UnitId::new(3)));
        let decoded = Memory::decode(&memory.encode()).unwrap();
        assert!(decoded.released.is_empty() && decoded.campaign_losses.is_empty());
    }
}
