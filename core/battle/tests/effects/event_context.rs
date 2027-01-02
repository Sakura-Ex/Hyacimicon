//! 合成用例验证监听器读到的事件参数与次数限制。
mod death_record;
mod enemy_phases;
mod health;
mod prevention;
mod resources;
mod shields;
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

fn hook(owner: UnitId, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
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
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("hit", vec![damage(100.0, Target::AbilityTarget)])];
    let mut partner = unit(UnitId(1), 10.0);
    partner.stats.max_hp = 1500.0;
    let mut s = scenario(vec![hero, partner], vec![vec![unit(UnitId(2), 1.0)]]);
    s.max_actions = 1;
    s.mechanics.triggers.push(hook(
        UnitId(0),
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
    for (id, hp) in [(UnitId(0), 1000.0), (UnitId(1), 1500.0)] {
        let values = &state(&r, id).dynamic_values;
        close(values[&"hit".into()], 100.0);
        close(values[&"max".into()], hp);
        assert_eq!(values[&"zero".into()].to_bits(), (-0.0_f64).to_bits());
    }
}

#[test]
fn constant_writes_validate_finiteness_only_for_selected_targets() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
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
    assert!(!state(&r, UnitId(0))
        .dynamic_values
        .contains_key(&"x".into()));
    s.allies[0].actions = vec![action("bad", vec![invalid(Target::AllAllies)])];
    assert_eq!(
        simulate(&s, 42).unwrap_err(),
        "nonfinite dynamic expression result"
    );
}

#[test]
fn overkill_reports_final_damage_shield_and_actual_loss() {
    let mut hero = unit(UnitId(0), 100.0);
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
    let mut foe = unit(UnitId(1), 1.0);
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
            UnitId(1),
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
            UnitId(0),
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
            UnitId(0),
            BattleEvent::Kill,
            vec![record("effective", EventValue::EffectiveDamage)],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, UnitId(0));
    close(hero.energy, 7.0);
    close(state(&r, UnitId(1)).accumulated_hp_loss, 100.0);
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
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("hit", vec![damage(10.0, Target::AllEnemies)])];
    let mut s = scenario(
        vec![hero, unit(UnitId(1), 2.0)],
        vec![vec![unit(UnitId(2), 1.0), unit(UnitId(3), 1.0)]],
    );
    s.max_actions = 1;
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        ..hook(
            UnitId(1),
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
    close(state(&r, UnitId(0)).energy, 2.0);
    close(state(&r, UnitId(1)).energy, 0.0);
    for id in [UnitId(2), UnitId(3)] {
        close(state(&r, id).hp, 987.0);
        close(state(&r, id).energy, 10.0);
    }
}

#[test]
fn revival_keeps_both_deaths_but_only_final_kill_rewards_attacker() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("hit", vec![damage(20.0, Target::AllEnemies); 2])];
    let mut foe = unit(UnitId(2), 1.0);
    foe.initial_hp = 1.0;
    foe.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.01,
        av_penalty: 0.0,
    });
    let mut s = scenario(vec![hero, unit(UnitId(1), 2.0)], vec![vec![foe]]);
    s.mechanics
        .triggers
        .push(hook(UnitId(1), BattleEvent::Death, vec![reward(1.0)]));
    for id in [UnitId(0), UnitId(1)] {
        s.mechanics.triggers.push(hook(
            id,
            BattleEvent::Kill,
            vec![when(EventFlag::SourceIsSelf, reward(10.0))],
        ));
    }
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 10.0);
    close(state(&r, UnitId(1)).energy, 2.0);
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
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action(
        "twice",
        vec![
            limited(LimitScope::Action, reward(1.0)),
            limited(LimitScope::Action, reward(2.0)),
            limited(LimitScope::NaturalTurn, reward(10.0)),
            limited(LimitScope::NaturalTurn, reward(20.0)),
        ],
    )];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 22.0);
}

#[test]
fn limits_share_keys_across_hooks_and_reset_for_each_owner_and_scope() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("hit", vec![damage(10.0, Target::AllEnemies); 3])];
    let mut s = scenario(
        vec![hero, unit(UnitId(1), 2.0)],
        vec![vec![unit(UnitId(2), 1.0)]],
    );
    s.max_actions = 2;
    for id in [UnitId(0), UnitId(1)] {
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
    for id in [UnitId(0), UnitId(1)] {
        close(state(&r, id).energy, 22.0);
    }
}

