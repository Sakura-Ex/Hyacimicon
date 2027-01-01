use super::*;

#[test]
fn purchases_and_projectors_fill_power_without_extra_slots_or_hidden_copies() {
    let (mut run, rules) = setup();
    let aha = rules.aha;
    run.set_offer(0, Some(aha));
    let body = run.buy_shop_offer(0).unwrap();
    assert!(!run.traits.moon_lord_progress().unwrap().active);
    for power in 2..=4 {
        run.set_offer(0, Some(aha));
        assert_eq!(run.buy_shop_offer(0), Ok(body));
        assert_eq!(run.traits.moon_lord_progress().unwrap().power, power);
        assert_eq!(run.unit(body).stars, 1);
        assert_eq!(run.card_pool().unwrap().remaining(aha), 9);
    }
    assert_eq!(run.economy.coins(), 84);
    run.set_offer(0, Some(aha));
    run.set_coins(3);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.traits.moon_lord_progress().unwrap().power, 4);
    for _ in 0..2 {
        run.grant_consumable(Consumable::PerfectProjector);
    }
    assert!(run.use_projector(ProjectorKind::Perfect, body));
    assert_eq!(run.character_cost(aha), 5);
    assert_eq!(run.sale_price(body), 5);
    assert!(run.use_projector(ProjectorKind::Perfect, body));
    assert_eq!(run.economy.coins(), 8);
    assert_eq!(run.items.projector_uses(ProjectorKind::Perfect), 0);
    assert_eq!(run.buy_shop_offer(0), Ok(body));
    assert_eq!(run.economy.coins(), 8);
    assert_eq!(run.units().count(), 1);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 9);
    assert_eq!(run.sell_unit(body), 5);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 10);
    run.set_offer(0, Some(aha));
    let next = run.buy_shop_offer(0).unwrap();
    assert_ne!(next, body);
    assert_eq!(run.economy.coins(), 8);
}

#[test]
fn single_body_rejects_high_star_rerolls_and_defers_purchase_promotions() {
    use crate::effect::{Effect, Replacement};
    let (mut run, rules) = setup();
    let aha = rules.aha;
    let four = run.catalog().character_id(4, 1);
    run.bind_effects(
        crate::route::InvestmentId::from_id(303901).unwrap().into(),
        &[Effect::Replace(Replacement::PromoteEachCost(2))],
    );
    run.set_offer(0, Some(aha));
    let body = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.unit(body).stars, 1);
    assert!(run.card_pool().unwrap().drawable(aha) > 0);
    run.sell_unit(body);

    run.set_offer(0, Some(four));
    let other = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.unit(other).stars, 2);
    run.reroll_bench(0..1, |_| 0);
    assert_eq!(run.unit(other).character, four);
    run.sell_unit(other);

    let body = reach_five(&mut run, aha);
    let before = run.economy.coins();
    assert_eq!(
        run.grant_reward_unit(Unit {
            character: aha,
            stars: 1
        }),
        body
    );
    assert_eq!(run.economy.coins(), before + 5);
    assert_eq!(run.units().count(), 1);
}

#[test]
fn exact_seven_never_takes_a_five_cost_card_before_ascension() {
    let (mut run, rules) = setup();
    let aha = rules.aha;
    let entry = aha.pool_entry();
    reach_five(&mut run, aha);
    assert_eq!(run.actual_cost(aha), crate::board::CharacterCost::FIVE);
    let available = run.card_pool().unwrap().drawable(aha);
    run.refresh_shop_at_cost(crate::board::CharacterCost::SEVEN, |n| n - 1);
    assert!(!run.shop.offers().contains(&Some(aha)));
    assert_eq!(
        run.card_pool().unwrap().drawable(entry.character()),
        available
    );
    run.refresh_shop_at_cost(crate::board::CharacterCost::FIVE, |n| n - 1);
    assert_eq!(run.shop.offers(), &[Some(aha); 5]);
    assert_eq!(
        run.card_pool().unwrap().drawable(entry.character()),
        available - 5
    );
}

