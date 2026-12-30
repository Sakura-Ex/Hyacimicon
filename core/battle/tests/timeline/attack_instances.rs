//! 合成技能借助真实监听器核对攻击实例的事件顺序。
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression as E, model::*};
use BattleEvent::{
    AfterAttack, AfterBeingAttacked, AttackCompleted, AttackSegmentEnd, AttackStart,
    DamageResolved, Hit,
};
use EventValue::{AttackId, HitIndex, SegmentIndex, TargetCount};

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("skill", effects)];
    let mut s = scenario(
        vec![hero],
        vec![vec![unit(UnitId(1), 1.), unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s
}

fn listen(owner: UnitId, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        effects,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
    }
}

fn write(key: &str, value: E) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}

// 各样例中的编号和计数都只有一位。每次事件追加一位，首位 1 保留开头的零。
fn check(mut s: Scenario, expected: &[(BattleEvent, EventValue, &[u8])]) -> BattleResult {
    for &(event, field, _) in expected {
        let key = format!("{event:?}_{field:?}");
        s.mechanics.triggers.push(listen(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![write(&key, E::Constant { value: 1. })],
        ));
        let next = E::Add {
            left: E::Multiply {
                left: E::Variable {
                    key: key.clone().into(),
                }
                .into(),
                right: E::Constant { value: 10. }.into(),
            }
            .into(),
            right: E::Event { field }.into(),
        };
        s.mechanics
            .triggers
            .push(listen(UnitId(0), event, vec![write(&key, next)]));
    }
    let r = simulate(&s, 42).unwrap();
    let values = &state(&r, UnitId(0)).dynamic_values;
    for &(event, field, digits) in expected {
        let key = format!("{event:?}_{field:?}");
        let sequence = digits.iter().fold(1., |acc, &n| acc * 10. + f64::from(n));
        assert_eq!(values[&key.as_str().into()], sequence, "{key}: {digits:?}");
    }
    r
}

fn receive(id: UnitId) -> Trigger {
    listen(
        id,
        AfterBeingAttacked,
        vec![Effect::DynamicEnergy {
            amount: E::Event { field: AttackId },
            target: Target::SelfUnit,
        }],
    )
}

#[test]
fn two_attacks_in_one_action_reset_counters_and_recipients() {
    let mut s = scene(vec![
        Effect::AttackInstance {
            effects: vec![
                Effect::Damage {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 5.,
                    hits: 2,
                    can_crit: false,
                    target: Target::AllEnemies,
                },
                Effect::DynamicDamage {
                    scale: Scale::Attack,
                    ratio: E::Constant { value: 1. },
                    flat: E::Constant { value: 0. },
                    hits: 2,
                    can_crit: false,
                    target: Target::AllEnemies,
                },
            ],
        },
        Effect::AttackInstance {
            effects: vec![damage(7., Target::AbilityTarget)],
        },
    ]);
    s.mechanics
        .triggers
        .extend([receive(UnitId(1)), receive(UnitId(2))]);
    let r = check(
        s,
        &[
            (AttackStart, AttackId, &[1, 2]),
            (AttackStart, SegmentIndex, &[0, 0]),
            (AttackStart, HitIndex, &[0, 0]),
            (AttackStart, TargetCount, &[0, 0]),
            (Hit, HitIndex, &[1, 2, 3, 4, 5, 6, 7, 8, 1]),
            (Hit, TargetCount, &[1, 2, 2, 2, 2, 2, 2, 2, 1]),
            (DamageResolved, SegmentIndex, &[1, 1, 2, 2, 3, 3, 4, 4, 1]),
            (DamageResolved, HitIndex, &[1, 2, 3, 4, 5, 6, 7, 8, 1]),
            (AttackSegmentEnd, HitIndex, &[2, 4, 6, 8, 1]),
            (AttackSegmentEnd, SegmentIndex, &[1, 2, 3, 4, 1]),
            (AfterAttack, AttackId, &[1, 2]),
            (AttackCompleted, AttackId, &[1, 2]),
            (AfterAttack, TargetCount, &[2, 1]),
        ],
    );
    // 每个实际受击者按攻击实例回能一次。第二次攻击只命中 a。
    close(state(&r, UnitId(1)).energy, 3.);
    close(state(&r, UnitId(2)).energy, 1.);
    close(state(&r, UnitId(1)).hp, 963.);
    close(state(&r, UnitId(2)).hp, 970.);
}

