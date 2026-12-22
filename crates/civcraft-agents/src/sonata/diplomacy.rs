//! E11: deals, answered and proposed.
//!
//! A deal's value to us, in gold:
//!
//! ```text
//! value = Σ what we get − Σ what we give − RISK · (military value of what we give to a rival
//!         with attitude < 0)
//! ```
//!
//! Gold is at face value (gold per turn for `GOLD_PER_TURN_TURNS` turns); an
//! advance at `GET_TECH_SHARE` of its research cost (nothing for one we
//! know); a map by the
//! tiles it would reveal (guessed from the rival's cities known, as we
//! cannot see what it knows); a city by E4; Right of Passage and Mutual
//! Protection by the attitude (E12) and the rival's expected aggression
//! (E14); an alliance by E13's desire for the war it joins; peace by E13.
//! Every clause the game offers is priced, so any deal can be answered.
//!
//! We accept when `value > 0` and `value ≥ DEAL_MARGIN · Σ what we give`,
//! and never hand over gold we cannot spare (the treasury beyond its
//! reserve). At each review we open the embassies we can afford (an embassy
//! shows the trade table), then propose, to each rival met in peace that we
//! do not take as hostile, that is not Furious with us and has not warned it
//! is preparing war, the best deal we can build whose value clears the same
//! margin and `MIN_PROPOSAL_GOLD`, among those the rival is expected to
//! accept: an advance swap (with gold to even it), purchase or sale, priced
//! from Sonata’s market estimate (a buyer pays up to `RIVAL_BID_SHARE` of
//! an advance's research cost, a seller asks `RIVAL_ASK_SHARE`, both read
//! with `ACCEPT_SLACK`); and, with a rival Polite or better, a world map
//! swap, Mutual Protection, Right of Passage, or an alliance against a rival
//! we are at war with. Peace is proposed by [`super::war`]. The game checks
//! the rest (embassies, advances needed, a person's cooldown), as for any
//! person.

mod policy;
use policy::Policy;

use super::Actor;
use super::constants::{
    ACCEPT_SLACK, ALLIANCE_GOLD, CITY_GOLD_PER_POINT, CONTACT_GIVE_GOLD, CONTACT_GOLD, DECLARE_AT,
    EMBARGO_GET_GOLD, EMBARGO_GIVE_GOLD, EMBASSY_GOLD, EMBASSY_RETRY_TURNS, GET_TECH_SHARE,
    GIVE_TECH_SHARE, GOLD_PER_TURN_TURNS, K_CAPITAL, K_SIZE, MAP_GIVE_TILE_GOLD, MAP_MAX_GOLD,
    MAP_NEW_SHARE, MAP_TILE_GOLD, MAP_TILES_PER_GOLD, MIN_TRADE_EXPECTATION, PASSAGE_GET_GOLD,
    PASSAGE_GIVE_GOLD, PEACE_AT, PEACE_GOLD, PROTECT_GOLD_PER_POINT, PROTECT_TRUST, RESERVE_TURNS,
    RESOURCE_GIVE_GOLD, RESOURCE_GOLD, RISK, RIVAL_ASK_SHARE, RIVAL_BID_SHARE,
    RIVAL_COMMERCIAL_ASK, RIVAL_SPEND_SHARE, RUSH_RESERVE_GOLD, SALE_MIN_SHARE,
    TERRITORY_TILES_PER_CITY, WANTED_CONSIDERED, WARNING_TURNS,
};
use super::economy::Ledger;
use super::memory::Memory;
use super::research::{Knowledge, military_ladder};
use super::rivals::{self, AGGRESSION, TRADE};
use super::war;
use civcraft_sim::agent_api::{
    Attitude, Building, CivTrait, Command, Concessions, EspionageMission, EspionageRisk, Pact,
    Resource, SeatView, Tech, TreatyMap, TreatyOffer,
};

/// Proposals made at one review, at most.
const MAX_PROPOSALS: usize = 3;

/// A deal's worth to us, in gold.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Worth {
    pub(crate) get: f64,
    pub(crate) give: f64,
    /// The military part of what we give.
    pub(crate) military: f64,
}

impl Worth {
    /// `Σ get − Σ give − RISK · military` when the rival is disliked.
    pub(crate) fn value(&self, disliked: bool) -> f64 {
        self.get - self.give - if disliked { RISK * self.military } else { 0.0 }
    }

    pub(crate) fn acceptable(&self, disliked: bool, margin: f64) -> bool {
        let value = self.value(disliked);
        value > 0.0 && value >= margin * self.give
    }

    fn add_signed(&mut self, value: f64) {
        if value >= 0.0 {
            self.get += value;
        } else {
            self.give -= value;
        }
    }
}

/// What the valuation reads once per decision.
struct Pricing<'v, 'a> {
    view: &'v SeatView<'a>,
    memory: &'v Memory,
    knowledge: Knowledge,
    military: Vec<Tech>,
    policy: Option<Policy>,
}

impl<'v, 'a> Pricing<'v, 'a> {
    fn new(view: &'v SeatView<'a>, memory: &'v Memory, rival: usize) -> Self {
        Self {
            view,
            memory,
            knowledge: Knowledge::new(view),
            military: if memory.director.enabled {
                policy::military_advances()
            } else {
                military_ladder()
            },
            policy: memory
                .director
                .enabled
                .then(|| Policy::read(view, memory, rival)),
        }
    }

