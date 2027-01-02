mod aha_transform;
mod completion;
mod damage;
mod effects;
mod green;
mod node_rewards;
mod opening;
mod transform;

use super::super::tests::setup;
use super::*;
use crate::{
    Health,
    board::BenchOccupant,
    items::{EquipmentBox, ProjectorKind},
    shop::{AhaProduct, ShopOffer},
};

fn offer(run: &mut RunState, id: u16) -> AhaProduct {
    let miracle = Miracle::draw(id >= 401, &mut |_| {
        usize::from(id % 100 - 1 - u16::from(id > 412))
    });
    assert_eq!(miracle.id(), id);
    let product = AhaProduct::Miracle(miracle);
    run.shop.aha_offer = Some(product);
    product
}

fn buy(run: &mut RunState, id: u16) {
    let product = offer(run, id);
    assert_eq!(run.buy_aha_offer(|_| unreachable!()), Ok(product));
    assert_eq!(run.shop.offer(4), None);
}

#[test]
fn coins_and_flip_apply_once_after_affordability_check() {
    let mut run = setup(0, 5);
    run.set_coins(0);
    let product = offer(&mut run, 325);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.shop.offer(4), Some(ShopOffer::Aha(product)));
    run.set_coins(1);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 2);
        1
    })
    .unwrap();
    assert_eq!(run.economy.coins(), 5);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::EmptyOffer)
    );
    offer(&mut run, 425);
    run.buy_aha_offer(|_| 0).unwrap();
    assert_eq!(run.economy.coins(), 7);
    for id in [301, 401, 458] {
        buy(&mut run, id);
    }
    assert_eq!(run.economy.coins(), 17);
}

#[test]
fn free_refreshes_stack_and_only_replace_paid_rolls() {
    let mut run = setup(0, 5);
    run.set_coins(17);
    for id in [302, 402, 340, 440] {
        buy(&mut run, id);
    }
    assert_eq!(run.economy.coins(), 0);
    run.auto_refresh_shop(|_| 0);
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert_eq!(run.free_shop_refreshes(), 21);
    run.buy_shop_refresh_at(1, |_| 0).unwrap();
    for _ in 0..20 {
        run.buy_shop_refresh(|_| 0).unwrap();
    }
    assert_eq!(run.free_shop_refreshes(), 0);
    assert_eq!(
        run.buy_shop_refresh(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
}

#[test]
fn rest_respects_cap_and_sleep_keeps_missing_health() {
    let mut run = setup(0, 5);
    run.set_health(Health {
        current: 25,
        maximum: 30,
    });
    buy(&mut run, 332);
    assert_eq!(run.health().current, 27);
    buy(&mut run, 433);
    assert_eq!((run.health().current, run.health().maximum), (42, 45));
    buy(&mut run, 432);
    assert_eq!(run.health().current, 45);
    assert_eq!(run.economy.coins(), 6);
}

#[test]
fn tools_keep_their_own_stacks_and_aha_variants() {
    use Consumable::*;
    let mut run = setup(0, 5);
    run.set_coins(100);
    for id in [306, 406, 339, 439, 312, 318, 350, 450, 351, 451, 352] {
        buy(&mut run, id);
    }
    assert_eq!(run.items.projector_uses(ProjectorKind::Employee), 2);
    assert_eq!(run.items.projector_uses(ProjectorKind::Perfect), 2);
    assert_eq!(run.items.removal_wrench_uses(), 1);
    assert_eq!(run.items.furnace_uses(), 3);
    assert_eq!(
        run.items
            .consumables()
            .iter()
            .map(|c| c.kind)
            .collect::<Vec<_>>(),
        [
            AhaRemovalWrench,
            AhaRemovalWrench,
            AhaFurnace,
            AhaFurnace,
            AhaFurnace,
            AhaPrivilegeCard
        ]
    );
    assert_eq!(run.board.bench(), &[None]);
}

#[test]
fn reward_boxes_overflow_and_paid_card_includes_aha_box() {
    let mut run = setup(0, 5);
    run.set_coins(16);
    buy(&mut run, 317);
    buy(&mut run, 452);
    let boxed = |kind| Some(BenchOccupant::Box(EquipmentBox::new(kind)));
    assert_eq!(run.board.bench(), &[boxed(EquipmentBoxKind::Basic)]);
    assert_eq!(
        run.board.overflow(),
        &[boxed(EquipmentBoxKind::AhaBasic); 2]
    );
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(
        run.items.consumables()[0].kind,
        Consumable::AhaPrivilegeCard
    );
}

#[test]
fn pending_effects_leave_coins_and_offer_intact() {
    let mut run = setup(0, 5);
    let product = offer(&mut run, 313);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::UnsupportedMiracle)
    );
    assert_eq!(run.economy.coins(), 10);
    assert_eq!(run.shop.offer(4), Some(ShopOffer::Aha(product)));
}

