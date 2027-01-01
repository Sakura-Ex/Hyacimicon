use super::WEALTH_DIAMOND;
use crate::RunState;

#[test]
fn crafting_wealth_diamonds_updates_population_and_back_slots() {
    let mut run = RunState::empty(
        crate::Layout {
            field: 10,
            bench: 2,
            offers: 1,
        },
        crate::tests::fixtures(),
    );
    crate::tests::place_front(&mut run);
    let unit = run.board.field()[0].unwrap();
    let initial = run.population_limit();
    let [blue, red] = [350602, 350601].map(|id| run.add_equipment(id));
    assert!(run.combine_in_bag(blue, red));
    assert_eq!(run.population_limit(), initial + 1);

    for _ in 0..2 {
        let red = run.add_equipment(350601);
        assert!(run.equip_from_bag(red, unit));
    }
    assert_eq!(run.population_limit(), initial + 2);

    let copy = run.grant_reward_unit(*run.unit(unit));
    for owner in [unit, copy] {
        let blue = run.add_equipment(350602);
        assert!(run.equip_from_bag(blue, owner));
    }
    run.grant_reward_unit(*run.unit(unit));
    assert_eq!(run.unit(unit).stars, 2);
    assert_eq!(run.population_limit(), initial + 3);
    assert_eq!(run.board.field().len(), 13);
    assert_eq!(run.items.equipment().len(), 3);
    assert!(
        run.items
            .equipment()
            .iter()
            .all(|e| e.definition_id == WEALTH_DIAMOND)
    );
}