    /// An advance we would receive: `GET_TECH_SHARE` of its research cost,
    /// unless we know it.
    fn tech_got(&mut self, tech: Tech) -> f64 {
        if self.knowledge.knows(tech) {
            0.0
        } else {
            let cost = f64::from(self.view.tech_cost(tech).max(0));
            GET_TECH_SHARE
                * if self.policy.is_some() {
                    policy::research_saved(self.view, self.memory, tech, cost)
                } else {
                    cost
                }
        }
    }

    /// An advance we would give: `GIVE_TECH_SHARE` of its research cost,
    /// or all of it to a rival we lead in advances (`lead`), and all of that
    /// cost military when it is on the military ladder.
    fn tech_given(&self, tech: Tech, lead: bool) -> (f64, f64) {
        let cost = advance_cost(self.view, tech);
        (
            cost * if lead { 1.0 } else { GIVE_TECH_SHARE },
            if self.military.contains(&tech) {
                cost
            } else {
                0.0
            },
        )
    }

    fn unknown_tiles(&self) -> f64 {
        let size = self.view.map_size();
        let all = f64::from(size.width.max(0)) * f64::from(size.height.max(0));
        (all - self.view.known_tiles().count() as f64).max(0.0)
    }

    fn rival_cities(&self, rival: usize) -> usize {
        self.view
            .known_cities()
            .iter()
            .filter(|city| city.owner == rival)
            .count()
    }

    /// E4 of a city, in gold.
    fn city_gold(&self, id: civcraft_sim::agent_api::CityId) -> f64 {
        let own = self.view.cities().into_iter().find(|city| city.id == id);
        let points = if let Some(city) = own {
            let capital = self
                .view
                .city_details(city.id)
                .is_some_and(|details| details.buildings.contains(&Building::PALACE));
            K_SIZE * f64::from(city.size) + if capital { K_CAPITAL } else { 0.0 }
        } else {
            self.view
                .known_cities()
                .into_iter()
                .find(|city| city.id == id)
                .map_or(K_SIZE, |city| K_SIZE * f64::from(city.size.max(1)))
        };
        points * CITY_GOLD_PER_POINT
    }

    /// The worth of one side's concessions: `receiving` when we get them.
    fn side(&mut self, side: &Concessions, rival: usize, receiving: bool, worth: &mut Worth) {
        let gold = f64::from(side.gold.max(0))
            + f64::from(side.gold_per_turn.max(0)) * f64::from(GOLD_PER_TURN_TURNS);
        let turns = f64::from(GOLD_PER_TURN_TURNS);
        if receiving {
            worth.get += gold;
            for tech in side.technologies() {
                worth.get += self.tech_got(tech);
            }
            for map in side.maps() {
                // What the rival is likely to know: its territory, or three
                // times that for its world map, and never more than we lack.
                let territory = TERRITORY_TILES_PER_CITY * self.rival_cities(rival).max(1) as f64;
                let tiles = match map {
                    TreatyMap::World => (3.0 * territory).min(self.unknown_tiles()),
                    TreatyMap::Territory => territory.min(self.unknown_tiles()),
                };
                worth.get += tiles * MAP_TILE_GOLD;
            }
            for &city in side.cities() {
                worth.get += self.city_gold(city);
            }
            for &resource in side.resources() {
                let bonus = import_interest(self.view, self.memory, resource);
                worth.get += if bonus > 0. {
                    f64::from(input_bid(self.view.cities().len())) + bonus * RESOURCE_GOLD * turns
                } else {
                    RESOURCE_GOLD * turns
                };
            }
            if side.passage() {
                worth.get += PASSAGE_GET_GOLD;
            }
            for &target in side.embargoes() {
                if rivals::attitude(self.memory, target) < 0.0 {
                    worth.get += EMBARGO_GET_GOLD;
                }
            }
            let met = self.view.rivals_met();
            for &contact in side.contacts() {
                if !met.contains(&contact) {
                    worth.get += CONTACT_GOLD;
                }
            }
            let seen = self.view.seen_units();
            for &id in side.workers() {
                worth.get += seen
                    .iter()
                    .find(|unit| unit.id == id)
                    .map_or(0.0, |unit| f64::from(unit.kind.stats().cost));
            }
        } else {
            worth.give += gold;
            // Our lead in advances keeps a rival's fear of us (a nation
            // weighs what its rivals know beyond it when it picks a war), so
            // an advance handed to a rival we lead is counted in full.
            let lead = side.technologies().next().is_some()
                && self
                    .view
                    .trade_table(rival)
                    .is_some_and(|table| table.ours.len() > table.theirs.len());
            for tech in side.technologies() {
                let (cost, military) = self.tech_given(tech, lead);
                worth.give += cost;
                worth.military += military;
            }
            let cities = self.view.cities().len() as f64;
            for map in side.maps() {
                let tiles = match map {
                    TreatyMap::World => self.view.known_tiles().count() as f64,
                    TreatyMap::Territory => self
                        .view
                        .known_tiles()
                        .filter(|(_, _, tile)| tile.owner == Some(self.view.seat()))
                        .count() as f64,
                };
                worth.give += tiles * MAP_GIVE_TILE_GOLD;
                // Where our cities stand, for an army.
                worth.military += cities * K_SIZE;
            }
            for &city in side.cities() {
                let value = self.city_gold(city);
                worth.give += value;
                worth.military += value;
            }
            worth.give += side.resources().len() as f64 * RESOURCE_GIVE_GOLD * turns;
            if side.passage() {
                worth.give += PASSAGE_GIVE_GOLD;
                // An army let in: worth its expected aggression.
                worth.military +=
                    100.0 * rivals::expected(self.view, self.memory, rival, AGGRESSION);
            }
            for &target in side.embargoes() {
                if rivals::attitude(self.memory, target) >= 0.0 {
                    worth.give += EMBARGO_GIVE_GOLD;
                }
            }
            worth.give += side.contacts().len() as f64 * CONTACT_GIVE_GOLD;
            let own = self.view.units();
            for &id in side.workers() {
                worth.give += own
                    .iter()
                    .find(|unit| unit.id == id)
                    .map_or(0.0, |unit| f64::from(unit.kind.stats().cost));
            }
        }
    }

