use crate::route::session::LineupAction;
use crate::{
    Position, RunState, Unit,
    items::Consumable,
    route::{
        RouteProgress,
        session::{Action, Decision, MatchSession},
    },
    simulation::s2_fixture,
};

fn setup(rank: usize) -> RunState {
    let mut run = s2_fixture();
    let chamber = run.catalog().s2_trait(100602).unwrap();
    // 一费角色构造高星成员，让真实商会池保留普通样本。
    for i in 0..rank.max(2) {
        let character = run.catalog().character_id(1, i + 2);
        run.add_extra_trait(character, chamber);
        let id = run.insert_unit(Unit {
            character,
            stars: if i < rank { 3 } else { 1 },
        });
        run.set_position(Position::Field(i), Some(id)).unwrap();
    }
    run.set_coins(1000);
    run
}

#[test]
fn ranks_separate_bodies_from_stars_and_manual_from_automatic() {
    for rank in 0..=5 {
        let mut run = setup(rank);
        assert_eq!(run.chamber_rank(), rank as u8);
        run.set_shop_progress(7, 0);
        run.enter_chamber();
        assert_eq!(run.free_shop_refreshes(), u32::from(rank >= 2));
        if rank >= 2 {
            let p = run.preview_shop_refresh(2).unwrap();
            assert_eq!(p.shop_xp, 0);
            run.buy_shop_refresh(|n| n - 1).unwrap();
            assert_eq!(run.economy.experience(), 0);
        }
        assert_eq!(
            run.preview_shop_refresh(2).unwrap().shop_xp,
            u32::from(rank >= 1)
        );
        run.buy_shop_refresh(|n| n - 1).unwrap();
        assert_eq!(run.economy.experience(), u32::from(rank >= 1));
        let manual = run.chamber().manual_refreshes;
        run.automatic_deal(true, |n| n - 1);
        assert_eq!(run.chamber().manual_refreshes, manual);
        if rank >= 3 {
            assert!(run.shop.offers().iter().flatten().any(|&ch| {
                run.catalog()
                    .get(ch)
                    .innate_traits
                    .contains(&run.chamber_trait().unwrap())
            }));
        }
    }
}

#[test]
fn two_and_three_star_contributions_apply_to_chamber_members_once() {
    for (rank, percent) in [(0, 4), (1, 10), (2, 16), (3, 48)] {
        let run = setup(rank);
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let b = game.start_battle(|| 4).unwrap();
        let roster = game.battle_roster(b.id).unwrap();
        for m in &roster.members {
            assert!(m.trait_bonuses.lucky_chance >= percent);
            assert!(m.trait_bonuses.lucky_damage >= percent);
        }
    }
}

#[test]
fn twelve_special_refreshes_are_once_per_run_and_only_manual() {
    let mut run = setup(6);
    run.set_coins(0);
    run.economy.grant_free_refreshes(1);
    assert_eq!(run.chamber().boosted_refreshes, 12);
    for remaining in (0..12).rev() {
        let preview = run.preview_shop_refresh(2).unwrap();
        assert_eq!(preview.payment, crate::shop::RefreshPayment::ChamberCredit);
        assert_eq!(preview.shop_xp, 0);
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(run.chamber().boosted_refreshes, remaining);
        assert!(run.shop.unit(0).unwrap().stars > 1);
        assert_eq!(run.free_shop_refreshes(), 1);
        run.set_shop_locked(true);
        run.automatic_deal(true, |_| panic!());
        assert_eq!(run.chamber().boosted_refreshes, remaining);
        run.automatic_deal(true, |_| 0);
        assert_eq!(run.shop.unit(0).unwrap().stars, 1);
        run.swap_positions(Position::Field(5), Position::Bench(0))
            .unwrap();
        assert_eq!(run.chamber().boosted_refreshes, 0);
        run.swap_positions(Position::Field(5), Position::Bench(0))
            .unwrap();
        assert_eq!(run.chamber().boosted_refreshes, remaining);
    }
    assert_eq!(
        run.preview_shop_refresh(2).unwrap().payment,
        crate::shop::RefreshPayment::ShopCredit
    );
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.shop.unit(0).unwrap().stars, 1);
    assert!(run.buy_shop_refresh(|_| panic!()).is_err());
    assert_eq!(run.chamber().manual_refreshes, 13);
}

#[test]
fn four_stars_roll_at_single_price_and_return_the_full_reservation() {
    let mut run = setup(6);
    let two = run.catalog().s2_character(151202).unwrap();
    let other = run.catalog().s2_character(150202).unwrap();
    run.set_offer(0, Some(two));
    run.set_offer(1, Some(other));
    run.shop
        .roll_chamber_stars(run.pool.as_mut().unwrap(), &run.traits, &mut |_| 0);
    assert_eq!(run.shop.unit(0).unwrap().stars, 4);
    assert_eq!(run.shop.unit(1).unwrap().stars, 3);
    assert_eq!(run.shop_unit_price(0), Some(2));
    assert_eq!(run.shop_unit_price(1), Some(3));
    assert_eq!(run.card_pool().unwrap().remaining(two), 0);
    run.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert_eq!(run.chamber_rank(), 5);
    assert_eq!(run.shop_unit_price(0), Some(2));
    let unit = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.economy.coins(), 998);
    assert_eq!(run.unit(unit).stars, 4);
    run.sell_unit(unit);
    run.set_offer(1, None);
    for id in [two, other] {
        let pool = run.card_pool().unwrap();
        assert_eq!(pool.remaining(id), pool.capacity(id));
    }
}

