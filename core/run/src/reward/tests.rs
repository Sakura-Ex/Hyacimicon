use super::*;
use crate::{
    effect::Reward,
    items::{EquipmentCatalog, EquipmentKind, ReforgePool},
};

#[test]
fn draw_once_for_copies_and_once_per_random_item() {
    let mut run = crate::tests::state().with_equipment_catalog(
        EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![1, 2, 3], vec![], vec![], vec![], [10, 11]),
            Default::default(),
        )
        .into(),
    );
    let copies = |count| Reward::EquipmentCopies {
        pool: &[1, 2, 3],
        count,
    };
    run.grant_effect_reward(copies(0), &mut |_| panic!("no draw for zero copies"));
    let mut choices = [2, 0, 1, 2].into_iter();
    let mut draw = |n| {
        assert_eq!(n, 3);
        choices.next().unwrap()
    };
    run.grant_effect_reward(copies(3), &mut draw);
    run.grant_effect_reward(Reward::Random(EquipmentKind::Basic, 3), &mut draw);
    assert!(choices.next().is_none());
    assert!(
        run.items
            .equipment()
            .iter()
            .map(|item| item.definition_id)
            .eq([3, 3, 3, 1, 2, 3])
    );
    for (i, item) in run.items.equipment().iter().enumerate() {
        assert!(
            run.items.equipment()[..i]
                .iter()
                .all(|other| other.instance_id != item.instance_id)
        );
    }
}

#[test]
fn receipts_reflect_replacement_by_earlier_items_in_the_same_bundle() {
    let mut run = crate::tests::state();
    let coins = run.economy.coins();
    let precise = Consumable::PrecisionWrench;
    let ordinary = Consumable::RemovalWrench;
    let actual = run.grant_bundle(Box::new([
        ResolvedReward::Item(ordinary),
        ResolvedReward::Item(precise),
        ResolvedReward::Item(ordinary),
    ]));
    assert_eq!(
        &*actual,
        &[
            RewardReceipt::Item(ordinary),
            RewardReceipt::Item(precise),
            RewardReceipt::Coins(1)
        ]
    );
    run.grant_copies(ResolvedReward::Item(ordinary), 3);
    assert_eq!(run.economy.coins(), coins + 4);
    assert_eq!(run.items.removal_wrench_uses(), 1);
}
