use super::super::tests::setup;
use super::*;
use crate::{AhaProduct, BenchOccupant, EquipmentBox, Health, ProjectorKind, ShopOffer};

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
    assert_eq!(run.shop_offer(4), None);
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
    assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(product)));
    run.set_coins(1);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 2);
        1
    })
    .unwrap();
    assert_eq!(run.coins(), 5);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::EmptyOffer)
    );
    offer(&mut run, 425);
    run.buy_aha_offer(|_| 0).unwrap();
    assert_eq!(run.coins(), 7);
    for id in [301, 401, 458] {
        buy(&mut run, id);
    }
    assert_eq!(run.coins(), 17);
}

#[test]
fn free_refreshes_stack_and_only_replace_paid_rolls() {
    let mut run = setup(0, 5);
    run.set_coins(17);
    for id in [302, 402, 340, 440] {
        buy(&mut run, id);
    }
    assert_eq!(run.coins(), 0);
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
    assert_eq!(run.coins(), 6);
}

#[test]
fn tools_keep_their_own_stacks_and_aha_variants() {
    use Consumable::*;
    let mut run = setup(0, 5);
    run.set_coins(100);
    for id in [306, 406, 339, 439, 312, 318, 350, 450, 351, 451, 352] {
        buy(&mut run, id);
    }
    assert_eq!(run.projector_uses(ProjectorKind::Employee), 2);
    assert_eq!(run.projector_uses(ProjectorKind::Perfect), 2);
    assert_eq!(run.removal_wrench_uses(), 1);
    assert_eq!(run.furnace_uses(), 3);
    assert_eq!(
        run.consumables().iter().map(|c| c.kind).collect::<Vec<_>>(),
        [
            AhaRemovalWrench,
            AhaRemovalWrench,
            AhaFurnace,
            AhaFurnace,
            AhaFurnace,
            AhaPrivilegeCard
        ]
    );
    assert_eq!(run.bench(), &[None]);
}

#[test]
fn reward_boxes_overflow_and_paid_card_includes_aha_box() {
    let mut run = setup(0, 5);
    run.set_coins(16);
    buy(&mut run, 317);
    buy(&mut run, 452);
    let boxed = |kind| Some(BenchOccupant::Box(EquipmentBox::new(kind)));
    assert_eq!(run.bench(), &[boxed(EquipmentBoxKind::Basic)]);
    assert_eq!(run.overflow(), &[boxed(EquipmentBoxKind::AhaBasic); 2]);
    assert_eq!(run.coins(), 0);
    assert_eq!(run.consumables()[0].kind, Consumable::AhaPrivilegeCard);
}

#[test]
fn pending_effects_leave_coins_and_offer_intact() {
    let mut run = setup(0, 5);
    let product = offer(&mut run, 304);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::UnsupportedMiracle)
    );
    assert_eq!(run.coins(), 10);
    assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(product)));
}

#[test]
fn gold_reuses_unsold_copies_before_falling_back_to_other_tiers() {
    use crate::{CardPool, CharacterCatalog, CharacterSpec, Layout, Unit};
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
        let unit = run.insert_unit(Unit {
            character: five,
            stars: 2,
        });
        run.set_position(crate::Position::Bench(slot), Some(unit))
            .unwrap();
    }
    for slot in 0..3 {
        run.set_offer(slot, Some(five));
    }
    assert_eq!(run.card_pool().unwrap().remaining(five), 0);
    run.set_coins(3);
    offer(&mut run, 341);
    run.buy_aha_offer(|_| 0).unwrap();
    assert_eq!(
        run.offers(),
        &[Some(five), Some(five), Some(five), Some(one), Some(one)]
    );
    assert_eq!(run.card_pool().unwrap().remaining(five), 0);
    assert_eq!(run.card_pool().unwrap().remaining(one), 28);
}
