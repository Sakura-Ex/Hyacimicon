use crate::{
    Layout,
    Position::*,
    RunState, Unit,
    board::{CharacterCatalog, CharacterSpec},
    items::EquipmentLocation,
    traits::TraitKind,
};

#[test]
fn emblems_follow_the_equipped_copy_and_do_not_duplicate_a_trait() {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 2],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    catalog.bind_s2_roles(&[100402, 122502]).unwrap();
    let break_trait = catalog
        .define_s2_trait(200502, TraitKind::Style, [2])
        .unwrap();
    let traveler = catalog
        .define_s2_trait(100402, TraitKind::Faction, [1])
        .unwrap();
    let welt = catalog.character_id(1, 0);
    let fugue = catalog.character_id(1, 1);
    catalog.set_innate_traits(fugue, [break_trait]);
    let mut run = RunState::empty(
        Layout {
            field: 4,
            bench: 3,
            offers: 1,
        },
        catalog.into(),
    );
    run.set_shop_progress(2, 0);
    let [active, copy, native] = [welt, welt, fugue].map(|character| {
        run.insert_unit(Unit {
            character,
            stars: 1,
        })
    });
    run.set_position(Field(0), Some(active)).unwrap();
    run.set_position(Bench(0), Some(copy)).unwrap();
    run.set_position(Field(1), Some(native)).unwrap();
    let [first, duplicate, other] =
        [355200502, 355200502, 355100402].map(|item| run.add_equipment(item));
    assert!(!run.equip_from_bag(first, native));
    assert!(!run.equip_from_bag(other, native));
    assert!(run.equip_from_bag(first, copy));
    assert!(!run.equip_from_bag(duplicate, copy));
    assert!(run.equip_from_bag(other, copy));
    assert_eq!(run.traits.status(break_trait).members, 1);
    assert!(run.battle_trait_ids(welt).is_empty());
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(run.traits.status(break_trait).active_threshold, 2);
    assert_eq!(run.traits.status(traveler).members, 1);
    assert_eq!(run.battle_trait_ids(welt), [200502, 100402]);
    let mut merged = run.clone();
    assert!(merged.equip_from_bag(duplicate, active));
    merged.grant_reward_character(welt);
    assert_eq!(merged.unit(copy).stars, 2);
    assert_eq!(merged.traits.status(break_trait).members, 2);
    assert!(
        merged
            .items
            .equipment()
            .iter()
            .any(|item| item.instance_id == duplicate && item.location == EquipmentLocation::Bag)
    );
    merged.grant_consumable(crate::items::Consumable::RemovalWrench);
    assert!(merged.use_removal_wrench(copy));
    assert_eq!(merged.traits.status(break_trait).members, 1);
    assert_eq!(merged.traits.status(traveler).members, 0);
    assert!(merged.equip_from_bag(first, copy));
    merged.grant_consumable(crate::items::Consumable::Furnace);
    assert!(merged.use_furnace(
        crate::items::ReforgeTarget::Character(copy),
        |_| unreachable!()
    ));
    assert_eq!(merged.traits.status(break_trait).members, 1);

    assert!(run.equip_from_bag(duplicate, active));
    run.add_extra_trait(welt, break_trait);
    for id in [first, duplicate] {
        assert!(
            run.items
                .equipment()
                .iter()
                .any(|piece| piece.instance_id == id && piece.location == EquipmentLocation::Bag)
        );
    }
    assert_eq!(run.traits.status(traveler).members, 1);
    assert_eq!(run.traits.status(break_trait).members, 2);
    assert!(!run.equip_from_bag(first, copy));
    run.remove_extra_trait(welt, break_trait);
    assert_eq!(run.traits.status(break_trait).members, 1);
    run.sell_unit(copy);
    assert_eq!(run.traits.status(traveler).members, 0);
    assert_eq!(run.drain_trait_changes().count(), 0);

    // 先消耗下标更小的材料，成品仍沿用身上材料的实例。
    let [b, a] = [350602, 350207].map(|item| run.add_equipment(item));
    let mut repeated = run.clone();
    assert!(repeated.equip_from_bag(first, active));
    for (state, unit) in [(&mut run, native), (&mut repeated, active)] {
        assert!(state.equip_from_bag(a, unit));
        assert!(state.equip_from_bag(b, unit));
        assert!(
            !state
                .items
                .equipment()
                .iter()
                .any(|piece| piece.instance_id == b)
        );
        let result = state
            .items
            .equipment()
            .iter()
            .find(|piece| piece.instance_id == a)
            .unwrap();
        assert_eq!(result.definition_id, 355200502);
        assert_eq!(result.location, EquipmentLocation::Bag);
        assert_eq!(state.traits.status(break_trait).members, 1);
    }
    assert!(run.equip_from_bag(a, active));
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(run.traits.status(break_trait).members, 2);
}
