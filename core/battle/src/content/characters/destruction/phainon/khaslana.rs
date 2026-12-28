//! 卡厄斯兰那的专属动作、监听和归队结算。
use super::actions::{action, blast, hit};
use super::talent::all;
use super::*;

/// 均分段出手前重新统计可选敌人。生命归零、等待转阶段的敌人不计入人数，也不承受本段伤害。
fn split(b: &CharacterBuild, kind: AttackType, ratio: Expr) -> Vec<Effect> {
    let mut out = count_enemies();
    let ratio = Expr::Divide {
        left: ratio.into(),
        right: var(ENEMIES).into(),
    };
    out.push(when(
        at_least(var(ENEMIES), 1.),
        hit(b, Target::AllEnemies, kind, ratio, 20.),
    ));
    out
}

fn rain(b: &CharacterBuild, skill: f64) -> Action {
    let spent = Expr::Minimum {
        left: var(SCOURGE).into(),
        right: n(4.).into(),
    };
    let mut out = vec![
        set(SPENT, spent),
        when(
            not(Condition::CopiedAction),
            vec![set(
                SCOURGE,
                Expr::Subtract {
                    left: var(SCOURGE).into(),
                    right: var(SPENT).into(),
                },
            )],
        ),
        Effect::Dispel {
            kind: StatusKind::Debuff,
            count: None,
            target: SelfUnit,
        },
        set(TOTAL, n(0.)),
        Effect::DynamicBounce {
            hits: mul(n(4.), var(SPENT)),
            selection: BounceSelection::Random,
            repeat_factor: 1.,
            effects: hit(
                b,
                ContextTarget,
                AttackType::Direct,
                n(0.225 * skill),
                10. / 3.,
            ),
        },
        when(
            at_least(var(SPENT), 4.),
            split(b, AttackType::Direct, n(2.25 * skill)),
        ),
        Effect::AttackFinish,
    ];
    if b.eidolons >= 6 {
        // Rank06 的 AllEnemy.GetAliveOnly.SortByHP.SelectLast 读取天裁结束后的当前生命。
        out.push(Effect::WithTargets {
            selection: TargetSelection {
                order: TargetOrder::HighestHp,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![Effect::TrueDamage {
                amount: mul(var(TOTAL), n(0.36)),
                target: ContextTarget,
            }],
        });
    }
    if b.eidolons >= 2 {
        out.push(when(
            at_least(var(SPENT), 4.),
            vec![Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: None,
                target: SelfUnit,
            }],
        ));
    }
    action(RAIN, ActionKind::Skill, out)
}

fn counter(b: &CharacterBuild, skill: f64) -> Action {
    let scale = add(n(1.), mul(n(0.2), var(STACKS)));
    let mut out = hit(
        b,
        Target::AllEnemies,
        AttackType::Insert,
        mul(n(0.2 * skill), scale.clone()),
        10.,
    );
    out.push(Effect::DynamicBounce {
        hits: n(4.),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit(
            b,
            ContextTarget,
            AttackType::Insert,
            mul(n(0.15 * skill), scale),
            5.,
        ),
    });
    let effects = vec![
        Effect::WithAttackTypeAlias {
            original: AttackType::Insert,
            regarded_as: AttackType::Direct,
            effects: out,
        },
        Effect::AttackFinish,
        remove(GUARD),
        set(STACKS, n(0.)),
    ];
    action(COUNTER, ActionKind::FollowUp, effects)
}

fn actions(b: &CharacterBuild) -> Vec<Action> {
    let basic = 0.4 + 0.1 * f64::from(b.levels.basic + u8::from(b.eidolons >= 3));
    let skill = growth(b.levels.skill + 2 * u8::from(b.eidolons >= 5));
    let ultimate = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
    let mut enhanced = vec![gain(n(2.))];
    for weight in [0.3, 0.7] {
        enhanced.extend(blast(b, 2.5 * basic, 0.75 * basic, weight, 30.));
    }
    enhanced.push(Effect::AttackFinish);
    let mut guard = count_enemies();
    guard.extend([
        gain(var(ENEMIES)),
        set(STACKS, n(if b.eidolons >= 4 { 5. } else { 1. })),
        apply(GUARD),
        Effect::Advance {
            fraction: 1.,
            target: Target::AllEnemies,
        },
    ]);
    let ratio = mul(
        n(4.8 * ultimate),
        add(n(1.), mul(n(-0.125), var(REMAINING))),
    );
    let mut last = split(b, AttackType::Ultimate, ratio);
    last.push(Effect::AttackFinish);
    let mut actions = vec![
        action(BASIC, ActionKind::Basic, enhanced),
        action(GUARD_ACTION, ActionKind::Skill, guard),
        rain(b, skill),
        counter(b, skill),
        action(FINISHER, ActionKind::FollowUp, last),
    ];
    if b.technique {
        actions.push(actions::technique(b));
    }
    actions
}

