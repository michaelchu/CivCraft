use super::*;
use crate::sim::diplomacy::war_planning_game;
use crate::sim::{Government, HUMAN};

/// Two nations at peace that know nothing of each other, on a Standard map.
fn plain() -> Standing {
    Standing {
        limit: 100,
        ..Standing::default()
    }
}

fn holding(deed: Deed, count: i32) -> Record {
    let mut record = Record::default();
    record[deed] = count;
    record
}

/// Each number r0 to r18: the points of one, and the most it can add.
#[test]
fn each_record_has_its_weight_and_cap() {
    for (deed, one, many) in [
        (Deed::DeclaredWar, 4, 80),
        (Deed::BrokeDeal, 4, 8),
        (Deed::DesertedUs, 8, 16),
        (Deed::StruckFromInside, 2, 4),
        (Deed::SpyCaught, 4, 80),
        (Deed::Attacked, 1, 10),
        (Deed::Demanded, 2, 40),
        (Deed::GaveIn, -1, -20),
        (Deed::RefusedDemand, 1, 20),
        (Deed::Traded, -1, -1),
        (Deed::NukedUs, 32, 100),
        (Deed::NukedOthers, 16, 100),
        (Deed::Damage, 1, 10),
        (Deed::DamageThisTurn, 1, 10),
        (Deed::DeclinedCity, -1, -10),
        (Deed::RazedCity, 16, 100),
        (Deed::KilledCitizens, 1, 20),
        (Deed::OrderedOut, 1, 20),
    ] {
        for (count, points) in [(1, one), (20, many)] {
            let record = holding(deed, count);
            let standing = Standing { record, ..plain() };
            assert_eq!(standing.score(false), points, "{count} {deed:?}");
        }
    }
    for (gold, points) in [(9, 0), (25, -2), (100, -10), (5_000, -10)] {
        let record = holding(Deed::Gifts, gold);
        let standing = Standing { record, ..plain() };
        assert_eq!(standing.score(false), points, "{gold} gold");
    }
}

#[test]
fn each_fact_of_the_day_has_its_points() {
    let base = plain;
    #[rustfmt::skip]
    let cases = [
        (Standing { aggression: 2, ..base() }, 2),
        (Standing { aggression: -2, ..base() }, -2),
        (Standing { captives: 3, ..base() }, 3),
        (Standing { allied_against_us: true, ..base() }, 10),
        (Standing { embargoes_us: true, ..base() }, 10),
        (Standing { embargoes_us: true, at_war: true, ..base() }, 7),
        (Standing { at_war: true, ..base() }, 5),
        (Standing { trespass: Trespassing::Present, ..base() }, 1),
        (Standing { trespass: Trespassing::Intolerable, ..base() }, 5),
        (Standing { trespass: Trespassing::Intolerable, at_war: true, ..base() }, 5),
        (Standing { government: GovernmentOpinion::Favorite, ..base() }, -5),
        (Standing { government: GovernmentOpinion::Different, ..base() }, 1),
        (Standing { government: GovernmentOpinion::Shunned, ..base() }, 5),
        (Standing { culture: [100, 49], ..base() }, 1),
        (Standing { culture: [100, 50], ..base() }, 0),
        (Standing { culture: [100, 200], ..base() }, 0),
        (Standing { culture: [100, 201], ..base() }, -1),
        (Standing { embassy: true, ..base() }, -2),
        (Standing { embassy: true, at_war: true, ..base() }, 6),
        (Standing { same_culture_group: true, ..base() }, -1),
        (Standing { resource_trade: true, ..base() }, -5),
        (Standing { protection: true, ..base() }, -10),
        (Standing { passage: true, ..base() }, -5),
        (Standing { alliances: 2, ..base() }, -4),
        (Standing { religion: 4, ..base() }, -4),
    ];
    for (standing, points) in cases {
        assert_eq!(standing.score(false), points, "{standing:?}");
    }
}

/// What it does about our enemies, and what others tell us of it.
#[test]
fn enemies_and_reports_have_their_points_and_caps() {
    let with = |enemies| Standing { enemies, ..plain() };
    let fights = |deed, count| with(vec![EnemyOfOurs::Fights(holding(deed, count))]).score(false);
    assert_eq!(fights(Deed::Traded, 1), -3);
    for (deed, cap) in [
        (Deed::DamageThisTurn, 1),
        (Deed::SpyCaught, 2),
        (Deed::Attacked, 4),
        (Deed::Damage, 5),
    ] {
        assert_eq!(fights(deed, 1), -4, "{deed:?}");
        assert_eq!(fights(deed, 50), -3 - cap, "{deed:?}");
    }
    assert_eq!(with(vec![EnemyOfOurs::Embargoes; 2]).score(false), -4);
    assert_eq!(with(vec![EnemyOfOurs::Neither]).score(false), 0);
    for (deed, cap) in [
        (Deed::DeclaredWar, 2),
        (Deed::BrokeDeal, 2),
        (Deed::DesertedUs, 3),
        (Deed::StruckFromInside, 1),
        (Deed::RazedCity, 8),
        (Deed::KilledCitizens, 1),
        (Deed::NukedUs, 0),
    ] {
        let reports = vec![holding(deed, 50); 2];
        let standing = Standing { reports, ..plain() };
        assert_eq!(standing.score(false), 2 * cap, "{deed:?}");
    }
}