#[test]
fn each_bounce_finishes_one_segment_after_all_its_damage_effects() {
    let mut s = scene(vec![Effect::AttackInstance {
        effects: vec![Effect::DynamicBounce {
            selection: battle_core::model::BounceSelection::BoundFirst,
            hits: battle_core::expression::Expression::Constant { value: 3. },
            repeat_factor: 1.,
            effects: vec![
                damage(2., Target::ContextTarget),
                damage(3., Target::ContextTarget),
            ],
        }],
    }]);
    s.waves[0].truncate(1);
    s.mechanics.triggers.push(receive(UnitId(1)));
    let r = check(
        s,
        &[
            (Hit, SegmentIndex, &[1, 1, 2, 2, 3, 3]),
            (AttackSegmentEnd, SegmentIndex, &[1, 2, 3]),
            (AttackSegmentEnd, HitIndex, &[2, 4, 6]),
            (AttackSegmentEnd, TargetCount, &[1, 1, 1]),
            (AfterAttack, HitIndex, &[6]),
        ],
    );
    close(state(&r, UnitId(1)).hp, 985.);
    close(state(&r, UnitId(1)).energy, 1.);
}

#[test]
fn deferred_bounce_keeps_the_bound_first_hit_and_draws_a_living_enemy_next() {
    for selection in [BounceSelection::BoundFirst, BounceSelection::PreferUnhit] {
        let mut s = scene(vec![Effect::DeferDeathSettlement {
            effects: vec![
                damage(10., Target::AbilityTarget),
                Effect::DynamicBounce {
                    hits: E::Constant { value: 2. },
                    selection,
                    repeat_factor: 1.,
                    effects: vec![damage(7., Target::ContextTarget)],
                },
            ],
        }]);
        s.waves[0][0].initial_hp = 5.;
        let r = check(s, &[(Hit, TargetCount, &[1, 1, 2])]);
        close(state(&r, UnitId(2)).hp, 993.);
    }
}

#[test]
fn deferred_volley_keeps_all_preselected_hits_after_a_lethal_first_hit() {
    let mut s = scene(vec![Effect::DeferDeathSettlement {
        effects: vec![Effect::PreselectedVolley {
            count: E::Constant { value: 3. },
            opening: vec![],
            effects: vec![damage(10., Target::ContextTarget)],
        }],
    }]);
    s.waves[0].truncate(1);
    s.waves[0][0].initial_hp = 5.;
    let r = check(s, &[(Hit, HitIndex, &[1, 2, 3])]);
    close(state(&r, UnitId(1)).accumulated_hp_loss, 5.);
}

#[test]
fn nested_listener_attack_restores_outer_hit_and_recipient_list() {
    let mut s = scene(vec![Effect::AttackInstance {
        effects: vec![
            damage(10., Target::AbilityTarget),
            damage(20., Target::AbilityTarget),
        ],
    }]);
    s.allies.push(unit(UnitId(1), 1.));
    crate::common::number_enemies(&mut s);
    // 先注册追击监听器，记录器会先看到内层两次命中，再看到恢复后的外层首次命中。
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        uses: 1,
        ..listen(
            UnitId(1),
            Hit,
            vec![Effect::AttackInstance {
                effects: vec![damage(5., Target::AllEnemies)],
            }],
        )
    });
    s.mechanics
        .triggers
        .extend([receive(UnitId(2)), receive(UnitId(3))]);
    let r = check(
        s,
        &[
            (AttackStart, AttackId, &[1, 2]),
            (Hit, AttackId, &[2, 2, 1, 1]),
            (Hit, HitIndex, &[1, 2, 1, 2]),
            (DamageResolved, AttackId, &[2, 2, 1, 1]),
            (DamageResolved, TargetCount, &[1, 2, 1, 1]),
            (AttackSegmentEnd, AttackId, &[2, 1, 1]),
            (AfterAttack, AttackId, &[2, 1]),
            (AttackCompleted, AttackId, &[2, 1]),
            (AfterAttack, SegmentIndex, &[1, 2]),
            (AfterAttack, TargetCount, &[2, 1]),
        ],
    );
    close(state(&r, UnitId(2)).energy, 3.);
    close(state(&r, UnitId(3)).energy, 2.);
}

