use super::*;
use crate::{
    CharacterCatalog, CharacterSpec, Consumable, CrystalQuality, CrystalReward, EquipmentCatalog,
    EquipmentLocation, Layout, Position::*, ReforgePool, TraitKind, Unit,
};

fn setup(n: usize) -> (RunState, TraitId) {
    setup_pool(n, vec![1, 2, 3], vec![10, 11])
}

fn setup_pool(n: usize, basic: Vec<u32>, advanced: Vec<u32>) -> (RunState, TraitId) {
    let count = basic.len();
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 8],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let id = catalog.define_trait(TraitKind::Style, TIERS);
    for i in 0..8 {
        catalog.set_innate_traits(catalog.character_id(1, i), [id]);
    }
    let gear = EquipmentCatalog::new(
        [(1, 3, 10), (2, 3, 11)],
        ReforgePool::new(basic, advanced, vec![12], vec![], [13, 14]),
        [(10, 12)].into(),
    );
    let mut run = RunState::empty(
        Layout {
            field: 10,
            bench: 9,
            offers: 0,
        },
        catalog.into(),
    )
    .with_equipment_catalog(gear.into());
    assert!(run.set_shop_progress(8, 0));
    for i in 0..n {
        let character = run.catalog().character_id(1, i);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(i), Some(unit)).unwrap();
    }
    let mut rolls = [0, 1, 0].into_iter();
    assert!(run.enable_aha(id, |bound| {
        assert_eq!(bound, count);
        rolls.next().unwrap()
    }));
    assert_eq!(rolls.len(), 0);
    (run, id)
}

#[test]
fn slots_follow_tiers_without_rerolling_or_losing_gear() {
    let (mut run, id) = setup(8);
    assert!(!run.enable_aha(id, |_| unreachable!()));
    assert_eq!(run.aha_stars(), 4);
    assert_eq!(run.aha_slots()[3], None);
    let gear = run.add_aha_equipment(11).unwrap();
    assert!(run.equip_aha(gear));
    let slots = run.aha_slots().to_vec();
    assert_eq!(slots[3].unwrap().instance_id, gear);
    let extra = run.add_aha_equipment(10).unwrap();
    for (i, stars) in [(7, 3), (6, 3), (5, 2), (4, 1), (3, 1), (2, 0)] {
        run.swap_positions(Field(i), Bench(i)).unwrap();
        assert_eq!(run.aha_stars(), stars);
        assert_eq!(run.aha_slots(), &slots[..stars]);
        assert!(!run.equip_aha(extra));
    }
    for i in 2..8 {
        run.swap_positions(Bench(i), Field(i)).unwrap();
    }
    assert_eq!(run.aha_slots(), slots);
    assert_eq!(run.aha_bag()[0].instance_id, extra);
}

#[test]
fn full_slots_merge_left_to_right_without_touching_normal_gear() {
    let (mut run, _) = setup(6);
    let unit = run.field()[0].unwrap();
    let normal = run.add_equipment(1);
    assert!(run.equip_from_bag(normal, unit));
    let normal_material = run.add_equipment(3);
    let before = run.equipment().to_vec();
    let slots = run.aha_slots().to_vec();
    assert!(run.add_aha_equipment(12).is_none());
    assert!(run.add_aha_equipment(999).is_none());
    let material = run.add_aha_equipment(3).unwrap();
    assert!(run.equip_aha(material));
    assert!(!run.equip_aha(material));
    assert_eq!(run.aha_slots()[0].unwrap().definition_id, 10);
    assert_eq!(
        run.aha_slots()[0].unwrap().instance_id,
        slots[0].unwrap().instance_id
    );
    assert_eq!(run.aha_slots()[1..], slots[1..]);
    let next = run.add_aha_equipment(3).unwrap();
    assert!(run.equip_aha(next));
    assert_eq!(run.aha_slots()[1].unwrap().definition_id, 11);
    assert_eq!(run.equipment(), before);
    let aha = run.aha_slots().to_vec();
    assert!(run.equip_from_bag(normal_material, unit));
    assert_eq!(run.equipment()[0].definition_id, 10);
    assert_eq!(run.aha_slots(), aha);
    assert!(run.aha_bag().is_empty());
}

