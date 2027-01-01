use super::*;
use crate::{
    Layout, Unit,
    board::{CharacterCatalog, CharacterSpec},
    items::{EquipmentCatalog, ReforgePool},
    shop::CardPool,
    traits::TraitKind,
};
use Position::*;

pub(super) fn setup(members: usize, offers: usize) -> RunState {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 6],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let id = catalog.define_trait(TraitKind::Style, [3, 5, 6, 8]);
    for i in 0..6 {
        catalog.set_innate_traits(catalog.character_id(1, i), [id]);
    }
    let equipment = EquipmentCatalog::new(
        [],
        ReforgePool::new(vec![1, 2, 3, 4], vec![10, 11], vec![], vec![], [20, 21]),
        Default::default(),
    );
    let mut run = RunState::with_card_pool(
        Layout {
            field: 10,
            bench: 1,
            offers,
        },
        CardPool::new(catalog.into()),
    )
    .with_equipment_catalog(equipment.into());
    assert!(run.set_shop_progress(6, 0));
    for i in 0..members {
        let character = run.catalog().character_id(1, i);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(i), Some(unit)).unwrap();
    }
    assert!(run.enable_aha(id, |_| 0));
    run.set_coins(10);
    run
}

#[test]
fn fifth_slot_replaces_one_draw_and_never_reserves_a_hidden_card() {
    let mut run = setup(5, 5);
    let ch = run.catalog().character_id(1, 0);
    let stock = |run: &RunState| run.card_pool().unwrap().remaining(ch);
    let initial = stock(&run);
    run.refresh_shop(|_| 0);
    assert_eq!(stock(&run), initial - 5);
    let weights = AhaShopWeights {
        character: 3,
        basic: 1,
        ..Default::default()
    };
    run.set_aha_shop_weights(weights, Default::default());
    let mut calls = 0;
    run.buy_shop_refresh(|bound| {
        calls += 1;
        if calls == 9 {
            assert_eq!(bound, 4);
            3
        } else {
            0
        }
    })
    .unwrap();
    assert_eq!(calls, 10);
    assert_eq!(
        run.shop.offers(),
        &[Some(ch), Some(ch), Some(ch), Some(ch), None]
    );
    assert_eq!(
        run.shop.offer(4),
        Some(ShopOffer::Aha(AhaProduct::Basic(1)))
    );
    assert_eq!(run.shop.offer(5), None);
    assert_eq!(run.buy_shop_offer(4), Err(PurchaseError::EmptyOffer));
    assert_eq!(stock(&run), initial - 4);
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop.offer(4), Some(ShopOffer::Character(ch)));
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::EmptyOffer)
    );
    assert_eq!(stock(&run), initial - 5);
}

#[test]
fn tiers_and_lock_only_change_the_shelf_on_an_actual_refresh() {
    let mut run = setup(6, 5);
    run.set_aha_shop_weights(
        AhaShopWeights {
            basic: 1,
            ..Default::default()
        },
        AhaShopWeights {
            advanced: 1,
            ..Default::default()
        },
    );
    run.auto_refresh_shop(|_| 0);
    {
        use crate::effect::{Effect, Modifier};
        let mut shared = run.clone();
        assert_eq!(shared.aha_offer_price(), Some(6));
        shared.bind_effects(
            crate::route::InvestmentId::from_id(340401).unwrap().into(),
            &[Effect::Modify(Modifier::SharedAha(2))],
        );
        assert_eq!(shared.aha_offer_price(), Some(8));
        shared.buy_aha_offer(|_| unreachable!()).unwrap();
        assert_eq!(
            (shared.economy.coins(), shared.aha_offer_price()),
            (2, None)
        );
        shared.swap_positions(Field(5), Bench(0)).unwrap();
        shared.auto_refresh_shop(|_| 0);
        assert_eq!(shared.aha_offer_price(), Some(6));
        assert_eq!(
            shared.buy_aha_offer(|_| unreachable!()),
            Err(PurchaseError::InsufficientCoins)
        );
        assert_eq!(
            (shared.economy.coins(), shared.aha_offer_price()),
            (2, Some(6))
        );
    }
    run.set_shop_locked(true);
    run.swap_positions(Field(5), Bench(0)).unwrap();
    run.auto_refresh_shop(|_| unreachable!());
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::Advanced(10))
    );
    assert_eq!(run.economy.coins(), 4);
    assert_eq!(run.items.aha_bag()[0].definition_id, 10);
    assert!(run.items.equipment().is_empty());
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::EmptyOffer)
    );
    run.set_shop_locked(true);
    run.auto_refresh_shop(|_| unreachable!());
    assert_eq!(run.shop.offer(4), None);
    run.auto_refresh_shop(|_| 0);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::Basic(1))
    );
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.items.aha_bag().len(), 2);
    run.set_position(Field(4), None).unwrap();
    run.auto_refresh_shop(|_| 0);
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
}

