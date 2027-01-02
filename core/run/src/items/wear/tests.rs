use super::*;

#[test]
fn incompatible_products_return_to_the_bag() {
    let mut run = crate::tests::state();
    crate::tests::place_front(&mut run);
    let unit = run.board.field()[0].unwrap();
    let unique = run.add_equipment(35030308);
    assert!(run.equip_from_bag(unique, unit));
    for (a, b, product) in [(350208, 350203, 35030308), (350204, 350204, 35030404)] {
        let [held, incoming] = [a, b].map(|id| run.add_equipment(id));
        assert!(run.equip_from_bag(held, unit));
        assert!(run.equip_from_bag(incoming, unit));
        let piece = run.items.equipment().last().unwrap();
        assert_eq!(piece.instance_id, held);
        assert_eq!(piece.definition_id, product);
        assert_eq!(piece.location, EquipmentLocation::Bag);
        assert!(!run.equip_from_bag(held, unit));
    }
    let radiant = run.add_equipment(35040404);
    assert!(!run.equip_from_bag(radiant, unit));
}