#[test]
fn special_wrench_is_single_use_and_only_returns_aha_pieces() {
    let (mut run, _) = setup(6);
    let unit = run.field()[0].unwrap();
    let normal = run.add_equipment(1);
    assert!(run.equip_from_bag(normal, unit));
    let drop = run.add_crystal(
        CrystalQuality::White,
        [
            Consumable::AhaRemovalWrench,
            // 先领普通扳手，精密扳手到手后新发的普通扳手会兑换为金币。
            Consumable::RemovalWrench,
            Consumable::PrecisionWrench,
            Consumable::AhaRemovalWrench,
        ]
        .map(CrystalReward::Item),
    );
    run.open_crystal(drop).unwrap();
    let wrench = run.consumables()[0].id;
    let precision = run.consumables()[1].id;
    let spare = run.consumables()[2].id;
    let original: Vec<_> = run.aha_slots().iter().flatten().copied().collect();
    assert!(!run.use_aha_removal_wrench(precision));
    assert!(!run.use_precision_wrench(wrench, unit));
    assert!(run.use_aha_removal_wrench(wrench));
    assert_eq!(run.aha_bag(), original);
    assert_eq!(run.aha_slots(), [None; 3]);
    assert_eq!(
        run.equipment()[0].location,
        EquipmentLocation::Equipped { unit, slot: 0 }
    );
    assert_eq!(run.removal_wrench_uses(), 1);
    assert!(!run.use_aha_removal_wrench(spare));
    assert!(run.equip_aha(original[1].instance_id));
    assert!(!run.use_aha_removal_wrench(wrench));
    assert!(run.use_removal_wrench(unit));
    assert_eq!(run.aha_slots()[0], Some(original[1]));
    assert_eq!(run.aha_bag(), [original[0], original[2]]);
    assert_eq!(run.consumables().len(), 2);
}

#[test]
fn wrench_skips_unseen_slots_and_inactive_aha_preserves_inventory() {
    let (mut run, _) = setup(6);
    let third = run.aha_slots()[2];
    for i in 2..6 {
        run.swap_positions(Field(i), Bench(i)).unwrap();
    }
    run.grant_consumable(Consumable::AhaRemovalWrench);
    let wrench = run.consumables()[0].id;
    assert!(!run.use_aha_removal_wrench(wrench));
    run.swap_positions(Bench(2), Field(2)).unwrap();
    assert!(run.use_aha_removal_wrench(wrench));
    assert_eq!(run.aha_bag().len(), 3);
    assert_eq!(run.aha_bag()[2], third.unwrap());
    let (mut low, _) = setup(3);
    low.grant_consumable(Consumable::AhaRemovalWrench);
    assert!(low.use_aha_removal_wrench(low.consumables()[0].id));
    assert_eq!(low.aha_bag().len(), 1);
    for i in 3..5 {
        let character = low.catalog().character_id(1, i);
        let unit = low.insert_unit(Unit {
            character,
            stars: 1,
        });
        low.set_position(Field(i), Some(unit)).unwrap();
    }
    assert_eq!(low.aha_slots()[0], None);
    assert_eq!(low.aha_slots()[1].unwrap().definition_id, 2);
}

fn furnace_setup() -> (RunState, ConsumableId, ConsumableId) {
    let (mut run, _) = setup_pool(6, vec![1, 2, 3, 4, 5, 6], vec![10, 11, 20, 21, 22]);
    let drop = run.add_crystal(
        CrystalQuality::Blue,
        [
            Consumable::AhaFurnace,
            Consumable::Furnace,
            Consumable::AhaFurnace,
            Consumable::AhaRemovalWrench,
        ]
        .map(CrystalReward::Item),
    );
    run.open_crystal(drop).unwrap();
    let first = run.consumables()[0].id;
    let second = run.consumables()[1].id;
    (run, first, second)
}

