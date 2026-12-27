//! 主动耗血、实际扣血与治疗溢出的组合测试。
use super::{hook, hp_response, record, reward, when};
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("skill", effects)];
    let mut s = scenario(
        vec![hero, unit(UnitId(1), 2.0)],
        vec![vec![unit(UnitId(2), 1.0)]],
    );
    s.max_actions = 1;
    s
}

fn spend(cost: HpCost, minimum_hp: f64, target: Target) -> Effect {
    Effect::ConsumeHp {
        cost,
        minimum_hp,
        target,
    }
}

fn heal(flat: f64, target: Target) -> Effect {
    Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.0,
        flat,
        target,
    }
}

#[test]
fn support_replacement_uses_raw_amount_and_preserves_other_recipients() {
    let mut s = scene(vec![
        heal(100.0, Target::AllAllies),
        Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 600.0,
            max_total: 1000.0,
            duration_turns: 2,
            target: Target::AllAllies,
        },
    ]);
    s.mechanics.support_costs.insert(
        UnitId(1),
        SupportCost {
            hp_steps: None,
            ratio: 0.5,
            max_hp_fraction: 0.25,
        },
    );
    s.mechanics.opening_ally_shield_percent = vec![0, 10];
    s.allies[0].stats.healing_bonus = 0.2;
    s.allies[1].stats.incoming_healing_bonus = 0.5;
    s.mechanics.triggers = vec![Trigger {
        subject: Some(UnitId(1).into()),
        ..hook(UnitId(1), BattleEvent::HpConsumed, vec![reward(1.0)])
    }];
    let result = simulate(&s, 42).unwrap();
    let ally = state(&result, UnitId(1));
    close(ally.hp, 1000.0 - 50.0 - 85.0 - 250.0);
    close(ally.energy, 3.0);
    close(ally.shield, 0.0);
    close(state(&result, UnitId(0)).shield, 600.0);
}

#[test]
fn consumption_uses_payers_hp_skips_shield_and_stops_at_floor() {
    let mut s = scene(vec![
        Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 200.0,
            max_total: 200.0,
            duration_turns: 2,
            target: Target::AllAllies,
        },
        spend(HpCost::Max { ratio: 0.02 }, 1.0, Target::AllAllies),
        spend(HpCost::Current { ratio: 0.15 }, 1.0, Target::AllAllies),
        Effect::AttackFinish,
    ]);
    s.allies[1].stats.max_hp = 2000.0;
    s.allies[1].initial_hp = 30.0;
    s.allies[1].stats.damage_reduction = 0.9;
    s.mechanics.ally_damage_factor = 0.1;
    s.mechanics.triggers = vec![
        hook(
            UnitId(1),
            BattleEvent::HpLost,
            vec![when(EventFlag::HpConsumption, reward(1.0))],
        ),
        Trigger {
            subject: Some(UnitId(1).into()),
            ..hook(
                UnitId(0),
                BattleEvent::HpConsumed,
                vec![
                    record("requested", EventValue::RequestedHpCost),
                    record("paid", EventValue::HpConsumed),
                    when(EventFlag::SourceIsSelf, reward(2.0)),
                ],
            )
        },
        hook(UnitId(0), BattleEvent::Hit, vec![reward(10.0)]),
        hook(
            UnitId(1),
            BattleEvent::AfterBeingAttacked,
            vec![reward(10.0)],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, UnitId(0));
    close(hero.hp, 833.0);
    close(hero.energy, 2.0);
    close(hero.dynamic_values[&"requested".into()], 40.0);
    close(hero.dynamic_values[&"paid".into()], 29.0);
    let ally = state(&r, UnitId(1));
    close(ally.hp, 1.0);
    close(ally.shield, 200.0);
    close(ally.energy, 1.0);
}

#[test]
fn zero_allowed_consumption_can_restore_or_enter_incapacitation() {
    for restore in [true, false] {
        let mut s = scene(vec![spend(
            HpCost::Current { ratio: 1.0 },
            0.0,
            Target::SelfUnit,
        )]);
        if restore {
            s.mechanics
                .triggers
                .push(hook(UnitId(0), BattleEvent::HpLost, vec![hp_response()]));
        }
        s.mechanics.triggers.push(hook(
            UnitId(1),
            BattleEvent::Death,
            vec![
                when(EventFlag::HpConsumption, reward(1.0)),
                record("loss", EventValue::HpLoss),
            ],
        ));
        s.mechanics
            .triggers
            .push(hook(UnitId(1), BattleEvent::Kill, vec![reward(10.0)]));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).hp, if restore { 1000.0 } else { 0.0 });
        close(state(&r, UnitId(1)).energy, if restore { 0.0 } else { 1.0 });
        if !restore {
            close(state(&r, UnitId(1)).dynamic_values[&"loss".into()], 1000.0);
        }
    }
}

#[test]
fn healing_reports_per_recipient_values_including_full_hp() {
    let mut s = scene(vec![heal(100.0, Target::AllAllies)]);
    s.allies[0].stats.healing_bonus = 0.2;
    s.allies[1].stats.incoming_healing_bonus = 0.3;
    s.allies[1].initial_hp = 950.0;
    let mut effects = vec![];
    for (key, field) in [
        ("raw", EventValue::Healing),
        ("actual", EventValue::EffectiveHealing),
        ("overflow", EventValue::Overhealing),
    ] {
        effects.push(Effect::SetDynamicValue {
            key: key.into(),
            value: Expression::Event { field },
            target: Target::EventTarget,
        });
    }
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        ..hook(UnitId(0), BattleEvent::Heal, effects)
    });
    let r = simulate(&s, 42).unwrap();
    for (id, raw, actual) in [(UnitId(0), 120.0, 0.0), (UnitId(1), 150.0, 50.0)] {
        let u = state(&r, id);
        close(u.hp, 1000.0);
        close(u.dynamic_values[&"raw".into()], raw);
        close(u.dynamic_values[&"actual".into()], actual);
        close(u.dynamic_values[&"overflow".into()], raw - actual);
    }
}

