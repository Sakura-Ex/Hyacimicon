use super::*;
use run_core::CrystalQuality;

fn reserve(start: &StandardOpening) -> StandardOpening<3> {
    StandardOpening {
        lineup: std::array::from_fn(|i| (start.catalog.character_id(3, i), Position::Field(i))),
        catalog: start.catalog.clone(),
        starting_hp: start.starting_hp,
        layout: start.layout,
        bonuses: start.bonuses,
    }
}

#[test]
fn talent_reserve_replaces_the_entire_opening_before_dealing_and_tracks_current_stars() {
    use run_core::{CrystalReward, environment::ReserveBoost};
    let start = StandardOpening {
        catalog: CharacterCatalog::new(
            [3, 2, 3, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]),
        )
        .into(),
        ..opening()
    };
    let mut input = box_inputs();
    input.blue_ocean_result = Some(144);
    let mut choice = EnvironmentSelection::new(91, 2, [144, 113, 101]).unwrap();
    let trio = reserve(&start);
    let mut invalid = trio.clone();
    let wrong = start.catalog.character_id(2, 0);
    invalid.lineup[1].0 = wrong;
    assert_eq!(
        choice
            .choose(action(0, 0), &start, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::Opening(OpeningError::WrongLineupSize {
            expected: 3,
            actual: 4
        })
    );
    assert_eq!(
        choice
            .choose(action(0, 2), &trio, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::Opening(OpeningError::WrongLineupSize {
            expected: 4,
            actual: 3
        })
    );
    assert_eq!(
        choice
            .choose(action(0, 1), &invalid, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::Opening(OpeningError::InvalidReserveMember(wrong))
    );
    let mut misplaced = trio.clone();
    misplaced.lineup[2].1 = Position::Field(1);
    assert_eq!(
        choice
            .choose(action(0, 0), &misplaced, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::Opening(OpeningError::DuplicatePosition(Position::Field(1)))
    );
    let mut outside = trio.clone();
    let foreign =
        CharacterCatalog::new([6, 3, 1, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]))
            .character_id(3, 0);
    outside.lineup[2].0 = foreign;
    assert_eq!(
        choice
            .choose(action(0, 0), &outside, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::Opening(OpeningError::UnknownCharacter(foreign))
    );
    let (plain, _) = EnvironmentSelection::new(91, 2, [144, 101, 102])
        .unwrap()
        .choose(action(0, 0), &trio, &input, |_| 0)
        .unwrap();
    assert_eq!(plain.coins(), 3);
    assert_eq!(plain.units().count(), 3);
    let mut bounds = vec![];
    let (mut run, route) = choice
        .choose(action(0, 1), &trio, &input, |n| {
            bounds.push(n);
            0
        })
        .unwrap();
    assert_eq!(bounds, [100, 90, 100, 89, 100, 88, 100, 87, 100, 86]);
    assert_eq!((route.current().id, run.coins()), ("1-1", 9));
    assert_eq!(run.environment(), Some(id(144)));
    assert_eq!(run.field().iter().flatten().count(), 3);
    assert!(run.bench().iter().all(Option::is_none));
    for (i, (character, _)) in trio.lineup.into_iter().enumerate() {
        let held = run.field()[i].unwrap();
        assert_eq!(run.unit(held).character, character);
        assert_eq!(run.card_pool().unwrap().remaining(character), 17);
        assert_eq!(run.reserve_boost(held), None);
    }
    let held = run.field()[0].unwrap();
    for (count, speed_percent, damage_percent) in [(2, 11, 22), (6, 33, 66)] {
        let crystal = run.add_crystal(
            CrystalQuality::Blue,
            vec![CrystalReward::Character(trio.lineup[0].0); count],
        );
        run.open_crystal(crystal).unwrap();
        assert_eq!(
            run.reserve_boost(held),
            Some(ReserveBoost {
                speed_percent,
                damage_percent
            })
        );
    }
    let other = run.add_crystal(
        CrystalQuality::Blue,
        vec![CrystalReward::Character(wrong); 3],
    );
    run.open_crystal(other).unwrap();
    let two_cost = run.bench()[0].unwrap().unit().unwrap();
    assert_eq!(run.unit(two_cost).stars, 2);
    assert_eq!(run.reserve_boost(two_cost), None);
    run.sell_unit(held);
    assert_eq!(run.reserve_boost(held), None);
}
