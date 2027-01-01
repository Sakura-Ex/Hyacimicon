use crate::*;
use crate::{
    board::{CharacterCatalog, CharacterSpec},
    traits::{TargetRule, TraitKind},
};
use Position::*;

#[test]
fn selection_tracks_the_character_until_the_last_field_exit() {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 3],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let [a, b, c] = [0, 1, 2].map(|i| catalog.character_id(1, i));
    let [front, pair, mentor] = [
        TargetRule::Front,
        TargetRule::DancePartners,
        TargetRule::Mentor { student: b },
    ]
    .map(|rule| {
        let id = catalog.define_trait(TraitKind::Style, [1]);
        catalog.set_target_rule(id, rule);
        id
    });
    catalog.set_innate_traits(b, [front, pair, mentor]);
    let mut run = RunState::empty(
        Layout {
            field: 5,
            bench: 2,
            offers: 1,
        },
        catalog.into(),
    );
    run.set_shop_progress(3, 0);
    for (pos, character, stars) in [
        (Field(0), a, 1),
        (Field(1), b, 1),
        (Field(2), c, 1),
        (Bench(0), a, 2),
    ] {
        crate::tests::place_unit(&mut run, pos, character, stars);
    }
    assert!(run.select_trait_targets(front, &[a]));
    assert!(!run.select_trait_targets(pair, &[a, a]));
    assert!(run.select_trait_targets(pair, &[a, c]));
    assert!(!run.select_trait_targets(mentor, &[b]));
    assert!(run.select_trait_targets(mentor, &[a]));
    for _ in 0..2 {
        run.swap_positions(Field(0), Bench(0)).unwrap();
        assert_eq!(run.active_trait_targets(front), [a]);
    }
    run.swap_positions(Field(0), Field(4)).unwrap();
    assert_eq!(run.traits.targets(front), [a]);
    assert!(run.active_trait_targets(front).is_empty());
    assert!(!run.select_trait_targets(front, &[a]));
    run.swap_positions(Field(4), Field(0)).unwrap();
    run.swap_positions(Field(1), Bench(1)).unwrap();
    assert!(run.active_trait_targets(front).is_empty());
    assert_eq!(run.traits.targets(mentor), [a]);
    run.swap_positions(Field(1), Bench(1)).unwrap();
    assert_eq!(run.active_trait_targets(front), [a]);
    assert_eq!(run.active_trait_targets(mentor), [a]);
    run.swap_positions(Field(0), Bench(1)).unwrap();
    run.swap_positions(Field(0), Bench(1)).unwrap();
    assert!(run.traits.targets(front).is_empty());
    assert_eq!(run.traits.targets(pair), [c]);
    assert!(run.active_trait_targets(pair).is_empty());
    assert!(run.select_trait_targets(front, &[a]));
    run.sell_unit(run.board.field()[0].unwrap());
    assert!(run.traits.targets(front).is_empty());
}