#[test]
fn furnace_previews_are_stable_per_item_and_target_and_charge_once() {
    let (mut run, first, second) = furnace_setup();
    let before = run.aha_slots().to_vec();
    let id = before[1].unwrap().instance_id;
    let other = before[0].unwrap().instance_id;
    let wrench = run.consumables()[2].id;
    let bag = run.add_aha_equipment(3).unwrap();
    let ordinary = run.add_equipment(2);
    assert_eq!(run.view_aha_furnace(first, bag, |_| unreachable!()), None);
    assert_eq!(run.view_aha_furnace(wrench, id, |_| unreachable!()), None);
    assert!(!run.use_aha_furnace(first, id, 0));
    let offers = run.view_aha_furnace(first, id, |_| 0).unwrap();
    assert_eq!(offers, [1, 3, 4, 5]);
    assert_eq!(
        run.view_aha_furnace(second, id, |n| n - 1),
        Some([6, 5, 4, 3])
    );
    assert_eq!(
        run.view_aha_furnace(first, other, |_| 0),
        Some([2, 3, 4, 5])
    );
    assert_eq!(
        run.view_aha_furnace(first, id, |_| unreachable!()),
        Some(offers)
    );
    assert!(!run.use_aha_furnace(first, id, 4));
    assert_eq!(run.aha_slots(), before);
    assert_eq!(run.consumables().len(), 3);
    assert!(run.use_aha_furnace(first, id, 2));
    assert_eq!(
        run.aha_slots()[1],
        Some(AhaEquipment {
            instance_id: id,
            definition_id: 4
        })
    );
    assert_eq!(run.aha_slots()[0], before[0]);
    assert_eq!(run.aha_slots()[2], before[2]);
    assert!(!run.use_aha_furnace(first, other, 0));
    assert!(!run.use_aha_furnace(second, id, 0));
    assert_eq!(run.view_aha_furnace(second, id, |_| 0), Some([1, 2, 3, 5]));
    assert_eq!(run.consumables().len(), 2);
    assert_eq!(run.aha_bag()[0].instance_id, bag);
    assert_eq!(run.furnace_uses(), 1);
    assert_eq!(run.equipment()[0].instance_id, ordinary);
    assert_eq!(run.equipment()[0].definition_id, 2);
}

#[test]
fn crafting_discards_old_choices_and_locked_or_removed_gear_cannot_be_reforged() {
    let (mut run, first, second) = furnace_setup();
    let target = run.aha_slots()[0].unwrap().instance_id;
    run.view_aha_furnace(first, target, |_| 0).unwrap();
    let material = run.add_aha_equipment(3).unwrap();
    assert!(run.equip_aha(material));
    assert!(!run.use_aha_furnace(first, target, 0));
    assert_eq!(
        run.view_aha_furnace(first, target, |_| 0),
        Some([11, 20, 21, 22])
    );
    assert!(run.use_aha_furnace(first, target, 1));
    assert_eq!(run.aha_slots()[0].unwrap().definition_id, 20);
    let third = run.aha_slots()[2].unwrap().instance_id;
    run.view_aha_furnace(second, third, |_| 0).unwrap();
    run.swap_positions(Field(5), Bench(0)).unwrap();
    assert!(!run.use_aha_furnace(second, third, 0));
    assert_eq!(
        run.view_aha_furnace(second, third, |_| unreachable!()),
        None
    );
    let wrench = run.consumables()[1].id;
    assert!(run.use_aha_removal_wrench(wrench));
    assert!(!run.use_aha_furnace(second, third, 1));
    assert_eq!(run.consumables()[0].id, second);
}

#[test]
fn insufficient_alternatives_leave_furnace_and_gear_untouched() {
    let (mut run, _) = setup_pool(3, vec![1, 2, 3, 4], vec![10, 11]);
    run.grant_consumable(Consumable::AhaFurnace);
    let furnace = run.consumables()[0].id;
    let original = run.aha_slots()[0].unwrap();
    assert_eq!(
        run.view_aha_furnace(furnace, original.instance_id, |_| unreachable!()),
        None
    );
    assert!(!run.use_aha_furnace(furnace, original.instance_id, 0));
    assert_eq!(run.consumables()[0].id, furnace);
    assert_eq!(run.aha_slots()[0], Some(original));
}

