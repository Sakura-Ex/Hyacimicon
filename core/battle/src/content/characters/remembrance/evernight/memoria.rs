//! 管理长夜月的忆质与至暗之谜充能。获得、判断阈值和消费分别随对应事件执行。

use super::*;

pub(super) const BEFORE_COST: VariableKey = VariableKey::new(8, "evernight.before_cost");

/// 检查当前忆质。满足门槛时标记长夜就绪，按阵位提前行动或请求额外回合。
pub(super) fn ready(t: &Tuning) -> Effect {
    let mut queue = vec![grant(READY, OwnedMemosprite)];
    if t.back.is_some() {
        queue.push(Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: Some(BURST.into()),
            target: OwnedMemosprite,
        });
    } else {
        queue.push(revoke(AUTO));
        queue.push(Effect::Conditional {
            condition: Condition::IsTurnOwner {
                target: OwnedMemosprite,
            },
            then_effects: vec![Effect::AdvanceNext {
                target: OwnedMemosprite,
                fraction: 1.,
            }],
            else_effects: vec![Effect::MakeTargetReady {
                target: OwnedMemosprite,
            }],
        });
    }
    let mut effects = Vec::new();
    if t.back.is_none() {
        effects.push(when(
            not(has(ENDURANCE, SelfUnit)),
            vec![
                Effect::Dispel {
                    kind: StatusKind::Control,
                    count: None,
                    target: SelfUnit,
                },
                grant(ENDURANCE, SelfUnit),
            ],
        ));
    }
    effects.push(when(
        all(vec![
            has(EVEY, OwnedMemosprite),
            not(has(READY, OwnedMemosprite)),
            Condition::HasSelectableEnemy,
        ]),
        queue,
    ));
    when(at_least(MEMORIA.read(), t.p.threshold), effects)
}

/// 处理一次独立的忆质收益，先计入星魂追加量，再累计召唤羁绊的治疗进度。
pub(super) fn gain(b: &CharacterBuild, t: &Tuning, amount: Expr) -> Vec<Effect> {
    let amount = if b.eidolons >= 2 {
        add(amount, n(bonus::E2_MEMORIA))
    } else {
        amount
    };
    let mut effects = vec![MEMORIA.set(add(MEMORIA.read(), amount.clone()))];
    if t.summon_heal > 0. {
        effects.extend([
            when(
                has(EVEY, OwnedMemosprite),
                vec![SPRITE_HP.set(hp(OwnedMemosprite))],
            ),
            PROGRESS.set(add(PROGRESS.read(), amount)),
            Effect::Repeat {
                count: floor_ratio(PROGRESS.read(), 24.),
                effects: vec![
                    PROGRESS.set(add(PROGRESS.read(), n(-24.))),
                    each(
                        TargetSide::Friendly,
                        TargetArea::Row(BattleRow::Front),
                        vec![Effect::DynamicHeal {
                            target: ContextTarget,
                            amount: mul(SPRITE_HP.read(), n(t.summon_heal)),
                        }],
                    ),
                ],
            },
        ]);
    }
    effects.push(ready(t));
    effects
}

/// 在效果结算时读取长夜月剩余的至暗之谜层数。
pub(super) fn charges() -> Expr {
    Expr::ModifierStacks {
        id: CHARGE.into(),
        target: SelfUnit,
    }
}

/// 清零当前忆质并结清充能。六魂返还量按本次强化忆灵技已记录的消耗计算。
fn spend(b: &CharacterBuild, t: &Tuning) -> Vec<Effect> {
    let mut effects = vec![MEMORIA.set(n(0.))];
    if t.back.is_none() {
        effects.extend([
            revoke(ENDURANCE),
            revoke(POEM),
            Effect::Conditional {
                condition: at_least(charges(), 2.),
                then_effects: vec![Effect::AddModifier {
                    id: CHARGE.into(),
                    target: SelfUnit,
                    stacks: add(charges(), n(-1.)),
                }],
                else_effects: vec![revoke(CHARGE)],
            },
        ]);
    } else {
        effects.push(revoke(READY));
    }
    if b.eidolons >= 6 {
        effects.extend(gain(
            b,
            t,
            Expr::Floor {
                value: mul(SPENT.read(), n(bonus::E6_MEMORIA_REFUND)).into(),
            },
        ));
    }
    if t.back.is_some() {
        effects.extend(aura::darkest());
    }
    effects
}

/// 按实际扣除的生命值为各前台成员治疗。扣血保留一点生命。
fn cost(target: Target, rate: f64) -> Vec<Effect> {
    let current = || Expr::TargetHealth {
        target,
        field: TargetHealthField::Hp,
    };
    vec![
        BEFORE_COST.set(current()),
        Effect::ConsumeHp {
            target,
            cost: HpCost::Max { ratio: 0.5 },
            minimum_hp: 1.,
        },
        BEFORE_COST.set(Expr::Subtract {
            left: BEFORE_COST.read().into(),
            right: current().into(),
        }),
        when(
            Condition::Compare {
                left: BEFORE_COST.read(),
                comparison: Comparison::Greater,
                right: n(0.),
            },
            vec![each(
                TargetSide::Friendly,
                TargetArea::RowIncludingUnselectable(BattleRow::Front),
                vec![Effect::HealBy {
                    healer: target,
                    target: ContextTarget,
                    amount: mul(BEFORE_COST.read(), n(rate)),
                }],
            )],
        ),
    ]
}

