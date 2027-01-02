//! 多施加者、覆盖策略与逐层消耗。
use super::{hook, record, reward, when};
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

fn shield(key: u32, amount: f64, turns: u16, mode: ShieldMode) -> Effect {
    Effect::LayeredShield {
        key,
        amount: Expression::Constant { value: amount },
        mode,
        max_total: Expression::Constant { value: 100.0 },
        duration_turns: turns,
        target: Target::AllAllies,
    }
}

#[test]
fn short_layer_expires_without_refreshing_another_casters_layer() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0), unit(UnitId(1), 1.0)],
        vec![vec![unit(UnitId(2), 2.0)]],
    );
    s.max_actions = 1;
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![shield(1, 80.0, 3, ShieldMode::Stack)],
        ),
        hook(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![shield(1, 40.0, 1, ShieldMode::Stack)],
        ),
        hook(
            UnitId(1),
            BattleEvent::ShieldExpired,
            vec![
                when(EventFlag::SourceIsSelf, reward(1.0)),
                record("expired", EventValue::ShieldAmount),
            ],
        ),
        hook(UnitId(1), BattleEvent::ShieldBroken, vec![reward(10.0)]),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).shield, 80.0);
    let b = state(&r, UnitId(1));
    close(b.shield, 120.0);
    close(b.energy, 1.0);
    close(b.dynamic_values[&"expired".into()], 40.0);
}

#[test]
fn stacking_replacing_and_keeping_stronger_are_scoped_to_one_key() {
    for (mode, total, gained) in [
        (ShieldMode::Stack, 120.0, 3.0),
        (ShieldMode::Replace, 50.0, 2.0),
        (ShieldMode::KeepStronger, 100.0, 2.0),
    ] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.0)],
            vec![vec![unit(UnitId(1), 2.0)]],
        );
        s.max_actions = 1;
        s.allies[0].actions = vec![action(
            "cast",
            vec![
                shield(1, 80.0, 2, mode),
                shield(2, 20.0, 2, mode),
                shield(1, 30.0, 2, mode),
            ],
        )];
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::ShieldGained,
            vec![reward(1.0)],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).shield, total);
        close(state(&r, UnitId(0)).energy, gained);
    }
}

#[test]
fn hit_breaks_soonest_expiring_first_then_opening_shield_last() {
    for (amount, remaining, hp, count) in [(45.0, 135.0, 1000.0, 1.0), (200.0, 0.0, 980.0, 3.0)] {
        let mut s = scenario(
            vec![unit(UnitId(0), 1.0)],
            vec![vec![unit(UnitId(1), 100.0)]],
        );
        s.max_actions = 1;
        s.mechanics.opening_ally_shield_percent = vec![10];
        s.waves[0][0].actions = vec![action("strike", vec![damage(amount, Target::AllEnemies)])];
        s.mechanics.triggers = vec![
            hook(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![
                    shield(1, 50.0, 3, ShieldMode::Stack),
                    shield(2, 30.0, 1, ShieldMode::Stack),
                ],
            ),
            hook(
                UnitId(0),
                BattleEvent::ShieldBroken,
                vec![
                    reward(1.0),
                    Effect::Conditional {
                        condition: Condition::ShieldKey { key: 2 },
                        then_effects: vec![record("broken", EventValue::ShieldAmount)],
                        else_effects: vec![],
                    },
                ],
            ),
        ];
        let r = simulate(&s, 42).unwrap();
        let a = state(&r, UnitId(0));
        close(a.shield, remaining);
        close(a.hp, hp);
        close(a.energy, count);
        close(a.dynamic_values[&"broken".into()], 30.0);
    }
}

