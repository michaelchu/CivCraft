use crate::rules::{Building, Genus, Tech, TechEra};
use crate::sim::{HUMAN, Production, Simulation, Terrain};

fn tags(game: &Simulation) -> Vec<String> {
    game.notifications
        .iter()
        .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.clone()))
        .collect()
}

#[test]
fn a_rival_wonder_is_heard_of_when_begun_and_done_and_ours_is_switched() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    for (owner, x) in [(HUMAN, 10), (1, 30)] {
        for (_, _, tx, ty) in Simulation::city_radius_at(x, 20) {
            game.tile_mut(tx, ty).terrain = Terrain::Grassland;
        }
        game.create_city(owner, x, 20);
        game.players[owner].known = Tech::all()
            .filter(|tech| tech.era() < TechEra::Modern)
            .collect();
    }
    game.make_diplomatic_contact(HUMAN, 1);
    let (ours, theirs) = (game.cities[0].id, game.cities[1].id);
    let wonder = Building::all()
        .filter(|building| building.data().genus == Genus::GreatWonder)
        .find(|&building| {
            game.cities
                .iter()
                .all(|city| game.can_produce(city, Production::Building(building)))
        })
        .expect("both cities can build some great wonder");
    // The first look takes in what is already under way.
    game.announce_wonders_begun(HUMAN);
    for city in &mut game.cities {
        city.production = Production::Building(wonder);
    }
    game.announce_wonders_begun(HUMAN);
    game.announce_wonders_begun(HUMAN);
    assert_eq!(tags(&game), ["SUMMARY_TRAVELERS_REPORT"]);

    game.finish_building(theirs, 1, wonder, 0);

    assert_eq!(
        tags(&game),
        ["SUMMARY_TRAVELERS_REPORT", "WONDERPRODUCE", "WONDERCHANGE"]
    );
    let switched = game.city_by_id(ours).unwrap().production;
    assert_ne!(switched, Production::Building(wonder));
    assert!(
        matches!(switched, Production::Building(other)
            if other.data().genus == Genus::GreatWonder),
        "ours goes on to another great wonder"
    );
}

#[test]
fn travelers_report_restarts_and_city_moves_but_not_unchanged_orders() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    for (owner, x) in [(1, 10), (1, 20), (2, 30)] {
        for (_, _, tx, ty) in Simulation::city_radius_at(x, 20) {
            game.tile_mut(tx, ty).terrain = Terrain::Grassland;
        }
        game.create_city(owner, x, 20);
        game.make_diplomatic_contact(HUMAN, owner);
    }
    let mut wonders = Building::all()
        .filter(|b| b.data().genus == Genus::GreatWonder)
        .map(Production::Building);
    let first = wonders.next().unwrap();
    let second = wonders.next().unwrap();
    let idle = game.cities[0].production;
    game.announce_wonders_begun(HUMAN);
    for (city, production, count) in [
        (0, first, 1),
        (0, second, 2),
        (0, first, 3),
        (0, idle, 3),
        (1, first, 4),
        (2, first, 5),
    ] {
        game.cities[city].production = production;
        game.announce_wonders_begun(HUMAN);
        assert_eq!(tags(&game), vec!["SUMMARY_TRAVELERS_REPORT"; count]);
    }

    let path = crate::sim::io::save::tests::temporary_save("wonder-news");
    game.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let before = tags(&loaded);
    loaded.announce_wonders_begun(HUMAN);
    assert_eq!(tags(&loaded), before);
    loaded.cities[2].production = second;
    loaded.announce_wonders_begun(HUMAN);
    assert_eq!(tags(&loaded).len(), before.len() + 1);
}
