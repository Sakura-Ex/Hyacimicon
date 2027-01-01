use super::*;

#[test]
fn removal_leaves_stable_ids() {
    let mut run = crate::tests::state();
    let unit = Unit {
        character: crate::tests::character(5),
        stars: 1,
    };
    let first = run.insert_unit(unit);
    let second = run.insert_unit(unit);
    assert_eq!(run.remove_unit(first), unit);
    let third = run.insert_unit(unit);
    assert_ne!(first, third);
    assert_eq!(run.unit(second), &unit);
    assert_eq!(run.unit_slots(), &[None, Some(unit), Some(unit)]);
    run.units.get_mut(second).stars = 2;
    assert_eq!(run.unit(second).stars, 2);
    let ids: Vec<_> = run.units().map(|(id, _)| id).collect();
    assert_eq!(ids, [second, third]);
    run.set_position(crate::Position::Field(0), Some(ids[0]))
        .unwrap();
    assert_eq!(run.board.field(), &[Some(second)]);
}