#[test]
fn privilege_card_upgrades_one_aha_piece_and_invalidates_its_reforge_choices() {
    let (mut run, furnace, _) = furnace_setup();
    let drop = run.add_crystal(
        CrystalQuality::Gold,
        [
            Consumable::AhaPrivilegeCard,
            Consumable::PrivilegeCard,
            Consumable::AhaPrivilegeCard,
        ]
        .map(CrystalReward::Item),
    );
    run.open_crystal(drop).unwrap();
    let cards = run.consumables().to_vec();
    let spare = cards[3].id;
    let ordinary = cards[4].id;
    let card = cards[5].id;
    let normal = run.add_equipment(10);
    for _ in 0..2 {
        let material = run.add_aha_equipment(3).unwrap();
        assert!(run.equip_aha(material));
    }
    let target = run.aha_slots()[0].unwrap().instance_id;
    let other = run.aha_slots()[1].unwrap();
    assert_eq!(other.definition_id, 11);
    let untouched = run.aha_slots()[2];
    assert!(!run.use_privilege_card(card, normal));
    assert!(!run.use_aha_privilege_card(ordinary, target));
    assert!(!run.use_aha_privilege_card(card, other.instance_id));
    assert!(!run.use_aha_privilege_card(card, untouched.unwrap().instance_id));
    assert_eq!(run.consumables(), cards);
    run.view_aha_furnace(furnace, target, |_| 0).unwrap();
    assert!(run.use_aha_privilege_card(card, target));
    assert_eq!(run.aha_slots(), &[None, Some(other), untouched]);
    assert_eq!(
        run.aha_bag(),
        &[AhaEquipment {
            instance_id: target,
            definition_id: 12
        }]
    );
    assert_eq!(run.consumables(), &cards[..5]);
    assert_eq!(run.equipment()[0].definition_id, 10);
    assert!(run.equip_aha(target));
    assert!(!run.use_aha_furnace(furnace, target, 0));
    assert!(!run.use_aha_privilege_card(spare, target));
    assert_eq!(run.aha_slots()[0].unwrap().definition_id, 12);
    assert_eq!(run.consumables(), &cards[..5]);
}

#[test]
fn privilege_card_rejects_bag_and_locked_slots_without_spending() {
    let (mut run, _) = setup(8);
    run.grant_consumable(Consumable::AhaPrivilegeCard);
    let card = run.consumables()[0];
    let target = run.add_aha_equipment(10).unwrap();
    assert!(!run.use_aha_privilege_card(card.id, target));
    assert!(run.equip_aha(target));
    run.swap_positions(Field(7), Bench(0)).unwrap();
    assert!(!run.use_aha_privilege_card(card.id, target));
    assert_eq!(run.consumables(), &[card]);
    run.swap_positions(Bench(0), Field(7)).unwrap();
    assert!(run.use_aha_privilege_card(card.id, target));
    assert_eq!(run.aha_slots()[3], None);
    assert_eq!(run.aha_bag()[0].instance_id, target);
    assert!(run.consumables().is_empty());
}

#[test]
fn aha_bonus_requires_activation_and_one_visible_template_choice() {
    let (mut run, _) = setup(3);
    run.bind_effects(
        crate::EffectSource::Advantage(1),
        &[crate::effect::Effect::Replace(
            crate::effect::Replacement::AhaTemplates {
                damage: 40,
                choices: 4,
            },
        )],
    );
    let options = [[1, 2, 3], [3, 1, 2], [2, 1, 3], [1, 3, 2]];
    assert_eq!(run.investment_bonuses().aha_damage, 40);
    assert!(!run.choose_aha_template(&options[..3], 1));
    assert!(run.choose_aha_template(&options, 1));
    assert_eq!(run.aha_slots().len(), 1);
    for i in 3..6 {
        let character = run.catalog().character_id(1, i);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(i), Some(unit)).unwrap();
    }
    assert_eq!(
        run.aha_slots()
            .iter()
            .flatten()
            .map(|p| p.definition_id)
            .collect::<Vec<_>>(),
        options[1]
    );
    assert!(!run.choose_aha_template(&options, 2));
}