#[test]
fn attack_ids_continue_across_action_boundaries() {
    let mut s = scene(vec![Effect::AttackInstance {
        effects: vec![damage(1., Target::AbilityTarget)],
    }]);
    s.max_actions = 2;
    check(
        s,
        &[
            (AttackStart, AttackId, &[1, 2]),
            (AfterAttack, AttackId, &[1, 2]),
            (AfterAttack, HitIndex, &[1, 1]),
        ],
    );
}

fn repeated_finishes() -> Vec<Effect> {
    vec![
        damage(10., Target::AllEnemies),
        Effect::AttackFinish,
        Effect::AttackFinish,
        damage(20., Target::AbilityTarget),
        Effect::AttackFinish,
    ]
}

#[test]
fn explicit_attack_finishes_once_even_with_manual_finish_markers() {
    let mut s = scene(vec![Effect::AttackInstance {
        effects: repeated_finishes(),
    }]);
    s.mechanics
        .triggers
        .extend([receive(UnitId(1)), receive(UnitId(2))]);
    let r = check(
        s,
        &[
            (AttackStart, AttackId, &[1]),
            (AfterAttack, AttackId, &[1]),
            (AfterAttack, HitIndex, &[3]),
            (AfterAttack, TargetCount, &[2]),
        ],
    );
    close(state(&r, UnitId(1)).energy, 1.);
    close(state(&r, UnitId(2)).energy, 1.);
}

#[test]
fn manual_finishes_share_counters_but_only_notify_new_recipients() {
    let mut s = scene(repeated_finishes());
    s.mechanics
        .triggers
        .extend([receive(UnitId(1)), receive(UnitId(2))]);
    let r = check(
        s,
        &[
            (AttackStart, AttackId, &[1]),
            (AfterAttack, AttackId, &[1, 1, 1]),
            (AttackCompleted, AttackId, &[1]),
            (AttackCompleted, HitIndex, &[3]),
            (AttackCompleted, TargetCount, &[2]),
            (AfterAttack, SegmentIndex, &[1, 1, 2]),
            (AfterAttack, HitIndex, &[2, 2, 3]),
            (AfterAttack, TargetCount, &[2, 2, 2]),
        ],
    );
    // 中间的空收尾没有受击者。末次只有 a 再次受击。
    close(state(&r, UnitId(1)).energy, 2.);
    close(state(&r, UnitId(2)).energy, 1.);
}

