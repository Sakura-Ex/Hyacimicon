use crate::*;
use crate::{
    board::{CharacterCatalog, CharacterSpec},
    items::EquipmentLocation,
    traits::TraitKind,
};
use Position::*;

#[test]
fn manual_choice_then_promotion_and_same_character_swap() {
    let mut catalog = CharacterCatalog::new([
        vec![],
        vec![],
        vec![],
        vec![],
        vec![CharacterSpec { max_stars: 3 }; 2],
    ]);
    catalog.bind_s2_roles(&[121302, 141402]).unwrap();
    let character = catalog.character_id(5, 0);
    let trait_ids = [200602, 200402, 201002, 200802];
    let options = trait_ids.map(|id| catalog.define_s2_trait(id, TraitKind::Style, [1]).unwrap());
    let mut run = RunState::empty(
        Layout {
            field: 5,
            bench: 4,
            offers: 1,
        },
        catalog.into(),
    );
    assert!(run.enable_imbibitor(character, options));
    for (position, stars) in [(Field(0), 2), (Bench(0), 2), (Bench(1), 1), (Bench(2), 1)] {
        crate::tests::place_unit(&mut run, position, character, stars);
    }
    assert_eq!(run.imbibitor_options(), options);
    assert!(run.imbibitor_traits().is_empty());
    assert!(options.iter().all(|&id| run.traits.status(id).members == 0));
    let (source, companion) = run.twin_dragons().unwrap();
    let summon = run.add_equipment(355200602);
    assert!(run.equip_from_bag(summon, source));
    assert!(run.choose_imbibitor_trait(options[0]));
    assert_eq!(run.items.equipment()[0].location, EquipmentLocation::Bag);
    assert_eq!(run.battle_trait_ids(character), [200602]);
    run.add_extra_trait(character, options[0]);
    assert_eq!(run.battle_trait_ids(character), [200602]);
    assert_eq!(run.traits.status(options[0]).members, 1);
    assert!(run.choose_imbibitor_trait(options[1]));
    assert_eq!(run.battle_trait_ids(character), [200602, 200402]);
    assert_eq!(run.traits.status(options[0]).members, 1);
    run.remove_extra_trait(character, options[0]);
    assert_eq!(run.traits.status(options[0]).members, 0);
    assert_eq!(run.imbibitor_traits(), [options[1]]);
    assert_eq!(run.battle_trait_ids(character), [200402]);
    assert_eq!(run.unit(companion).stars, 2);
    let healing = run.add_equipment(355201002);
    assert!(run.equip_from_bag(healing, source));
    let item = run.add_equipment(42);
    assert!(run.equip_from_bag(item, companion));
    run.set_offer(0, Some(character));
    run.set_coins(5);
    let promoted = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.unit(promoted).stars, 3);
    assert!(
        run.items
            .equipment()
            .iter()
            .any(|piece| piece.instance_id == healing && piece.location == EquipmentLocation::Bag)
    );
    assert_eq!(run.twin_dragons(), Some((source, companion)));
    assert_eq!(run.unit(companion).stars, 3);
    assert_eq!(run.equipment_slot_count(companion), 3);
    assert_eq!(run.battle_equipment(promoted)[0].instance_id, item);
    assert_eq!(run.imbibitor_paths().unwrap().len(), 4);
    assert_eq!(run.imbibitor_traits(), options);
    assert_eq!(run.battle_trait_ids(character), trait_ids);
    assert!(
        run.battle_trait_ids(run.unit(companion).character)
            .is_empty()
    );
    assert!(run.imbibitor_options().is_empty());
    assert!(!run.choose_imbibitor_trait(options[2]));
    assert!(options.iter().all(|&id| run.traits.status(id).members == 1));
    crate::tests::place_unit(&mut run, Bench(0), character, 1);
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(
        options.map(|id| run.traits.status(id).members),
        [0, 1, 0, 0]
    );
    assert_eq!(run.battle_trait_ids(character), [200402]);
    run.swap_positions(Field(0), Bench(0)).unwrap();
    run.sell_unit(promoted);
    assert!(run.battle_trait_ids(character).is_empty());
    assert!(run.twin_dragons().is_none());
    assert!(run.board.back()[0].is_none());
    assert!(
        run.items
            .equipment()
            .iter()
            .all(|piece| piece.location == EquipmentLocation::Bag)
    );
    assert!(options.iter().all(|&id| run.traits.status(id).members == 0));
}