#[test]
fn elation_promotion_unlocks_seven_and_regular_three_copy_merges() {
    let (mut run, rules) = setup();
    let aha = rules.aha;
    assert!(!run.recruitable(5, 1).any(|ch| ch == aha));
    let body = reach_five(&mut run, aha);
    assert!(run.recruitable(5, 1).any(|ch| ch == aha));
    assert!(!run.recruitable(5, 2).any(|ch| ch == aha));
    for (i, stars) in [3, 3, 2].into_iter().enumerate() {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(i + 1), ch, stars);
    }
    assert_eq!(run.traits.moon_lord_progress().unwrap().elation_stars, 9);
    let material = run.catalog().character_id(1, 3);
    crate::tests::place_unit(&mut run, Field(4), material, 1);
    assert_eq!(run.character_cost(aha), 7);
    assert!(!run.recruitable(5, 1).any(|ch| ch == aha));
    assert!(!run.recruitable(5, 2).any(|ch| ch == aha));
    run.swap_positions(Field(4), Bench(0)).unwrap();
    assert_eq!(run.character_cost(aha), 7);
    run.set_offer(0, Some(aha));
    run.set_offer(1, Some(aha));
    assert_eq!(run.buy_shop_offer(0), Ok(body));
    assert_eq!(run.economy.coins(), 86);
    assert_eq!(run.unit(body).stars, 2);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 7);
    assert_eq!(run.sell_unit(body), 20);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 10);
    assert!(!run.traits.moon_lord_progress().unwrap().active);
}

#[test]
fn moon_stars_count_only_on_field_and_independently_of_elation() {
    let (mut run, rules) = setup();
    reach_five(&mut run, rules.aha);
    for (slot, i) in (4..8).enumerate() {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(slot + 1), ch, if i == 7 { 2 } else { 3 });
        run.add_extra_trait(ch, rules.moon_game);
    }
    let status = run.traits.moon_lord_progress().unwrap();
    assert_eq!(
        (status.elation_stars, status.moon_stars, status.cost),
        (1, 11, 5)
    );
    let extra = run.catalog().character_id(1, 0);
    crate::tests::place_unit(&mut run, Field(5), extra, 1);
    run.swap_positions(Field(5), Bench(0)).unwrap();
    run.add_extra_trait(extra, rules.moon_game);
    assert_eq!(run.character_cost(rules.aha), 5);
    run.swap_positions(Bench(0), Field(5)).unwrap();
    assert_eq!(run.character_cost(rules.aha), 7);
}

#[test]
fn two_star_merge_on_a_full_bench_updates_the_active_threshold() {
    let (mut run, rules) = setup();
    reach_five(&mut run, rules.aha);
    for (i, stars) in [3, 3, 1, 1].into_iter().enumerate() {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(i + 1), ch, stars);
    }
    let ch = run.catalog().character_id(1, 3);
    run.grant_reward_character(ch);
    assert_eq!(run.character_cost(rules.aha), 5);
    run.set_offer(0, Some(ch));
    run.buy_shop_offer(0).unwrap();
    assert_eq!(run.character_cost(rules.aha), 7);
}

#[test]
fn only_unlocked_node_entries_upgrade_distinct_character_slots() {
    let (mut run, rules) = setup();
    let body = crate::tests::place_unit(&mut run, Field(0), rules.aha, 1);
    let one = run.catalog().character_id(1, 0);
    let two = run.catalog().character_id(2, 0);
    run.auto_refresh_shop(|_| 0);
    assert_eq!(
        run.shop.offers(),
        &[Some(two), Some(one), Some(one), Some(one), Some(one)]
    );
    assert_eq!(run.card_pool().unwrap().remaining(one), 26);
    assert_eq!(run.card_pool().unwrap().remaining(two), 24);
    for _ in 0..4 {
        run.grant_reward_character(rules.aha);
    }
    run.set_shop_locked(true);
    run.auto_refresh_shop(|_| unreachable!());
    assert_eq!(run.shop.offers()[1], Some(one));
    run.auto_refresh_shop(|_| 0);
    assert_eq!(
        run.shop.offers(),
        &[Some(two), Some(two), Some(one), Some(one), Some(one)]
    );
    assert_eq!(run.card_pool().unwrap().remaining(one), 27);
    assert_eq!(run.card_pool().unwrap().remaining(two), 23);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.shop.offers(), &[Some(one); 5]);
    run.swap_positions(Field(0), Bench(0)).unwrap();
    run.auto_refresh_shop(|_| 0);
    assert_eq!(run.shop.offers(), &[Some(one); 5]);
    assert_eq!(run.sale_price(body), 5);
}

