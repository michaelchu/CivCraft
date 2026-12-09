use super::super::super::*;
use super::luxury_faces;

/// A city of eight with `luxuries` on road tiles around it.
fn city_with(luxuries: &[Resource], marketplace: bool) -> (i32, i32, i32) {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    game.create_city(HUMAN, 10, 20);
    for (dx, dy) in [
        (0, 0),
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
    ] {
        let (x, y) = game.map_wrap.offset(10, 20, dx, dy).unwrap();
        let tile = game.tile_mut(x, y);
        tile.resource = None;
        tile.owner = Some(HUMAN);
        tile.road = true;
    }
    for (step, &luxury) in luxuries.iter().enumerate() {
        let (dx, dy) = [(1, 0), (-1, 0), (0, 1), (0, -1)][step];
        let (x, y) = game.map_wrap.offset(10, 20, dx, dy).unwrap();
        let tile = game.tile_mut(x, y);
        tile.terrain = [
            Terrain::Grassland,
            Terrain::Plains,
            Terrain::Desert,
            Terrain::Hills,
            Terrain::Mountains,
            Terrain::Forest,
            Terrain::Jungle,
            Terrain::Tundra,
        ]
        .into_iter()
        .find(|terrain| terrain.resource_options().contains(&luxury))
        .expect("the luxury has a land terrain");
        tile.resource = Some(luxury);
    }
    game.cities[0].size = 8;
    if marketplace {
        game.cities[0].buildings.push(Building::MARKETPLACE);
    }
    game.city_feelings(&game.cities[0], 0)
}

#[test]
fn each_different_connected_luxury_lifts_one_citizen() {
    let (happy, unhappy, angry) = city_with(&[], false);
    // The lift a citizen's mood has, counting each step up once.
    let mood = |(happy, unhappy, angry): (i32, i32, i32)| happy - unhappy - 2 * angry;
    let none = mood((happy, unhappy, angry));
    assert_eq!(mood(city_with(&[Resource::Wine], false)), none + 1);
    assert_eq!(
        mood(city_with(&[Resource::Wine, Resource::Wine], false)),
        none + 1
    );
    let three = [Resource::Wine, Resource::Silk, Resource::Gems];
    assert_eq!(mood(city_with(&three, false)), none + 3);
    assert_eq!(mood(city_with(&three, true)), none + 4);
}

#[test]
fn luxuries_grow_with_a_marketplace_as_in_civ_iii() {
    let with: Vec<_> = (0..=8).map(|count| luxury_faces(count, true)).collect();
    assert_eq!(with, [0, 1, 2, 4, 6, 9, 12, 16, 20]);
    assert_eq!(luxury_faces(8, false), 8);
}