#[test]
fn team_shield_spends_one_pool_across_two_recipients_and_breaks_once() {
    let mut s = scenario(
        vec![unit(UnitId(0), 200.)],
        vec![vec![unit(UnitId(1), 10.), unit(UnitId(2), 10.)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action("hit", vec![damage(60., Target::AllEnemies)])];
    s.mechanics.triggers = vec![
        hook(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![Effect::TeamShield {
                key: 71,
                amount: Expression::Constant { value: 100. },
            }],
        ),
        hook(
            UnitId(1),
            BattleEvent::ShieldBroken,
            vec![when(EventFlag::SourceIsSelf, reward(1.))],
        ),
    ];
    let r = simulate(&s, 5).unwrap();
    close(state(&r, UnitId(1)).hp, 1000.);
    close(state(&r, UnitId(2)).hp, 980.);
    close(state(&r, UnitId(1)).energy, 1.);
    close(state(&r, UnitId(2)).shield, 0.);
}

fn team(key: u32, value: f64) -> Effect {
    Effect::TeamShield {
        key,
        amount: Expression::Constant { value },
    }
}

fn hit_across_shield_books(amount: f64, shared: f64, personal: f64) -> BattleResult {
    let (attacker, enemy) = (UnitId(0), UnitId(1));
    let mut s = scenario(vec![unit(attacker, 100.)], vec![vec![unit(enemy, 1.)]]);
    s.max_actions = 1;
    s.waves[0][0].initial_hp = 0.5;
    s.allies[0].actions = vec![action(
        "hit",
        vec![Effect::TrueDamage {
            amount: Expression::Constant { value: amount },
            target: Target::AllEnemies,
        }],
    )];
    s.mechanics.triggers = vec![
        hook(
            enemy,
            BattleEvent::BattleStart,
            vec![team(1, shared), shield(2, personal, 2, ShieldMode::Stack)],
        ),
        hook(enemy, BattleEvent::HpLost, vec![reward(10.)]),
        hook(
            attacker,
            BattleEvent::DamageResolved,
            vec![
                record("absorbed", EventValue::ShieldAbsorbed),
                record("loss", EventValue::HpLoss),
            ],
        ),
    ];
    simulate(&s, 42).unwrap()
}

#[test]
fn full_absorption_across_shared_and_personal_layers_skips_hp_loss() {
    // 16.1 加上余量会舍入到略小于 100.8 的值。个人盾足够覆盖整份余量。
    let r = hit_across_shield_books(100.8, 16.1, 100.);
    let target = state(&r, UnitId(1));
    close(target.shield, 15.3);
    assert_eq!((target.hp, target.energy), (0.5, 0.));
    let values = &state(&r, UnitId(0)).dynamic_values;
    assert_eq!(values[&"absorbed".into()], 100.8);
    assert_eq!(values[&"loss".into()], 0.);
}

#[test]
fn a_real_remainder_reaches_hp_even_if_total_absorption_rounds_up() {
    // 两层实扣量之和舍入到 1，逐层扣减后仍有可表示的余量。
    let gap = 2.0_f64.powi(-54);
    let r = hit_across_shield_books(1., 0.5, 0.5 - gap);
    let target = state(&r, UnitId(1));
    assert_eq!(
        (target.shield, target.hp, target.energy),
        (0., 0.5 - gap, 10.)
    );
    let values = &state(&r, UnitId(0)).dynamic_values;
    assert_eq!(values[&"absorbed".into()], 1.);
    assert_eq!(values[&"loss".into()], gap);
}

#[test]
fn overkill_preserves_the_sum_paid_by_team_and_personal_layers() {
    let (attacker, enemy) = (UnitId(0), UnitId(1));
    let mut s = scenario(vec![unit(attacker, 100.)], vec![vec![unit(enemy, 1.)]]);
    s.max_actions = 1;
    s.waves[0][0].initial_hp = 100.;
    s.allies[0].actions = vec![action(
        "hit",
        vec![Effect::TrueDamage {
            amount: Expression::Constant {
                value: 2.0_f64.powi(54),
            },
            target: Target::AllEnemies,
        }],
    )];
    s.mechanics.triggers = vec![
        hook(
            enemy,
            BattleEvent::BattleStart,
            vec![team(1, 1.), shield(2, 1., 2, ShieldMode::Stack)],
        ),
        hook(
            attacker,
            BattleEvent::ShieldBroken,
            vec![record("broken", EventValue::ShieldAmount), reward(1.)],
        ),
        hook(
            attacker,
            BattleEvent::DamageResolved,
            vec![
                record("absorbed", EventValue::ShieldAbsorbed),
                record("effective", EventValue::EffectiveDamage),
            ],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    let target = state(&r, enemy);
    assert_eq!((target.shield, target.hp), (0., 0.));
    let source = state(&r, attacker);
    assert_eq!(source.energy, 2.);
    let v = &source.dynamic_values;
    assert_eq!(v[&"broken".into()], 1.);
    assert_eq!(v[&"absorbed".into()], 2.);
    assert_eq!(v[&"effective".into()], 102.);
}

#[test]
fn shared_balance_precedes_personal_shields_and_the_other_team_is_independent() {
    let mut s = scenario(
        vec![unit(UnitId(0), 10.), unit(UnitId(1), 1.)],
        vec![vec![unit(UnitId(2), 200.)]],
    );
    s.max_actions = 1;
    s.allies[0].stats.shield_bonus = 0.25;
    s.waves[0][0].actions = vec![action("blast", vec![damage(60., Target::AllEnemies)])];
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![team(7, 40.), team(7, 80.)],
        ),
        hook(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![shield(4, 30., 2, ShieldMode::Stack)],
        ),
        hook(UnitId(2), BattleEvent::BattleStart, vec![team(7, 66.)]),
        hook(
            UnitId(0),
            BattleEvent::ShieldBroken,
            vec![record("last", EventValue::ShieldAmount)],
        ),
        hook(
            UnitId(0),
            BattleEvent::UnitAttacked,
            vec![Effect::Conditional {
                condition: Condition::AttackedWithShield { key: 7 },
                then_effects: vec![reward(1.)],
                else_effects: vec![],
            }],
        ),
    ];
    let r = simulate(&s, 6).unwrap();
    let a = state(&r, UnitId(0));
    close(a.shield, 30.);
    close(state(&r, UnitId(1)).shield, 10.);
    close(state(&r, UnitId(2)).shield, 66.);
    close(a.dynamic_values[&"last".into()], 40.);
    close(a.energy, 2.);
}

#[test]
fn remaining_team_balance_is_observable_on_every_living_member() {
    let mut s = scenario(
        vec![unit(UnitId(0), 10.), unit(UnitId(1), 1.)],
        vec![vec![unit(UnitId(2), 200.)]],
    );
    s.max_actions = 1;
    s.waves[0][0].actions = vec![action("blast", vec![damage(20., Target::AllEnemies)])];
    s.mechanics.triggers = vec![
        hook(UnitId(0), BattleEvent::BattleStart, vec![team(7, 100.)]),
        hook(UnitId(0), BattleEvent::ShieldGained, vec![reward(5.)]),
        hook(
            UnitId(0),
            BattleEvent::ActionEnd,
            vec![Effect::Conditional {
                condition: Condition::HasShield {
                    target: Target::AllAllies,
                    key: 7,
                },
                then_effects: vec![reward(3.)],
                else_effects: vec![],
            }],
        ),
    ];
    let r = simulate(&s, 6).unwrap();
    for id in [UnitId(0), UnitId(1)] {
        close(state(&r, id).shield, 60.)
    }
    close(state(&r, UnitId(0)).energy, 8.);
}

#[test]
fn source_exits_without_consuming_a_teammates_layer_or_firing_a_break() {
    let mut s = scenario(
        vec![unit(UnitId(0), 200.), unit(UnitId(1), 1.)],
        vec![vec![unit(UnitId(2), 10.)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action("leave", vec![Effect::ForceDefeatSelf])];
    s.mechanics.triggers = vec![
        hook(UnitId(0), BattleEvent::BattleStart, vec![team(7, 100.)]),
        hook(UnitId(1), BattleEvent::BattleStart, vec![team(7, 80.)]),
        hook(UnitId(1), BattleEvent::ShieldBroken, vec![reward(2.)]),
    ];
    let r = simulate(&s, 6).unwrap();
    close(state(&r, UnitId(0)).shield, 0.);
    close(state(&r, UnitId(1)).shield, 80.);
    close(state(&r, UnitId(1)).energy, 0.);
}

#[test]
fn team_shield_requires_a_finite_non_negative_amount() {
    for value in [-1., f64::INFINITY, f64::NAN] {
        let mut s = scenario(vec![unit(UnitId(0), 1.)], vec![vec![unit(UnitId(1), 200.)]]);
        s.max_actions = 1;
        s.mechanics.triggers = vec![hook(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![team(1, value)],
        )];
        assert!(simulate(&s, 1).is_err());
    }
}

#[test]
fn revoking_one_source_after_a_hit_preserves_the_other_sources_exact_balance() {
    for (layer_key, expected) in [(None, 39.5), (Some(2), 56.5), (Some(9), 96.5)] {
        let mut s = scenario(
            vec![unit(UnitId(0), 10.), unit(UnitId(1), 20.)],
            vec![vec![unit(UnitId(2), 100.)]],
        );
        s.max_actions = 1;
        s.waves[0][0].actions = vec![action("impact", vec![damage(35.5, Target::AllEnemies)])];
        let clear = Effect::ClearShieldLayers {
            source: Target::SelfUnit,
            layer_key,
            target: Target::AllAllies,
        };
        s.mechanics.triggers = vec![
            hook(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![
                    shield(1, 10., 1, ShieldMode::Stack),
                    shield(2, 40., 4, ShieldMode::Stack),
                    Effect::Shield {
                        scale: Scale::Attack,
                        ratio: 0.,
                        flat: 17.,
                        max_total: 500.,
                        duration_turns: 5,
                        target: Target::AllAllies,
                    },
                ],
            ),
            hook(
                UnitId(1),
                BattleEvent::BattleStart,
                vec![
                    shield(2, 40., 3, ShieldMode::Stack),
                    shield(2, 25., 3, ShieldMode::Stack),
                ],
            ),
            hook(
                UnitId(0),
                BattleEvent::AttackCompleted,
                vec![clear.clone(), clear],
            ),
            hook(UnitId(0), BattleEvent::ShieldBroken, vec![reward(1.)]),
            hook(UnitId(0), BattleEvent::ShieldExpired, vec![reward(10.)]),
        ];
        let r = simulate(&s, 42).unwrap();
        // 每个持有者先耗尽第一源的短盾，再从第二源的同键盾扣 25.5。
        for id in [0, 1] {
            assert_eq!(state(&r, UnitId(id)).shield, expected);
        }
        close(state(&r, UnitId(0)).energy, 2.);
    }
}

#[test]
fn clear_by_event_source_preserves_opening_and_shared_shields() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 1.)],
        vec![vec![unit(UnitId(2), 2.)]],
    );
    s.max_actions = 1;
    s.mechanics.opening_ally_shield_percent = vec![10, 10];
    s.allies[0].actions = vec![action(
        "protect",
        vec![
            Effect::TeamShield {
                key: 5,
                amount: Expression::Constant { value: 20. },
            },
            shield(5, 40., 2, ShieldMode::Stack),
        ],
    )];
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(1).into()),
        ..Trigger::new(
            UnitId(1),
            BattleEvent::ShieldGained,
            vec![Effect::ClearShieldLayers {
                source: Target::EventSource,
                layer_key: None,
                target: Target::SelfUnit,
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).shield, 160.);
    close(state(&r, UnitId(1)).shield, 120.);
}