#[test]
fn protected_odds_use_only_unlocked_costs_and_return_unsold_high_stars() {
    let mut run = setup(6);
    let floor = super::Floor::at(&run, 6).unwrap();
    assert_eq!(floor.peaks, [100, 40, 25, 5, 0]);
    run.set_shop_progress(6, 0);
    let id = run.catalog().s2_character(111202).unwrap();
    let mut clone = run.clone();
    for game in [&mut run, &mut clone] {
        game.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(
            game.shop.unit(0).unwrap(),
            Unit {
                character: id,
                stars: 4
            }
        );
        assert_eq!(game.shop_unit_price(0), Some(1));
        for i in 0..game.shop.offers().len() {
            game.set_offer(i, None);
        }
        assert_eq!(
            game.card_pool().unwrap().remaining(id),
            game.card_pool().unwrap().capacity(id)
        );
    }
}

#[test]
fn charged_card_uses_previous_rolls_once_and_survives_a_tier_loss() {
    let mut run = setup(5);
    run.economy.grant_free_refreshes(15);
    for _ in 0..15 {
        run.buy_shop_refresh(|_| 0).unwrap();
    }
    run.sync_chamber(&mut |_| 0);
    assert_eq!(run.chamber().charges, 2);
    let card = run
        .items
        .consumables()
        .iter()
        .find(|c| c.kind == Consumable::ChamberCard)
        .unwrap()
        .id;
    let advanced = crate::generated_run_catalog::PRIVILEGE_UPGRADES[0].0;
    for left in [1, 0] {
        let item = run.add_equipment(advanced);
        assert!(run.use_privilege_card(card, item));
        assert!(!run.use_privilege_card(card, item));
        assert_eq!(run.chamber().charges, left);
    }
    let item = run.add_equipment(advanced);
    assert!(!run.use_privilege_card(card, item));
    for _ in 0..2 {
        run.swap_positions(Position::Field(0), Position::Bench(0))
            .unwrap();
        run.sync_chamber(&mut |_| panic!());
    }
    assert_eq!(run.chamber().charges, 0);
    assert_eq!(
        run.items
            .consumables()
            .iter()
            .filter(|c| c.kind == Consumable::ChamberCard)
            .count(),
        1
    );
    for _ in 0..15 {
        run.buy_shop_refresh(|_| 0).unwrap();
    }
    assert!(run.use_privilege_card(card, item));
}

#[test]
fn chamber_previews_four_rewards_even_without_money_and_claims_no_random_draws() {
    let mut run = setup(4);
    run.set_coins(0);
    let mut game = MatchSession::new(run, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    let (id, Decision::ChamberTreasury(vault)) = game.decision() else {
        panic!()
    };
    use crate::traits::VaultReward::*;
    assert_eq!(vault.offers, [Coins(30), Coins(8), Coins(8), Refreshes(4)]);
    let free = game.session().run().free_shop_refreshes();
    assert!(
        game.step(id, Action::RefreshTreasury, |_| panic!())
            .is_err()
    );
    assert_eq!(game.session().run().chamber().vault, Some(vault));
    game.step(id, Action::ClaimChamber, |_| panic!()).unwrap();
    assert_eq!(game.session().run().economy.coins(), 46);
    assert_eq!(game.session().run().free_shop_refreshes(), free + 4);
    assert_eq!(game.session().run().chamber().manual_refreshes, 0);
}

#[test]
fn chamber_treasury_refreshes_once_and_is_not_a_tea_break() {
    let run = setup(4);
    let mut game = MatchSession::new(run, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    let node = game.session().route().current().key;
    let Decision::ChamberTreasury(first) = game.decision().1 else {
        panic!()
    };
    assert_eq!(first.id.0, 1001);
    let coins = game.session().run().economy.coins();
    game.step(game.decision().0, Action::RefreshTreasury, |n| n - 1)
        .unwrap();
    assert_eq!(game.session().run().economy.coins(), coins - 1);
    let (id, Decision::ChamberTreasury(second)) = game.decision() else {
        panic!()
    };
    assert_ne!(first, second);
    assert!(
        game.step(id, Action::RefreshTreasury, |_| panic!())
            .is_err()
    );
    let run = game.session().run();
    assert_eq!(run.chamber().vault, Some(second));
    assert_eq!(
        second.offers,
        [
            crate::traits::VaultReward::Boxes(crate::items::EquipmentBoxKind::StarEmblem, 2),
            crate::traits::VaultReward::Equipment(350208),
            crate::traits::VaultReward::Equipment(350208),
            crate::traits::VaultReward::Equipment(350208)
        ]
    );
    let before = run.items.equipment().len();
    game.step(id, Action::ClaimChamber, |_| panic!()).unwrap();
    assert_eq!(game.session().route().current().key, node);
    assert_eq!(game.session().run().crystals.pending().len(), 0);
    assert_eq!(game.session().run().items.equipment().len(), before + 3);
    assert_eq!(
        game.session()
            .run()
            .board
            .bench()
            .iter()
            .flatten()
            .filter(|x| matches!(x, crate::board::BenchOccupant::Box(_)))
            .count(),
        2
    );
    assert!(
        game.step(game.decision().0, Action::ClaimChamber, |_| panic!())
            .is_err()
    );
    assert_eq!(game.decision().1, Decision::Preparation);
    for _ in 0..2 {
        game.step(
            game.decision().0,
            Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(8))),
            |_| 0,
        )
        .unwrap();
        assert!(game.session().run().traits.chamber_vault().is_none());
    }
}
