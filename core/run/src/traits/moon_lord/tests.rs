use super::*;
use crate::{
    Layout,
    Position::*,
    Unit,
    board::{CharacterCatalog, CharacterSpec},
    items::{Consumable, EquipmentCatalog, ProjectorKind, ReforgePool},
    shop::{AhaProduct, CardPool, PurchaseError, ShopOffer},
    traits::TraitKind,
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
        field(&mut run, ch, i + 1, stars);
    }
    assert_eq!(run.traits.moon_lord_progress().unwrap().elation_stars, 9);
    let material = run.catalog().character_id(1, 3);
    field(&mut run, material, 4, 1);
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
        field(&mut run, ch, slot + 1, if i == 7 { 2 } else { 3 });
        run.add_extra_trait(ch, rules.moon_game);
    }
    let status = run.traits.moon_lord_progress().unwrap();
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
    let reserve = run.insert_unit(Unit {
        character: five,
        stars: 3,
    });
    run.set_position(Bench(0), Some(reserve)).unwrap();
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
        field(&mut run, ch, i + 1, 3);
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
    assert_eq!(run.economy.coins(), 100);
    assert_eq!(run.card_pool().unwrap().remaining(rules.aha), 7);
}

fn miracle(run: &RunState) -> crate::shop::Miracle {
    let Some(ShopOffer::Aha(AhaProduct::Miracle(m))) = run.shop.offer(4) else {
        panic!("expected a miracle");
    };
    m
}

fn fight(run: &mut RunState) {
    run.settle_shop_effects(crate::route::CompletedNode::Battle(
        crate::route::NodeResult::Win,
    ));
}

#[test]
fn miracle_requires_fielded_aha_but_no_elation_tier() {
    let (mut run, rules) = setup_with_miracles(100);
    run.refresh_shop(|_| 0);
    let one = run.catalog().character_id(1, 0);
    let before = run.card_pool().unwrap().remaining(one);
    let body = field(&mut run, rules.aha, 0, 1);
    fight(&mut run);
    run.refresh_shop(|n| if n == 57 { 11 } else { 0 });
    let m = miracle(&run);
    assert_eq!((m.id(), m.price(), m.ascended()), (312, 0, false));
    assert_eq!(
        run.shop.offers(),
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
    assert_eq!(
        run.board.bench()[0],
        Some(crate::board::BenchOccupant::Unit(body))
    );
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop.offers()[4], Some(one));
    assert_eq!(run.card_pool().unwrap().remaining(one), before);
}

#[test]
fn locked_miracle_keeps_its_price_until_the_next_draw() {
    let (mut run, rules) = setup_with_miracles(100);
    reach_five(&mut run, rules.aha);
    fight(&mut run);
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
    assert_eq!(run.economy.coins(), 1);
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
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.shop.offer(4), None);
}

#[test]
fn ascended_pool_skips_normal_only_furnace_and_includes_exclusives() {
    let (mut run, rules) = setup_with_miracles(100);
    reach_five(&mut run, rules.aha);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, i + 1, 3);
    }
    fight(&mut run);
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
    fight(&mut run);
    run.refresh_shop(|n| if n == 100 { 19 } else { 0 });
    assert_eq!(miracle(&run).id(), 301);
    run.refresh_shop(|n| if n == 100 { 20 } else { 0 });
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
}

#[test]
fn aha_rewards_gain_power_then_refund_and_moon_membership_can_ascend() {
    let (mut run, rules) = setup_with_miracles(100);
    field(&mut run, rules.aha, 0, 1);
    for _ in 0..5 {
        fight(&mut run);
        run.refresh_shop(|n| if n == 57 { 45 } else { 0 });
        assert_eq!(miracle(&run).id(), 346);
        run.buy_aha_offer(|_| unreachable!()).unwrap();
    }
    assert_eq!(run.character_cost(rules.aha), 5);
    assert_eq!(run.economy.coins(), 80);
    for (slot, i) in (4..8).enumerate() {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, slot + 1, if i == 7 { 2 } else { 3 });
    }
    assert_eq!(run.traits.moon_lord_progress().unwrap().moon_stars, 11);
    fight(&mut run);
    run.refresh_shop(|n| if n == 57 { 34 } else { 0 });
    run.buy_aha_offer(|_| unreachable!()).unwrap();
    assert_eq!(run.traits.extra_traits(rules.aha), &[rules.moon_game]);
    assert_eq!(run.character_cost(rules.aha), 7);
    assert_eq!(run.economy.coins(), 68);
}