fn prepare_delight() -> RunState {
    use crate::effect::{Effect, Replacement};

    let (mut run, _) = setup_pool(8, vec![1, 2, 3, 4, 5], vec![10, 11]);
    run.grant_consumable(Consumable::AhaRemovalWrench);
    assert!(run.use_aha_removal_wrench(run.consumables()[0].id));
    run.bind_effects(
        crate::InvestmentId::from_id(240901).unwrap().into(),
        &[Effect::Replace(Replacement::AhaTemplates {
            damage: 40,
            choices: 4,
        })],
    );
    run
}

#[test]
fn delight_restores_a_starter_used_as_material_and_refunds_the_actual_base_once() {
    let mut run = prepare_delight();
    let original = run.aha_bag()[0];
    let extra = run.add_aha_equipment(3).unwrap();
    assert!(run.equip_aha(extra));
    assert!(run.equip_aha(original.instance_id));
    let combined = run.aha_slots()[0].unwrap();
    assert_eq!((combined.instance_id, combined.definition_id), (extra, 10));
    run.grant_consumable(Consumable::AhaPrivilegeCard);
    assert!(run.use_aha_privilege_card(run.consumables()[0].id, extra));
    assert!(run.equip_aha(extra));
    let options = [1, 2, 3, 4].map(|id| [id; 3]);
    assert!(!run.choose_aha_template(&options, 4));
    assert_eq!(run.aha_slots()[0].unwrap().definition_id, 12);
    assert!(run.choose_aha_template(&options, 3));
    let restored = run.aha_slots()[0].unwrap();
    assert_eq!(
        (restored.instance_id, restored.definition_id),
        (original.instance_id, 4)
    );
    assert!(!run.choose_aha_template(&options, 1));
    assert_eq!(run.aha_bag().len(), 3);
    assert_eq!(
        run.aha_bag()
            .iter()
            .filter(|x| x.definition_id == 4)
            .count(),
        2
    );
    assert_eq!(
        run.aha_bag()
            .iter()
            .filter(|x| x.instance_id == extra && x.definition_id == 3)
            .count(),
        1
    );
}

#[test]
fn delight_updates_an_unprocessed_loan_and_the_piece_returned_by_the_wrench() {
    use crate::effect::{Effect, Modifier};
    let mut run = prepare_delight();
    run.bind_effects(
        crate::InvestmentId::from_id(340401).unwrap().into(),
        &[Effect::Modify(Modifier::SharedAha(1))],
    );
    let original = run.aha_bag()[0];
    let unit = run.field()[0].unwrap();
    assert!(run.equip_aha_on_character(original.instance_id, unit));
    let loan = run.equipment()[0];
    let options = [1, 2, 3, 4].map(|id| [id; 3]);
    assert!(run.choose_aha_template(&options, 3));
    assert_eq!(run.equipment().len(), 1);
    assert_eq!(run.equipment()[0].instance_id, loan.instance_id);
    assert_eq!(run.equipment()[0].location, loan.location);
    assert_eq!(run.equipment()[0].definition_id, 4);
    run.grant_consumable(Consumable::RemovalWrench);
    assert!(run.use_removal_wrench(unit));
    assert!(run.equipment().is_empty());
    assert_eq!(run.aha_bag().len(), 3);
    assert!(run.aha_bag().iter().all(|x| x.definition_id == 4));
    assert!(
        run.aha_bag()
            .iter()
            .any(|x| x.instance_id == original.instance_id)
    );
}

#[test]
fn delight_restores_both_starters_in_template_order_after_combining_them() {
    let catalog = std::sync::Arc::new(EquipmentCatalog::new(
        [(1, 2, 10)],
        ReforgePool::new(vec![1, 2, 3, 4], vec![10, 11], vec![12], vec![], [13, 14]),
        Default::default(),
    ));
    for (first, second) in [(0, 1), (1, 0)] {
        let mut run = prepare_delight().with_equipment_catalog(catalog.clone());
        let originals = run.aha_bag().to_vec();
        assert!(run.equip_aha(originals[first].instance_id));
        assert!(run.equip_aha(originals[second].instance_id));
        assert_eq!(run.aha_slots()[0].unwrap().definition_id, 10);
        let options = [[2, 3, 4], [1, 2, 3], [3, 2, 1], [4, 1, 2]];
        assert!(run.choose_aha_template(&options, 0));
        let mut pieces = run.aha_bag().to_vec();
        pieces.extend(run.aha_slots().iter().flatten().copied());
        assert_eq!(pieces.len(), 3);
        for (original, expected) in originals.into_iter().zip(options[0]) {
            assert!(
                pieces
                    .iter()
                    .any(|piece| piece.instance_id == original.instance_id
                        && piece.definition_id == expected)
            );
        }
    }
}