    /// An alliance against `target`: E13's desire for that war. In a war
    /// already fought, any desire to go on is help; a new war must be
    /// wanted, half as much as a declaration of our own.
    fn alliance(&self, target: usize) -> f64 {
        let desire = war::desire(self.view, self.memory, target).total();
        let at_war = self
            .view
            .relations()
            .iter()
            .any(|relation| relation.rival == target && relation.pact == Pact::War);
        if at_war {
            // Help against a verified leader is particularly valuable.
            let support = if self.policy.is_some() && self.memory.director.rival == Some(target) {
                0.5
            } else {
                0.
            };
            (desire - PEACE_AT + support) * ALLIANCE_GOLD
        } else {
            (desire - DECLARE_AT / 2.0) * ALLIANCE_GOLD
        }
    }

    /// The whole offer's worth from our side; `None` for an offer we never
    /// take (vassalage under another, or war).
    fn offer(&mut self, rival: usize, offer: &TreatyOffer) -> Option<Worth> {
        let seat = self.view.seat();
        let mut worth = Worth::default();
        if let Some(terms) = offer.vassalage {
            // Another nation submitting to us is a gain; we submit to none.
            if terms.master == seat
                && (self.policy.is_none()
                    || policy::can_take_vassal(self.view, self.memory, rival, terms.kind))
            {
                worth.get += 10.0 * CITY_GOLD_PER_POINT * K_SIZE;
                return Some(worth);
            }
            return None;
        }
        let ours = usize::from(seat > rival);
        let (give, get) = (&offer.terms[ours], &offer.terms[1 - ours]);
        if let Some(policy) = self.policy {
            if !policy.permits(&self.memory.director, give, get, &self.military)
                || (give.gold_per_turn > 0 && !policy::sustainable(self.view, give.gold_per_turn))
                || (offer.pact == Some(Pact::Peace) && war::allied_against(self.view, rival))
                || give.alliances().len() > 1
                || give
                    .alliances()
                    .iter()
                    .any(|&target| !war::may_join(self.view, self.memory, target))
            {
                return None;
            }
            // Refuse to break our own trade commitments via embargo.
            for &target in give.embargoes() {
                if self.view.deals().iter().any(|d| d.with == target) {
                    return None;
                }
                if get.embargoes().contains(&target) && self.memory.director.rival == Some(target) {
                    worth.get += 0.5 * ALLIANCE_GOLD;
                }
            }
        }
        self.side(get, rival, true, &mut worth);
        self.side(give, rival, false, &mut worth);
        // Clauses written on both sides count once.
        if give.protection() && get.protection() {
            let attitude = rivals::attitude(self.memory, rival);
            worth.add_signed((attitude - PROTECT_TRUST) * PROTECT_GOLD_PER_POINT);
        }
        for &target in give.alliances() {
            if get.alliances().contains(&target) {
                worth.add_signed(self.alliance(target));
            }
        }
        match offer.pact {
            Some(Pact::War) => return None,
            Some(Pact::Peace) => {
                let at_war = self
                    .view
                    .relations()
                    .iter()
                    .any(|relation| relation.rival == rival && relation.pact == Pact::War);
                if at_war {
                    let desire = war::desire(self.view, self.memory, rival).total();
                    worth.add_signed(-desire * PEACE_GOLD);
                }
            }
            None => {}
        }
        Some(worth)
    }
}

/// An advance's research cost to us. The view prices only advances we lack
/// (one we know costs nothing more), so a known one is priced from its
/// catalog cost at the rate the advances open to research show.
pub(crate) fn advance_cost(view: &SeatView<'_>, tech: Tech) -> f64 {
    let cost = view.tech_cost(tech);
    if cost > 0 {
        return f64::from(cost);
    }
    let base = f64::from(tech.cost().unwrap_or(0).max(0));
    let rates: Vec<f64> = view
        .research_choices()
        .into_iter()
        .filter_map(|choice| {
            let now = view.tech_cost(choice);
            let catalog = choice.cost()?;
            (now > 0 && catalog > 0).then(|| f64::from(now) / f64::from(catalog))
        })
        .collect();
    let scale = if rates.is_empty() {
        1.0
    } else {
        rates.iter().sum::<f64>() / rates.len() as f64
    };
    base * scale
}

/// The answer to a deal `from` offers.
pub(crate) fn answer_deal(
    view: &SeatView<'_>,
    memory: &Memory,
    from: usize,
    offer: &TreatyOffer,
) -> Command {
    if acceptable(view, memory, from, offer) {
        Command::AcceptOffer(from, offer.clone())
    } else {
        Command::DeclineOffer(from)
    }
}