#[test]
fn nested_heal_uses_actual_cost_and_preserves_outer_event() {
    let mut s = scene(vec![spend(
        HpCost::Amount {
            value: Expression::Constant { value: 100.0 },
        },
        1.0,
        Target::SelfUnit,
    )]);
    s.allies[0].initial_hp = 41.0;
    s.allies[1].stats.healing_bonus = 0.5;
    s.mechanics.triggers = vec![
        hook(
            UnitId(1),
            BattleEvent::HpConsumed,
            vec![
                Effect::DynamicHeal {
                    amount: Expression::Event {
                        field: EventValue::HpConsumed,
                    },
                    target: Target::EventTarget,
                },
                record("paid", EventValue::HpLoss),
            ],
        ),
        hook(
            UnitId(1),
            BattleEvent::Heal,
            vec![
                record("restored", EventValue::EffectiveHealing),
                record("overflow", EventValue::Overhealing),
            ],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 61.0);
    let values = &state(&r, UnitId(1)).dynamic_values;
    close(values[&"paid".into()], 40.0);
    close(values[&"restored".into()], 60.0);
    close(values[&"overflow".into()], 0.0);
}

#[test]
fn consumption_and_received_attack_share_one_action_limit() {
    let mut s = scene(vec![damage(10.0, Target::AllEnemies), Effect::AttackFinish]);
    s.waves[0][0].actions = vec![action(
        "attack",
        vec![damage(10.0, Target::AllEnemies), Effect::AttackFinish],
    )];
    s.waves[0][0].stats.speed = 200.0;
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::AfterBeingAttacked,
            vec![
                spend(HpCost::Max { ratio: 0.1 }, 1.0, Target::SelfUnit),
                super::limited(LimitScope::Action, reward(10.0)),
            ],
        ),
        hook(
            UnitId(0),
            BattleEvent::HpConsumed,
            vec![when(
                EventFlag::TargetIsSelf,
                super::limited(LimitScope::Action, reward(1.0)),
            )],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 890.0);
    close(state(&r, UnitId(0)).energy, 1.0);
}

#[test]
fn negative_amounts_and_floor_are_rejected() {
    for effect in [
        heal(-1.0, Target::SelfUnit),
        spend(HpCost::Current { ratio: -0.1 }, 1.0, Target::SelfUnit),
        spend(HpCost::Max { ratio: 0.2 }, -1.0, Target::SelfUnit),
    ] {
        assert!(simulate(&scene(vec![effect]), 42)
            .unwrap_err()
            .contains("negative"));
    }
}

#[test]
fn only_the_hp_change_out_of_zero_marks_recovery() {
    let (hero, ally) = (UnitId(0), UnitId(1));
    for save in [
        Some(Effect::RestoreEventHp { fraction: 0.5 }),
        Some(Effect::PreventDeathHeal { fraction: 0.5 }),
        None,
    ] {
        let mut s = scene(vec![
            heal(100., Target::SelfUnit),
            spend(HpCost::Current { ratio: 1. }, 0., Target::SelfUnit),
        ]);
        s.allies[0].initial_hp = 600.;
        let recovered = |amount| when(EventFlag::RecoveredFromZero, reward(amount));
        s.mechanics.triggers.push(hook(
            ally,
            BattleEvent::HpChanged,
            vec![reward(1.), recovered(10.)],
        ));
        s.mechanics
            .triggers
            .push(hook(ally, BattleEvent::Heal, vec![recovered(50.)]));
        if let Some(effect) = save {
            // 嵌套恢复结束后，外层仍然是濒死事件。
            s.mechanics.triggers.push(hook(
                ally,
                BattleEvent::BeforeIncapacitation,
                vec![effect, recovered(50.)],
            ));
        } else {
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
        }
        let result = simulate(&s, 42).unwrap();
        close(state(&result, hero).hp, 500.);
        // 普通治疗、扣到零、恢复各通知一次。仅最后一次命中标记。
        close(state(&result, ally).energy, 13.);
    }
}

#[test]
fn a_guard_checks_surviving_losses_and_recoveries_but_not_ordinary_heals() {
    let ally = UnitId(1);
    for save in [
        Some(Effect::RestoreEventHp { fraction: 0.5 }),
        Some(Effect::PreventDeathHeal { fraction: 0.5 }),
        None,
    ] {
        let mut s = scene(vec![
            spend(HpCost::Current { ratio: 0.5 }, 0., Target::SelfUnit),
            heal(50., Target::SelfUnit),
            spend(HpCost::Current { ratio: 1. }, 0., Target::SelfUnit),
        ]);
        s.mechanics.register_trigger(hook(
            ally,
            BattleEvent::HpGuardCheck,
            vec![reward(1.), when(EventFlag::RecoveredFromZero, reward(10.))],
        ));
        if let Some(effect) = save {
            s.mechanics.register_trigger(hook(
                ally,
                BattleEvent::BeforeIncapacitation,
                vec![effect],
            ));
        } else {
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
        }
        let result = simulate(&s, 42).unwrap();
        close(state(&result, UnitId(0)).hp, 500.);
        // 第一次扣血和从零恢复各检查一次。普通治疗和仍为零血的目标均跳过。
        close(state(&result, ally).energy, 12.);
    }
}
