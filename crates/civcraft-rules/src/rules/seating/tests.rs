use super::*;

fn place(x: i32, landmass: usize, by_sea: bool) -> StartPlace {
    StartPlace {
        at: (x, 10),
        landmass,
        by_sea,
    }
}

fn choice(human: Option<&'static str>, rivals: &[Option<&'static str>]) -> RosterChoice {
    RosterChoice {
        human,
        rivals: rivals.to_vec(),
    }
}

#[test]
fn chosen_civilizations_take_their_seats_and_the_rest_are_filled() {
    let choice = choice(Some("japan"), &[None, Some("rome"), Some("japan")]);
    for seed in 0..50 {
        let roster = seat_nations(seed, 16, &choice, &mut []);
        assert_eq!(roster[0].id, "japan");
        assert_eq!(roster[2].id, "rome");
        let unique: std::collections::HashSet<_> = roster.iter().map(|civ| &civ.id).collect();
        assert_eq!(unique.len(), 16);
    }
}

/// 1.1: one draw, and the first free nation from there.
#[test]
fn a_person_without_a_choice_gets_a_drawn_nation() {
    let seed = 7;
    let drawn = Civ3Rng::new(seed).draw() as usize % 31;
    let free = seat_nations(seed, 4, &choice(None, &[]), &mut []);
    assert_eq!(free[0].id, all()[drawn].id);
    let rival = all()[drawn].id.as_str();
    let taken = seat_nations(seed, 4, &choice(None, &[Some(rival)]), &mut []);
    assert_eq!(taken[0].id, all()[(drawn + 1) % 31].id);
    assert_eq!(taken[1].id, rival);
}

/// 1.1: nations left to chance are not counted, except the person's.
#[test]
fn the_sea_quota_counts_known_seafaring_nations() {
    let quota = |choice| sea_quota(7, 4, &choice);
    assert_eq!(quota(RosterChoice::default()), 0);
    assert_eq!(quota(choice(Some("england"), &[Some("spain"), None])), 2);
    // A choice beyond the seats of the map is not in the game.
    let many = [None, None, None, Some("spain")];
    assert_eq!(quota(choice(Some("england"), &many)), 1);
    let seed = (0..)
        .find(|&seed| is_seafaring(&all()[Civ3Rng::new(seed).draw() as usize % 31]))
        .unwrap();
    assert_eq!(sea_quota(seed, 4, &choice(None, &[])), 1);
}

/// 1.6: the culture group comes from any nation seated on the landmass.
#[test]
fn nations_of_one_culture_group_start_on_one_landmass() {
    let group = |id| by_id(id).unwrap().culture_group_index;
    let choice = choice(Some("rome"), &[None, Some("china"), None, None]);
    for seed in 0..50 {
        let mut places = [1, 1, 2, 2, 3].map(|landmass| place(landmass as i32, landmass, false));
        let roster = seat_nations(seed, 5, &choice, &mut places);
        assert_eq!(roster[1].culture_group_index, group("rome"));
        assert_eq!(roster[3].culture_group_index, group("china"));
    }
    // Alone on its landmass, a nation of any group may come.
    let groups: std::collections::HashSet<_> = (0..50)
        .map(|seed| {
            let mut places = [1, 2].map(|landmass| place(landmass as i32, landmass, false));
            let rome = RosterChoice::default();
            seat_nations(seed, 2, &rome, &mut places)[1].culture_group_index
        })
        .collect();
    assert_eq!(groups.len(), 5);
}

/// 1.7, with the person's place among those that can be taken.
#[test]
fn a_seafaring_nation_changes_places_for_a_coast() {
    let nations = ["rome", "england", "china", "spain", "portugal"].map(|id| by_id(id).unwrap());
    let coasts = |coasts: [bool; 5]| {
        let mut x = -1;
        let mut places = coasts.map(|by_sea| {
            x += 1;
            place(x, 1, by_sea)
        });
        give_coasts(&nations, &mut places);
        places.map(|place| place.at.0)
    };
    assert_eq!(coasts([true, false, false, false, false]), [1, 0, 2, 3, 4]);
    // England's own coast is not free for Spain, which takes China's.
    assert_eq!(coasts([false, true, true, false, false]), [0, 1, 3, 2, 4]);
    assert_eq!(coasts([false; 5]), [0, 1, 2, 3, 4]);
}