#[test]
fn color_miracles_replace_all_slots_and_charge_only_the_listed_price() {
    for (id, cost, balance) in [
        (303, 3, 100),
        (403, 3, 101),
        (342, 4, 99),
        (442, 4, 100),
        (341, 5, 97),
        (441, 5, 98),
    ] {
        let (mut run, rules) = setup_with_miracles(100);
        let ascended = id >= 400;
        if ascended {
            reach_five(&mut run, rules.aha);
            for i in 0..3 {
                let ch = run.catalog().character_id(1, i);
                field(&mut run, ch, i + 1, 3);
            }
        } else {
            field(&mut run, rules.aha, 0, 1);
        }
        assert!(run.set_shop_progress(5, 0));
        let old = run.catalog().character_id(1, if ascended { 3 } else { 0 });
        let before = run.card_pool().unwrap().remaining(old);
        fight(&mut run);
        let size = if ascended { 65 } else { 57 };
        let pick = usize::from(id % 100 - 1 - u16::from(id > 412));
        run.refresh_shop(|n| if n == size { pick } else { 0 });
        assert_eq!(miracle(&run).id(), id);
        assert_eq!(run.card_pool().unwrap().remaining(old), before - 4);
        run.set_shop_locked(true);
        run.buy_aha_offer(|n| n - 1).unwrap();
        assert_eq!(run.economy.coins(), balance);
        assert!(!run.shop.locked());
        assert_eq!(run.card_pool().unwrap().remaining(old), before);
        let target = run.catalog().character_id(cost, usize::from(cost == 4));
        assert_eq!(run.shop.offers(), &[Some(target); 5]);
        assert_eq!(run.shop.offer(4), Some(ShopOffer::Character(target)));
        assert_eq!(
            run.card_pool().unwrap().remaining(target),
            run.card_pool().unwrap().capacity(target) - 5
        );
        run.refresh_shop(|_| 0);
        assert_eq!(
            run.card_pool().unwrap().remaining(target),
            run.card_pool().unwrap().capacity(target)
        );
    }
}

#[test]
fn gold_miracle_draws_five_cost_aha_and_keeps_free_rolls() {
    let (mut run, rules) = setup_with_miracles(100);
    reach_five(&mut run, rules.aha);
    fight(&mut run);
    run.refresh_shop(|n| if n == 57 { 1 } else { 0 });
    run.buy_aha_offer(|_| unreachable!()).unwrap();
    fight(&mut run);
    run.refresh_shop(|n| if n == 57 { 40 } else { 0 });
    run.set_coins(2);
    let old = run.shop.offers().to_vec();
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.shop.offers(), old);
    assert_eq!(miracle(&run).id(), 341);
    run.set_coins(3);
    run.buy_aha_offer(|n| n - 1).unwrap();
    assert_eq!(run.shop.offers(), &[Some(rules.aha); 5]);
    assert_eq!(run.card_pool().unwrap().remaining(rules.aha), 4);
    assert_eq!(run.free_shop_refreshes(), 2);
    assert_eq!(run.economy.coins(), 0);
}

#[test]
fn leaving_the_field_requires_another_battle_even_if_aha_returns_immediately() {
    use crate::route::{CompletedNode, NodeResult};
    let (mut run, rules) = setup_with_miracles(100);
    field(&mut run, rules.aha, 0, 1);
    run.refresh_shop(|_| 0);
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
    run.settle_node(CompletedNode::TeaBreak, 0);
    assert!(!run.shop.miracle_ready());
    run.settle_node(CompletedNode::Battle(NodeResult::Loss), 0);
    run.swap_positions(Field(0), Field(4)).unwrap();
    assert!(run.shop.miracle_ready());
    run.refresh_shop(|_| 0);
    assert_eq!(miracle(&run).id(), 301);
    run.swap_positions(Field(4), Bench(0)).unwrap();
    assert!(!run.shop.miracle_ready());
    run.swap_positions(Bench(0), Field(0)).unwrap();
    run.refresh_shop(|_| 0);
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
    run.settle_node(CompletedNode::Supply, 0);
    assert!(!run.shop.miracle_ready());
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    run.refresh_shop(|_| 0);
    assert_eq!(miracle(&run).id(), 301);
}