#[test]
fn two_attack_segments_share_one_recipient_reward_per_action() {
    let mut enemy = unit(UnitId(1), 100.0);
    enemy.actions = vec![action(
        "attack",
        vec![
            damage(5.0, Target::AllEnemies),
            Effect::AttackFinish,
            damage(5.0, Target::AllEnemies),
            Effect::AttackFinish,
        ],
    )];
    let mut s = scenario(vec![unit(UnitId(0), 1.0)], vec![vec![enemy]]);
    s.max_actions = 2;
    s.mechanics.triggers.push(hook(
        UnitId(0),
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
    close(state(&r, UnitId(0)).energy, 2.0);
    close(state(&r, UnitId(1)).energy, 4.0);
}

fn hp_response() -> Effect {
    Effect::Conditional {
        condition: Condition::EventHpBelow { fraction: 0.01 },
        then_effects: vec![Effect::RestoreEventHp { fraction: 1.0 }, reward(1.0)],
        else_effects: vec![],
    }
}

fn lethal_case(amount: f64) -> Scenario {
    let mut hero = unit(UnitId(0), 1.0);
    hero.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 5.0,
    });
    let mut enemy = unit(UnitId(2), 100.0);
    enemy.actions = vec![action("strike", vec![damage(amount, Target::AllEnemies)])];
    let mut s = scenario(vec![hero, unit(UnitId(1), 2.0)], vec![vec![enemy]]);
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.max_actions = 1;
    s.mechanics.triggers = vec![
        hook(UnitId(1), BattleEvent::Death, vec![reward(1.0)]),
        hook(UnitId(1), BattleEvent::Revive, vec![reward(10.0)]),
        hook(UnitId(2), BattleEvent::Kill, vec![reward(20.0)]),
        hook(
            UnitId(2),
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
            .push(hook(UnitId(0), BattleEvent::HpLost, vec![hp_response()]));
        let r = simulate(&s, 42).unwrap();
        let hero = state(&r, UnitId(0));
        close(hero.hp, hp);
        close(hero.energy, energy);
        assert_eq!(hero.revivals_left, 1);
        close(state(&r, UnitId(1)).energy, 0.0);
        close(
            state(&r, UnitId(2)).energy,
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
                .push(hook(UnitId(0), BattleEvent::HpLost, vec![hp_response()]));
        }
        if ally {
            for _ in 0..2 {
                s.mechanics.triggers.push(hook(
                    UnitId(1),
                    BattleEvent::BeforeIncapacitation,
                    vec![Effect::RestoreEventHp { fraction: 0.25 }, reward(5.0)],
                ));
            }
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).hp, hp);
        assert_eq!(state(&r, UnitId(0)).revivals_left, charges);
        close(state(&r, UnitId(1)).energy, events);
        close(r.penalty_av, if charges == 0 { 5.0 } else { 0.0 });
        close(state(&r, UnitId(2)).energy, 1.0);
    }
}

#[test]
fn restored_target_can_be_defeated_again_inside_same_callback() {
    let mut s = lethal_case(1000.0);
    s.mechanics.triggers.push(Trigger {
        uses: 1,
        ..hook(
            UnitId(0),
            BattleEvent::HpLost,
            vec![
                Effect::RestoreEventHp { fraction: 0.25 },
                damage(260.0, Target::SelfUnit),
            ],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 500.0);
    close(state(&r, UnitId(1)).energy, 11.0);
}

#[test]
fn shield_only_hit_does_not_fire_hp_loss() {
    let mut s = lethal_case(50.0);
    s.mechanics.triggers.push(hook(
        UnitId(0),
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
        .push(hook(UnitId(0), BattleEvent::HpLost, vec![reward(1.0)]));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 0.0);
    close(state(&r, UnitId(0)).hp, 1000.0);
}

#[test]
fn opening_loss_allows_threshold_response_without_hit_or_kill() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    s.max_actions = 1;
    s.waves[0][0].initial_hp = 5.0;
    s.mechanics.opening_enemy_hp_loss_percent = 1;
    s.mechanics
        .triggers
        .push(hook(UnitId(1), BattleEvent::HpLost, vec![hp_response()]));
    for event in [BattleEvent::Hit, BattleEvent::Kill, BattleEvent::Death] {
        s.mechanics
            .triggers
            .push(hook(UnitId(0), event, vec![reward(1.0)]));
    }
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 1000.0);
    close(state(&r, UnitId(1)).accumulated_hp_loss, 5.0);
    close(state(&r, UnitId(0)).energy, 0.0);
}

#[test]
fn global_event_has_no_damage_amount() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![record("hp", EventValue::HpLoss)],
    ));
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("requires damage context"));
}

