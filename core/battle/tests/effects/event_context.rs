//! 合成用例验证监听器读到的事件参数与次数限制。
mod enemy_phases;
mod health;
mod prevention;
mod resources;
mod shields;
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
fn group_writes_share_hit_values_and_read_each_recipients_health() {
    let write = |key: &str, value| Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::AllAllies,
    };
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action("hit", vec![damage(100.0, Target::AbilityTarget)])];
    let mut partner = unit("partner", 10.0);
    partner.stats.max_hp = 1500.0;
    let mut s = scenario(vec![hero, partner], vec![vec![unit("foe", 1.0)]]);
    s.max_actions = 1;
    s.mechanics.triggers.push(hook(
        "hero",
        BattleEvent::Hit,
        vec![
            write(
                "hit",
                Expression::Event {
                    field: EventValue::Damage,
                },
            ),
            write("max", Expression::MaxHp),
            write("zero", Expression::Constant { value: 1.0 }),
            write("zero", Expression::Constant { value: -0.0 }),
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    for (id, hp) in [("hero", 1000.0), ("partner", 1500.0)] {
        let values = &state(&r, id).dynamic_values;
        close(values[&"hit".into()], 100.0);
        close(values[&"max".into()], hp);
        assert_eq!(values[&"zero".into()].to_bits(), (-0.0_f64).to_bits());
    }
}

#[test]
fn constant_writes_validate_finiteness_only_for_selected_targets() {
    let mut s = scenario(vec![unit("hero", 100.0)], vec![vec![unit("foe", 1.0)]]);
    let invalid = |target| Effect::SetDynamicValue {
        key: "x".into(),
        value: Expression::Constant {
            value: f64::INFINITY,
        },
        target,
    };
    s.max_actions = 1;
    s.allies[0].actions = vec![action("empty", vec![invalid(Target::EventTarget)])];
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "hero").dynamic_values.contains_key(&"x".into()));
    s.allies[0].actions = vec![action("bad", vec![invalid(Target::AllAllies)])];
    assert_eq!(
        simulate(&s, 42).unwrap_err(),
        "nonfinite dynamic expression result"
    );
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
    close(state(&r, "foe").accumulated_hp_loss, 100.0);
    for (key, expected) in [
        ("amount", 600.0),
        ("shield", 50.0),
        ("hp", 100.0),
        ("effective", 150.0),
    ] {
        close(hero.dynamic_values[&key.into()], expected);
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
fn empty_boundary_events_still_reset_action_and_turn_limits() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action(
        "twice",
        vec![
            limited(LimitScope::Action, reward(1.0)),
            limited(LimitScope::Action, reward(2.0)),
            limited(LimitScope::NaturalTurn, reward(10.0)),
            limited(LimitScope::NaturalTurn, reward(20.0)),
        ],
    )];
    let mut s = scenario(vec![hero], vec![vec![unit("foe", 1.0)]]);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "hero").energy, 22.0);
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

fn hp_response() -> Effect {
    Effect::Conditional {
        condition: Condition::EventHpBelow { fraction: 0.01 },
        then_effects: vec![Effect::RestoreEventHp { fraction: 1.0 }, reward(1.0)],
        else_effects: vec![],
    }
}

fn lethal_case(amount: f64) -> Scenario {
    let mut hero = unit("hero", 1.0);
    hero.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 5.0,
    });
    let mut enemy = unit("enemy", 100.0);
    enemy.actions = vec![action("strike", vec![damage(amount, Target::AllEnemies)])];
    let mut s = scenario(vec![hero, unit("helper", 2.0)], vec![vec![enemy]]);
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.max_actions = 1;
    s.mechanics.triggers = vec![
        hook("helper", BattleEvent::Death, vec![reward(1.0)]),
        hook("helper", BattleEvent::Revive, vec![reward(10.0)]),
        hook("enemy", BattleEvent::Kill, vec![reward(20.0)]),
        hook(
            "enemy",
            BattleEvent::Hit,
            vec![when(EventFlag::Lethal, reward(1.0))],
        ),
    ];
    s.allies[1].stats.max_hp = 5000.0;
    s.allies[1].initial_hp = 5000.0;
    s
}

