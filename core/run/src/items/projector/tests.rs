use crate::*;
use crate::{
    items::{Consumable, CrystalQuality, CrystalReward, ProjectorKind},
    shop::CardPool,
};

fn setup(cost: u8, charges: usize, item: Consumable) -> (RunState, CharacterId) {
    let pool = CardPool::new(crate::tests::catalog([1; 5], 3));
    let character = pool.character_id(cost, 0);
    let mut run = RunState::with_card_pool(
        Layout {
            offers: 2,
            field: 1,
            bench: 1,
        },
        pool,
    );
    let crystal = run.add_crystal(
        CrystalQuality::Blue,
        vec![CrystalReward::Item(item); charges],
    );
    run.open_crystal(crystal).unwrap();
    (run, character)
}

#[test]
fn projector_copies_low_cost_units_at_one_star() {
    assert!(ProjectorKind::Perfect.accepts(6));
    for (kind, item, max) in [
        (ProjectorKind::Intern, Consumable::InternProjector, 1),
        (ProjectorKind::Employee, Consumable::EmployeeProjector, 3),
        (ProjectorKind::Perfect, Consumable::PerfectProjector, 5),
    ] {
        for cost in 1..=5 {
            let (mut run, character) = setup(cost, 1, item);
            let id = crate::tests::place_unit(&mut run, Position::Field(0), character, 2);
            let gear = run.add_equipment(42);
            assert!(run.equip_from_bag(gear, id));
            let before = run.card_pool().unwrap().remaining(character);
            let eligible = cost <= max;
            assert_eq!(run.can_use_projector(kind, id), eligible);
            assert_eq!(run.use_projector(kind, id), eligible);
            assert_eq!(run.items.projector_uses(kind), u32::from(!eligible));
            assert_eq!(
                run.card_pool().unwrap().remaining(character),
                before - u32::from(eligible)
            );
            assert_eq!(run.items.equipment().len(), 1);
            if eligible {
                let copy = run.board.bench()[0].unwrap().unit().unwrap();
                assert_eq!(
                    *run.unit(copy),
                    Unit {
                        character,
                        stars: 1
                    }
                );
                assert!(!run.can_use_projector(kind, id));
                assert!(!run.use_projector(kind, id));
            } else {
                assert_eq!(run.board.bench()[0], None);
            }
        }
    }
}

#[test]
fn full_bench_requires_an_immediate_promotion() {
    let (mut run, character) = setup(3, 2, Consumable::EmployeeProjector);
    let field = crate::tests::place_unit(&mut run, Position::Field(0), character, 1);
    let other = crate::tests::place_unit(&mut run, Position::Bench(0), character, 2);
    assert!(!run.can_use_projector(ProjectorKind::Employee, field));
    assert!(!run.use_projector(ProjectorKind::Employee, field));
    assert_eq!(run.items.projector_uses(ProjectorKind::Employee), 2);
    assert_eq!(run.card_pool().unwrap().remaining(character), 14);
    assert_eq!(run.unit_slots().len(), 2);
    run.sell_unit(other);
    assert!(!run.can_use_projector(ProjectorKind::Employee, other));
    assert!(!run.use_projector(ProjectorKind::Employee, other));
    crate::tests::place_unit(&mut run, Position::Bench(0), character, 1);
    assert!(run.can_use_projector(ProjectorKind::Employee, field));
    assert!(run.use_projector(ProjectorKind::Employee, field));
    assert_eq!(run.unit(field).stars, 2);
    assert_eq!(run.items.projector_uses(ProjectorKind::Employee), 1);
    assert_eq!(run.unit_slots().len(), 3);
    assert_eq!(run.board.bench()[0], None);
    assert!(run.board.overflow().is_empty());
    assert_eq!(run.card_pool().unwrap().remaining(character), 15);
}

#[test]
fn perfect_projector_can_borrow_from_an_empty_pool() {
    let (mut run, character) = setup(5, 1, Consumable::PerfectProjector);
    let field = crate::tests::place_unit(&mut run, Position::Field(0), character, 3);
    assert_eq!(run.card_pool().unwrap().remaining(character), 0);
    assert!(run.can_use_projector(ProjectorKind::Perfect, field));
    assert!(run.use_projector(ProjectorKind::Perfect, field));
    run.sell_unit(field);
    assert_eq!(run.card_pool().unwrap().remaining(character), 8);
}
