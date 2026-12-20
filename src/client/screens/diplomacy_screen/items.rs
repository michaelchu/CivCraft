//! What each column of the diplomacy screen offers to put on the table.

use crate::client::view_text;
use crate::sim::{
    Concessions, DiplomacyMeetingView, Resource, TreatyMap, TreatyOffer, VassalTerms,
};

/// Rows of `diplo_icons.pcx`.
const AGREEMENTS: usize = 0;
const ALLIANCES: usize = 1;
const EMBARGOES: usize = 2;
const MAPS: usize = 3;
const CONTACTS: usize = 4;
const RESOURCES: usize = 5;
const LUXURIES: usize = 6;
const GOLD: usize = 7;
const TECHNOLOGY: usize = 8;
const CITIES: usize = 9;
const WORKERS: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Pick {
    /// The table as it would be with the item on it.
    Put(Box<TreatyOffer>),
    /// Asks how much, up to `max`.
    Amount { per_turn: bool, max: i32 },
}

pub(super) struct Group {
    pub(super) name: String,
    pub(super) icon: usize,
    pub(super) items: Vec<(String, Pick)>,
}

impl Group {
    pub(super) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// An amount kept between nothing and what can be given.
pub(super) fn clamp_amount(amount: i32, max: i32) -> i32 {
    amount.clamp(0, max.max(0))
}

// 51FF45–5200E4. Once both lists are occupied, only agreement,
// alliance and embargo entries (kinds 0..2) allow another price inquiry.
pub(super) fn price_question(offer: &TreatyOffer) -> Option<&'static str> {
    if offer.vassalage.is_some() {
        return None;
    }
    let occupied = offer
        .terms
        .each_ref()
        .map(|t| offer.pact.is_some() || *t != Concessions::default());
    match occupied {
        [false, true] => Some("USERASKFORCOUNTER"),
        [true, false] => Some("USERASKFOREXCHANGE"),
        [true, true]
            if offer.terms.iter().all(|t| {
                t.gold == 0
                    && t.gold_per_turn == 0
                    && t.technologies().next().is_none()
                    && t.maps().next().is_none()
                    && t.resources().is_empty()
                    && t.contacts().is_empty()
                    && t.cities().is_empty()
                    && t.workers().is_empty()
            }) =>
        {
            Some("USERASKFORTREATY")
        }
        _ => None,
    }
}