pub(crate) fn acceptable(
    view: &SeatView<'_>,
    memory: &Memory,
    from: usize,
    offer: &TreatyOffer,
) -> bool {
    let disliked = rivals::attitude(memory, from) < 0.0;
    // Never more gold at once than the treasury can spare.
    let ours = usize::from(view.seat() > from);
    let gold = offer.terms[ours].gold;
    if gold > 0 && gold > spendable(view, memory) {
        return false;
    }
    Pricing::new(view, memory, from)
        .offer(from, offer)
        .is_some_and(|worth| worth.acceptable(disliked, memory.profile.diplomacy.deal_margin))
}

/// The attitude buckets in order, Furious lowest.
pub(crate) fn attitude_rank(attitude: Attitude) -> u8 {
    match attitude {
        Attitude::Furious => 0,
        Attitude::Annoyed => 1,
        Attitude::Cautious => 2,
        Attitude::Polite => 3,
        Attitude::Gracious => 4,
    }
}

/// Whether `rival` warned it is preparing war on us within `WARNING_TURNS`.
pub(crate) fn warned(memory: &Memory, rival: usize, turn: u32) -> bool {
    memory
        .clock(rival)
        .is_some_and(|clock| clock.warned_turn != 0 && turn < clock.warned_turn + WARNING_TURNS)
}

/// What the nations met know of our advances: for each rival, the advances
/// of ours it lacks (its trade table), and how many nations we know of.
struct Market {
    lacking: Vec<(usize, Vec<Tech>)>,
    nations: usize,
}

impl Market {
    fn new(view: &SeatView<'_>) -> Self {
        let met = view.rivals_met();
        let lacking = met
            .iter()
            .filter_map(|&rival| view.trade_table(rival).map(|table| (rival, table.ours)))
            .collect();
        Self {
            lacking,
            nations: met.len() + 1,
        }
    }

    /// What `rival` is expected to pay for an advance of ours it lacks: the
    /// published market rule's `RIVAL_BID_SHARE` of what it would cost the
    /// rival to research. As on our own science screen, that cost falls
    /// with each nation it has met that knows the advance
    /// (`contact_factor`): we count us and
    /// every other nation we know whose trade table lacks it, and only the
    /// nations we have met, so the estimate errs low.
    fn rival_bid(&self, view: &SeatView<'_>, rival: usize, tech: Tech) -> f64 {
        let knowers = 1 + self
            .lacking
            .iter()
            .filter(|(other, lacking)| *other != rival && !lacking.contains(&tech))
            .count();
        RIVAL_BID_SHARE * advance_cost(view, tech) * contact_factor(knowers, self.nations)
    }
}

/// Civ III's research cost factor for an advance `knowers` of `nations`
/// met know: one share less for each, of 7/4 of the nations rounded down.
fn contact_factor(knowers: usize, nations: usize) -> f64 {
    let shares = 7 * nations.max(1) / 4;
    1.0 - knowers.min(shares) as f64 / shares as f64
}

/// What `rival` is expected to ask for one of its advances: the seller's
/// `RIVAL_ASK_SHARE`, more for a Commercial seller.
fn rival_ask(view: &SeatView<'_>, rival: usize, tech: Tech) -> f64 {
    let commercial = view
        .civilization(rival)
        .is_some_and(|civ| civ.traits.contains(&CivTrait::Commercial));
    let share = RIVAL_ASK_SHARE
        + if commercial {
            RIVAL_COMMERCIAL_ASK
        } else {
            0.0
        };
    share * advance_cost(view, tech)
}

/// Gold we may hand over at once: the treasury beyond `RESERVE_TURNS` of
/// upkeep and `RUSH_RESERVE_GOLD`.
pub(super) fn spendable(view: &SeatView<'_>, memory: &Memory) -> i32 {
    let ledger = Ledger::new(view);
    let reserve = RESERVE_TURNS * ledger.upkeep(memory.economy.gold_residual) + RUSH_RESERVE_GOLD;
    let keep = reserve
        .max(super::strategy::revolution_fund(view, memory))
        .saturating_add(super::economy::research_commitment(view, memory));
    let keep = if memory.director.enabled {
        keep.max(memory.director.reserve)
    } else {
        keep
    };
    (view.treasury() - keep).max(0)
}

/// Builds an offer from our side's and the rival's concessions.
fn offer_of(seat: usize, rival: usize, ours: Concessions, theirs: Concessions) -> TreatyOffer {
    let mut offer = TreatyOffer::default();
    let mine = usize::from(seat > rival);
    offer.terms[mine] = ours;
    offer.terms[1 - mine] = theirs;
    offer
}

/// One upfront payment for a temporary import. Budget one military
/// use per three cities, bounded even in very large empires.
fn input_bid(cities: usize) -> i32 {
    20 * (1 + cities.min(15) as i32 / 3)
}

/// Consult the same revealed needs as the worker and settlement plans.
/// A temporary import for a signature unit needs a near-term use.
fn import_interest(view: &SeatView<'_>, memory: &Memory, resource: Resource) -> f64 {
    let d = &memory.director;
    if d.enabled && super::resources::missing_for(view, memory).contains(&resource) {
        let immediate = d.signature.is_some_and(|k| {
            !d.obsolete
                && view.unit_inputs(k).contains(&resource)
                && k.required_tech()
                    .is_none_or(|t| view.knows_advance(t) || memory.research_goal == Some(t))
        });
        let space = memory.victory.goal == super::victory::Goal::Space
            && matches!(
                resource,
                Resource::Aluminum | Resource::Rubber | Resource::Uranium
            );
        if immediate || space {
            return 1.3;
        }
    }
    if super::resources::needed(view, resource) {
        1.
    } else {
        0.
    }
}

