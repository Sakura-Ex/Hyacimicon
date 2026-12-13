//! 合成用例验证监听器读到的事件参数与次数限制。
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

fn hook(owner: &str, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: None,
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn record(key: &str, field: EventValue) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Event { field },
        target: Target::SelfUnit,
    }
}

fn reward(amount: f64) -> Effect {
    Effect::Energy {
        amount,
        target: Target::SelfUnit,
    }
}

fn when(flag: EventFlag, effect: Effect) -> Effect {
    Effect::Conditional {
        condition: Condition::EventFlag { flag },
        then_effects: vec![effect],
        else_effects: vec![],
    }
}

#[test]
fn overkill_reports_final_damage_shield_and_actual_loss() {
    let mut hero = unit("hero", 100.0);
    hero.stats.crit_rate = 1.0;
    hero.actions = vec![action(
        "hit",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 100.0,
            hits: 1,
            can_crit: true,
            target: Target::AllEnemies,
        }],
    )];
    let mut foe = unit("foe", 1.0);
    foe.initial_hp = 100.0;
    let mut s = scenario(vec![hero], vec![vec![foe]]);
    s.mechanics.currency_wars.push(CurrencyWarsPanel {
        lucky_hit_rate: 1.0,
        lucky_hit_damage: 1.0,
        ..Default::default()
    });
    s.mechanics.ally_damage_percent.push(DamagePercent {
        dealt: 150,
        taken: 100,
    });
    s.mechanics.triggers = vec![
        hook(
            "foe",
            BattleEvent::BattleStart,
            vec![Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 50.0,
                max_total: 50.0,
                duration_turns: 2,
                target: Target::SelfUnit,
            }],
        ),
        hook(
            "hero",
            BattleEvent::Hit,
            vec![
                record("amount", EventValue::Damage),
                record("shield", EventValue::ShieldAbsorbed),
                record("hp", EventValue::HpLoss),
                when(EventFlag::Critical, reward(1.0)),
                when(EventFlag::LuckyHit, reward(2.0)),
                when(EventFlag::Lethal, reward(4.0)),
                when(EventFlag::TargetIsSelf, reward(8.0)),
            ],
        ),
        hook(
            "hero",
            BattleEvent::Kill,
            vec![record("effective", EventValue::EffectiveDamage)],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, "hero");
    close(hero.energy, 7.0);
    for (key, expected) in [
        ("amount", 600.0),
        ("shield", 50.0),
        ("hp", 100.0),
        ("effective", 150.0),
    ] {
        close(hero.dynamic_values[key], expected);
    }
}

#[test]
fn nested_hit_restores_source_recipient_and_amount_for_each_aoe_victim() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action("hit", vec![damage(10.0, Target::AllEnemies)])];
    let mut s = scenario(
        vec![hero, unit("helper", 2.0)],
        vec![vec![unit("a", 1.0), unit("b", 1.0)]],
    );
    s.max_actions = 1;
    s.mechanics.triggers.push(Trigger {
        subject: Some("hero".into()),
        ..hook(
            "helper",
            BattleEvent::Hit,
            vec![
                damage(3.0, Target::EventTarget),
                Effect::DynamicEnergy {
                    amount: Expression::Event {
                        field: EventValue::HpLoss,
                    },
                    target: Target::EventTarget,
                },
                Effect::Energy {
                    amount: 1.0,
                    target: Target::EventSource,
                },
            ],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "hero").energy, 2.0);
    close(state(&r, "helper").energy, 0.0);
    for id in ["a", "b"] {
        close(state(&r, id).hp, 987.0);
        close(state(&r, id).energy, 10.0);
    }
}

#[test]
fn revival_keeps_both_deaths_but_only_final_kill_rewards_attacker() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action("hit", vec![damage(20.0, Target::AllEnemies); 2])];
    let mut foe = unit("foe", 1.0);
    foe.initial_hp = 1.0;
    foe.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.01,
        av_penalty: 0.0,
    });
    let mut s = scenario(vec![hero, unit("helper", 2.0)], vec![vec![foe]]);
    s.mechanics
        .triggers
        .push(hook("helper", BattleEvent::Death, vec![reward(1.0)]));
    for id in ["hero", "helper"] {
        s.mechanics.triggers.push(hook(
            id,
            BattleEvent::Kill,
            vec![when(EventFlag::SourceIsSelf, reward(10.0))],
        ));
    }
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "hero").energy, 10.0);
    close(state(&r, "helper").energy, 2.0);
}

fn limited(scope: LimitScope, effect: Effect) -> Effect {
    Effect::Limited {
        scope,
        key: 1,
        max_uses: 1,
        effects: vec![effect],
    }
}

#[test]
fn limits_share_keys_across_hooks_and_reset_for_each_owner_and_scope() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action("hit", vec![damage(10.0, Target::AllEnemies); 3])];
    let mut s = scenario(
        vec![hero, unit("helper", 2.0)],
        vec![vec![unit("foe", 1.0)]],
    );
    s.max_actions = 2;
    for id in ["hero", "helper"] {
        s.mechanics.triggers.push(hook(
            id,
            BattleEvent::TurnStart,
            vec![
                limited(LimitScope::NaturalTurn, reward(10.0)),
                limited(LimitScope::Action, reward(20.0)),
            ],
        ));
        s.mechanics.triggers.push(hook(
            id,
            BattleEvent::Hit,
            vec![
                limited(LimitScope::NaturalTurn, reward(20.0)),
                limited(LimitScope::Action, reward(1.0)),
            ],
        ));
    }
    let r = simulate(&s, 42).unwrap();
    for id in ["hero", "helper"] {
        close(state(&r, id).energy, 22.0);
    }
}

#[test]
fn two_attack_segments_share_one_recipient_reward_per_action() {
    let mut enemy = unit("enemy", 100.0);
    enemy.actions = vec![action(
        "attack",
        vec![
            damage(5.0, Target::AllEnemies),
            Effect::AttackFinish,
            damage(5.0, Target::AllEnemies),
            Effect::AttackFinish,
        ],
    )];
    let mut s = scenario(vec![unit("wearer", 1.0)], vec![vec![enemy]]);
    s.max_actions = 2;
    s.mechanics.triggers.push(hook(
        "wearer",
        BattleEvent::AfterBeingAttacked,
        vec![
            when(
                EventFlag::TargetIsSelf,
                limited(LimitScope::Action, reward(1.0)),
            ),
            Effect::Energy {
                amount: 1.0,
                target: Target::EventSource,
            },
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "wearer").energy, 2.0);
    close(state(&r, "enemy").energy, 4.0);
}

#[test]
fn global_event_has_no_damage_amount() {
    let mut s = scenario(vec![unit("hero", 100.0)], vec![vec![unit("foe", 1.0)]]);
    s.mechanics.triggers.push(hook(
        "hero",
        BattleEvent::BattleStart,
        vec![record("hp", EventValue::HpLoss)],
    ));
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("requires damage context"));
}
