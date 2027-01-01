use crate::{
    Layout, Position, RunState,
    board::{CharacterCatalog, CharacterSpec},
};

fn setup() -> RunState {
    let mut catalog =
        CharacterCatalog::new([0, 0, 0, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[110702]).unwrap();
    let character = catalog.character_id(5, 0);
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 1,
            offers: 5,
        },
        catalog.into(),
    );
    crate::tests::place_unit(&mut run, Position::Field(0), character, 1);
    run
}

#[test]
fn visible_choices_survive_rejections_and_benching() {
    let mut run = setup();
    for ids in [&[][..], &[1001, 1001], &[4001, 110702], &[1002, 2003]] {
        assert!(run.offer_svarog_enhancements(ids).is_err());
        assert!(run.traits.svarog_choices().is_empty());
    }
    run.offer_svarog_enhancements(&[1002, 1004]).unwrap();
    let choices = run.traits.svarog_choices().to_vec();
    assert_eq!(
        choices.iter().map(|id| id.number()).collect::<Vec<_>>(),
        [1002, 1004]
    );
    assert!(run.offer_svarog_enhancements(&[5001]).is_err());
    assert!(run.choose_svarog_enhancement(5001).is_err());
    assert!(run.choose_svarog_enhancement(1004).is_err());
    run.set_coins(2);
    assert!(run.choose_svarog_enhancement(1002).is_err());
    assert_eq!(run.economy.coins(), 2);
    assert_eq!(run.traits.svarog_progress().pending, 1);
    assert!(run.traits.svarog_progress().enhancements.is_empty());
    run.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert!(run.traits.svarog_choices().is_empty());
    assert!(run.choose_svarog_enhancement(1004).is_err());
    run.swap_positions(Position::Bench(0), Position::Field(0))
        .unwrap();
    assert_eq!(run.traits.svarog_choices(), choices);
    assert_eq!(run.svarog_choice_cost(choices[1]), Ok(1));
    run.select_svarog_choice(choices[1]).unwrap();
    assert_eq!(run.economy.coins(), 1);
    assert_eq!(run.traits.svarog_progress().pending, 0);
    assert!(run.traits.svarog_choices().is_empty());
}

#[test]
fn stale_selection_cannot_spend_another_chance() {
    let mut run = setup();
    run.offer_svarog_enhancements(&[5001, 4001]).unwrap();
    let stale = run.traits.svarog_choices()[1];
    run.choose_svarog_enhancement(5001).unwrap();
    assert!(run.select_svarog_choice(stale).is_err());
    assert!(run.offer_svarog_enhancements(&[5001, 1003]).is_err());
    assert!(run.choose_svarog_enhancement(4001).is_err());
    assert_eq!(run.traits.svarog_progress().pending, 5);
    run.offer_svarog_enhancements(&[4001]).unwrap();
    run.select_svarog_choice(run.traits.svarog_choices()[0])
        .unwrap();
    assert_eq!(run.traits.svarog_progress().pending, 4);
}

#[test]
fn extra_choices_and_repeatable_upgrades() {
    let mut run = setup();
    run.choose_svarog_enhancement(5001).unwrap();
    assert_eq!(run.traits.svarog_progress().pending, 5);
    assert!(run.choose_svarog_enhancement(5001).is_err());
    run.set_coins(4);
    for id in [1001, 1002, 1003, 4001, 4001] {
        run.offer_svarog_enhancements(&[id]).unwrap();
        run.choose_svarog_enhancement(id).unwrap();
    }
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.traits.svarog_progress().pending, 0);
    assert_eq!(
        run.traits.svarog_progress().enhancements,
        [5001, 1001, 1002, 1003, 4001, 4001]
    );
}