/// The candidate deals for `rival`, each with what it is (for traces).
fn candidates(
    pricing: &Pricing<'_, '_>,
    rival: usize,
    spare: i32,
    withheld: &mut usize,
) -> Vec<(&'static str, TreatyOffer)> {
    let (view, memory) = (pricing.view, pricing.memory);
    let seat = view.seat();
    let mut out = Vec::new();
    let knowledge = Knowledge::new(view);
    let attitude = rivals::attitude(memory, rival);
    let trade = rivals::expected(view, memory, rival, TRADE);
    let relations = view.relations();
    let Some(relation) = relations.iter().find(|relation| relation.rival == rival) else {
        return out;
    };
    let embassy = relation.our_embassy || relation.their_embassy;
    let default = Concessions::default;
    let friendly = attitude_rank(relation.attitude) >= attitude_rank(Attitude::Polite);
    // Advances, with the trade table an embassy shows, priced so the rival
    // is expected to accept (its bid and ask, with `ACCEPT_SLACK`).
    if trade >= MIN_TRADE_EXPECTATION
        && let Some(table) = view.trade_table(rival)
    {
        let bid = input_bid(view.cities().len());
        if bid <= spare {
            for resource in view.resource_imports(rival) {
                if import_interest(view, memory, resource) > 0. {
                    out.push((
                        "strategic_import",
                        offer_of(
                            seat,
                            rival,
                            default().set_gold(bid),
                            default().add_resource(resource),
                        ),
                    ));
                }
            }
        }
        let cost = |tech: Tech| advance_cost(view, tech);
        let order = |tech: Tech| (cost(tech).round() as i64, std::cmp::Reverse(tech.0));
        let disliked = attitude < 0.0;
        let military = &pricing.military;
        let market = Market::new(view);
        // A military advance changes hands only with a friend: we give none
        // to a rival we dislike or that is not friendly, and a nation that
        // is not friendly does not sell one.
        let ours: Vec<Tech> = table
            .ours
            .iter()
            .copied()
            .filter(|&tech| {
                let allowed = pricing.policy.is_none_or(|p| p.can_sell(tech, military));
                *withheld += usize::from(!allowed);
                allowed
            })
            .filter(|tech| !(military.contains(tech) && (disliked || !friendly)))
            .collect();
        let mut wanted: Vec<Tech> = table
            .theirs
            .iter()
            .copied()
            .filter(|&tech| !knowledge.knows(tech))
            .filter(|tech| friendly || !military.contains(tech))
            .collect();
        if pricing.policy.is_some() {
            wanted.sort_by_cached_key(|&tech| {
                std::cmp::Reverse((
                    policy::research_saved(view, memory, tech, cost(tech)).round() as i64,
                    std::cmp::Reverse(tech.0),
                ))
            });
        } else {
            wanted.sort_by_key(|&tech| std::cmp::Reverse(order(tech)));
        }
        wanted.truncate(WANTED_CONSIDERED);
        for wanted in wanted {
            let ask = rival_ask(view, rival, wanted) * (1.0 + ACCEPT_SLACK);
            // A swap: the cheapest of ours the rival values at its ask, or
            // else our dearest with gold to make up the difference.
            let even = ours
                .iter()
                .copied()
                .filter(|&tech| market.rival_bid(view, rival, tech) >= ask)
                .min_by_key(|&tech| order(tech));
            if let Some(swap) = even {
                out.push((
                    "advance_swap",
                    offer_of(
                        seat,
                        rival,
                        default().add_technology(swap),
                        default().add_technology(wanted),
                    ),
                ));
            } else if let Some(swap) = ours.iter().copied().max_by_key(|&tech| order(tech)) {
                let gold = (ask - market.rival_bid(view, rival, swap)).ceil() as i32;
                if gold > 0 && gold <= spare {
                    out.push((
                        "advance_swap_gold",
                        offer_of(
                            seat,
                            rival,
                            default().add_technology(swap).set_gold(gold),
                            default().add_technology(wanted),
                        ),
                    ));
                }
            }
            // A purchase at the rival's ask.
            let price = ask.ceil() as i32;
            if price > 0 && price <= spare {
                out.push((
                    "advance_purchase",
                    offer_of(
                        seat,
                        rival,
                        default().set_gold(price),
                        default().add_technology(wanted),
                    ),
                ));
            }
        }
        // Our world map for the dearest advance wanted, when the tiles it
        // would show the rival (`MAP_NEW_SHARE` of ours: we cannot see what
        // it knows) are worth its ask at the published rate.
        let known = view.known_tiles().count() as f64;
        let map_bid = (known * MAP_NEW_SHARE / MAP_TILES_PER_GOLD).min(MAP_MAX_GOLD);
        if let Some(&wanted) = table
            .theirs
            .iter()
            .filter(|&&tech| !knowledge.knows(tech))
            .filter(|tech| friendly || !military.contains(tech))
            .filter(|&&tech| map_bid >= rival_ask(view, rival, tech) * (1.0 + ACCEPT_SLACK))
            .max_by_key(|&&tech| order(tech))
        {
            out.push((
                "map_for_advance",
                offer_of(
                    seat,
                    rival,
                    default().set_map(Some(TreatyMap::World)),
                    default().add_technology(wanted),
                ),
            ));
        }
        // A sale, for what the rival is expected to pay and can spare, only
        // to a rival we do not lead in advances (one we lead would gain on
        // us for gold).
        let budget = if table.ours.len() > table.theirs.len() {
            0.0
        } else {
            f64::from(table.gold.max(0)) * RIVAL_SPEND_SHARE
        };
        let sale = ours
            .iter()
            .copied()
            .map(|tech| {
                let price =
                    (market.rival_bid(view, rival, tech) / (1.0 + ACCEPT_SLACK)).min(budget);
                (tech, price.floor() as i32)
            })
            .filter(|&(tech, price)| {
                f64::from(price)
                    >= (SALE_MIN_SHARE * cost(tech)).max(memory.profile.diplomacy.min_proposal_gold)
            })
            .max_by_key(|&(tech, price)| (price, std::cmp::Reverse(tech.0)));
        if let Some((sale, price)) = sale {
            out.push((
                "advance_sale",
                offer_of(
                    seat,
                    rival,
                    default().add_technology(sale),
                    default().set_gold(price),
                ),
            ));
        }
    }
    // With an identified runaway, start with a peaceful embargo or
    // enlist a partner in an existing war. A pact reported as War may
    // actually mean no contact, so require a confirmed peace between them.
    let leader = memory.director.rival;
    if let Some(policy) = pricing.policy
        && !policy.risky()
        && embassy
        && attitude >= 0.
        && let Some(target) = leader
        && view.pact_between(rival, target) == Some(Pact::Peace)
        && let Some(enemy) = relations.iter().find(|r| r.rival == target)
        && !enemy.allied
        && enemy.master.is_none()
    {
        let deals = view.deals();
        if enemy.pact == Pact::War
            && knowledge.knows(Tech::WRITING)
            && !deals
                .iter()
                .any(|d| d.with == rival && d.alliance_against.contains(&target))
        {
            out.push((
                "alliance",
                TreatyOffer::default().with_mutual_alliance(target),
            ));
        } else if enemy.pact == Pact::Peace
            && knowledge.knows(Tech::NATIONALISM)
            && !deals
                .iter()
                .any(|d| d.with == target || (d.with == rival && d.embargo.0.contains(&target)))
        {
            out.push((
                "containment",
                TreatyOffer::default().with_mutual_embargo(target),
            ));
        }
    }
    // The rest only with a friend: a nation that is not at least Polite
    // gives away no map, passage, protection or alliance.
    if !friendly {
        return out;
    }
    // World maps exchanged.
    out.push((
        "map_swap",
        offer_of(
            seat,
            rival,
            default().set_map(Some(TreatyMap::World)),
            default().set_map(Some(TreatyMap::World)),
        ),
    ));
    if embassy {
        // Mutual Right of Passage with a friend.
        let passage = if memory.director.enabled {
            Tech::MAP_MAKING
        } else {
            Tech::WRITING
        };
        if attitude >= memory.profile.diplomacy.ally_trust && knowledge.knows(passage) {
            out.push((
                "passage",
                offer_of(
                    seat,
                    rival,
                    default().set_passage(true),
                    default().set_passage(true),
                ),
            ));
        }
        // Mutual Protection with a trusted friend.
        if attitude > PROTECT_TRUST && knowledge.knows(Tech::NATIONALISM) {
            out.push((
                "mutual_protection",
                TreatyOffer::default().with_mutual_protection(),
            ));
        }
        // An alliance against an enemy of ours it is not allied with.
        if attitude >= memory.profile.diplomacy.ally_trust && knowledge.knows(Tech::WRITING) {
            for enemy in relations
                .iter()
                .filter(|other| other.pact == Pact::War && other.rival != rival)
                .filter(|other| {
                    pricing.policy.is_none()
                        || (Some(other.rival) != leader
                            && view.pact_between(rival, other.rival) == Some(Pact::Peace)
                            && !view.deals().iter().any(|d| {
                                d.with == rival && d.alliance_against.contains(&other.rival)
                            }))
                })
            {
                out.push((
                    "alliance",
                    TreatyOffer::default().with_mutual_alliance(enemy.rival),
                ));
            }
        }
    }
    out
}