#[test]
fn threshold_includes_zero_but_excludes_exactly_one_percent() {
    for (amount, hp, energy) in [
        (990.0, 10.0, 0.0),
        (991.0, 1000.0, 1.0),
        (1200.0, 1000.0, 1.0),
    ] {
        let mut s = lethal_case(amount);
        s.mechanics
            .triggers
            .push(hook("hero", BattleEvent::HpLost, vec![hp_response()]));
        let r = simulate(&s, 42).unwrap();
        let hero = state(&r, "hero");
        close(hero.hp, hp);
        close(hero.energy, energy);
        assert_eq!(hero.revivals_left, 1);
        close(state(&r, "helper").energy, 0.0);
        close(
            state(&r, "enemy").energy,
            if amount >= 1000.0 { 1.0 } else { 0.0 },
        );
    }
}

#[test]
fn ally_prevention_runs_only_after_self_response_and_before_system_revival() {
    for (own, ally, hp, events, charges) in [
        (true, true, 1000.0, 0.0, 1),
        (false, true, 250.0, 5.0, 1),
        (false, false, 500.0, 11.0, 0),
    ] {
        let mut s = lethal_case(1000.0);
        if own {
            s.mechanics
                .triggers
                .push(hook("hero", BattleEvent::HpLost, vec![hp_response()]));
        }
        if ally {
            for _ in 0..2 {
                s.mechanics.triggers.push(hook(
                    "helper",
                    BattleEvent::BeforeIncapacitation,
                    vec![Effect::RestoreEventHp { fraction: 0.25 }, reward(5.0)],
                ));
            }
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "hero").hp, hp);
        assert_eq!(state(&r, "hero").revivals_left, charges);
        close(state(&r, "helper").energy, events);
        close(r.penalty_av, if charges == 0 { 5.0 } else { 0.0 });
        close(state(&r, "enemy").energy, 1.0);
    }
}

#[test]
fn restored_target_can_be_defeated_again_inside_same_callback() {
    let mut s = lethal_case(1000.0);
    s.mechanics.triggers.push(Trigger {
        uses: 1,
        ..hook(
            "hero",
            BattleEvent::HpLost,
            vec![
                Effect::RestoreEventHp { fraction: 0.25 },
                damage(260.0, Target::SelfUnit),
            ],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "hero").hp, 500.0);
    close(state(&r, "helper").energy, 11.0);
}

#[test]
fn shield_only_hit_does_not_fire_hp_loss() {
    let mut s = lethal_case(50.0);
    s.mechanics.triggers.push(hook(
        "hero",
        BattleEvent::BattleStart,
        vec![Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 50.0,
            max_total: 50.0,
            duration_turns: 2,
            target: Target::SelfUnit,
        }],
    ));
    s.mechanics
        .triggers
        .push(hook("hero", BattleEvent::HpLost, vec![reward(1.0)]));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "hero").energy, 0.0);
    close(state(&r, "hero").hp, 1000.0);
}

#[test]
fn opening_loss_allows_threshold_response_without_hit_or_kill() {
    let mut s = scenario(vec![unit("hero", 100.0)], vec![vec![unit("foe", 1.0)]]);
    s.max_actions = 1;
    s.waves[0][0].initial_hp = 5.0;
    s.mechanics.opening_enemy_hp_loss_percent = 1;
    s.mechanics
        .triggers
        .push(hook("foe", BattleEvent::HpLost, vec![hp_response()]));
    for event in [BattleEvent::Hit, BattleEvent::Kill, BattleEvent::Death] {
        s.mechanics
            .triggers
            .push(hook("hero", event, vec![reward(1.0)]));
    }
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "foe").hp, 1000.0);
    close(state(&r, "foe").accumulated_hp_loss, 5.0);
    close(state(&r, "hero").energy, 0.0);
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