#[test]
fn gold_reuses_unsold_copies_before_falling_back_to_other_tiers() {
    use crate::{
        Layout,
        board::{CharacterCatalog, CharacterSpec},
        shop::CardPool,
    };
    let catalog =
        CharacterCatalog::new([1, 0, 0, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let five = catalog.character_id(5, 0);
    let one = catalog.character_id(1, 0);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 3,
            offers: 5,
        },
        CardPool::new(catalog.into()),
    );
    for slot in 0..2 {
        crate::tests::place_unit(&mut run, crate::Position::Bench(slot), five, 2);
    }
    for slot in 0..3 {
        run.set_offer(slot, Some(five));
    }
    assert_eq!(run.card_pool().unwrap().remaining(five), 0);
    run.set_coins(3);
    offer(&mut run, 341);
    run.buy_aha_offer(|_| 0).unwrap();
    assert_eq!(
        run.shop.offers(),
        &[Some(five), Some(five), Some(five), Some(one), Some(one)]
    );
    assert_eq!(run.card_pool().unwrap().remaining(five), 0);
    assert_eq!(run.card_pool().unwrap().remaining(one), 28);
}

fn reward_run() -> (RunState, crate::traits::MoonLordRules) {
    let (run, rules, _) = reward_run_with_rail();
    (run, rules)
}

fn reward_run_with_rail() -> (
    RunState,
    crate::traits::MoonLordRules,
    crate::traits::TraitId,
) {
    use crate::{
        Layout, Position,
        board::{CharacterCatalog, CharacterSpec},
        shop::CardPool,
        traits::{MoonLordRules, TraitKind},
    };
    let mut catalog =
        CharacterCatalog::new([3, 0, 0, 6, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let aha = catalog.character_id(4, 0);
    let elation = catalog.define_trait(TraitKind::Style, [3, 5, 6, 8]);
    let moon = catalog.define_trait(TraitKind::Faction, [3, 5, 7, 9]);
    let rail = catalog.define_trait(TraitKind::Faction, [2, 4, 6, 8, 10]);
    catalog.set_innate_traits(aha, [elation]);
    for i in 0..3 {
        catalog.set_innate_traits(catalog.character_id(1, i), [elation]);
    }
    let rules = MoonLordRules::new(aha, elation, moon);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 10,
            bench: 1,
            offers: 5,
        },
        CardPool::new(catalog.into()),
    );
    run.set_coins(100);
    assert!(run.set_shop_progress(10, 0));
    assert!(run.enable_moon_lord(rules));
    run.grant_reward_character(aha);
    run.swap_positions(Position::Bench(0), Position::Field(0))
        .unwrap();
    (run, rules, rail)
}

#[test]
fn rejected_second_recruit_keeps_the_first_card_and_original_stock() {
    use crate::choice::PoolError;
    let (mut run, _) = reward_run();
    let first = run.catalog().character_id(4, 1);
    let product = offer(&mut run, 311);
    let mut bounds = Vec::new();
    let result = run.buy_aha_offer(|upper| {
        bounds.push(upper);
        if bounds.len() == 1 { 0 } else { upper }
    });
    assert_eq!(bounds, [5, 4]);
    assert_eq!(
        result,
        Err(PurchaseError::Draw(PoolError::InvalidRoll {
            upper: 4,
            actual: 4
        }))
    );
    assert_eq!(run.economy.coins(), 100);
    assert_eq!(run.shop.offer(4), Some(ShopOffer::Aha(product)));
    assert_eq!(run.units().count(), 1);
    assert_eq!(run.card_pool().unwrap().remaining(first), 10);
    assert_eq!(run.buy_aha_offer(|_| 0), Ok(product));
    assert_eq!(run.card_pool().unwrap().remaining(first), 9);
    assert_eq!(run.units().count(), 3);
}