/// At a review: an embassy with each rival met in peace we have none with,
/// while the treasury can spare `EMBASSY_GOLD` (the espionage panel's
/// mission, open once we know Writing), a failed try repeated only after
/// `EMBASSY_RETRY_TURNS`.
fn open_embassies(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let view = actor.view();
    if !Knowledge::new(&view).knows(Tech::WRITING) {
        return;
    }
    let turn = view.turn();
    let rivals: Vec<usize> = view
        .relations()
        .iter()
        .filter(|relation| relation.pact == Pact::Peace && !relation.our_embassy)
        .map(|relation| relation.rival)
        .filter(|&rival| {
            memory.clock(rival).is_none_or(|clock| {
                clock.embassy_turn == 0 || turn >= clock.embassy_turn + EMBASSY_RETRY_TURNS
            })
        })
        .collect();
    for rival in rivals {
        if spendable(&actor.view(), memory) < EMBASSY_GOLD {
            break;
        }
        let opened = actor.apply(Command::Espionage(
            rival,
            EspionageMission::EstablishEmbassy,
            None,
            EspionageRisk::Immediate,
        ));
        actor
            .turn
            .trace("embassy", &format!("with {rival}, opened {opened}"));
        if let Some(clock) = memory.clock_mut(rival) {
            clock.embassy_turn = turn.max(1);
        }
    }
}

