use super::super::deals::Deal;
use crate::sim::{HUMAN, Pact, Simulation};

fn tags(game: &Simulation) -> Vec<String> {
    game.notifications
        .iter()
        .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.clone()))
        .collect()
}

#[test]
fn pacts_and_embargoes_between_rivals_are_news_only_once_we_know_both() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let deal = Deal {
        parties: (1, 2),
        protection: true,
        embargo: [vec![HUMAN], Vec::new()],
        alliance: vec![HUMAN],
        ..Deal::default()
    };
    game.make_diplomatic_contact(HUMAN, 1);
    game.report_deal_signed(&deal);
    assert!(tags(&game).is_empty(), "we have not met the second");

    game.make_diplomatic_contact(HUMAN, 2);
    game.report_deal_signed(&deal);
    game.report_deal_ended(&deal);
    assert_eq!(
        tags(&game),
        [
            "TRADEEMBARGO",
            "MILITARYALLIANCEAGAINSTUS",
            "MUTUALPROTECTIONPACT",
            "TRADEEMBARGOENDS"
        ]
    );
}

#[test]
fn rivals_making_peace_and_war_are_news() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.make_diplomatic_contact(HUMAN, 1);
    game.make_diplomatic_contact(HUMAN, 2);
    game.make_diplomatic_contact(1, 2);
    let before = tags(&game).len();

    // Met, the two start at peace.
    assert!(game.cancel_pact_inner(1, 2, true));
    game.set_pact_state(1, 2, Pact::Peace);

    assert_eq!(tags(&game)[before..], ["SUMMARY_DECLARE_WAR", "MAKEPEACE"]);
}