/// War leaves no goodwill, distrust of the strong halves what is left of it
/// in peace, and the limit ends both sides.
#[test]
fn war_power_and_the_limit_bound_the_score() {
    let liked = Standing {
        protection: true,
        passage: true,
        ..plain()
    };
    assert_eq!(liked.score(false), -15);
    let at_war = Standing {
        at_war: true,
        ..liked.clone()
    };
    assert_eq!(at_war.score(false), 0);
    let stronger = Standing {
        stronger: true,
        ..liked
    };
    assert_eq!((stronger.score(false), stronger.score(true)), (-7, -15));
    let disliked = Standing {
        allied_against_us: true,
        stronger: true,
        ..plain()
    };
    assert_eq!(disliked.score(false), 10);
    let bound = |deed| {
        let record = holding(deed, 500);
        Standing { record, ..plain() }.score(false)
    };
    assert_eq!((bound(Deed::GaveIn), bound(Deed::NukedUs)), (-100, 100));
}

#[test]
fn the_words_change_at_a_tenth_of_the_limit() {
    for (score, expected) in [
        (-100, Attitude::Gracious),
        (-11, Attitude::Gracious),
        (-10, Attitude::Polite),
        (-1, Attitude::Polite),
        (0, Attitude::Cautious),
        (1, Attitude::Annoyed),
        (10, Attitude::Annoyed),
        (11, Attitude::Furious),
        (100, Attitude::Furious),
    ] {
        assert_eq!(word(score, 100), expected, "{score}");
    }
}

/// The audit's worked examples (`example.py`).
#[test]
fn the_worked_examples_come_out() {
    let mut record = holding(Deed::Gifts, 120);
    record[Deed::Traded] = 3;
    let friend = Standing {
        aggression: 3,
        record,
        government: GovernmentOpinion::Different,
        embassy: true,
        passage: true,
        ..plain()
    };
    let check = |standing: &Standing, ignore_power, score, expected| {
        assert_eq!(standing.score(ignore_power), score);
        assert_eq!(word(score, 100), expected);
    };
    check(&friend, false, -14, Attitude::Gracious);
    let supplier = Standing {
        resource_trade: true,
        stronger: true,
        ..friend.clone()
    };
    check(&supplier, false, -9, Attitude::Polite);
    check(&supplier, true, -19, Attitude::Gracious);
    let mut betrayed = Standing {
        passage: false,
        ..friend
    };
    betrayed.record[Deed::DeclaredWar] = 1;
    betrayed.record[Deed::BrokeDeal] = 2;
    betrayed.record[Deed::RazedCity] = 1;
    check(&betrayed, false, 19, Attitude::Furious);
    let mut told = holding(Deed::DeclaredWar, 1);
    told[Deed::BrokeDeal] = 2;
    told[Deed::RazedCity] = 1;
    let third = Standing {
        aggression: 3,
        government: GovernmentOpinion::Different,
        embassy: true,
        reports: vec![told],
        ..plain()
    };
    check(&third, false, 6, Attitude::Annoyed);
}

/// The score of a nation in the game reads its record and the present state,
/// and a person's nation has one like any other.
#[test]
fn a_nations_score_follows_the_game() {
    let mut game = war_planning_game();
    // Germany does not take to others for living in Despotism as it does.
    game.players[1].civilization_id = Some("germany".into());
    game.diplomacy.records.clear();
    let before = game.attitude_score_ignoring_power(1, HUMAN);
    game.players[HUMAN].government = Government::MONARCHY;
    assert_eq!(game.attitude_score_ignoring_power(1, HUMAN), before + 1);
    game.diplomacy
        .remember_many(1, HUMAN, Deed::RefusedDemand, 40);
    let after = game.attitude_score_ignoring_power(1, HUMAN);
    assert_eq!(after, before + 41);
    assert_eq!(game.attitude_towards(1, HUMAN), Attitude::Furious);
    game.diplomacy
        .remember_many(HUMAN, 1, Deed::RefusedDemand, 60);
    assert_eq!(game.attitude_towards(HUMAN, 1), Attitude::Furious);
}

#[test]
fn governments_are_liked_or_shunned_by_nation() {
    let mut game = war_planning_game();
    let (nation, shunned, favorite) = crate::rules::civilizations::all()
        .iter()
        .find_map(|nation| {
            let (favorite, shunned) =
                crate::rules::civilizations::favorite_and_shunned_governments(&nation.id)?;
            let known = |name: &str| Government::all().find(|kind| kind.name() == name);
            Some((nation.id.clone(), known(shunned)?, known(favorite)?))
        })
        .unwrap();
    game.players[1].civilization_id = Some(nation);
    for (ours, theirs, opinion) in [
        (favorite, favorite, GovernmentOpinion::Favorite),
        (shunned, shunned, GovernmentOpinion::Same),
        (favorite, shunned, GovernmentOpinion::Shunned),
        (shunned, favorite, GovernmentOpinion::Different),
    ] {
        game.players[1].government = ours;
        game.players[HUMAN].government = theirs;
        assert_eq!(game.opinion_of_government(1, HUMAN), opinion);
    }
}
