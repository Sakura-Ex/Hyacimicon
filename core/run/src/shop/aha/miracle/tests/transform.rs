use super::*;
use crate::{
    CardPool, CharacterCatalog, CharacterSpec, EquipmentLocation, Layout, MoonLordRules,
    Position::*, TraitKind, Unit, UnitId,
};

fn game() -> RunState {
    let mut tiers = [2, 1, 1, 3, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]);
    tiers[2][0].max_stars = 4;
    tiers[3][1].max_stars = 1;
    let mut catalog = CharacterCatalog::new(tiers);
    let aha = catalog.character_id(4, 0);
    let elation = catalog.define_trait(TraitKind::Style, [3, 5, 6, 8]);
    let moon = catalog.define_trait(TraitKind::Faction, [3, 5, 7, 9]);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 10,
            bench: 1,
            offers: 5,
        },
        CardPool::new(catalog.into()),
    );
    assert!(run.enable_moon_lord(MoonLordRules::new(aha, elation, moon)));
    assert!(run.set_shop_progress(10, 0));
    run.set_coins(10);
    let body = run.insert_unit(Unit {
        character: aha,
        stars: 1,
    });
    run.set_position(Field(0), Some(body)).unwrap();
    run
}

fn reserve(run: &mut RunState, cost: u8, stars: u8) -> UnitId {
    let character = run.catalog().character_id(cost, usize::from(cost == 4));
    let id = run.insert_unit(Unit { character, stars });
    let pos = run.board.reward_position();
    run.set_position(pos, Some(id)).unwrap();
    id
}

#[test]
fn single_changes_keep_stars_equipment_and_charge_the_correct_copies() {
    for (first, second) in [(330, 331), (430, 431)] {
        let mut run = game();
        let left = reserve(&mut run, 3, 1);
        let right = reserve(&mut run, 3, 2);
        let gear = run.add_equipment(123);
        assert!(run.equip_from_bag(gear, right));
        let three = run.unit(left).character;
        let four = run.catalog().character_id(4, 2);
        let five = run.catalog().character_id(5, 0);
        offer(&mut run, first);
        run.buy_aha_offer(|n| n - 1).unwrap();
        assert_eq!(run.unit(left).character, three);
        assert_eq!(run.unit(right).character, four);
        assert_eq!(run.card_pool().unwrap().remaining(three), 17);
        assert_eq!(run.card_pool().unwrap().remaining(four), 7);
        buy(&mut run, second);
        assert_eq!(run.unit(right).character, five);
        assert_eq!(run.unit(right).stars, 2);
        assert_eq!(run.board.unit_at(Overflow(0)), Some(right));
        assert_eq!(
            run.equipment()[0].location,
            EquipmentLocation::Equipped {
                unit: right,
                slot: 0
            }
        );
        assert_eq!(run.card_pool().unwrap().remaining(four), 10);
        assert_eq!(run.card_pool().unwrap().remaining(five), 6);
        run.sell_unit(right);
        assert_eq!(run.card_pool().unwrap().remaining(five), 9);
    }
}

#[test]
fn upgrade_finishes_all_replacements_before_merging_and_skips_boxes_and_fives() {
    for (id, balance) in [(344, 0), (444, 1)] {
        let mut run = game();
        run.grant_reward_box(EquipmentBoxKind::Basic);
        let original = run.bench()[0];
        let a = reserve(&mut run, 1, 1);
        let b = reserve(&mut run, 2, 1);
        let c = reserve(&mut run, 2, 1);
        let d = reserve(&mut run, 5, 1);
        buy(&mut run, id);
        assert_eq!(run.bench()[0], original);
        assert_eq!(run.coins(), balance);
        for (unit, cost) in [(a, 2), (b, 3), (c, 3), (d, 5)] {
            assert_eq!(
                run.unit(unit).character,
                run.catalog().character_id(cost, 0)
            );
            assert_eq!(run.unit(unit).stars, 1);
        }
    }
}