#[test]
fn new_recruits_exclude_field_bench_and_overflow_but_not_shop() {
    let (mut run, _) = reward_run();
    let [a, b, c, d, e] = [1, 2, 3, 4, 5].map(|i| run.catalog().character_id(4, i));
    run.grant_reward_character(a);
    run.grant_reward_character(b);
    run.set_offer(0, Some(c));
    offer(&mut run, 311);
    run.buy_aha_offer(|n| n - 1).unwrap();
    assert_eq!(run.economy.coins(), 93);
    assert_eq!(run.units().count(), 5);
    for ch in [a, b, d, e] {
        assert_eq!(run.card_pool().unwrap().remaining(ch), 9);
    }
    let product = offer(&mut run, 411);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCandidates)
    );
    assert_eq!(run.shop.offer(4), Some(ShopOffer::Aha(product)));
    assert_eq!(run.economy.coins(), 93);
    assert_eq!(run.card_pool().unwrap().remaining(c), 9);
    assert_eq!(run.units().count(), 5);
    let id = run.units().find(|(_, u)| u.character == e).unwrap().0;
    run.sell_unit(id);
    run.buy_aha_offer(|_| 0).unwrap();
    assert_eq!(run.card_pool().unwrap().remaining(c), 8);
    assert_eq!(run.shop.offers()[0], Some(c));
}

#[test]
fn singles_use_actual_cost_and_can_promote_from_an_empty_pool() {
    let (mut run, rules) = reward_run();
    offer(&mut run, 308);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 6);
        0
    })
    .unwrap();
    assert_eq!(run.traits.moon_lord_progress().unwrap().power, 2);
    for _ in 0..3 {
        run.grant_reward_character(rules.aha);
    }
    offer(&mut run, 309);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 3);
        0
    })
    .unwrap();
    assert_eq!(run.economy.coins(), 96);
    offer(&mut run, 408);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 5);
        0
    })
    .unwrap();
    let five = run.catalog().character_id(5, 1);
    run.grant_reward_character(five);
    run.grant_reward_character(five);
    run.pool.as_mut().unwrap().reserve(five, 7);
    offer(&mut run, 409);
    run.buy_aha_offer(|n| n - 1).unwrap();
    let (id, unit) = run.units().find(|(_, u)| u.character == five).unwrap();
    assert_eq!(unit.stars, 2);
    assert_eq!(run.economy.coins(), 89);
    run.sell_unit(id);
    assert_eq!(run.card_pool().unwrap().remaining(five), 2);
}

#[test]
fn showcase_uses_fives_and_herald_samples_the_trait_union_once() {
    use crate::{Position, Unit};
    let (mut run, rules) = reward_run();
    for _ in 0..4 {
        run.grant_reward_character(rules.aha);
    }
    buy(&mut run, 337);
    assert_eq!(run.economy.coins(), 60);
    assert_eq!(run.units().count(), 3);
    assert!(run.has_overflow_occupants());
    for i in 0..3 {
        let id = run.insert_unit(Unit {
            character: run.catalog().character_id(1, i),
            stars: 3,
        });
        run.set_position(Position::Field(i + 1), Some(id)).unwrap();
    }
    assert_eq!(run.character_cost(rules.aha), 7);
    buy(&mut run, 437);
    assert_eq!(run.economy.coins(), 15);
    assert_eq!(run.card_pool().unwrap().remaining(rules.aha), 9);
    for i in 0..2 {
        assert_eq!(
            run.card_pool()
                .unwrap()
                .remaining(run.catalog().character_id(5, i)),
            7
        );
    }
    let dual = run.catalog().character_id(4, 1);
    run.add_extra_trait(dual, rules.moon_game);
    run.add_extra_trait(dual, rules.elation);
    for i in [1, 0] {
        offer(&mut run, 461);
        run.buy_aha_offer(|n| {
            assert_eq!(n, 2);
            i
        })
        .unwrap();
    }
    assert_eq!(run.card_pool().unwrap().remaining(dual), 9);
    assert_eq!(run.card_pool().unwrap().remaining(rules.aha), 8);
    assert_eq!(run.economy.coins(), 9);
}
