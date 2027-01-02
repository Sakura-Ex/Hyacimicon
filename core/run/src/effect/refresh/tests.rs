use super::*;
use crate::{
    Layout, RunState,
    effect::EffectSource,
    effect::{Effect::On, Trigger::*},
    shop::{CardPool, PurchaseError},
    tests::catalog,
};

fn run() -> RunState {
    RunState::with_card_pool(
        Layout {
            offers: 1,
            field: 1,
            bench: 1,
        },
        CardPool::new(catalog([3, 3, 3, 3, 3], 3)),
    )
}

#[test]
fn paid_and_manual_goals_advance_only_on_committed_shop_actions() {
    let mut run = run();
    let env = EffectSource::Environment(crate::environment::EnvironmentId {
        season: 2,
        portal_id: 106,
    });
    let first = run.bind_effects(
        env,
        &[On(ManualRefresh(RefreshGoal {
            scope: CountedRefreshes::AllManual,
            count: 2,
            gold: 30,
            projector: true,
            price_after: None,
        }))],
    );
    run.bind_effects(
        EffectSource::Equipment(12),
        &[
            On(ManualRefresh(RefreshGoal {
                scope: CountedRefreshes::PaidOnly,
                count: 1,
                gold: 20,
                projector: false,
                price_after: Some(1),
            })),
            On(PaidRefreshXp(2)),
        ],
    );
    // 固定在 8 级起点，让本次 2 经验留在当前等级，单独核对手刷入账。
    assert!(run.set_shop_progress(8, 0));
    run.auto_refresh_shop(|_| 0);
    assert_eq!(run.effects.refreshes_until_reward(), Some(2));
    assert_eq!(
        run.buy_shop_refresh(|_| panic!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.effects.refreshes_until_reward(), Some(2));
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert_eq!(run.effects.refreshes_until_reward(), Some(1));
    assert_eq!(run.economy.coins(), 0);
    run.set_coins(2);
    let preview = run.preview_shop_refresh(2).unwrap();
    assert_eq!(
        (preview.balance, preview.bonus, preview.shop_xp),
        (50, 50, 2)
    );
    assert!(preview.employee_projector);
    assert_eq!(run.effects.refreshes_until_reward(), Some(1));
    assert_eq!(run.shop_refresh_price(), 2);
    let mut crossing = run.clone();
    assert!(crossing.set_shop_progress(1, 0));
    crossing.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(
        (crossing.economy.level(), crossing.economy.experience()),
        (2, 0)
    );
    let mut paused = run.clone();
    paused.set_effect_active(first, false);
    paused.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(paused.economy.coins(), 20);
    assert_eq!(paused.shop_refresh_price(), 1);
    paused.set_effect_active(first, true);
    assert_eq!(paused.effects.refreshes_until_reward(), Some(1));
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.economy.coins(), 50);
    assert_eq!((run.economy.level(), run.economy.experience()), (8, 2));
    assert_eq!(run.effects.refreshes_until_reward(), Some(0));
    assert_eq!(run.shop_refresh_price(), 1);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.economy.coins(), 49);
}

#[test]
fn each_plane_credit_keeps_its_policy_and_is_spent_in_registration_order() {
    let mut run = run();
    let [carry, expire] =
        [(1, UnusedRefreshes::Carry), (2, UnusedRefreshes::Expire)].map(|(n, policy)| {
            run.bind_effects(
                EffectSource::Advantage(n),
                &[On(PlaneRefreshes {
                    grants: [2, 1, 0],
                    policy,
                })],
            )
        });
    run.effects.grant_plane_credits(0);
    assert_eq!(run.free_shop_refreshes(), 4);
    run.buy_shop_refresh(|_| 0).unwrap();
    run.effects.grant_plane_credits(1);
    assert_eq!(run.free_shop_refreshes(), 3);
    run.effects.grant_plane_credits(2);
    assert_eq!(run.free_shop_refreshes(), 2);
    run.bind_effects(EffectSource::Advantage(3), &[On(ExpireRefreshes(1))]);
    run.set_effect_active(carry, false);
    run.elapse_free_refreshes(1000);
    run.set_effect_active(carry, true);
    assert_eq!(run.free_shop_refreshes(), 0, "限时清空后不能恢复已过期次数");

    run.effects.grant_plane_credits(0);
    run.set_effect_active(expire, false);
    run.set_effect_active(carry, false);
    assert_eq!(run.free_shop_refreshes(), 0);
    run.effects.grant_plane_credits(1);
    run.set_effect_active(expire, true);
    assert_eq!(run.free_shop_refreshes(), 0, "停用期间旧次数按位面到期");
    run.set_effect_active(carry, true);
    assert_eq!(
        run.free_shop_refreshes(),
        2,
        "跨位面保留旧次数，停用期间不发新次数"
    );
}
