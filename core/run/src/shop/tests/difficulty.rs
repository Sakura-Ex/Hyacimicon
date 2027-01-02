use super::*;

#[test]
fn buying_xp_carries_excess_and_only_changes_future_draws() {
    let pool = crate::shop::CardPool::new(crate::tests::catalog([1, 1, 1, 1, 1], 3));
    let current = pool.character_id(1, 0);
    let next = pool.character_id(4, 0);
    let mut run = RunState::with_card_pool(
        crate::Layout {
            offers: 1,
            field: 0,
            bench: 0,
        },
        pool,
    );
    run.set_shop_progress(4, 5);
    run.set_offer(0, Some(current));
    run.set_coins(6);
    assert_eq!(run.roll_shop_cost(99), 3);
    assert_eq!(run.buy_shop_xp(), Ok((5, 3)));
    assert_eq!(run.economy.coins(), 2);
    assert_eq!(run.shop.offers(), &[Some(current)]);
    run.refresh_shop(|bound| bound - 1);
    assert_eq!(run.shop.offers(), &[Some(next)]);
}

#[test]
fn xp_prices_change_only_the_current_payment() {
    let mut run = crate::tests::state();
    run.set_shop_progress(5, 0);
    run.set_coins(3);
    assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientCoins));
    assert_eq!(
        (
            run.economy.coins(),
            run.economy.level(),
            run.economy.experience()
        ),
        (3, 5, 0)
    );
    assert_eq!(run.buy_shop_xp_at(2), Ok((5, 4)));
    assert_eq!(run.buy_shop_xp_at(0), Ok((5, 8)));
    assert_eq!(run.economy.coins(), 1);
    assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientCoins));
    assert_eq!(run.economy.experience(), 8);
}

#[test]
fn xp_crosses_multiple_levels_and_stops_at_the_normal_cap() {
    let mut run = crate::tests::state();
    assert_eq!(run.add_shop_xp(0), (1, 0));
    assert_eq!(run.add_shop_xp(15), (5, 1));
    assert_eq!(run.add_shop_xp(19), (6, 0));
    assert_eq!(run.add_shop_xp(40 + 52 + 72), (9, 0));
    assert_eq!(run.add_shop_xp(83), (9, 83));
    run.set_coins(10);
    assert_eq!(run.buy_shop_xp(), Ok((10, 0)));
    assert_eq!(run.buy_shop_xp(), Err(BuyXpError::AtLevelCap));
    assert_eq!(run.economy.coins(), 6);
    run.set_shop_progress(11, 0);
    assert_eq!(run.buy_shop_xp_at(0), Err(BuyXpError::AtLevelCap));
    assert_eq!(run.add_shop_xp(u32::MAX), (11, 0));
}

#[test]
fn s2_difficulty_stages_round_trip_and_preserve_boundary() -> Result<(), &'static str> {
    use crate::{Difficulty, shop::DifficultyStage};
    let mut run = crate::tests::state();
    assert_eq!(run.shop.stage().id(), Some(20601));
    for (level, count) in (0..=8).zip([3, 3, 3, 5, 7, 10, 10, 10, 20]) {
        let difficulty = Difficulty::try_from(level)?;
        assert_eq!(difficulty.configured_stage_count(), count);
        assert!(difficulty.stage(0).is_none());
        assert_eq!(
            difficulty.stage(count + 1).is_some(),
            difficulty == Difficulty::A8
        );
        for progress in 1..=count {
            let stage = difficulty.stage(progress).ok_or("missing stage")?;
            let id = 20100 + u32::from(level) * 100 + progress;
            assert_eq!(stage.id(), Some(id));
            assert_eq!(
                stage.enemy_difficulty(),
                u64::from(difficulty.stages()[(progress - 1) as usize].1)
            );
            assert_eq!(DifficultyStage::try_from(id)?, stage);
            assert!(run.set_difficulty_stage(stage));
            assert_eq!(run.shop.stage(), stage);
            assert_eq!(
                run.shop.difficulty().xp_to_next(5),
                Some(if level < 5 { 16 } else { 20 })
            );
        }
    }
    for id in [10601, 20508, 20600, 20921] {
        assert!(DifficultyStage::try_from(id).is_err());
    }
    run.set_shop_progress(5, 16);
    assert!(!run.set_difficulty_stage(DifficultyStage::try_from(20507)?));
    assert_eq!(run.shop.stage().id(), Some(20920));
    Ok(())
}

#[test]
fn a8_enemy_difficulty_extends_each_ten_stages() -> Result<(), &'static str> {
    use crate::Difficulty;
    for (progress, level) in [
        (1, 67),
        (10, 76),
        (11, 80),
        (20, 89),
        (21, 93),
        (30, 102),
        (31, 106),
        (101, 197),
        (u32::MAX, 5583457548),
    ] {
        let stage = Difficulty::A8.stage(progress).ok_or("missing A8 stage")?;
        assert_eq!(stage.enemy_difficulty(), level);
        assert_eq!(stage.id().is_some(), progress <= 20);
    }
    for (difficulty, level) in [
        (Difficulty::A5, 48),
        (Difficulty::A6, 58),
        (Difficulty::A7, 72),
    ] {
        assert_eq!(
            difficulty
                .stage(10)
                .ok_or("missing final stage")?
                .enemy_difficulty(),
            level
        );
        assert!(difficulty.stage(11).is_none());
    }
    Ok(())
}

#[test]
fn difficulty_changes_xp_from_a5_without_changing_draw_odds() {
    assert!(crate::Difficulty::try_from(9).is_err());
    assert!(crate::Difficulty::try_from(10).is_err());
    let mut run = crate::tests::state();
    use crate::Difficulty as D;
    for (level, difficulty) in (0..=8).zip([
        D::A0,
        D::A1,
        D::A2,
        D::A3,
        D::A4,
        D::A5,
        D::A6,
        D::A7,
        D::A8,
    ]) {
        assert_eq!(D::try_from(level), Ok(difficulty));
        run.set_shop_progress(5, 0);
        assert!(run.set_difficulty(difficulty));
        let expected = if level < 5 {
            [4, 6, 16, 36, 48, 60, 72]
        } else {
            [4, 6, 20, 40, 52, 72, 84]
        };
        assert_eq!(
            [3, 4, 5, 6, 7, 8, 9].map(|l| difficulty.xp_to_next(l)),
            expected.map(Some)
        );
        for invalid in [0, 10, 11, 255] {
            assert_eq!(difficulty.xp_to_next(invalid), None);
        }
        assert_eq!(run.shop_cost_odds(), &[45, 33, 20, 2, 0]);
        run.add_shop_xp(12);
        assert_eq!(
            run.buy_shop_xp_at(0),
            Ok(if level < 5 { (6, 0) } else { (5, 16) })
        );
    }
    assert!(!run.set_difficulty(D::A4));
    assert_eq!(run.economy.experience(), 16);
    assert_eq!(run.shop.difficulty(), D::A8);
}