#[test]
fn box_failure_keeps_product_and_balance_then_grants_only_aha_gear() {
    let mut run = setup(5, 5);
    run.set_aha_shop_weights(
        AhaShopWeights {
            basic_box: 1,
            ..Default::default()
        },
        Default::default(),
    );
    run.refresh_shop(|_| 0);
    run.set_coins(5);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.economy.coins(), 5);
    run.set_coins(7);
    let unit = run.buy_shop_offer(0).unwrap();
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::BenchFull)
    );
    assert_eq!(run.economy.coins(), 6);
    assert!(!run.has_overflow_occupants());
    run.sell_unit(unit);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::BasicBox)
    );
    assert_eq!(run.economy.coins(), 1);
    assert_eq!(run.view_equipment_box(Bench(0), |_| 0), Some([1, 2, 3, 4]));
    assert!(run.open_aha_equipment_box(Bench(0), 2).is_some());
    assert_eq!(run.items.aha_bag()[0].definition_id, 3);
}

#[test]
fn tools_and_explicit_slot_replacement_do_not_leave_stale_products() {
    let mut run = setup(5, 5);
    let tools = AhaShopWeights {
        wrench: 1,
        furnace: 1,
        ..Default::default()
    };
    run.set_aha_shop_weights(tools, Default::default());
    run.refresh_shop(|_| 0);
    run.set_offer(4, None);
    assert_eq!(run.shop.offer(4), None);
    run.refresh_shop(|_| 0);
    run.set_offer(4, Some(run.catalog().character_id(1, 0)));
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
    run.refresh_shop(|_| 0);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::RemovalWrench)
    );
    run.refresh_shop(|n| n - 1);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::Furnace)
    );
    assert_eq!(
        run.items.consumables()[0].kind,
        Consumable::AhaRemovalWrench
    );
    assert_eq!(run.items.consumables()[1].kind, Consumable::AhaFurnace);
    assert_eq!(run.economy.coins(), 8);
    let mut short = setup(5, 4);
    short.set_aha_shop_weights(tools, Default::default());
    short.refresh_shop(|_| 0);
    assert!(short.shop.offers().iter().all(Option::is_some));
    assert_eq!(short.shop.offer(4), None);
}

#[test]
fn direct_privilege_card_is_free_but_its_miracle_is_paid() {
    let mut run = setup(5, 5);
    let weights = AhaShopWeights {
        privilege_card: 1,
        ..Default::default()
    };
    run.set_aha_shop_weights(weights, Default::default());
    run.refresh_shop(|_| 0);
    let product = AhaProduct::PrivilegeCard;
    assert_eq!(product.price(), 0);
    // 神迹「阿哈，点点关注！」在两个形态中都有独立售价。
    for (ascended, index, id, price) in [(false, 51, 352, 12), (true, 50, 452, 9)] {
        let miracle = Miracle::draw(ascended, &mut |_| index);
        assert_eq!(miracle.id(), id);
        assert_eq!(AhaProduct::Miracle(miracle).price(), price);
    }
    assert_eq!(run.shop.offer(4), Some(ShopOffer::Aha(product)));
    run.set_coins(0);
    assert!(run.items.consumables().is_empty());
    run.set_aha_shop_weights(Default::default(), Default::default());
    run.set_shop_locked(true);
    run.auto_refresh_shop(|_| unreachable!());
    assert_eq!(run.buy_aha_offer(|_| unreachable!()), Ok(product));
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::EmptyOffer)
    );
    assert_eq!(run.items.consumables().len(), 1);
    assert_eq!(
        run.items.consumables()[0].kind,
        Consumable::AhaPrivilegeCard
    );
    assert_eq!(run.shop.offer(4), None);
    run.refresh_shop(|_| 0);
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
}