fn passives(b: &CharacterBuild, entity: UnitId) -> Vec<(i32, Trigger)> {
    use BattleEvent::*;
    // MAvatar_Phainon_00_Ultra 在 OnLimboWaitHeal 请求自救和最终一击。
    let mut rescue = Trigger::new(
        entity,
        BeforeIncapacitation,
        vec![
            // 濒死时实体生命已归零，按事件目标写入本次变身的退场标记。
            Effect::SetDynamicValue {
                key: LIMBO.into(),
                value: n(1.),
                target: Target::EventTarget,
            },
            Effect::PreventFormDeath { heal_ratio: 0.25 },
        ],
    );
    rescue.subject = Some(entity.into());
    let mut listeners = vec![(-80, rescue)];
    let mut listen = |event, subject, action: Option<ActionKey>, effects| {
        listeners.push((
            0,
            Trigger {
                subject,
                action: action.map(String::from),
                ..Trigger::new(entity, event, effects)
            },
        ))
    };
    if b.technique {
        listen(WaveStart, None, None, vec![request(TECHNIQUE)]);
    }
    let enemy = || not(Condition::EventSourceInTeam);
    listen(
        BeforeSkillUse,
        None,
        None,
        vec![when(enemy(), vec![set(ATTACKED, n(0.))])],
    );
    listen(
        AfterAttack,
        Some(entity.into()),
        None,
        vec![Effect::Heal {
            scale: Scale::MaxHp,
            ratio: 0.2,
            flat: 0.,
            target: SelfUnit,
        }],
    );
    if b.eidolons >= 6 {
        listen(
            DamageResolved,
            Some(entity.into()),
            Some(RAIN),
            vec![when(
                not(Condition::HitAttackType {
                    attack_type: AttackType::TrueDamage,
                }),
                vec![set(
                    TOTAL,
                    add(
                        var(TOTAL),
                        Expr::Event {
                            field: EventValue::Damage,
                        },
                    ),
                )],
            )],
        );
    }
    // 每次受击后的攻击收尾各加一层。未命中的敌方行动在动作结束时补一层。
    let fury = || set(STACKS, add(var(STACKS), n(1.)));
    listen(
        AfterBeingAttacked,
        Some(entity.into()),
        None,
        vec![when(has(GUARD), vec![fury(), set(ATTACKED, n(1.))])],
    );
    // 守势在致命伤后解除，敌方行动收尾时不再插入反击。
    listen(
        ActionEnd,
        None,
        None,
        vec![when(
            all(vec![has(GUARD), at_least(var(LIMBO), 1.)]),
            vec![remove(GUARD), set(STACKS, n(0.))],
        )],
    );
    listen(
        ActionEnd,
        None,
        None,
        vec![when(
            all(vec![has(GUARD), enemy()]),
            vec![
                when(not(at_least(var(ATTACKED), 1.)), vec![fury()]),
                when(Condition::NoReadyEnemy, vec![request(COUNTER)]),
            ],
        )],
    );
    let mut start = vec![when(has(GUARD), vec![request(COUNTER)])];
    start.extend(count_enemies());
    listen(ExtraTurnStart, Some(entity.into()), None, start);
    listeners
}

/// 本体交出行动权后，卡厄斯兰那独立计时。归队交还毁伤，致命伤使最终一击提前。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    base: f64,
    speed_bonus_ratio: f64,
) -> Result<(), String> {
    let entity_id = scene.next_transformation_id();
    let listeners = passives(input, entity_id);
    let mut enter = vec![gain(n(4.)), apply(FORM)];
    enter.extend(count_enemies());
    let mut end_effects = vec![Effect::AddModifier {
        id: SPEED.into(),
        stacks: n(1.),
        target: Target::AllAllies,
    }];
    if input.traces.b1 {
        end_effects.push(flame(3.));
    }
    if input.traces.b3 {
        end_effects.push(apply(B3));
    }
    // AvatarPromotionConfig 1408。玩法被动还会继承速度增幅。
    let e1 = input.eidolons >= 1;
    let ratio = super::form_speed_ratio(input);
    let form = Transformation {
        entity_id,
        entity_actions: actions(input),
        enter_effects: enter,
        returned_values: vec![SCOURGE.into()],
        // Avatar_Phainon_00_Ability 6410–6648，昔涟增益在自然耗尽的最终一击后判定。
        renew_after_finisher: Some(at_least(var(CYRENE_RENEWAL), 1.)),
        turns: 8,
        speed: base * ratio,
        speed_increment: if e1 { base * 0.015 } else { 0. },
        speed_cap: if e1 { base * 0.84 } else { base * ratio },
        speed_bonus_ratio,
        weakness: Element::Physical,
        actions: vec![
            (RAIN.into(), vec![at_least(var(SCOURGE), 4.)]),
            // Skill21 的人数和低血量预判只影响自动选择。手动仍可主动使用守势。
            (
                GUARD_ACTION.into(),
                vec![
                    at_least(var(ENEMIES), 3.),
                    Condition::Compare {
                        left: Expr::TargetHealth {
                            target: SelfUnit,
                            field: crate::expression::TargetHealthField::Hp,
                        },
                        comparison: Comparison::GreaterEqual,
                        right: mul(Expr::MaxHp, n(0.1)),
                    },
                ],
            ),
            (BASIC.into(), vec![]),
        ],
        required: [(RAIN.into(), vec![at_least(var(SCOURGE), 1.)])].into(),
        finisher: FINISHER.into(),
        end_effects,
        remaining_resource: REMAINING.into(),
    };
    scene
        .form_attack(
            form.entity_id,
            BASIC,
            BlastScoring {
                element: Element::Physical,
                single: SingleAttackScoring::HealthWithStrongPriority,
                weights: super::generated_ai::FORM_WEIGHTS,
                prefer_lowest_hp: false,
            },
        )
        .advance_enemies = Some(GUARD_ACTION.into());
    scene.register_khaslana(
        form,
        GUARD_ACTION,
        listeners,
        &[(COUNTER.name(), InsertAbilityPriority::Attack)],
    )
}