#[test]
fn enhanced_props_keep_the_fifth_slot_and_lose_the_boost_when_benched() {
    let (run, rules) = setup_with_miracles(50);
    let gear = EquipmentCatalog::new(
        [],
        ReforgePool::new(vec![1], vec![], vec![], vec![], [2, 3]),
        Default::default(),
    );
    let mut run = run.with_equipment_catalog(gear.into());
    assert!(run.enable_aha(rules.elation, |_| 0));
    crate::tests::place_unit(&mut run, Field(0), rules.aha, 1);
    for i in 0..4 {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(i + 1), ch, 1);
    }
    run.set_aha_shop_weights(
        AhaShopWeights {
            wrench: 1,
            ..Default::default()
        },
        Default::default(),
    );
    run.auto_refresh_shop(|_| 0);
    assert_eq!(run.shop.offer(4), Some(ShopOffer::Aha(AhaProduct::Furnace)));
    fight(&mut run);
    run.refresh_shop(|n| n - 1);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::Furnace)
    );
    assert!(run.shop.miracle_ready());
    run.refresh_shop(|_| 0);
    assert_eq!(miracle(&run).id(), 301);
    run.buy_aha_offer(|_| unreachable!()).unwrap();
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop.offer(4), Some(ShopOffer::Aha(AhaProduct::Furnace)));
    run.swap_positions(Field(0), Bench(0)).unwrap();
    run.refresh_shop(|_| 0);
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
}

#[test]
fn ascended_aha_moves_tiers_but_is_never_a_four_to_five_upgrade() {
    let (mut run, rules) = setup();
    let aha = rules.aha;
    let four = run.catalog().character_id(4, 1);
    let five = run.catalog().character_id(5, 0);
    reach_five(&mut run, aha);
    crate::tests::place_unit(&mut run, Bench(0), five, 3);
    // 仅剩一名普通四费角色，五费档中只有升费后的阿哈。
    let four_roll = |bound: usize| if bound == 100 { 35 } else { 0 };
    run.auto_refresh_shop(four_roll);
    assert_eq!(
        run.shop.offers(),
        &[Some(aha), Some(aha), Some(four), Some(four), Some(four)]
    );
    assert_eq!(run.card_pool().unwrap().remaining(aha), 7);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(i + 1), ch, 3);
    }
    assert_eq!(run.character_cost(aha), 7);
    run.auto_refresh_shop(four_roll);
    assert_eq!(run.shop.offers(), &[Some(four); 5]);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 9);
    run.refresh_shop(|n| n - 1);
    assert_eq!(run.shop.offers(), &[Some(aha); 5]);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 4);
}

#[test]
fn full_power_can_ascend_immediately_and_projectors_resume_normal_merging() {
    let (mut run, rules) = setup();
    let body = crate::tests::place_unit(&mut run, Field(0), rules.aha, 1);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(i + 1), ch, 3);
    }
    assert_eq!(run.character_cost(rules.aha), 4);
    for _ in 0..6 {
        run.grant_consumable(Consumable::PerfectProjector);
        assert!(run.use_projector(ProjectorKind::Perfect, body));
    }
    assert_eq!(run.character_cost(rules.aha), 7);
    assert_eq!(run.unit(body).stars, 2);
    assert_eq!(run.economy.coins(), 100);
    assert_eq!(run.card_pool().unwrap().remaining(rules.aha), 7);
}
