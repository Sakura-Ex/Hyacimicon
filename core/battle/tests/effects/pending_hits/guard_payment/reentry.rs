//! 付款中的命中沿用当前攻击。逐项检查预览、已扣伤害和命中结束任务。
use super::*;

#[test]
fn payment_hits_finish_locally_but_root_tasks_recheck_the_payer_at_outer_settlement() {
    let target = Target::AllyLowestHp;
    // 同一个目标分别走立即扣血、仅有分摊标记、实际分摊和真伤路径。
    for (outer, guard) in [
        (damage(1000., target), None),
        (damage(1000., target), Some(OWNER)),
        (damage(1000., target), Some(HERO)),
        (Effect::FixedDamage { target }, None),
        (Effect::MaxHpTrueDamage { target, ratio: 1. }, None),
        (lethal(target), None),
    ] {
        for revive in [false, true] {
            let mut payer = unit(HERO, 200.);
            payer.revival = Some(revival());
            payer.actions = vec![action("strike", vec![outer.clone()])];
            let mut ally = unit(OWNER, 1.);
            ally.initial_hp = 450.;
            let mut s = scenario(vec![payer, ally], vec![vec![unit(PART, 1.)]]);
            s.max_actions = 1;
            let mut response = vec![damage(10., Target::AllEnemies)];
            if revive {
                response.push(Effect::ForceDefeatSelf);
            }
            install_guard(&mut s, response);
            if let Some(guard) = guard {
                let share = timed_status(
                    &mut s,
                    "share",
                    StatusKind::Buff,
                    2,
                    &[],
                    None,
                    Target::AllAllies,
                )
                .unwrap();
                s.mechanics
                    .damage_shares
                    .insert("cw/status/share".into(), 0.5);
                s.mechanics.register_trigger(Trigger::new(
                    guard,
                    BattleEvent::BattleStart,
                    vec![share],
                ));
            }
            // 付款者先打中敌人。受保护者旁观这次命中，登记两项任务。
            let later = |root, amount| Effect::AtHitEnd {
                root,
                effects: vec![reward(amount)],
            };
            s.mechanics.register_trigger(Trigger {
                subject: Some(HERO.into()),
                uses: 1,
                ..Trigger::new(
                    OWNER,
                    BattleEvent::Hit,
                    vec![later(false, 1.), later(true, 10.)],
                )
            });
            let r = simulate(&s, 42).unwrap();
            assert_payment(&r);
            let payer = state(&r, HERO);
            let ally = state(&r, OWNER);
            assert_eq!(payer.revivals_left, u8::from(!revive));
            assert_eq!(
                payer.hp,
                if revive || guard == Some(HERO) {
                    500.
                } else {
                    1000.
                }
            );
            assert_eq!((ally.hp, state(&r, PART).hp), (1., 990.));
            assert_eq!(
                ally.energy,
                if revive { 1. } else { 11. },
                "{outer:?}, {guard:?}"
            );
        }
    }
}
