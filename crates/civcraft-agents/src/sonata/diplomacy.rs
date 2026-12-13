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
//! advance at its research cost (nothing for one we know); a map by the
//! tiles it would reveal (guessed from the rival's cities known, as we
//! cannot see what it knows); a city by E4; Right of Passage and Mutual
//! Protection by the attitude (E12) and the rival's expected aggression
//! (E14); an alliance by E13's desire for the war it joins; peace by E13.
//! Every clause the game offers is priced, so any deal can be answered.
//!
//! We accept when `value > 0` and `value ≥ DEAL_MARGIN · Σ what we give`.
//! At each review we propose, to each rival met in peace that we do not
//! take as hostile, the best deal we can build whose value clears the same
//! margin and `MIN_PROPOSAL_GOLD`: an advance swap, purchase or sale (with
//! an embassy, which shows the trade table), a world map swap, Mutual
//! Protection, Right of Passage, or an alliance against a rival we are at
//! war with. Peace is proposed by [`super::war`]. The game checks the rest
//! (embassies, advances needed, a person's cooldown), as for any person.

use super::Actor;
use super::constants::{
    ALLIANCE_GOLD, ALLY_TRUST, CITY_GOLD_PER_POINT, CONTACT_GIVE_GOLD, CONTACT_GOLD, DEAL_MARGIN,
    DECLARE_AT, EMBARGO_GET_GOLD, EMBARGO_GIVE_GOLD, GIVE_TECH_SHARE, GOLD_PER_TURN_TURNS,
    HOSTILE_AT, K_CAPITAL, K_SIZE, MAP_GIVE_TILE_GOLD, MAP_TILE_GOLD, MIN_PROPOSAL_GOLD,
    MIN_TRADE_EXPECTATION, PASSAGE_GET_GOLD, PASSAGE_GIVE_GOLD, PEACE_AT, PEACE_GOLD,
    PROTECT_GOLD_PER_POINT, PROTECT_TRUST, RESERVE_TURNS, RESOURCE_GIVE_GOLD, RESOURCE_GOLD, RISK,
    RUSH_RESERVE_GOLD, TERRITORY_TILES_PER_CITY,
};
use super::economy::Ledger;
use super::memory::Memory;
use super::research::{Knowledge, military_ladder};
use super::rivals::{self, AGGRESSION, TRADE};
use super::war;
use civcraft_sim::agent_api::{
    Building, Command, Concessions, Pact, SeatView, Tech, TreatyMap, TreatyOffer,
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

    pub(crate) fn acceptable(&self, disliked: bool) -> bool {
        let value = self.value(disliked);
        value > 0.0 && value >= DEAL_MARGIN * self.give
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
}

impl<'v, 'a> Pricing<'v, 'a> {
    fn new(view: &'v SeatView<'a>, memory: &'v Memory) -> Self {
        Self {
            view,
            memory,
            knowledge: Knowledge::new(view),
            military: military_ladder(),
        }
    }

    /// An advance we would receive: its research cost, unless we know it.
    fn tech_got(&mut self, tech: Tech) -> f64 {
        if self.knowledge.knows(tech) {
            0.0
        } else {
            f64::from(self.view.tech_cost(tech).max(0))
        }
    }

    /// An advance we would give: `GIVE_TECH_SHARE` of its research cost,
    /// and all of that cost military when it is on the military ladder.
    fn tech_given(&self, tech: Tech) -> (f64, f64) {
        let cost = advance_cost(self.view, tech);
        (
            cost * GIVE_TECH_SHARE,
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
            worth.get += side.resources().len() as f64 * RESOURCE_GOLD * turns;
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
            for tech in side.technologies() {
                let (cost, military) = self.tech_given(tech);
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
            (desire - PEACE_AT) * ALLIANCE_GOLD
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
            if terms.master == seat {
                worth.get += 10.0 * CITY_GOLD_PER_POINT * K_SIZE;
                return Some(worth);
            }
            return None;
        }
        let ours = usize::from(seat > rival);
        let (give, get) = (&offer.terms[ours], &offer.terms[1 - ours]);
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
    Pricing::new(view, memory)
        .offer(from, offer)
        .is_some_and(|worth| worth.acceptable(disliked))
}

/// Gold we may hand over at once: the treasury beyond `RESERVE_TURNS` of
/// upkeep and `RUSH_RESERVE_GOLD`.
fn spendable(view: &SeatView<'_>, memory: &Memory) -> i32 {
    let ledger = Ledger::new(view);
    let reserve = RESERVE_TURNS * ledger.upkeep(memory.economy.gold_residual) + RUSH_RESERVE_GOLD;
    (view.treasury() - reserve).max(0)
}

/// Builds an offer from our side's and the rival's concessions.
fn offer_of(seat: usize, rival: usize, ours: Concessions, theirs: Concessions) -> TreatyOffer {
    let mut offer = TreatyOffer::default();
    let mine = usize::from(seat > rival);
    offer.terms[mine] = ours;
    offer.terms[1 - mine] = theirs;
    offer
}

/// The candidate deals for `rival`, each with what it is (for traces).
fn candidates(
    view: &SeatView<'_>,
    memory: &Memory,
    rival: usize,
    spare: i32,
) -> Vec<(&'static str, TreatyOffer)> {
    let seat = view.seat();
    let mut out = Vec::new();
    let mut knowledge = Knowledge::new(view);
    let attitude = rivals::attitude(memory, rival);
    let trade = rivals::expected(view, memory, rival, TRADE);
    let relations = view.relations();
    let Some(relation) = relations.iter().find(|relation| relation.rival == rival) else {
        return out;
    };
    let embassy = relation.our_embassy || relation.their_embassy;
    let default = Concessions::default;
    // Advances, with the trade table an embassy shows.
    if trade >= MIN_TRADE_EXPECTATION
        && let Some(table) = view.trade_table(rival)
    {
        let cost = |tech: Tech| advance_cost(view, tech).round() as i32;
        let disliked = attitude < 0.0;
        let military = military_ladder();
        let ours: Vec<Tech> = table
            .ours
            .iter()
            .copied()
            .filter(|tech| !(disliked && military.contains(tech)))
            .collect();
        // The dearest advance we lack.
        let wanted = table
            .theirs
            .iter()
            .copied()
            .filter(|&tech| !knowledge.knows(tech))
            .max_by_key(|&tech| (cost(tech), std::cmp::Reverse(tech.0)));
        if let Some(wanted) = wanted {
            let worth = f64::from(cost(wanted));
            // A swap: the dearest of ours that still leaves our margin.
            let limit = worth / (1.0 + DEAL_MARGIN);
            let swap = ours
                .iter()
                .copied()
                .filter(|&tech| f64::from(cost(tech)) <= limit)
                .max_by_key(|&tech| (cost(tech), std::cmp::Reverse(tech.0)));
            if let Some(swap) = swap {
                out.push((
                    "advance_swap",
                    offer_of(
                        seat,
                        rival,
                        default().add_technology(swap),
                        default().add_technology(wanted),
                    ),
                ));
            }
            // A purchase.
            let price = (limit.floor() as i32).min(spare);
            if price > 0 && f64::from(price) <= limit {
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
        // A sale, for what the rival can pay.
        let sale = ours
            .iter()
            .copied()
            .filter(|&tech| f64::from(cost(tech)) * (1.0 + DEAL_MARGIN) <= f64::from(table.gold))
            .max_by_key(|&tech| (cost(tech), std::cmp::Reverse(tech.0)));
        if let Some(sale) = sale {
            let price = (f64::from(cost(sale)) * (1.0 + DEAL_MARGIN)).ceil() as i32;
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
        if attitude >= ALLY_TRUST && knowledge.knows(Tech::WRITING) {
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
        if attitude >= ALLY_TRUST && knowledge.knows(Tech::WRITING) {
            for enemy in relations
                .iter()
                .filter(|other| other.pact == Pact::War && other.rival != rival)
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

/// At a review: one proposal to each of at most `MAX_PROPOSALS` rivals met
/// in peace, the best deal for us that clears E11's margin, rivals expected
/// to trade most first.
pub(crate) fn propose(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let view = actor.view();
    let turn = view.turn();
    let spare = spendable(&view, memory);
    let mut rivals: Vec<(f64, usize)> = view
        .relations()
        .iter()
        .filter(|relation| relation.pact == Pact::Peace && relation.master != Some(view.seat()))
        .map(|relation| relation.rival)
        .filter(|&rival| rivals::attitude(memory, rival) >= HOSTILE_AT)
        .filter(|&rival| war::may_ask(memory, rival, turn))
        .map(|rival| (rivals::expected(&view, memory, rival, TRADE), rival))
        .collect();
    rivals.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut chosen: Vec<(usize, &'static str, TreatyOffer, f64)> = Vec::new();
    for &(_, rival) in &rivals {
        let disliked = rivals::attitude(memory, rival) < 0.0;
        let mut pricing = Pricing::new(&view, memory);
        let best = candidates(&view, memory, rival, spare)
            .into_iter()
            .filter_map(|(kind, offer)| {
                let worth = pricing.offer(rival, &offer)?;
                let value = worth.value(disliked);
                (worth.acceptable(disliked) && value >= MIN_PROPOSAL_GOLD)
                    .then_some((kind, offer, value))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((kind, offer, value)) = best {
            chosen.push((rival, kind, offer, value));
            if chosen.len() >= MAX_PROPOSALS {
                break;
            }
        }
    }
    for (rival, kind, offer, value) in chosen {
        let accepted = actor.apply(Command::ProposeTreaty(rival, offer));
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deal_must_clear_the_margin() {
        let fair = Worth {
            get: 110.0,
            give: 100.0,
            military: 0.0,
        };
        assert!(fair.acceptable(false));
        let thin = Worth { get: 109.0, ..fair };
        assert!(!thin.acceptable(false));
        // Something for nothing, and nothing for nothing.
        assert!(
            Worth {
                get: 1.0,
                ..Worth::default()
            }
            .acceptable(false)
        );
        assert!(!Worth::default().acceptable(false));
    }

    #[test]
    fn military_value_given_to_a_disliked_rival_costs_extra() {
        let worth = Worth {
            get: 150.0,
            give: 100.0,
            military: 100.0,
        };
        assert!(worth.acceptable(false));
        assert!(!worth.acceptable(true));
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