#[test]
fn only_a_successful_miracle_purchase_spends_the_node_limit() {
    use crate::route::{CompletedNode, NodeResult};
    let (mut run, rules) = setup_with_miracles(100);
    field(&mut run, rules.aha, 0, 1);
    let mut route = crate::route::RouteProgress::default();
    route
        .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(miracle(&run).id(), 301);
    run.refresh_shop(|n| if n == 57 { 1 } else { 0 });
    run.set_coins(0);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert!(run.shop.miracle_ready());
    run.refresh_shop(|_| 0);
    assert_eq!(miracle(&run).id(), 301);
    run.buy_aha_offer(|_| unreachable!()).unwrap();
    assert!(!run.shop.miracle_ready());
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
    run.settle_node(CompletedNode::Supply, 0);
    assert!(!run.shop.miracle_ready());
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    run.refresh_shop(|_| 0);
    assert_eq!(miracle(&run).id(), 301);
}

#[test]
fn crystal_pays_refunds_and_other_rewards_at_the_coin_limit() {
    use crate::items::{CrystalQuality, CrystalReward};
    let (mut run, rules) = setup();
    reach_five(&mut run, rules.aha);
    let id = run.add_crystal(
        CrystalQuality::Gold,
        [CrystalReward::Character(rules.aha), CrystalReward::Coins(2)],
    );
    run.set_coins(u32::MAX - 6);
    run.open_crystal(id).unwrap();
    assert_eq!(run.economy.coins(), u32::MAX);
}

#[test]
fn gift_restores_sold_aha_before_recurring_boss_recruitment() {
    use crate::items::CrystalReward;
    let (mut run, rules) = setup();
    let body = reach_five(&mut run, rules.aha);
    run.sell_unit(body);
    run.bind_effects(
        crate::effect::EffectSource::Trait(rules.elation),
        &[crate::effect::Effect::On(
            crate::effect::Trigger::RecurringRecruit {
                character: rules.aha,
                after_supply: 0,
            },
        )],
    );
    let gift = [CrystalReward::Character(rules.aha)];
    run.set_coins(0);
    run.grant_bundle(gift.into());
    run.grant_entry_recruits();
    assert_eq!(run.economy.coins(), 5);
}

#[test]
fn entry_refunds_before_investment_and_lethal_defeat_skips_the_next_entry() {
    use crate::{
        Health,
        route::{CompletedNode, NodeOutcome, NodeResult, RouteChange, RouteProgress, RouteStage},
    };
    let (mut run, rules) = setup();
    reach_five(&mut run, rules.aha);
    run.set_health(Health {
        current: 1,
        maximum: 100,
    });
    let mut route = RouteProgress::default();
    route.complete_node(&mut run, |_| 0).unwrap();
    run.bind_effects(
        crate::effect::EffectSource::Trait(rules.elation),
        &[crate::effect::Effect::On(
            crate::effect::Trigger::RecurringRecruit {
                character: rules.aha,
                after_supply: 0,
            },
        )],
    );
    run.set_coins(u32::MAX - 4);
    route.complete_node(&mut run, |_| 0).unwrap();
    assert_eq!(route.stage(), RouteStage::InvestmentChoice);
    assert_eq!(run.economy.coins(), u32::MAX);
    run.set_coins(0);
    route.complete_investment(&mut run, |_| 0).unwrap();
    assert_eq!(run.economy.coins(), 0);
    let income = run
        .preview_node(CompletedNode::Battle(NodeResult::Loss), u32::MAX)
        .gold
        .total();
    run.set_coins(u32::MAX - income);
    route.start_battle(&run).unwrap();
    let (_, next) = route
        .finish_node(
            &mut run,
            NodeOutcome::Combat {
                result: NodeResult::Loss,
                progress_percent: 0.,
            },
            |_| 0,
        )
        .unwrap();
    assert_eq!(next, RouteChange::Finished);
    assert_eq!(run.economy.coins(), u32::MAX);
}

#[test]
fn crystal_can_promote_aha_straight_to_seven_without_a_refund() {
    use crate::items::{CrystalQuality, CrystalReward};
    let (mut run, rules) = setup();
    let aha = rules.aha;
    field(&mut run, aha, 0, 1);
    for _ in 0..3 {
        run.grant_reward_character(aha);
    }
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        field(&mut run, ch, i + 1, 3);
    }
    assert_eq!(run.traits.moon_lord_progress().unwrap().power, 4);
    assert_eq!(run.character_cost(aha), 4);
    let id = run.add_crystal(
        CrystalQuality::Gold,
        [CrystalReward::Character(aha), CrystalReward::Character(aha)],
    );
    run.set_coins(u32::MAX);
    run.open_crystal(id).unwrap();
    assert_eq!(run.character_cost(aha), 7);
    assert_eq!(run.economy.coins(), u32::MAX);
    assert_eq!(run.units().filter(|(_, u)| u.character == aha).count(), 2);
}