#[test]
fn owner_and_global_turn_limits_include_opening_and_reset_independently() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 1.)],
        vec![vec![unit(UnitId(2), 2.)]],
    );
    s.max_actions = 2;
    for owner in [UnitId(0), UnitId(1)] {
        for event in [BattleEvent::BattleStart, BattleEvent::TurnStart] {
            s.mechanics.triggers.push(Trigger::new(
                owner,
                event,
                vec![
                    limited(LimitScope::UntilTurnEnd, reward(1.)),
                    limited(LimitScope::OwnerTurn, reward(10.)),
                ],
            ));
        }
    }
    let r = simulate(&s, 42).unwrap();
    // 开场两人各获 11。首回合只有行动者的个人计数重置，第二回合两人都重置全局计数。
    close(state(&r, UnitId(0)).energy, 32.);
    close(state(&r, UnitId(1)).energy, 12.);
}

#[test]
fn completed_attack_checks_only_hit_enemies_once() {
    use battle_core::modifiers::{ModifierDefinition, Property, PropertyChange, StackMode};
    for (broken, down, expected) in [
        (false, false, 0.),
        (true, false, 1.),
        (false, true, 10.),
        (true, true, 11.),
    ] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.)],
            vec![vec![unit(UnitId(1), 1.), unit(UnitId(2), 2.)]],
        );
        s.max_actions = 1;
        for target in &mut s.waves[0] {
            target.stats.toughness_broken = broken;
        }
        let mut effects = vec![];
        if down {
            s.mechanics.modifier_definitions.insert(
                "def".into(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                    properties: vec![PropertyChange {
                        property: Property::DefenseReductionTaken,
                        value: Expression::Constant { value: 0.1 },
                    }],
                },
            );
            effects.push(Effect::AddModifier {
                id: "def".into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::AllEnemies,
            });
        }
        effects.push(Effect::AttackInstance {
            effects: vec![damage(1., Target::AllEnemies); 2],
        });
        s.allies[0].actions = vec![action("test", effects)];
        for (condition, amount) in [
            (Condition::AttackHitBrokenEnemy, 1.),
            (Condition::AttackHitDefenseDownEnemy, 10.),
        ] {
            s.mechanics.triggers.push(Trigger::new(
                UnitId(0),
                BattleEvent::AttackCompleted,
                vec![Effect::Conditional {
                    condition,
                    then_effects: vec![reward(amount)],
                    else_effects: vec![],
                }],
            ));
        }
        close(
            state(&simulate(&s, 42).unwrap(), UnitId(0)).energy,
            expected,
        );
    }
}

#[test]
fn pending_option_preserves_zero_self_writes() {
    for include in [false, true] {
        let mut s = lethal_case(1200.);
        war_buff(&mut s, "saved", &[]);
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::HpLost,
            vec![
                Effect::ApplyModifier {
                    id: "saved".into(),
                    target: Target::SelfUnit,
                    stacks: Expression::Constant { value: 1. },
                    options: Box::new(ModifierOptions {
                        include_pending_death: include,
                        ..Default::default()
                    }),
                },
                Effect::RestoreEventHp { fraction: 0.3 },
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, UnitId(0));
        close(u.hp, 300.);
        assert_eq!(
            u.modifiers.iter().map(|m| m.stacks).collect::<Vec<_>>(),
            [1],
            "include={include}"
        );
    }
}

#[test]
fn pending_modifier_batch_skips_defeated_and_replaced_lives() {
    for revive in [false, true] {
        let mut s = lethal_case(0.);
        s.allies.swap(0, 1);
        for (n, u) in s.allies.iter_mut().enumerate() {
            u.id = UnitId(n);
        }
        if !revive {
            s.allies[1].revival = None;
        }
        war_buff(&mut s, "saved", &[]);
        s.mechanics.triggers = vec![hook(
            UnitId(2),
            BattleEvent::BattleStart,
            vec![Effect::ApplyModifier {
                id: "saved".into(),
                target: Target::AllEnemies,
                stacks: Expression::Constant { value: 1. },
                options: Box::new(ModifierOptions {
                    include_pending_death: true,
                    on_success: vec![damage(1200., Target::AllEnemies)],
                    ..Default::default()
                }),
            }],
        )];
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, UnitId(1));
        assert_eq!(u.alive, revive);
        assert!(u.modifiers.is_empty());
        assert_eq!(state(&r, UnitId(0)).modifiers.len(), 1);
    }
}