/// At a review: one proposal to each of at most `MAX_PROPOSALS` rivals met
/// in peace, the best deal for us that clears E11's margin, rivals expected
/// to trade most first.
pub(crate) fn propose(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    open_embassies(actor, memory);
    let view = actor.view();
    let turn = view.turn();
    let spare = spendable(&view, memory);
    // Why each rival is or is not asked, for the harness.
    let mut notes: Vec<String> = Vec::new();
    let mut rivals: Vec<(f64, usize)> = Vec::new();
    for relation in view.relations() {
        let rival = relation.rival;
        // A furious nation, or one preparing war on us, refuses every
        // exchange; asking only adds refusals.
        let skip = if relation.pact != Pact::Peace || relation.master == Some(view.seat()) {
            "not_at_peace"
        } else if relation.attitude == Attitude::Furious {
            "furious"
        } else if warned(memory, rival, turn) {
            "warned"
        } else if rivals::attitude(memory, rival) < memory.profile.diplomacy.hostile_at {
            "hostile"
        } else if !war::may_ask(memory, rival, turn) {
            "cooldown"
        } else if !view.may_approach(rival) {
            "silent"
        } else {
            rivals.push((rivals::expected(&view, memory, rival, TRADE), rival));
            continue;
        };
        notes.push(format!("{rival} {skip}"));
    }
    let preferences = super::civilization::Strategy::read(&view);
    let mut chosen = Vec::new();
    let mut considered = 0;
    let mut blocked = 0;
    let mut withheld = 0;
    let mut rejected = 0;
    let mut below = 0;
    for &(_, rival) in &rivals {
        let disliked = rivals::attitude(memory, rival) < 0.0;
        let mut pricing = Pricing::new(&view, memory, rival);
        let permitted = view.world_map_available(rival);
        let ranked: Vec<_> = candidates(&pricing, rival, spare, &mut withheld)
            .into_iter()
            .filter_map(|(kind, offer)| {
                considered += 1;
                if !clause_allowed(&offer, permitted) {
                    blocked += 1;
                    return None;
                }
                let Some(worth) = pricing.offer(rival, &offer) else {
                    rejected += 1;
                    return None;
                };
                let value = worth.value(disliked);
                if !worth.acceptable(disliked, memory.profile.diplomacy.deal_margin)
                    || value < memory.profile.diplomacy.min_proposal_gold
                {
                    below += 1;
                    return None;
                }
                // Break close calls only among already acceptable offers.
                let priority =
                    preference(preferences, kind) * policy::alignment(&memory.director, kind);
                Some((kind, offer, value * priority))
            })
            .collect();
        if !ranked.is_empty() {
            chosen.push((rival, ranked));
        } else {
            let table = if view.trade_table(rival).is_some() {
                "no_deal"
            } else {
                "no_deal_no_embassy"
            };
            notes.push(format!("{rival} {table}"));
        }
    }
    if memory.director.enabled {
        // Compare the best funded option across partners before spending
        // the three proposal slots, preserving seat order on equal value.
        let top = |offers: &[RankedOffer]| offers.iter().map(|o| o.2).fold(0., f64::max);
        chosen.sort_by(|(_, a), (_, b)| top(b).total_cmp(&top(a)));
        actor.turn.trace(
            "director_trade",
            &format!(
                "reserve={} spendable={spare} withheld={withheld} candidates={} partners={}",
                memory.director.reserve,
                considered,
                chosen.len()
            ),
        );
    }
    if !notes.is_empty() {
        actor
            .turn
            .trace("deal_none", &format!("spare {spare}: {}", notes.join(", ")));
    }
    let mut sent = 0;
    let mut executed = 0;
    let mut stale = 0;
    for (rival, ranked) in chosen {
        if sent == MAX_PROPOSALS {
            break;
        }
        // Earlier exchanges may have changed our treasury, technology
        // or strategic needs. Keep lower-ranked alternatives available.
        let view = actor.view();
        let mine = usize::from(view.seat() > rival);
        let later = view.answers_later(rival);
        let permitted = view.world_map_available(rival);
        let table = (sent > 0).then(|| view.trade_table(rival)).flatten();
        let Some((kind, offer, value)) = best_current(ranked, permitted, &mut stale, |kind, o| {
            let give = &o.terms[mine];
            let take = &o.terms[1 - mine];
            if give.gold > view.treasury()
                || (memory.director.enabled
                    && give.gold > 0
                    && give.gold > spendable(&view, memory))
                || (sent > 0
                    && (give.technologies().next().is_some()
                        || take.technologies().next().is_some())
                    && !table.as_ref().is_some_and(|t| {
                        give.technologies().all(|k| t.ours.contains(&k))
                            && take.technologies().all(|k| t.theirs.contains(&k))
                    }))
            {
                return false;
            }
            kind != "strategic_import"
                || (give.gold <= spendable(&view, memory)
                    && take
                        .resources()
                        .first()
                        .is_some_and(|&r| import_interest(&view, memory, r) > 0.))
        }) else {
            continue;
        };
        let value =
            value / (preference(preferences, kind) * policy::alignment(&memory.director, kind));
        if kind == "strategic_import" {
            let resource = offer.terms[1 - mine].resources()[0];
            let price = offer.terms[mine].gold;
            actor.turn.trace(
                "resource_bid",
                &format!("rival={rival} resource={resource:?} gold={price}"),
            );
        }
        sent += 1;
        let accepted = actor.apply(Command::ProposeTreaty(rival, offer));
        if later {
            actor.turn.trace(
                "deal_proposed",
                &format!("{kind} to person {rival}, worth {value:.0}, waiting {accepted}"),
            );
            if accepted {
                war::note_waiting(memory, rival, turn);
            }
            continue;
        }
        executed += usize::from(accepted);
        actor.turn.trace(
            "deal_proposed",
            &format!("{kind} to {rival}, worth {value:.0}, accepted {accepted}"),
        );
        if accepted {
            actor
                .turn
                .trace("deal_accepted", &format!("{kind} with {rival}"));
        }
        war::note_asked(memory, rival, turn, accepted);
    }
    actor.turn.trace("offer_review",&format!("considered={considered} map_blocked={blocked} unpriced={rejected} below_margin={below} stale={stale} submitted={sent} executed={executed}"));
}