/// The groups for `side`: 0 is ours, 1 theirs.
pub(super) fn groups(
    view: &DiplomacyMeetingView,
    side: usize,
    offer: &TreatyOffer,
    vassal_label: impl Fn(VassalTerms) -> String,
) -> Vec<Group> {
    if view.renewing_peace {
        return Vec::new();
    }
    let own = &view.sides[side];
    let terms = &offer.terms[side];
    let put = |change: Concessions| {
        let mut offer = offer.clone();
        offer.terms[side] = change;
        Pick::Put(Box::new(offer))
    };
    let group = |name: &str, icon: usize, items: Vec<(String, Pick)>| Group {
        name: name.to_owned(),
        icon,
        items,
    };

    let mut agreements = Vec::new();
    if offer.vassalage.is_none() {
        if let Some(pact) = view.next_pact.filter(|_| offer.pact.is_none()) {
            let mut changed = offer.clone();
            changed.pact = Some(pact);
            agreements.push((pact.name().to_owned(), Pick::Put(Box::new(changed))));
        }
        // Vassalage is a whole offer of its own, made from their column.
        if side == 1
            && let Ok(vassal) = &view.vassal_offer
            && let Some(terms) = vassal.vassalage
        {
            agreements.push((vassal_label(terms), Pick::Put(Box::new(vassal.clone()))));
        }
    }
    if offer.vassalage.is_some() {
        return vec![group("Agreements", AGREEMENTS, agreements)];
    }
    let mut treaties = Vec::new();
    // 512FD8–513140. Civ III puts agreements, alliances and embargoes on both sides.
    if view.sides[0].can_grant_passage
        && view.sides[1].can_grant_passage
        && !offer.terms.iter().any(|side| side.passage())
    {
        treaties.push((
            "Right of Passage".to_owned(),
            Pick::Put(Box::new(offer.with_mutual_passage())),
        ));
    }
    if view.can_protect && !terms.protection() {
        treaties.push((
            "Mutual Protection Pact".to_owned(),
            Pick::Put(Box::new(offer.with_mutual_protection())),
        ));
    }
    for (target, name) in &view.alliance_targets {
        if !terms.alliances().contains(target) {
            treaties.push((
                format!("Military Alliance against {name}"),
                Pick::Put(Box::new(offer.with_mutual_alliance(*target))),
            ));
        }
    }
    let embargoes = own
        .embargo_targets
        .iter()
        .filter(|(target, _)| {
            view.sides[1 - side]
                .embargo_targets
                .iter()
                .any(|(other, _)| other == target)
        })
        .filter(|(target, _)| {
            offer
                .terms
                .iter()
                .all(|side| !side.embargoes().contains(target))
        })
        .map(|(target, name)| {
            (
                format!("Joint embargo against {name}"),
                Pick::Put(Box::new(offer.with_mutual_embargo(*target))),
            )
        })
        .collect();
    let contacts = own
        .contacts
        .iter()
        .filter(|(other, _)| !terms.contacts().contains(other))
        .map(|(other, name)| (name.clone(), put(terms.add_contact(*other))))
        .collect();
    let workers = own
        .workers
        .iter()
        .filter(|worker| !terms.workers().contains(&worker.id))
        .map(|worker| {
            (
                view_text::treaty_worker(worker),
                put(terms.add_worker(worker.id)),
            )
        })
        .collect();

    let resources = |all: &[Resource]| {
        all.iter()
            .filter(|resource| !terms.resources().contains(resource))
            .map(|&resource| {
                (
                    resource.name().to_owned(),
                    put(terms.add_resource(resource)),
                )
            })
            .collect()
    };
    let mut gold = Vec::new();
    if own.gold > 0 && terms.gold == 0 {
        let max = own.gold;
        gold.push((
            "Lump sum".to_owned(),
            Pick::Amount {
                per_turn: false,
                max,
            },
        ));
    }
    if own.spare_income > 0 && terms.gold_per_turn == 0 {
        let max = own.spare_income;
        gold.push((
            format!("Per turn ({max})"),
            Pick::Amount {
                per_turn: true,
                max,
            },
        ));
    }
    let maps = TreatyMap::ALL
        .into_iter()
        .filter(|map| *map != TreatyMap::World || own.can_trade_world_map)
        .filter(|map| !terms.maps().any(|on| on == *map))
        .map(|map| (map.name().to_owned(), put(terms.set_map(Some(map)))))
        .collect();
    let technology = own
        .technologies
        .iter()
        .filter(|(tech, _)| !terms.technologies().any(|on| on == *tech))
        .map(|(tech, name)| (name.clone(), put(terms.add_technology(*tech))))
        .collect();
    let cities = own
        .cities
        .iter()
        .filter(|(city, _)| !terms.cities().contains(city))
        .map(|(city, name)| (name.clone(), put(terms.set_city(Some(*city)))))
        .collect();

    vec![
        group("Agreements", AGREEMENTS, agreements),
        group("Military Treaties", ALLIANCES, treaties),
        group("Trade Embargoes", EMBARGOES, embargoes),
        group("Luxuries", LUXURIES, resources(&own.luxuries)),
        group("Resources", RESOURCES, resources(&own.strategics)),
        group(&format!("Gold ({} in treasury)", own.gold), GOLD, gold),
        group("Maps", MAPS, maps),
        group("Contacts", CONTACTS, contacts),
        group("Workers", WORKERS, workers),
        group("Technology", TECHNOLOGY, technology),
        group("Cities", CITIES, cities),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Tech;
    use crate::sim::{Attitude, Pact};
    use civcraft_sim::review::TreatySideView;

    fn side(gold: i32, spare_income: i32) -> TreatySideView {
        TreatySideView {
            gold,
            technologies: vec![(Tech::all().next().unwrap(), "Alphabet".to_owned())],
            cities: Vec::new(),
            spare_income,
            luxuries: vec![Resource::Wine],
            strategics: Vec::new(),
            can_grant_passage: false,
            can_trade_world_map: true,
            workers: Vec::new(),
            contacts: Vec::new(),
            embargo_targets: Vec::new(),
        }
    }

    fn view() -> DiplomacyMeetingView {
        DiplomacyMeetingView {
            can_negotiate: true,
            ai_offer: None,
            renewing_peace: false,
            pact: Pact::War,
            next_pact: Some(Pact::Peace),
            allied: false,
            offer: TreatyOffer::default(),
            sides: [side(40, 0), side(0, 5)],
            vassal_offer: Err(String::new()),
            civilization_id: None,
            leader_name: "Leader".to_owned(),
            civ_name: "Them".to_owned(),
            attitude: Attitude::Cautious,
            can_cancel_pact: false,
            can_release: false,
            alliance_targets: Vec::new(),
            can_protect: false,
            others: vec![1],
            deals: Vec::new(),
            them: Default::default(),
            us: Default::default(),
            power: 1,
            science: 1,
            trade_barrier: None,
            distrusts_us: false,
            threatens: false,
            border_demand: None,
            border_city: String::new(),
            border_complaint: None,
            turn: 0,
            era_index: 0,
        }
    }

    fn named<'a>(groups: &'a [Group], name: &str) -> &'a Group {
        groups.iter().find(|g| g.name.starts_with(name)).unwrap()
    }

    fn labels(group: &Group) -> Vec<&str> {
        group
            .items
            .iter()
            .map(|(label, _)| label.as_str())
            .collect()
    }

    #[test]
    fn renewal_has_no_editable_items() {
        let mut view = view();
        view.renewing_peace = true;
        view.offer.pact = Some(Pact::Peace);
        for side in 0..2 {
            assert!(groups(&view, side, &view.offer, |_| unreachable!()).is_empty());
        }
    }

    #[test]
    fn two_sided_price_questions_are_only_for_treaties() {
        let mut offer = TreatyOffer::default();
        offer.terms[0].gold = 10;
        assert_eq!(price_question(&offer), Some("USERASKFOREXCHANGE"));
        offer.terms[1] = offer.terms[1].add_resource(Resource::Wine);
        assert_eq!(price_question(&offer), None);
        offer.terms[0].gold = 0;
        assert_eq!(price_question(&offer), Some("USERASKFORCOUNTER"));
        let mut offer = TreatyOffer::default().with_mutual_protection();
        assert_eq!(price_question(&offer), Some("USERASKFORTREATY"));
        offer.terms[1].gold_per_turn = 5;
        assert_eq!(price_question(&offer), None);
    }

    #[test]
    fn gold_lists_only_what_a_side_can_give() {
        let view = view();
        let ours = groups(&view, 0, &view.offer, |_| String::new());
        assert_eq!(named(&ours, "Gold").name, "Gold (40 in treasury)");
        assert_eq!(labels(named(&ours, "Gold")), ["Lump sum"]);
        let theirs = groups(&view, 1, &view.offer, |_| String::new());
        assert_eq!(labels(named(&theirs, "Gold")), ["Per turn (5)"]);
        assert!(named(&theirs, "Cities").is_empty());
        assert!(named(&theirs, "Resources").is_empty());
    }

    #[test]
    fn items_on_the_table_leave_the_column() {
        let view = view();
        let mut offer = TreatyOffer::default();
        offer.terms[0] = offer.terms[0].add_resource(Resource::Wine);
        offer.pact = Some(Pact::Peace);
        let ours = groups(&view, 0, &offer, |_| String::new());
        assert!(named(&ours, "Luxuries").is_empty());
        assert!(named(&ours, "Agreements").is_empty());
        let theirs = groups(&view, 1, &offer, |_| String::new());
        assert_eq!(labels(named(&theirs, "Luxuries")), ["Wine"]);
    }

    #[test]
    fn either_column_can_offer_a_joint_embargo_once() {
        let mut view = view();
        for side in &mut view.sides {
            side.embargo_targets.push((2, "Egypt".to_owned()));
        }
        for side in 0..2 {
            let available = groups(&view, side, &view.offer, |_| String::new());
            let choices = named(&available, "Trade Embargoes");
            assert_eq!(labels(choices), ["Joint embargo against Egypt"]);
            let Pick::Put(offer) = &choices.items[0].1 else {
                panic!("an embargo goes straight on the table");
            };
            assert_eq!(offer.terms[0].embargoes(), [2]);
            assert_eq!(offer.terms[1].embargoes(), [2]);
            for column in 0..2 {
                let changed = groups(&view, column, offer, |_| String::new());
                assert!(named(&changed, "Trade Embargoes").is_empty());
            }
        }
    }

    #[test]
    fn either_column_puts_right_of_passage_on_both_sides() {
        let mut view = view();
        for side in &mut view.sides {
            side.can_grant_passage = true;
        }
        for side in 0..2 {
            let available = groups(&view, side, &view.offer, |_| String::new());
            let choices = named(&available, "Military Treaties");
            assert_eq!(labels(choices), ["Right of Passage"]);
            let Pick::Put(offer) = &choices.items[0].1 else {
                panic!("right of passage goes straight on the table");
            };
            assert!(offer.terms[0].passage());
            assert!(offer.terms[1].passage());
            for column in 0..2 {
                let changed = groups(&view, column, offer, |_| String::new());
                assert!(named(&changed, "Military Treaties").is_empty());
            }
        }
    }

    #[test]
    fn picking_adds_to_that_sides_terms() {
        let view = view();
        let theirs = groups(&view, 1, &view.offer, |_| String::new());
        let Pick::Put(offer) = &named(&theirs, "Luxuries").items[0].1 else {
            panic!("a resource goes straight on the table");
        };
        assert_eq!(offer.terms[1].resources(), [Resource::Wine]);
        assert!(offer.terms[0].resources().is_empty());
    }

    #[test]
    fn amounts_stay_within_what_can_be_given() {
        assert_eq!(clamp_amount(-5, 40), 0);
        assert_eq!(clamp_amount(90, 40), 40);
        assert_eq!(clamp_amount(3, -1), 0);
    }
}