#[test]
fn joint_hits_complete_after_both_groups_and_before_the_resource_tail() {
    let actor = UnitId(0);
    let drain = Effect::Energy {
        target: Target::SelfUnit,
        amount: -10.,
    };
    let mut s = scene(vec![
        damage(10., Target::AbilityTarget),
        Effect::AttackFinish,
        Effect::JointAttack {
            effects: vec![damage(20., Target::AbilityTarget), Effect::AttackFinish],
        },
        drain.clone(),
    ]);
    // 两组收尾先扣能量，初始为零。完整攻击按总伤害回能，最后再执行尾段扣费。
    let total = E::Event {
        field: EventValue::AttackDamage,
    };
    s.mechanics.triggers.extend([
        listen(actor, AfterAttack, vec![drain]),
        listen(
            actor,
            AttackCompleted,
            vec![
                write("total", total.clone()),
                Effect::DynamicEnergy {
                    amount: total,
                    target: Target::SelfUnit,
                },
            ],
        ),
    ]);
    let r = check(
        s,
        &[
            (Hit, AttackId, &[1, 1]),
            (AfterAttack, HitIndex, &[1, 2]),
            (AttackCompleted, AttackId, &[1]),
            (AttackCompleted, HitIndex, &[2]),
        ],
    );
    close(state(&r, UnitId(1)).hp, 970.);
    close(state(&r, actor).dynamic_values[&"total".into()], 30.);
    close(state(&r, actor).energy, 20.);
}

/// 笑点入账会同步执行压轴奖励。固定增加和通用资源操作都要等这批命中返回。
#[test]
fn punchline_rewards_return_to_the_open_attack_before_completion() {
    for gain in [
        Effect::GainPunchlines { amount: 10. },
        Effect::ChangeResource {
            resource: Resource::Punchlines,
            operation: ResourceOperation::Add,
            amount: E::Constant { value: 10. },
            on_result: vec![],
        },
    ] {
        let mut s = scene(vec![
            damage(10., Target::AbilityTarget),
            Effect::AttackFinish,
            gain,
        ]);
        s.allies[0].actions.push(Action {
            kind: ActionKind::Elation,
            ..action("last", vec![])
        });
        s.mechanics.aha_moment = Some(AhaMoment {
            base_damage: 100.,
            speed: 1.,
            ..Default::default()
        });
        s.mechanics.finale = Some(FinaleRules {
            owner: UnitId(0),
            action: "last".into(),
            enhanced: false,
            borrow: None,
            team_merrymaking: 0.,
            ally_banger_ratio: 0.,
            speed_tiers: vec![],
            promotion: None,
            designation: None,
            reward: Some(PunchlineReward {
                threshold: 10.,
                used_key: "claimed".into(),
                effects: vec![damage(20., Target::AbilityTarget)],
            }),
        });
        let r = check(
            s,
            &[
                (Hit, AttackId, &[1, 1]),
                (AfterAttack, HitIndex, &[1, 2]),
                (AttackCompleted, HitIndex, &[2]),
            ],
        );
        close(state(&r, UnitId(1)).hp, 970.);
    }
}

#[test]
fn hit_healing_counts_groups_that_actually_hit_the_holder() {
    use battle_core::modifiers::Property;

    for (effects, heals) in [
        (repeated_finishes(), 2.),
        (
            vec![Effect::AttackInstance {
                effects: repeated_finishes(),
            }],
            1.,
        ),
    ] {
        let mut s = scene(effects);
        let heal = timed_status(
            &mut s,
            "hit_heal",
            StatusKind::Buff,
            3,
            &[Property::HealingOnHit],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![heal],
        ));
        let r = check(s, &[(AttackCompleted, AttackId, &[1])]);
        // 两次命中之间的空收尾没有受击者。显式攻击实例把两段合为一组。
        close(state(&r, UnitId(1)).hp, 1000. - 30. + heals);
        close(state(&r, UnitId(2)).hp, 1000. - 10. + 1.);
    }
}

