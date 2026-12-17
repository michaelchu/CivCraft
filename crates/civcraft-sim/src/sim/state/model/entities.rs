//! Rendering of cities, units, and other world entities.

use super::AgentId;
use super::units::UnitKind;
use crate::rules::{Building, Tech};
use crate::sim::state::entity_ids::{CityId, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UnitState {
    Idle,
    Fortifying,
    Fortified,
    Sentry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(from = "SavedWorkKind", into = "SavedWorkKind")]
pub enum WorkKind {
    Road,
    Railroad,
    Irrigation,
    Cultivate,
    Plant,
    Pillage(crate::sim::PillageTarget),
    BuildBase(crate::sim::Base),
    Clean(crate::sim::Contamination),
    Mine,
    /// A colony on a resource outside our borders.
    Colony,
}

/// How a save names a job. Farmland and the oil works are gone and load as the
/// job they stood on.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
enum SavedWorkKind {
    Road,
    Railroad,
    Irrigation,
    Farmland,
    Cultivate,
    Plant,
    Pillage(crate::sim::PillageTarget),
    BuildBase(crate::sim::Base),
    Clean(crate::sim::Contamination),
    OilWell,
    OilPlatform,
    Mine,
    Colony,
}

impl From<SavedWorkKind> for WorkKind {
    fn from(saved: SavedWorkKind) -> Self {
        use SavedWorkKind as Saved;
        match saved {
            Saved::Road => Self::Road,
            Saved::Railroad => Self::Railroad,
            Saved::Irrigation | Saved::Farmland => Self::Irrigation,
            Saved::Cultivate => Self::Cultivate,
            Saved::Plant => Self::Plant,
            Saved::Pillage(target) => Self::Pillage(target),
            Saved::BuildBase(base) => Self::BuildBase(base),
            Saved::Clean(target) => Self::Clean(target),
            Saved::Mine | Saved::OilWell | Saved::OilPlatform => Self::Mine,
            Saved::Colony => Self::Colony,
        }
    }
}

impl From<WorkKind> for SavedWorkKind {
    fn from(kind: WorkKind) -> Self {
        match kind {
            WorkKind::Road => Self::Road,
            WorkKind::Railroad => Self::Railroad,
            WorkKind::Irrigation => Self::Irrigation,
            WorkKind::Cultivate => Self::Cultivate,
            WorkKind::Plant => Self::Plant,
            WorkKind::Pillage(target) => Self::Pillage(target),
            WorkKind::BuildBase(base) => Self::BuildBase(base),
            WorkKind::Clean(target) => Self::Clean(target),
            WorkKind::Mine => Self::Mine,
            WorkKind::Colony => Self::Colony,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UnitOrder {
    Connect {
        x: i32,
        y: i32,
    },
    Patrol {
        origin: (i32, i32),
        destination: (i32, i32),
        returning: bool,
    },
    Bombard {
        x: i32,
        y: i32,
    },
    AirSuperiority {
        x: i32,
        y: i32,
    },
    PrecisionBombard {
        x: i32,
        y: i32,
    },
}

impl WorkKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Road => "road",
            Self::Railroad => "railroad",
            Self::Irrigation => "irrigation",
            Self::Cultivate => "cultivate",
            Self::Plant => "plant",
            Self::Pillage(_) => "pillage",
            Self::BuildBase(base) => base.name(),
            Self::Clean(target) => target.name(),
            Self::Mine => "mine",
            Self::Colony => "colony",
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Unit {
    pub id: UnitId,
    pub(in crate::sim) nationality: usize,
    pub owner: usize,
    pub kind: UnitKind,
    pub transport: Option<UnitId>,
    pub home_city: Option<CityId>,
    pub(in crate::sim) home_order: u32,
    /// Civ III experience rank retained for source HP and display behavior.
    pub veteran: usize,
    /// Selected ruleset veterancy level used for campaign mechanics. Always
    /// `kind.veteran_level_for_rank(veteran)`; write both through
    /// `Unit::set_experience_rank`.
    pub veteran_level: usize,
    /// Set once this unit has produced a Great Leader; each unit does so at
    /// most once.
    pub created_leader: bool,
    /// A Scientific Great Leader, born of a first discovery. It can rush any
    /// improvement or wonder but cannot form an Army; an ordinary (military)
    /// Leader cannot rush Great Wonders.
    #[serde(default)]
    pub scientific: bool,
    pub fuel: u8,
    /// OpenCiv3 FLC direction row: SW, S, SE, E, NE, N, NW, W.
    pub facing: u8,
    pub x: i32,
    pub y: i32,
    /// Derived from Army members, rebuilt after loading; never changes the save layout.
    #[serde(skip)]
    pub(in crate::sim) army_max_hp: i32,
    pub hp: i32,
    pub moves_left: i32,
    pub state: UnitState,
    pub moved: bool,
    /// Conquests defensive-bombard units get at most one reaction shot per
    /// owner turn. Reset with the unit's movement allowance.
    #[serde(default)]
    pub defensive_bombarded: bool,
    /// Round-trip the legacy flag. Interception ends the patrol through the order.
    #[serde(default, rename = "air_superiority_shot")]
    pub(in crate::sim) retired_air_superiority_shot: bool,
    /// Has attacked this turn; only a Blitz unit may do so again. Saved
    /// beside the units, as is `promotion_due`.
    #[serde(skip)]
    pub(in crate::sim) attacked: bool,
    /// Failed a promotion roll since its turn began: its next win promotes.
    #[serde(skip)]
    pub(in crate::sim) promotion_due: bool,
    /// A Great Leader's name, from his nation's list. Also saved beside the
    /// units.
    #[serde(skip)]
    pub leader_name: Option<&'static str>,
    pub automated: bool,
    pub work_kind: Option<WorkKind>,
    pub work_left: i32,
    pub(in crate::sim) work_done: i32,
    /// Freeciv's per-turn paradrop guard. This is independent of `moved`:
    /// units can move before paradropping, but may only paradrop once.
    #[serde(default)]
    pub paradropped: bool,
    #[serde(default)]
    pub order: Option<UnitOrder>,
}

impl Unit {
    /// This unit's persistent id (the same value as the `id` field).
    pub fn unit_id(&self) -> UnitId {
        self.id
    }

    pub(in crate::sim) fn new(id: UnitId, owner: usize, kind: UnitKind, x: i32, y: i32) -> Self {
        let veteran = if kind.conquests_id().is_some() {
            crate::sim::unit_rules::default_experience_rank()
        } else {
            0
        };
        Self {
            id,
            nationality: owner,
            owner,
            kind,
            transport: None,
            home_city: None,
            home_order: 0,
            veteran,
            veteran_level: kind.veteran_level_for_rank(veteran),
            created_leader: false,
            scientific: false,
            fuel: kind.fuel_capacity(),
            facing: 2,
            x,
            y,
            army_max_hp: 0,
            hp: kind.hit_points_at_rank(veteran),
            moves_left: 0,
            state: UnitState::Idle,
            moved: false,
            defensive_bombarded: false,
            retired_air_superiority_shot: false,
            attacked: false,
            promotion_due: false,
            leader_name: None,
            automated: false,
            work_kind: None,
            work_left: 0,
            work_done: 0,
            paradropped: false,
            order: None,
        }
    }

    /// What the unit is called: a Great Leader's name, or its type's.
    pub fn display_name(&self) -> &'static str {
        self.leader_name.unwrap_or(self.kind.name())
    }

    pub fn max_hit_points(&self) -> i32 {
        if self.kind == UnitKind::Army && self.army_max_hp > 0 {
            self.army_max_hp
        } else {
            self.kind.hit_points_at_rank(self.veteran)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Production {
    Unit(UnitKind),
    Building(Building),
}

impl Production {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unit(kind) => kind.name(),
            Self::Building(building) => building.data().name,
        }
    }

    pub fn cost(self) -> i32 {
        match self {
            Self::Unit(kind) => kind.stats().cost,
            Self::Building(building) => building.data().cost,
        }
    }

    /// Whether the Civil Engineers' store counts towards this item: any
    /// improvement, wonder or spaceship part, but not Wealth or a unit.
    pub fn takes_engineers(self) -> bool {
        matches!(self, Self::Building(building)
            if building.data().genus != crate::rules::Genus::Convert)
    }

    pub(in crate::sim) fn class(self) -> u8 {
        match self {
            Self::Unit(_) => 0,
            Self::Building(building)
                if matches!(
                    building.data().genus,
                    crate::rules::Genus::SmallWonder | crate::rules::Genus::GreatWonder
                ) =>
            {
                1
            }
            Self::Building(_) => 2,
        }
    }
}

/// One share of a nation's trade: the slots of `Player::rates`, of the
/// `[science, tax, luxury]` trade split, and of the AI's cached rates. The
/// order is Freeciv's `O_SCIENCE, O_GOLD, O_LUXURY` rate order and is part of
/// the save layout, so the discriminants must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TradeShare {
    Science = 0,
    Tax = 1,
    Lux = 2,
}

impl TradeShare {
    pub const ALL: [Self; 3] = [Self::Science, Self::Tax, Self::Lux];

    pub const fn index(self) -> usize {
        self as usize
    }
}

impl std::ops::Index<TradeShare> for [i32; 3] {
    type Output = i32;

    fn index(&self, share: TradeShare) -> &i32 {
        &self[share.index()]
    }
}

impl std::ops::IndexMut<TradeShare> for [i32; 3] {
    fn index_mut(&mut self, share: TradeShare) -> &mut i32 {
        &mut self[share.index()]
    }
}

/// Slots of the six-element city output vectors (production, surplus, CM
/// weights and minima), in Freeciv's `enum output_type_id` order.
pub mod output_slot {
    use super::TradeShare;

    pub const FOOD: usize = 0;
    pub const SHIELD: usize = 1;
    pub const TRADE: usize = 2;
    pub const GOLD: usize = 3;
    pub const LUXURY: usize = 4;
    pub const SCIENCE: usize = 5;
    pub const COUNT: usize = 6;

    /// The output slot a trade share is paid into.
    pub const fn of_trade_share(share: TradeShare) -> usize {
        match share {
            TradeShare::Science => SCIENCE,
            TradeShare::Tax => GOLD,
            TradeShare::Lux => LUXURY,
        }
    }
}

/// A Conquests specialist. The first three are stored in `City::specialists`
/// (whose order is part of the save layout) and the Conquests additions in
/// `City::extra_specialists`; `index` is the governor's 0..5 specialist slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Specialist {
    Scientist = 0,
    Taxman = 1,
    /// Freeciv's "Elvis".
    Entertainer = 2,
    Policeman = 3,
    CivilEngineer = 4,
}

impl Specialist {
    pub const ALL: [Self; 5] = [
        Self::Scientist,
        Self::Taxman,
        Self::Entertainer,
        Self::Policeman,
        Self::CivilEngineer,
    ];

    /// conquests.biq CTZN "Civil Engineer" `construction`.
    pub const CIVIL_ENGINEER_SHIELDS: i32 = 2;

    pub const fn index(self) -> usize {
        self as usize
    }

    /// The technology a civilization needs to employ one: conquests.biq CTZN
    /// `prerequisite`, TECH 43 for the Policeman and 57 for the Civil Engineer.
    pub const fn prerequisite(self) -> Option<Tech> {
        match self {
            Self::Policeman => Some(Tech::NATIONALISM),
            Self::CivilEngineer => Some(Tech::REPLACEABLE_PARTS),
            Self::Scientist | Self::Taxman | Self::Entertainer => None,
        }
    }

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// The trade share a base specialist adds to (scientists science,
    /// taxmen tax, entertainers luxury); `None` for the Conquests additions.
    pub const fn trade_share(self) -> Option<TradeShare> {
        match self {
            Self::Scientist => Some(TradeShare::Science),
            Self::Taxman => Some(TradeShare::Tax),
            Self::Entertainer => Some(TradeShare::Lux),
            Self::Policeman | Self::CivilEngineer => None,
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct City {
    pub id: CityId,
    pub owner: usize,
    pub x: i32,
    pub y: i32,
    pub name: String,
    pub size: i32,
    pub specialists: [i32; 3],
    pub worked_tiles: Vec<(i32, i32)>,
    pub(in crate::sim) was_happy: bool,
    /// Consecutive city turns in disorder; C2C3 uses this for revolutions.
    #[serde(default)]
    pub(in crate::sim) anarchy: i32,
    /// Temporarily unhappy citizens produced by failed propaganda attempts.
    #[serde(default)]
    pub(in crate::sim) confused_citizens: i32,
    /// Freeciv cumulative city culture history.
    pub(in crate::sim) history: i32,
    /// Civ III culture-source age and ownership, saved as an appended campaign
    /// record so older positional entity layouts stay frozen.
    #[serde(default)]
    pub(in crate::sim) culture_buildings: Vec<CultureBuildingAge>,
    pub(in crate::sim) foreign_citizens: Vec<(usize, i32)>,
    pub(in crate::sim) airlift_used: bool,
    pub food: i32,
    pub shields: i32,
    pub production: Production,
    pub(in crate::sim) founded_turn: i32,
    pub bought_production: bool,
    pub(in crate::sim) sold_building: bool,
    pub worklist: Vec<Production>,
    pub buildings: Vec<Building>,
    // The AI's stable advice for this city lives in `ai::AiState` (see
    // `agents/advisors/city_advice.rs`); the save writes it between
    // `buildings` and `drafts`, where it used to be a field.
    /// The turn of each citizen drafted this turn, for the draft limit.
    #[serde(default)]
    pub(in crate::sim) drafts: Vec<i32>,
    /// Citizens refusing to work after a capture, by nationality.
    #[serde(default)]
    pub(in crate::sim) resisters: Vec<(usize, i32)>,
    /// Conquests specialists beyond the original 3: `[policemen, civil_engineers]`.
    #[serde(default)]
    pub(in crate::sim) extra_specialists: [i32; 2],
    /// Turns the city still resents forced labor: every citizen sacrificed
    /// adds RULE `turnPenaltyForWhip` to this one timer (`[city+0x1c4]`).
    /// Saved as an appended campaign record.
    #[serde(default)]
    pub(in crate::sim) whip_turns: i32,
    /// Turns the city still resents the draft: RULE `draftTurnPenalty` per
    /// citizen, on one timer like forced labor's. Saved the same way.
    #[serde(default)]
    pub(in crate::sim) draft_turns: i32,
    /// Original terrain of a disease that strikes again this turn.
    #[serde(default)]
    pub(in crate::sim) disease_relapse: Option<super::DiseaseSource>,
    /// The Civil Engineers' own store (`[city+0x3b8]`): it counts towards
    /// improvements, wonders and spaceship parts only. Saved as an appended
    /// campaign record, so the positional city layout stays frozen.
    #[serde(default)]
    pub(in crate::sim) engineer_shields: i32,
    /// Culture other nations earned here while they held the city; the owner's
    /// is `history`. Saved, like the two fields below, as an appended record.
    #[serde(default)]
    pub(in crate::sim) former_culture: Vec<(usize, i32)>,
    /// Turns until the city may go over to another nation (`[city+0x58]`).
    #[serde(default)]
    pub(in crate::sim) conversion_immunity: i32,
    /// When its citizens were born and taken, by nationality.
    #[serde(default)]
    pub(in crate::sim) citizen_ages: Vec<CitizenAge>,
}

/// Citizens of a city with one history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CitizenAge {
    pub(in crate::sim) nation: usize,
    pub(in crate::sim) born: i32,
    /// The turn the city last changed hands while they were foreign to the new
    /// owner. Foreigners who joined the city themselves have none.
    pub(in crate::sim) taken: Option<i32>,
    pub(in crate::sim) count: i32,
}

impl City {
    /// Citizens unhappy while a resentment timer has `turns` left: one for every
    /// `per_citizen` turns, or part of them (`0x4c47c8`).
    pub(in crate::sim) fn resentful_citizens(turns: i32, per_citizen: i32) -> i32 {
        if turns <= 0 {
            0
        } else {
            (turns - 1) / per_citizen + 1
        }
    }

    /// This city's persistent id (the same value as the `id` field).
    pub fn city_id(&self) -> CityId {
        self.id
    }

    pub(in crate::sim) fn new(
        id: CityId,
        owner: usize,
        x: i32,
        y: i32,
        name: String,
        founded_turn: i32,
    ) -> Self {
        Self {
            id,
            owner,
            x,
            y,
            name,
            size: 1,
            specialists: [0; 3],
            worked_tiles: Vec::new(),
            was_happy: false,
            anarchy: 0,
            confused_citizens: 0,
            drafts: Vec::new(),
            resisters: Vec::new(),
            extra_specialists: [0; 2],
            whip_turns: 0,
            draft_turns: 0,
            disease_relapse: None,
            engineer_shields: 0,
            former_culture: Vec::new(),
            conversion_immunity: 0,
            citizen_ages: Vec::new(),
            history: 0,
            culture_buildings: Vec::new(),
            foreign_citizens: Vec::new(),
            airlift_used: false,
            food: 0,
            shields: 0,
            production: Production::Unit(UnitKind::Warrior),
            founded_turn,
            bought_production: false,
            sold_building: false,
            worklist: Vec::new(),
            buildings: Vec::new(),
        }
    }

    /// How many citizens work as `specialist`.
    pub fn specialist(&self, specialist: Specialist) -> i32 {
        let index = specialist.index();
        match index.checked_sub(3) {
            None => self.specialists[index],
            Some(extra) => self.extra_specialists[extra],
        }
    }

    pub(in crate::sim) fn specialist_mut(&mut self, specialist: Specialist) -> &mut i32 {
        let index = specialist.index();
        match index.checked_sub(3) {
            None => &mut self.specialists[index],
            Some(extra) => &mut self.extra_specialists[extra],
        }
    }

    /// Entertainers, the specialist every unassigned citizen defaults to.
    pub fn entertainers(&self) -> i32 {
        self.specialist(Specialist::Entertainer)
    }

    pub(in crate::sim) fn entertainers_mut(&mut self) -> &mut i32 {
        self.specialist_mut(Specialist::Entertainer)
    }

    pub(in crate::sim) fn record_culture_building(
        &mut self,
        building: Building,
        builder: usize,
        year: i32,
    ) {
        self.culture_buildings
            .retain(|record| record.building != building);
        self.culture_buildings.push(CultureBuildingAge {
            building,
            builder,
            active_since_year: year,
        });
    }

    pub(in crate::sim) fn forget_culture_building(&mut self, building: Building) {
        self.culture_buildings
            .retain(|record| record.building != building);
    }

    pub(in crate::sim) fn retain_existing_culture_buildings(&mut self) {
        let buildings = &self.buildings;
        self.culture_buildings
            .retain(|record| buildings.contains(&record.building));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CultureBuildingAge {
    pub building: Building,
    pub builder: usize,
    pub active_since_year: i32,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Player {
    pub name: String,
    #[serde(default)]
    pub civilization_id: Option<String>,
    pub gold: i32,
    pub rates: [i32; 3],
    pub government: crate::sim::Government,
    /// Freeciv national culture history, separate from the history of cities.
    #[serde(default)]
    pub history: i32,
    pub revolution_target: Option<crate::sim::Government>,
    pub revolution_turn: Option<i32>,
    #[serde(default)]
    pub mobilized: bool,
    /// The resources its cities could last draw on; `None` until first
    /// taken in, so that what an older save already had is not news.
    #[serde(default)]
    pub resources_reached: Option<Vec<crate::sim::Resource>>,
    /// Whether the advisor has warned of the treasury running dry, since
    /// it last recovered.
    #[serde(default)]
    pub treasury_warned: bool,
    /// Compatibility only. Preserve the public field and its saved value even
    /// though upkeep can now force several losses in a turn.
    #[doc(hidden)]
    #[serde(default)]
    pub upkeep_loss_turn: Option<i32>,
    /// The small wonders its cities could build at the last look; `None`
    /// until first taken in.
    #[serde(default)]
    pub small_wonders_open: Option<Vec<crate::rules::Building>>,
    /// Whether the civilization had been destroyed at the last look; `None`
    /// until first taken in, so that an older save's dead are not news.
    #[serde(default)]
    pub destroyed: Option<bool>,
    /// The rival cities heard to be building great wonders at the last
    /// look; `None` until first taken in.
    #[serde(default)]
    pub wonders_heard_of: Option<Vec<(crate::sim::CityId, crate::rules::Building)>>,
    /// The turn its Golden Age ends, while one is under way.
    #[serde(default)]
    pub golden_age_ends: Option<i32>,
    /// Whether it has had its one Golden Age.
    #[serde(default)]
    pub had_golden_age: bool,
    pub known: Vec<Tech>,
    pub researching: Tech,
    /// Compatibility only. New games leave this suspended project empty.
    #[doc(hidden)]
    pub retired_researching_saved: Option<Tech>,
    /// Turns of science the project under way has had, which Conquests limits
    /// to 4 at least and 50 at most. Holds the place of a retired field that
    /// was always 0.
    pub research_turns: i32,
    pub research_goal: Tech,
    pub future_techs: i32,
    /// A first-discovery free advance the person at this seat has yet to
    /// choose: the advance (Philosophy) whose era the choice is made in.
    /// Resolved by `Command::ChooseFreeAdvance`, or picked automatically when
    /// the next research turn comes first.
    #[serde(default)]
    pub pending_free_advance: Option<Tech>,
    pub research: i32,
    pub(in crate::sim) last_science: i32,
    /// Who decides for this seat. Read it only through the seat predicates in
    /// `sim/state/seats.rs` (AD-6).
    pub(in crate::sim) control: ControlMode,
    /// An agent seat's saved notes, opaque to the game (`agent_api`): at most
    /// `MAX_MEMORY_BYTES`. Empty for every other seat.
    pub(in crate::sim) agent_memory: Vec<u8>,
    /// What an agent seat was told of its diplomacy since its last turn
    /// ended, at most `MAX_DIPLOMATIC_NEWS`. Empty for every other seat.
    pub(in crate::sim) diplomatic_news: Vec<crate::sim::DiplomaticNews>,
    /// Saved beside the players, whose layout is frozen.
    #[serde(skip)]
    pub(in crate::sim) leadership: Leadership,
}

/// What a nation's Great Leaders and Armies have done for it.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Leadership {
    /// The turn its Age of Science ends, while one is under way.
    pub(in crate::sim) age_of_science_ends: Option<i32>,
    /// Whether it has won a battle with an Army, attacking or defending.
    pub(in crate::sim) won_with_army: bool,
    /// Where the next name comes from in its lists of military and of
    /// scientific Leaders.
    pub(in crate::sim) next_names: [usize; 2],
}

/// Who decides for a player seat (AD-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ControlMode {
    /// A person at the client decides.
    Human,
    /// The classic computer player decides.
    Ai,
    /// Nobody decides: the seat takes no turns of its own. Test fixtures use
    /// this for opponents that must stay still; real games never do.
    Inert,
    /// A registered agent decides. Appended last: bincode writes the variant
    /// index, so saves from before agents existed load unchanged.
    Agent(AgentId),
}

impl Player {
    pub fn leader_name(&self) -> String {
        self.civilization_id
            .as_deref()
            .and_then(crate::rules::civilizations::by_id)
            .map(|civilization| civilization.leader.clone())
            .unwrap_or_else(|| {
                if self.name == "Barbarians" {
                    "Chieftain".to_owned()
                } else {
                    "Rebel Council".to_owned()
                }
            })
    }
}

#[cfg(test)]
mod slot_tests {
    use super::{City, Specialist, TradeShare, output_slot};
    use crate::sim::CityId;

    /// The named slots must keep the positional layout saves and the trade
    /// split were written with: `[science, tax, luxury]`.
    #[test]
    fn trade_shares_keep_the_saved_rate_order() {
        let rates = [10, 20, 70];
        assert_eq!(rates[TradeShare::Science], 10);
        assert_eq!(rates[TradeShare::Tax], 20);
        assert_eq!(rates[TradeShare::Lux], 70);
        assert_eq!(
            TradeShare::ALL.map(output_slot::of_trade_share),
            [output_slot::SCIENCE, output_slot::GOLD, output_slot::LUXURY]
        );
        assert_eq!(
            [
                output_slot::FOOD,
                output_slot::SHIELD,
                output_slot::TRADE,
                output_slot::GOLD,
                output_slot::LUXURY,
                output_slot::SCIENCE,
            ],
            [0, 1, 2, 3, 4, 5]
        );
    }

    #[test]
    fn specialists_map_onto_the_saved_arrays() {
        let mut city = City::new(CityId::new(1), 0, 0, 0, "Test".into(), 1);
        city.specialists = [1, 2, 3];
        city.extra_specialists = [4, 5];
        assert_eq!(
            Specialist::ALL.map(|specialist| city.specialist(specialist)),
            [1, 2, 3, 4, 5]
        );
        assert_eq!(city.entertainers(), 3);
        for (index, specialist) in Specialist::ALL.into_iter().enumerate() {
            assert_eq!(specialist.index(), index);
            assert_eq!(Specialist::from_index(index), Some(specialist));
            assert_eq!(city.specialist_count(index), city.specialist(specialist));
        }
        assert_eq!(Specialist::from_index(5), None);
        assert_eq!(city.specialist_count(5), 0);
        *city.specialist_mut(Specialist::CivilEngineer) += 1;
        *city.entertainers_mut() -= 1;
        assert_eq!(
            (city.specialists, city.extra_specialists),
            ([1, 2, 2], [4, 6])
        );
        assert_eq!(
            Specialist::ALL.map(Specialist::trade_share),
            [
                Some(TradeShare::Science),
                Some(TradeShare::Tax),
                Some(TradeShare::Lux),
                None,
                None,
            ]
        );
    }
}

#[cfg(test)]
mod retired_job_tests {
    use super::*;
    use crate::sim::{Base, PillageTarget};

    /// Saves name jobs and bases by position, so the removed ones keep theirs.
    #[test]
    fn old_saves_load_the_removed_improvements_as_what_they_stood_on() {
        for (saved, job) in [
            (SavedWorkKind::Farmland, WorkKind::Irrigation),
            (SavedWorkKind::OilWell, WorkKind::Mine),
            (SavedWorkKind::OilPlatform, WorkKind::Mine),
        ] {
            assert_eq!(WorkKind::from(saved), job);
        }
        let mine: WorkKind = bincode::deserialize(&bincode::serialize(&11_u32).unwrap()).unwrap();
        assert_eq!(mine, WorkKind::Mine);
        // The old Fort, first in the saved list.
        let fort: Base = bincode::deserialize(&bincode::serialize(&0_u32).unwrap()).unwrap();
        assert_eq!(fort, Base::Fortress);
        let farm: PillageTarget =
            bincode::deserialize(&bincode::serialize(&3_u32).unwrap()).unwrap();
        assert_eq!(farm, PillageTarget::Irrigation);
    }
}