#[test]
fn delight_does_not_recreate_a_piece_consumed_by_ordinary_crafting() {
    use crate::effect::{Effect, Modifier};
    let mut run = prepare_delight();
    run.bind_effects(
        crate::InvestmentId::from_id(340401).unwrap().into(),
        &[Effect::Modify(Modifier::SharedAha(1))],
    );
    let original = run.aha_bag()[0];
    let unit = run.field()[0].unwrap();
    assert!(run.equip_aha_on_character(original.instance_id, unit));
    let component = run.add_equipment(3);
    assert!(run.equip_from_bag(component, unit));
    assert_eq!(run.equipment()[0].definition_id, 10);
    let options = [1, 2, 3, 4].map(|id| [id; 3]);
    assert!(run.choose_aha_template(&options, 3));
    run.grant_consumable(Consumable::RemovalWrench);
    assert!(run.use_removal_wrench(unit));
    assert_eq!(run.equipment().len(), 1);
    assert_eq!(run.equipment()[0].definition_id, 10);
    assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
    assert_eq!(run.aha_bag().len(), 2);
    assert!(
        run.aha_bag()
            .iter()
            .all(|piece| piece.definition_id == 4 && piece.instance_id != original.instance_id)
    );
}

#[test]
fn delight_splits_original_gear_even_after_upgrading_and_keeps_the_bonus_slot() {
    use crate::session::{Action, Decision, MatchSession};
    let (mut run, _) = setup_pool(8, vec![1, 2, 3, 4, 5], vec![10, 11]);
    let extra = run.add_aha_equipment(10).unwrap();
    assert!(run.equip_aha(extra));
    let originals = run.aha_slots().to_vec();
    let materials = [(); 3].map(|_| {
        let id = run.add_aha_equipment(3).unwrap();
        assert!(run.equip_aha(id));
        id
    });
    let target = run.aha_slots()[0].unwrap().instance_id;
    run.grant_consumable(Consumable::AhaPrivilegeCard);
    assert!(run.use_aha_privilege_card(run.consumables()[0].id, target));
    assert!(run.equip_aha(target));
    assert_eq!(run.aha_slots()[0].unwrap().definition_id, 12);
    run.enable_character_offers();
    run.bind_effects(
        crate::EffectSource::Advantage(1),
        &[crate::effect::Effect::Replace(
            crate::effect::Replacement::AhaTemplates {
                damage: 40,
                choices: 4,
            },
        )],
    );
    let mut session = MatchSession::new(run, Default::default())
        .unwrap()
        .into_decisions(|_| 0);
    let (id, Decision::AhaTemplates(options)) = session.decision() else {
        panic!()
    };
    assert_eq!(options, [1, 2, 3, 4]);
    assert!(
        session
            .step(id, Action::Choose(4), |_| unreachable!())
            .is_err()
    );
    assert!(
        session
            .step(id, Action::Wait(0), |_| unreachable!())
            .is_err()
    );
    assert_eq!(session.decision(), (id, Decision::AhaTemplates(options)));
    session
        .step(id, Action::Choose(3), |_| unreachable!())
        .unwrap();
    let run = session.session().run();
    assert_eq!(run.aha_template_count(), 0);
    assert!(run.aha_templates().is_none());
    for (i, original) in originals[..3].iter().enumerate() {
        let item = run.aha_slots()[i].unwrap();
        assert_eq!(item.definition_id, 4);
        assert_eq!(item.instance_id, original.unwrap().instance_id);
    }
    assert_eq!(run.aha_slots()[3], originals[3]);
    assert_eq!(
        run.aha_bag()
            .iter()
            .map(|x| x.instance_id)
            .collect::<Vec<_>>(),
        materials
    );
    assert!(run.aha_bag().iter().all(|x| x.definition_id == 3));
    assert_eq!(session.decision().1, Decision::Preparation);
}