#[test]
fn energy_listener_damage_stays_out_of_both_enclosing_attacks() {
    let mut s = scene(vec![Effect::AttackInstance {
        effects: vec![
            damage(10., Target::AbilityTarget),
            Effect::AttackInstance {
                effects: vec![
                    Effect::Energy {
                        amount: 1.,
                        target: Target::SelfUnit,
                    },
                    damage(20., Target::AbilityTarget),
                ],
            },
            damage(30., Target::AbilityTarget),
        ],
    }]);
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        ..listen(
            UnitId(0),
            BattleEvent::EnergyGained,
            vec![damage(5., Target::AllEnemies)],
        )
    });
    s.mechanics
        .triggers
        .extend([receive(UnitId(1)), receive(UnitId(2))]);
    let r = check(
        s,
        &[
            (AttackStart, AttackId, &[1, 2, 3]),
            (Hit, AttackId, &[1, 3, 3, 2, 1]),
            (AttackSegmentEnd, AttackId, &[1, 3, 2, 1]),
            (AfterAttack, AttackId, &[2, 1]),
            (AfterAttack, HitIndex, &[1, 2]),
            (AfterAttack, TargetCount, &[1, 1]),
        ],
    );
    // b 只受监听器伤害，不进入两次显式攻击的受击名单。
    close(state(&r, UnitId(1)).hp, 935.);
    close(state(&r, UnitId(1)).energy, 3.);
    close(state(&r, UnitId(2)).hp, 995.);
    close(state(&r, UnitId(2)).energy, 0.);
}

#[test]
fn nested_attack_restores_the_finished_prefix_and_discards_listener_hits() {
    let mut s = scene(vec![
        damage(1., Target::AbilityTarget),
        Effect::AttackFinish,
        Effect::AttackFinish,
    ]);
    s.allies.push(unit(UnitId(1), 1.));
    crate::common::number_enemies(&mut s);
    s.mechanics.triggers.extend([
        Trigger {
            uses: 1,
            ..listen(
                UnitId(0),
                AfterAttack,
                vec![
                    damage(2., Target::AllEnemies),
                    Effect::AttackInstance {
                        effects: vec![damage(3., Target::AllEnemies)],
                    },
                ],
            )
        },
        listen(
            UnitId(1),
            AfterAttack,
            vec![Effect::ForEachAttackTarget {
                effects: vec![Effect::Energy {
                    amount: 10.,
                    target: Target::ContextTarget,
                }],
            }],
        ),
        receive(UnitId(2)),
        receive(UnitId(3)),
    ]);
    let r = check(
        s,
        &[
            (AttackStart, AttackId, &[1, 2, 3]),
            (AfterAttack, AttackId, &[3, 1, 1]),
            (AfterAttack, TargetCount, &[2, 1, 1]),
        ],
    );
    // 内层 3 号攻击同时命中 a、b。外层两次收尾都只遍历 a，第二次没有新增受击者。
    close(state(&r, UnitId(2)).energy, 34.);
    close(state(&r, UnitId(3)).energy, 13.);
}

#[test]
fn listener_hit_is_a_random_candidate_only_until_the_current_finish_returns() {
    let actor = UnitId(0);
    let mut s = scene(vec![
        damage(100., Target::EnemyLowestHp),
        Effect::AttackFinish,
        Effect::AttackFinish,
    ]);
    s.waves[0][0].initial_hp = 20.;
    // 正式命中的目标已经退场。首个监听器打中另一人，只有本次重选能访问他。
    let bonus = |amount| Effect::Energy {
        amount,
        target: Target::ContextTarget,
    };
    let random = Effect::RetargetAttackRandom {
        effects: vec![bonus(3.)],
        empty_effects: vec![Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        }],
    };
    s.mechanics.triggers.extend([
        Trigger {
            uses: 1,
            ..listen(actor, AfterAttack, vec![damage(10., Target::AllEnemies)])
        },
        listen(
            actor,
            AfterAttack,
            vec![
                Effect::ForEachAttackTarget {
                    effects: vec![bonus(10.)],
                },
                random.clone(),
            ],
        ),
        listen(actor, AttackCompleted, vec![random]),
    ]);
    let r = check(
        s,
        &[
            (AfterAttack, TargetCount, &[1, 1]),
            (AttackCompleted, TargetCount, &[1]),
            (AttackCompleted, HitIndex, &[1]),
        ],
    );
    close(state(&r, actor).energy, 2.);
    close(state(&r, UnitId(2)).energy, 3.);
}

