use super::*;
use crate::{
    AhaProduct, CardPool, CharacterCatalog, CharacterSpec, Consumable, EquipmentCatalog, Layout,
    Position::*, ProjectorKind, PurchaseError, ReforgePool, ShopOffer, TraitKind, Unit,
};

fn setup() -> (RunState, MoonLordRules) {
    setup_with_miracles(0)
}

fn setup_with_miracles(chance: u8) -> (RunState, MoonLordRules) {
    let mut catalog =
        CharacterCatalog::new([8, 1, 1, 2, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let aha = catalog.character_id(4, 0);
    let elation = catalog.define_trait(TraitKind::Style, [3, 5, 6, 8]);
    let moon = catalog.define_trait(TraitKind::Faction, [3, 5, 7, 9]);
    catalog.set_innate_traits(aha, [elation]);
    for i in 0..8 {
        catalog.set_innate_traits(
            catalog.character_id(1, i),
            [if i < 4 { elation } else { moon }],
        );
    }
    let mut rules = MoonLordRules::new(aha, elation, moon);
    rules.miracle_chance = chance;
    rules.enhanced_props = Some(AhaShopWeights {
        furnace: 1,
        ..Default::default()
    });
    let mut run = RunState::with_card_pool(
        Layout {
            offers: 5,
            field: 10,
            bench: 1,
        },
        CardPool::new(catalog.into()),
    );
    assert!(run.set_shop_progress(10, 0));
    run.set_coins(100);
    assert!(run.enable_moon_lord(rules));
    (run, rules)
}

fn field(run: &mut RunState, ch: CharacterId, slot: usize, stars: u8) -> UnitId {
    let unit = run.insert_unit(Unit {
        character: ch,
        stars,
    });
    run.set_position(Field(slot), Some(unit)).unwrap();
    unit
}

fn reach_five(run: &mut RunState, aha: CharacterId) -> UnitId {
    let body = field(run, aha, 0, 1);
    for _ in 0..4 {
        run.grant_reward_character(aha);
    }
    assert_eq!(run.character_cost(aha), 5);
    body
}

#[test]
fn purchases_and_projectors_fill_power_without_extra_slots_or_hidden_copies() {
    let (mut run, rules) = setup();
    let aha = rules.aha;
    run.set_offer(0, Some(aha));
    let body = run.buy_shop_offer(0).unwrap();
    assert!(!run.moon_lord_progress().unwrap().active);
    for power in 2..=4 {
        run.set_offer(0, Some(aha));
        assert_eq!(run.buy_shop_offer(0), Ok(body));
        assert_eq!(run.moon_lord_progress().unwrap().power, power);
        assert_eq!(run.unit(body).stars, 1);
        assert_eq!(run.card_pool().unwrap().remaining(aha), 9);
    }
    assert_eq!(run.coins(), 84);
    run.set_offer(0, Some(aha));
    run.set_coins(3);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.moon_lord_progress().unwrap().power, 4);
    for _ in 0..2 {
        run.grant_consumable(Consumable::PerfectProjector);
    }
    assert!(run.use_projector(ProjectorKind::Perfect, body));
    assert_eq!(run.character_cost(aha), 5);
    assert_eq!(run.sale_price(body), 5);
    assert!(run.use_projector(ProjectorKind::Perfect, body));
    assert_eq!(run.coins(), 8);
    assert_eq!(run.projector_uses(ProjectorKind::Perfect), 0);
    assert_eq!(run.buy_shop_offer(0), Ok(body));
    assert_eq!(run.coins(), 8);
    assert_eq!(run.units().count(), 1);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 9);
    assert_eq!(run.sell_unit(body), 5);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 10);
    run.set_offer(0, Some(aha));
    let next = run.buy_shop_offer(0).unwrap();
    assert_ne!(next, body);
    assert_eq!(run.coins(), 8);
}

#[test]
fn elation_promotion_unlocks_seven_and_regular_three_copy_merges() {
    let (mut run, rules) = setup();
    let aha = rules.aha;
    let body = reach_five(&mut run, aha);
    for (i, stars) in [3, 3, 2].into_iter().enumerate() {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, i + 1, stars);
    }
    assert_eq!(run.moon_lord_progress().unwrap().elation_stars, 9);
    let material = run.catalog().character_id(1, 3);
    field(&mut run, material, 4, 1);
    assert_eq!(run.character_cost(aha), 7);
    run.swap_positions(Field(4), Bench(0)).unwrap();
    assert_eq!(run.character_cost(aha), 7);
    run.set_offer(0, Some(aha));
    run.set_offer(1, Some(aha));
    assert_eq!(run.buy_shop_offer(0), Ok(body));
    assert_eq!(run.coins(), 86);
    assert_eq!(run.unit(body).stars, 2);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 7);
    assert_eq!(run.sell_unit(body), 20);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 10);
    assert!(!run.moon_lord_progress().unwrap().active);
}

