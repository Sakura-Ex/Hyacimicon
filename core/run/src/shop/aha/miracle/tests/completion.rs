use super::*;
use crate::{
    Position,
    items::{EquipmentCatalog, ReforgePool},
};

fn gear_run() -> RunState {
    reward_run().0.with_equipment_catalog(
        EquipmentCatalog::new(
            [(1, 1, 10), (1, 2, 11), (1, 3, 11), (2, 3, 12)],
            ReforgePool::new(vec![1, 2, 3, 4], vec![10, 11, 12], vec![], vec![], [20, 21]),
            Default::default(),
        )
        .into(),
    )
}

#[test]
fn completion_draws_a_bag_piece_then_a_distinct_product() {
    let mut run = gear_run();
    let worn = run.add_equipment(1);
    assert!(run.equip_from_bag(worn, run.board.field()[0].unwrap()));
    run.add_aha_equipment(1).unwrap();
    let aha = run.items.aha_bag()[0];
    run.add_equipment(4);
    run.add_equipment(10);
    run.add_equipment(2);
    let chosen = run.add_equipment(1);
    let mut expected = run.items.equipment().to_vec();
    expected
        .iter_mut()
        .find(|item| item.instance_id == chosen)
        .unwrap()
        .definition_id = 11;
    let product = offer(&mut run, 314);
    let mut calls = 0;
    assert_eq!(
        run.buy_aha_offer(|n| {
            calls += 1;
            assert_eq!(n, 2);
            1
        }),
        Ok(product)
    );
    assert_eq!(calls, 2);
    assert_eq!(run.items.equipment(), expected);
    assert_eq!(run.items.aha_bag(), &[aha]);
    assert_eq!(run.economy.coins(), 97);
}

#[test]
fn ascended_completion_consumes_one_valid_pair_or_leaves_the_offer() {
    let mut run = gear_run();
    run.shop.miracle_ready = true;
    run.add_aha_equipment(1).unwrap();
    run.add_equipment(4);
    for id in [314, 414] {
        if id == 414 {
            run.add_equipment(1);
        }
        let product = offer(&mut run, id);
        let before = run.items.equipment().to_vec();
        assert_eq!(
            run.buy_aha_offer(|_| unreachable!()),
            Err(PurchaseError::InsufficientCandidates)
        );
        assert_eq!(run.items.equipment(), before);
        assert_eq!(run.shop.offer(4), Some(ShopOffer::Aha(product)));
        assert_eq!(run.economy.coins(), 100);
        assert!(run.shop.miracle_ready());
    }
    let kept = run.add_equipment(2);
    run.add_equipment(3);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 3);
        2
    })
    .unwrap();
    assert_eq!(run.items.equipment().len(), 3);
    assert_eq!(run.items.equipment()[2].instance_id, kept);
    assert_eq!(run.items.equipment()[2].definition_id, 12);
    assert_eq!(run.economy.coins(), 97);
    assert!(!run.shop.miracle_ready());
}

#[test]
fn rail_membership_activates_immediately_and_only_power_stacks() {
    let (mut run, rules, rail) = reward_run_with_rail();
    offer(&mut run, 347);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCandidates)
    );
    assert_eq!(run.economy.coins(), 100);
    assert!(run.traits.extra_traits(rules.aha).is_empty());
    assert!(run.enable_trailblaze_shop(rail, []));
    let ally = run.catalog().character_id(1, 0);
    run.add_extra_trait(ally, rail);
    run.grant_reward_character(ally);
    run.swap_positions(Position::Bench(0), Position::Field(1))
        .unwrap();
    assert!(!run.traits.open_trailblaze_shop());
    buy(&mut run, 347);
    assert!(run.traits.open_trailblaze_shop());
    assert_eq!(run.traits.trailblaze_shop().unwrap().power(), 150);
    assert_eq!(run.economy.coins(), 84);
    buy(&mut run, 447);
    assert_eq!(run.traits.extra_traits(rules.aha), &[rail]);
    assert_eq!(run.economy.coins(), 69);
    run.swap_positions(Position::Bench(0), Position::Field(0))
        .unwrap();
    let shop = run.traits.trailblaze_shop().unwrap();
    assert!(!shop.is_open());
    assert_eq!((shop.power(), shop.spent()), (650, 0));
}