#[test]
fn early_finish_does_not_hide_the_first_real_attack() {
    let mut s = scene(vec![
        Effect::AttackFinish,
        damage(3., Target::AbilityTarget),
    ]);
    s.mechanics.triggers.push(receive(UnitId(1)));
    let r = check(
        s,
        &[
            (AttackStart, AttackId, &[1]),
            (AfterAttack, AttackId, &[1]),
            (AfterAttack, HitIndex, &[1]),
        ],
    );
    close(state(&r, UnitId(1)).energy, 1.);
}

#[test]
fn finish_before_the_first_bounce_hit_preserves_automatic_completion() {
    let effects = vec![Effect::AttackFinish, damage(3., Target::ContextTarget)];
    for bounce in [
        Effect::DynamicBounce {
            selection: battle_core::model::BounceSelection::BoundFirst,
            hits: battle_core::expression::Expression::Constant { value: 1. },
            repeat_factor: 1.,
            effects: effects.clone(),
        },
        Effect::DynamicBounce {
            hits: E::Constant { value: 1. },
            selection: BounceSelection::PreferUnhit,
            repeat_factor: 1.,
            effects,
        },
    ] {
        let mut s = scene(vec![bounce]);
        s.mechanics.triggers.push(receive(UnitId(1)));
        let r = check(
            s,
            &[
                (AttackStart, AttackId, &[1]),
                (AttackSegmentEnd, HitIndex, &[1]),
                (AfterAttack, HitIndex, &[1]),
                (AfterAttack, TargetCount, &[1]),
            ],
        );
        close(state(&r, UnitId(1)).energy, 1.);
    }
}

#[test]
fn empty_owned_finishes_do_not_create_attack_events() {
    let s = scene(vec![
        Effect::AttackFinish,
        Effect::Repeat {
            count: E::Constant { value: 1. },
            effects: vec![Effect::AttackFinish],
        },
    ]);
    check(
        s,
        &[(AttackStart, AttackId, &[]), (AfterAttack, AttackId, &[])],
    );
}

#[test]
fn implicit_attack_finishes_once_with_original_target_and_attacker() {
    let mut s = scene(vec![
        damage(3., Target::AbilityTarget),
        damage(2., Target::AllEnemies),
    ]);
    s.allies.push(unit(UnitId(1), 1.));
    crate::common::number_enemies(&mut s);
    s.mechanics.triggers.extend([
        receive(UnitId(2)),
        receive(UnitId(3)),
        listen(
            UnitId(1),
            AfterAttack,
            vec![
                Effect::Energy {
                    amount: 10.,
                    target: Target::EventTarget,
                },
                Effect::Energy {
                    amount: 5.,
                    target: Target::EventSource,
                },
            ],
        ),
    ]);
    let r = check(
        s,
        &[
            (AttackStart, AttackId, &[1]),
            (AfterAttack, AttackId, &[1]),
            (AfterAttack, HitIndex, &[3]),
            (AfterAttack, TargetCount, &[2]),
        ],
    );
    close(state(&r, UnitId(0)).energy, 5.);
    close(state(&r, UnitId(1)).energy, 0.);
    close(state(&r, UnitId(2)).energy, 11.);
    close(state(&r, UnitId(3)).energy, 1.);
}

#[test]
fn support_action_skips_attack_events() {
    let s = scene(vec![Effect::Energy {
        amount: 5.,
        target: Target::SelfUnit,
    }]);
    check(
        s,
        &[(AttackStart, AttackId, &[]), (AfterAttack, AttackId, &[])],
    );
}

#[test]
fn inner_finish_does_not_suppress_implicit_action_finish() {
    let s = scene(vec![
        damage(2., Target::AbilityTarget),
        Effect::AttackInstance {
            effects: vec![damage(1., Target::AllEnemies)],
        },
    ]);
    check(
        s,
        &[
            (AttackStart, AttackId, &[1, 2]),
            (AfterAttack, AttackId, &[2, 1]),
            (AfterAttack, TargetCount, &[2, 1]),
        ],
    );
}