#[test]
fn moon_stars_count_only_on_field_and_independently_of_elation() {
    let (mut run, rules) = setup();
    reach_five(&mut run, rules.aha);
    for (slot, i) in (4..8).enumerate() {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, slot + 1, if i == 7 { 2 } else { 3 });
        run.add_extra_trait(ch, rules.moon_game);
    }
    let status = run.moon_lord_progress().unwrap();
    assert_eq!(
        (status.elation_stars, status.moon_stars, status.cost),
        (1, 11, 5)
    );
    let extra = run.catalog().character_id(1, 0);
    field(&mut run, extra, 5, 1);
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
        field(&mut run, ch, i + 1, stars);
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
    let body = field(&mut run, rules.aha, 0, 1);
    let one = run.catalog().character_id(1, 0);
    let two = run.catalog().character_id(2, 0);
    run.auto_refresh_shop(|_| 0);
    assert_eq!(
        run.offers(),
        &[Some(two), Some(one), Some(one), Some(one), Some(one)]
    );
    assert_eq!(run.card_pool().unwrap().remaining(one), 26);
    assert_eq!(run.card_pool().unwrap().remaining(two), 24);
    for _ in 0..4 {
        run.grant_reward_character(rules.aha);
    }
    run.set_shop_locked(true);
    run.auto_refresh_shop(|_| unreachable!());
    assert_eq!(run.offers()[1], Some(one));
    run.auto_refresh_shop(|_| 0);
    assert_eq!(
        run.offers(),
        &[Some(two), Some(two), Some(one), Some(one), Some(one)]
    );
    assert_eq!(run.card_pool().unwrap().remaining(one), 27);
    assert_eq!(run.card_pool().unwrap().remaining(two), 23);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.offers(), &[Some(one); 5]);
    run.swap_positions(Field(0), Bench(0)).unwrap();
    run.auto_refresh_shop(|_| 0);
    assert_eq!(run.offers(), &[Some(one); 5]);
    assert_eq!(run.sale_price(body), 5);
}

#[test]
fn enhanced_props_keep_the_fifth_slot_and_lose_the_boost_when_benched() {
    let (run, rules) = setup();
    let gear = EquipmentCatalog::new(
        [],
        ReforgePool::new(vec![1], vec![], vec![], vec![], [2, 3]),
        Default::default(),
    );
    let mut run = run.with_equipment_catalog(gear.into());
    assert!(run.enable_aha(rules.elation, |_| 0));
    field(&mut run, rules.aha, 0, 1);
    for i in 0..4 {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, i + 1, 1);
    }
    run.set_aha_shop_weights(
        AhaShopWeights {
            wrench: 1,
            ..Default::default()
        },
        Default::default(),
    );
    run.auto_refresh_shop(|_| 0);
    assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(AhaProduct::Furnace)));
    run.swap_positions(Field(0), Bench(0)).unwrap();
    run.refresh_shop(|_| 0);
    assert!(matches!(run.shop_offer(4), Some(ShopOffer::Character(_))));
}

#[test]
fn ascended_aha_moves_tiers_but_is_never_a_four_to_five_upgrade() {
    let (mut run, rules) = setup();
    let aha = rules.aha;
    let four = run.catalog().character_id(4, 1);
    let five = run.catalog().character_id(5, 0);
    reach_five(&mut run, aha);
    let reserve = run.insert_unit(Unit {
        character: five,
        stars: 3,
    });
    run.set_position(Bench(0), Some(reserve)).unwrap();
    // 仅剩一名普通四费角色，五费档中只有升费后的阿哈。
    let four_roll = |bound: usize| if bound == 100 { 35 } else { 0 };
    run.auto_refresh_shop(four_roll);
    assert_eq!(
        run.offers(),
        &[Some(aha), Some(aha), Some(four), Some(four), Some(four)]
    );
    assert_eq!(run.card_pool().unwrap().remaining(aha), 7);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, i + 1, 3);
    }
    assert_eq!(run.character_cost(aha), 7);
    run.auto_refresh_shop(four_roll);
    assert_eq!(run.offers(), &[Some(four); 5]);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 9);
    run.refresh_shop(|n| n - 1);
    assert_eq!(run.offers(), &[Some(aha); 5]);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 4);
}

#[test]
fn full_power_can_ascend_immediately_and_projectors_resume_normal_merging() {
    let (mut run, rules) = setup();
    let body = field(&mut run, rules.aha, 0, 1);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, i + 1, 3);
    }
    assert_eq!(run.character_cost(rules.aha), 4);
    for _ in 0..6 {
        run.grant_consumable(Consumable::PerfectProjector);
        assert!(run.use_projector(ProjectorKind::Perfect, body));
    }
    assert_eq!(run.character_cost(rules.aha), 7);
    assert_eq!(run.unit(body).stars, 2);
    assert_eq!(run.coins(), 100);
    assert_eq!(run.card_pool().unwrap().remaining(rules.aha), 7);
}

