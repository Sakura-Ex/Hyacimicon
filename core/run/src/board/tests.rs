use super::*;
use crate::{Layout, Unit};

#[test]
fn capacity_and_shop_changes_preserve_the_layout_and_roster() {
    let mut run = RunState::empty(
        Layout {
            field: 4,
            bench: 1,
            offers: 0,
        },
        crate::tests::fixtures(),
    );
    assert!(run.set_extra_population(3));
    assert!(run.set_extra_population(0));
    assert!(run.board.back().is_empty());
    assert!(run.set_shop_progress(3, 2));
    for i in 0..2 {
        crate::tests::place_unit(&mut run, Position::Field(i), crate::tests::character(i), 1);
    }
    assert!(run.set_shop_progress(1, 0));
    assert_eq!((run.economy.level(), run.economy.experience()), (1, 0));
    assert!(run.has_overflow_occupants());
    assert!(run.set_extra_population(1));
    assert!(run.set_shop_progress(1, 0));

    // 删去唯一一颗普通宝钻后，两个后台成员都留在原位。玩家手动撤下一人后回收空格。
    run.add_equipment(crate::items::WEALTH_DIAMOND);
    assert!(run.set_extra_population(0));
    let unit = run.board.field()[1].unwrap();
    run.swap_positions(Position::Field(1), Position::Field(4))
        .unwrap();
    let peppy = run.add_npc(1, [None; 3]);
    assert_eq!(run.board.field_occupant(5), Some(FieldOccupant::Npc(peppy)));
    run.remove_equipment(0);
    assert_eq!((run.population_limit(), run.board.field().len()), (2, 6));
    assert_eq!((run.field_slot_limit(), run.field_overflow()), (5, 1));
    let mut expanded = run.clone();
    let twin = expanded.add_npc(1, [None; 3]);
    assert_eq!(
        expanded.board.field_occupant(6),
        Some(FieldOccupant::Npc(twin))
    );
    assert_eq!(
        expanded.board.field_occupant(5),
        Some(FieldOccupant::Npc(peppy))
    );
    assert_eq!(expanded.field_overflow(), 1);
    assert!(expanded.set_extra_population(1));
    assert_eq!(expanded.field_overflow(), 0);
    assert!(run.has_overflow_occupants());
    assert_eq!(run.board.field()[4], Some(unit));
    assert_eq!(run.board.field_occupant(5), Some(FieldOccupant::Npc(peppy)));
    assert_eq!(run.board.bench(), &[None]);
    assert!(run.board.overflow().is_empty());
    run.swap_positions(Position::Field(4), Position::Bench(0))
        .unwrap();
    assert!(!run.has_overflow_occupants());
    assert_eq!(run.board.field().len(), 5);
    assert_eq!(run.board.field_occupant(4), Some(FieldOccupant::Npc(peppy)));
    assert_eq!(run.board.bench()[0], Some(BenchOccupant::Unit(unit)));
}

#[test]
fn short_front_row_cannot_grow_by_requesting_back_slots() {
    let mut run = crate::tests::state();
    assert!(run.set_extra_population(1));
    assert_eq!(run.board.front().len(), 1);
    assert!(run.board.back().is_empty());
    assert!(run.set_extra_population(0));
}

#[test]
fn standard_back_row_can_expand_without_preallocating_extra_slots() {
    let mut run = RunState::empty(
        Layout {
            offers: 5,
            field: 10,
            bench: 9,
        },
        crate::tests::fixtures(),
    );
    crate::tests::place_front(&mut run);
    let front = run.board.front()[0];
    assert!(run.set_extra_population(3));
    assert_eq!(run.board.back().len(), 9);
    assert_eq!(run.board.front()[0], front);
    assert!(run.set_extra_population(4));
    assert_eq!(run.board.back().len(), 9);

    assert!(run.set_extra_population(0));
    assert_eq!(
        run.swap_positions(Position::Field(0), Position::Overflow(0)),
        Err(PositionError::InvalidSlot)
    );
    assert_eq!(run.board.front()[0], front);
}

#[test]
fn duplicates_are_rejected_before_writing_but_can_replace_each_other() {
    let mut run = RunState::empty(
        Layout {
            offers: 0,
            field: 3,
            bench: 1,
        },
        crate::tests::fixtures(),
    );
    run.set_shop_progress(3, 0);
    let character = crate::tests::character(0);
    let one = run.insert_unit(Unit {
        character,
        stars: 1,
    });
    let two = run.insert_unit(Unit {
        character,
        stars: 2,
    });
    let three = run.insert_unit(Unit {
        character,
        stars: 3,
    });
    let other = run.insert_unit(Unit {
        character: crate::tests::character(1),
        stars: 1,
    });
    let field = Position::Field;
    let bench = Position::Bench(0);
    run.set_position(field(0), Some(one)).unwrap();
    assert_eq!(
        run.set_position(field(2), Some(two)),
        Err(PositionError::CharacterAlreadyFielded)
    );
    run.set_position(field(1), Some(other)).unwrap();
    run.set_position(bench, Some(two)).unwrap();
    let overflow = run.board.reward_position();
    run.set_position(overflow, Some(three)).unwrap();

    for pos in [bench, overflow] {
        for target in [field(1), field(2)] {
            assert_eq!(
                run.swap_positions(pos, target),
                Err(PositionError::CharacterAlreadyFielded)
            );
            assert_eq!(
                run.swap_positions(target, pos),
                Err(PositionError::CharacterAlreadyFielded)
            );
        }
    }
    assert_eq!(run.board.field(), &[Some(one), Some(other), None]);
    assert_eq!(
        run.board.bench(),
        &[Some(crate::board::BenchOccupant::Unit(two))]
    );
    assert_eq!(
        run.board.overflow(),
        &[Some(crate::board::BenchOccupant::Unit(three))]
    );

    run.swap_positions(field(0), bench).unwrap();
    assert_eq!(
        run.board.bench(),
        &[Some(crate::board::BenchOccupant::Unit(one))]
    );
    assert_eq!(run.board.field()[0], Some(two));
    run.swap_positions(bench, field(0)).unwrap();
    assert_eq!(run.board.field()[0], Some(one));
    run.swap_positions(field(0), bench).unwrap();
    run.swap_positions(field(0), field(1)).unwrap();
    run.swap_positions(overflow, field(1)).unwrap();
    assert_eq!(run.board.field(), &[Some(other), Some(three), None]);
    assert_eq!(
        run.board.overflow(),
        &[Some(crate::board::BenchOccupant::Unit(two))]
    );
    run.sell_unit(three);
    run.swap_positions(bench, field(2)).unwrap();
    assert_eq!(run.board.field(), &[Some(other), None, Some(one)]);
}