fn preference(preferences: super::civilization::Strategy, kind: &str) -> f64 {
    match kind {
        "advance_swap" | "advance_swap_gold" | "advance_purchase" if preferences.scientific => 1.08,
        "advance_sale" if preferences.commercial => 1.08,
        "map_swap" if preferences.expansionist || preferences.seafaring => 1.08,
        _ => 1.0,
    }
}

fn clause_allowed(offer: &TreatyOffer, maps: bool) -> bool {
    maps || !offer
        .terms
        .iter()
        .any(|terms| terms.maps().next().is_some())
}

type RankedOffer = (&'static str, TreatyOffer, f64);

fn best_current(
    ranked: Vec<RankedOffer>,
    maps: bool,
    stale: &mut usize,
    valid: impl Fn(&str, &TreatyOffer) -> bool,
) -> Option<RankedOffer> {
    ranked
        .into_iter()
        .filter(|(kind, o, _)| {
            let ok = clause_allowed(o, maps) && valid(kind, o);
            if !ok {
                *stale += 1;
            }
            ok
        })
        .max_by(|a, b| a.2.total_cmp(&b.2))
}

#[cfg(test)]
mod map_tests {
    #[test]
    fn refused_offer_starts_cooldown() {
        let mut memory = Memory::default();
        assert!(war::may_ask(&memory, 1, 30));
        war::note_asked(&mut memory, 1, 30, false);
        assert!(!war::may_ask(&memory, 1, 30));
    }
    use super::*;
    #[test]
    fn either_map_direction_is_filtered_without_losing_fallback() {
        let plain = Concessions::default();
        let map = plain.clone().set_map(Some(TreatyMap::World));
        for (a, b) in [
            (map.clone(), plain.clone()),
            (plain.clone(), map.clone()),
            (map.clone(), map),
        ] {
            let offer = offer_of(0, 1, a, b);
            assert!(clause_allowed(&offer, true));
            let fallback = offer_of(
                0,
                1,
                plain.clone().add_technology(Tech::WRITING),
                plain.clone().add_technology(Tech::NATIONALISM),
            );
            let choices = vec![("map", offer, 10.), ("advance_swap", fallback.clone(), 5.)];
            let mut stale = 0;
            let best = best_current(choices, false, &mut stale, |_, _| true).unwrap();
            assert_eq!(best.1, fallback);
            assert_eq!(stale, 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::constants::DEAL_MARGIN;
    use super::*;

    #[test]
    fn an_advance_known_more_widely_is_bid_lower() {
        // Two nations, the advance known to us alone: one of 7 * 2 / 4 = 3
        // shares, rounded down, so 2/3 is left.
        assert!((contact_factor(1, 2) - 0.666_666).abs() < 1e-5);
        assert!(contact_factor(3, 4) < contact_factor(1, 4));
        assert!(contact_factor(9, 2) >= 0.0);
    }

    #[test]
    fn a_war_warning_holds_for_its_turns() {
        let mut memory = Memory::default();
        assert!(!warned(&memory, 2, 10));
        memory.clock_mut(2).unwrap().warned_turn = 10;
        assert!(warned(&memory, 2, 10));
        assert!(warned(&memory, 2, 10 + WARNING_TURNS - 1));
        assert!(!warned(&memory, 2, 10 + WARNING_TURNS));
        assert!(!warned(&memory, 3, 10));
    }

    #[test]
    fn a_deal_must_clear_the_margin() {
        let fair = Worth {
            get: 110.0,
            give: 100.0,
            military: 0.0,
        };
        assert!(fair.acceptable(false, DEAL_MARGIN));
        let thin = Worth { get: 109.0, ..fair };
        assert!(!thin.acceptable(false, DEAL_MARGIN));
        // Something for nothing, and nothing for nothing.
        assert!(
            Worth {
                get: 1.0,
                ..Worth::default()
            }
            .acceptable(false, DEAL_MARGIN)
        );
        assert!(!Worth::default().acceptable(false, DEAL_MARGIN));
    }

    #[test]
    fn military_value_given_to_a_disliked_rival_costs_extra() {
        let worth = Worth {
            get: 150.0,
            give: 100.0,
            military: 100.0,
        };
        assert!(worth.acceptable(false, DEAL_MARGIN));
        assert!(!worth.acceptable(true, DEAL_MARGIN));
        assert!((worth.value(true) - 0.0).abs() < 1e-12);
    }

    #[test]
    fn signed_values_land_on_the_right_side() {
        let mut worth = Worth::default();
        worth.add_signed(30.0);
        worth.add_signed(-20.0);
        assert_eq!((worth.get, worth.give), (30.0, 20.0));
    }

    #[test]
    fn offers_put_our_terms_on_our_side() {
        let ours = Concessions::default().set_gold(5);
        let offer = offer_of(2, 1, ours.clone(), Concessions::default());
        assert_eq!(offer.terms[1], ours);
        let offer = offer_of(1, 2, ours.clone(), Concessions::default());
        assert_eq!(offer.terms[0], ours);
    }
}