fn miracle(run: &RunState) -> crate::Miracle {
    let Some(ShopOffer::Aha(AhaProduct::Miracle(m))) = run.shop_offer(4) else {
        panic!("expected a miracle");
    };
    m
}

#[test]
fn miracle_requires_fielded_aha_but_no_elation_tier() {
    let (mut run, rules) = setup_with_miracles(100);
    run.refresh_shop(|_| 0);
    let one = run.catalog().character_id(1, 0);
    let before = run.card_pool().unwrap().remaining(one);
    let body = field(&mut run, rules.aha, 0, 1);
    run.refresh_shop(|n| if n == 57 { 11 } else { 0 });
    let m = miracle(&run);
    assert_eq!((m.id(), m.price(), m.ascended()), (312, 0, false));
    assert_eq!(
        run.offers(),
        &[Some(one), Some(one), Some(one), Some(one), None]
    );
    assert_eq!(run.card_pool().unwrap().remaining(one), before + 1);
    run.set_coins(0);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::Miracle(m))
    );
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::EmptyOffer)
    );
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(run.bench()[0], Some(crate::BenchOccupant::Unit(body)));
    run.refresh_shop(|_| 0);
    assert_eq!(run.offers()[4], Some(one));
    assert_eq!(run.card_pool().unwrap().remaining(one), before);
}

#[test]
fn locked_miracle_keeps_its_price_until_the_next_draw() {
    let (mut run, rules) = setup_with_miracles(100);
    reach_five(&mut run, rules.aha);
    run.auto_refresh_shop(|n| if n == 57 { 1 } else { 0 });
    let m = miracle(&run);
    assert_eq!((m.id(), m.price()), (302, 2));
    run.set_shop_locked(true);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, i + 1, 3);
    }
    assert_eq!(run.character_cost(rules.aha), 7);
    run.auto_refresh_shop(|_| panic!("locked"));
    run.set_coins(1);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.coins(), 1);
    assert_eq!(miracle(&run), m);
    run.refresh_shop(|n| if n == 65 { 1 } else { 0 });
    let upgraded = miracle(&run);
    assert_eq!(
        (upgraded.id(), upgraded.price(), upgraded.ascended()),
        (402, 1, true)
    );
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::Miracle(upgraded))
    );
    assert_eq!(run.coins(), 0);
    assert_eq!(run.shop_offer(4), None);
}

#[test]
fn ascended_pool_skips_normal_only_furnace_and_includes_exclusives() {
    let (mut run, rules) = setup_with_miracles(100);
    reach_five(&mut run, rules.aha);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, i + 1, 3);
    }
    for (index, id, price) in [(10, 411, 7), (11, 413, 0), (56, 458, 0), (64, 466, 30)] {
        run.refresh_shop(|n| if n == 65 { index } else { 0 });
        let m = miracle(&run);
        assert_eq!((m.id(), m.price()), (id, price));
    }
}

#[test]
fn miracle_chance_falls_back_to_the_fifth_character_on_a_miss() {
    let (mut run, rules) = setup_with_miracles(20);
    field(&mut run, rules.aha, 0, 1);
    run.refresh_shop(|n| if n == 100 { 19 } else { 0 });
    assert_eq!(miracle(&run).id(), 301);
    run.refresh_shop(|n| if n == 100 { 20 } else { 0 });
    assert!(matches!(run.shop_offer(4), Some(ShopOffer::Character(_))));
}

#[test]
fn aha_rewards_gain_power_then_refund_and_moon_membership_can_ascend() {
    let (mut run, rules) = setup_with_miracles(100);
    field(&mut run, rules.aha, 0, 1);
    for _ in 0..5 {
        run.refresh_shop(|n| if n == 57 { 45 } else { 0 });
        assert_eq!(miracle(&run).id(), 346);
        run.buy_aha_offer(|_| unreachable!()).unwrap();
    }
    assert_eq!(run.character_cost(rules.aha), 5);
    assert_eq!(run.coins(), 80);
    for (slot, i) in (4..8).enumerate() {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, slot + 1, if i == 7 { 2 } else { 3 });
    }
    assert_eq!(run.moon_lord_progress().unwrap().moon_stars, 11);
    run.refresh_shop(|n| if n == 57 { 34 } else { 0 });
    run.buy_aha_offer(|_| unreachable!()).unwrap();
    assert_eq!(run.extra_traits(rules.aha), &[rules.moon_game]);
    assert_eq!(run.character_cost(rules.aha), 7);
    assert_eq!(run.coins(), 68);
}