#[test]
fn random_tier_then_character_keeps_stars_and_excludes_the_original() {
    for id in [343, 443] {
        let mut run = game();
        let unit = reserve(&mut run, 1, 2);
        let next = run.catalog().character_id(1, 1);
        offer(&mut run, id);
        run.buy_aha_offer(|n| {
            assert_eq!(n, 5);
            0
        })
        .unwrap();
        assert_eq!(run.unit(unit).character, next);
        assert_eq!(run.unit(unit).stars, 2);
        assert_eq!(run.card_pool().unwrap().remaining(next), 27);
        offer(&mut run, id);
        run.buy_aha_offer(|n| n - 1).unwrap();
        assert_eq!(run.character_cost(run.unit(unit).character), 5);
        assert_eq!(run.coins(), 10);
    }
}

#[test]
fn transformation_merges_onto_field_and_tracks_overdrawn_stock() {
    let mut run = game();
    let field = reserve(&mut run, 5, 1);
    run.swap_positions(Bench(0), Field(1)).unwrap();
    let five = run.unit(field).character;
    reserve(&mut run, 5, 1);
    let old = reserve(&mut run, 4, 1);
    let gear = run.add_equipment(77);
    assert!(run.equip_from_bag(gear, old));
    run.pool.as_mut().unwrap().reserve(five, 7);
    buy(&mut run, 331);
    assert_eq!(run.unit(field).stars, 2);
    assert_eq!(
        run.equipment()[0].location,
        EquipmentLocation::Equipped {
            unit: field,
            slot: 0
        }
    );
    assert!(!run.has_overflow_occupants());
    run.sell_unit(field);
    assert_eq!(run.card_pool().unwrap().remaining(five), 2);
}

#[test]
fn no_eligible_unit_keeps_the_shelf_gold_and_random_state() {
    let mut run = game();
    reserve(&mut run, 5, 1);
    for id in [330, 331, 344] {
        let product = offer(&mut run, id);
        assert_eq!(
            run.buy_aha_offer(|_| unreachable!()),
            Err(PurchaseError::InsufficientCandidates)
        );
        assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(product)));
        assert_eq!(run.coins(), 10);
    }
}

#[test]
fn high_star_sources_only_change_when_the_target_supports_their_stars() {
    let mut run = game();
    let three = run.catalog().character_id(3, 0);
    // 使用奖励规则在空池后继续获得角色，合成四星。
    for _ in 0..27 {
        run.grant_reward_character(three);
    }
    let id = run.board.unit_at(Bench(0)).unwrap();
    assert_eq!(run.unit(id).stars, 4);
    let product = offer(&mut run, 330);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCandidates)
    );
    assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(product)));
    assert_eq!(run.unit(id).character, three);
    assert_eq!(run.unit(id).stars, 4);
    run.sell_unit(id);
    let two = reserve(&mut run, 3, 2);
    buy(&mut run, 330);
    assert_eq!(run.unit(two).character, run.catalog().character_id(4, 2));
}

#[test]
fn replacing_the_aha_body_preserves_power_and_only_one_body_can_return() {
    let mut run = game();
    let body = run.field()[0].unwrap();
    let aha = run.unit(body).character;
    run.grant_reward_character(aha);
    run.swap_positions(Field(0), Bench(0)).unwrap();
    buy(&mut run, 331);
    assert_eq!(run.character_cost(run.unit(body).character), 5);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 10);
    let next = reserve(&mut run, 3, 1);
    offer(&mut run, 330);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 3);
        0
    })
    .unwrap();
    assert_eq!(run.unit(next).character, aha);
    assert_eq!(run.moon_lord_progress().unwrap().power, 2);
    let other = reserve(&mut run, 3, 1);
    offer(&mut run, 330);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 2);
        0
    })
    .unwrap();
    assert_ne!(run.unit(other).character, aha);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 9);
    run.grant_reward_character(aha);
    assert_eq!(run.moon_lord_progress().unwrap().power, 3);
}