fn back(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    t: &Tuning,
    sprite: UnitId,
    back: Back,
) {
    let mut turn = cost(OwnedMemosprite, back.healing);
    turn.extend(cost(SelfUnit, back.healing));
    turn.extend(gain(b, t, n(8.)));
    listen(
        scene,
        BattleEvent::TurnEnd,
        Some(sprite),
        None,
        vec![when(has(EVEY, OwnedMemosprite), turn)],
    );
    let recover = vec![
        when(
            has(EVEY, OwnedMemosprite),
            vec![Effect::DynamicHeal {
                target: OwnedMemosprite,
                amount: hp(OwnedMemosprite),
            }],
        ),
        Effect::DynamicHeal {
            target: SelfUnit,
            amount: hp(SelfUnit),
        },
        SPENT.set(n(0.)),
    ];
    listen(
        scene,
        BattleEvent::ActionEnd,
        Some(sprite),
        Some(BURST),
        recover,
    );
}

fn front(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, t: &Tuning, sprite: UnitId) {
    let owner = scene.owner();
    for (subject, target) in [(owner, SelfUnit), (sprite, OwnedMemosprite)] {
        let mut on_loss = vec![grant(TALENT, SelfUnit), grant(TALENT, OwnedMemosprite)];
        on_loss.extend(gain(b, t, n(t.p.hp_gain)));
        listen(
            scene,
            BattleEvent::AllyHpLostOncePerAttack,
            Some(subject),
            None,
            on_loss,
        );
        if b.traces.b1 {
            listen(
                scene,
                BattleEvent::BeforeSkillUse,
                Some(subject),
                None,
                vec![
                    Effect::ConsumeHp {
                        target,
                        cost: HpCost::Current {
                            ratio: bonus::TRACE_HP_COST,
                        },
                        minimum_hp: 1.,
                    },
                    grant(TRACE_CRIT, SelfUnit),
                    grant(TRACE_CRIT, OwnedMemosprite),
                ],
            );
        }
    }
    if b.traces.b2 {
        let energy = |amount, memoria| {
            let mut effects = vec![Effect::Energy {
                amount,
                target: SelfUnit,
            }];
            effects.extend(gain(b, t, n(memoria)));
            effects
        };
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            energy(bonus::OPENING_ENERGY, bonus::OPENING_MEMORIA),
        );
        let on_skill = energy(bonus::SKILL_ENERGY, bonus::SKILL_MEMORIA);
        listen(
            scene,
            BattleEvent::BeforeSkillUse,
            Some(owner),
            None,
            on_skill.clone(),
        );
        listen(
            scene,
            BattleEvent::BeforeSkillUse,
            None,
            None,
            vec![when(has(SPRITE, EventSource), on_skill)],
        );
    }
    listen(
        scene,
        BattleEvent::AfterAttack,
        Some(sprite),
        Some(NORMAL),
        gain(b, t, n(t.p.normal_gain)),
    );
    let cast = Condition::Any {
        conditions: vec![
            Condition::ActionKind {
                kind: ActionKind::Skill,
            },
            Condition::ActionKind {
                kind: ActionKind::Ultimate,
            },
        ],
    };
    listen(
        scene,
        BattleEvent::ActionEnd,
        Some(owner),
        None,
        vec![when(
            all(vec![
                cast,
                Condition::Compare {
                    left: BLESSING.read(),
                    comparison: Comparison::Greater,
                    right: n(0.),
                },
            ]),
            gain(b, t, n(1.)),
        )],
    );
    listen(
        scene,
        BattleEvent::BeforeSkillUse,
        Some(sprite),
        Some(BURST),
        vec![when(
            Condition::Compare {
                left: BLESSING.read(),
                comparison: Comparison::Greater,
                right: n(0.),
            },
            vec![grant(POEM, OwnedMemosprite)],
        )],
    );
}

/// 为主人和指定忆灵分别挂接消耗、收益与结算监听，使用组装时预留的忆灵实例号。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    t: &Tuning,
    sprite: UnitId,
) {
    if let Some(rules) = t.back {
        back(scene, b, t, sprite, rules);
    } else {
        front(scene, b, t, sprite);
    }
    if t.summon_gain > 0. {
        listen(
            scene,
            BattleEvent::ActionEnd,
            None,
            None,
            vec![when(
                all(vec![
                    Condition::OtherAlliedSummonAction,
                    not(Condition::OwnerHasModifier {
                        id: aura::SUMMON_HP.into(),
                        target: EventSource,
                    }),
                ]),
                gain(b, t, n(t.summon_gain)),
            )],
        );
    }
    listen(
        scene,
        BattleEvent::BeforeSkillUse,
        Some(sprite),
        Some(NORMAL),
        vec![NORMAL_STEPS.set(floor_ratio(MEMORIA.read(), t.p.step))],
    );
    listen(
        scene,
        BattleEvent::BeforeSkillUse,
        Some(sprite),
        Some(BURST),
        vec![SPENT.set(MEMORIA.read())],
    );
    listen(
        scene,
        BattleEvent::AfterAttack,
        Some(sprite),
        Some(BURST),
        spend(b, t),
    );
}
