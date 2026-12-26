//! 4.8.0 @1d1c113d0 Avatar_Acheron_00_Ability，PassiveSkill、LimboTransfer、PointB1。
use crate::{content::characters::n, content::prelude::*, expression::Expression as Expr};
use Target::{ContextTarget, EventTarget, SelfUnit};

pub(super) const KNOT: ModifierKey = ModifierKey::new("acheron.knot");
pub(crate) const OVERFLOW: VariableKey = VariableKey::new(0, "acheron.overflow");
pub(super) const ACTIVE: VariableKey = VariableKey::new(1, "acheron.in_ultimate");
const TECHNIQUE: VariableKey = VariableKey::new(2, "acheron.technique_attack");
const DEBUFF_SCORE: &str = "acheron.debuff_score";
const DEBUFF_PENDING: VariableKey = VariableKey::new(3, "acheron.debuff_pending");
const PENDING: VariableKey = VariableKey::new(4, "acheron.pending_knots");

// 敌方的槽位由各实例独立分配。装配时转换为共享 ValueKey，按实际目标取值。
pub(super) fn read(target: Target, key: &str) -> Expr {
    Expr::TargetVariable {
        target,
        key: key.into(),
        default: 0.,
    }
}

pub(super) fn set(target: Target, key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target,
        key: key.into(),
        value,
    }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

pub(super) fn when_positive(value: Expr, effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::Compare {
            left: value,
            comparison: Comparison::Greater,
            right: n(0.),
        },
        then_effects: effects,
        else_effects: vec![],
    }
}

pub(super) fn select(manual: bool, effects: Vec<Effect>) -> Effect {
    Effect::WithScoredEnemy {
        key: KNOT.name().into(),
        manual,
        effects,
    }
}

pub(super) fn sync(target: Target) -> Effect {
    let stacks = read(target, KNOT.name());
    Effect::Conditional {
        condition: Condition::Compare {
            left: stacks.clone(),
            comparison: Comparison::Greater,
            right: n(0.),
        },
        then_effects: vec![Effect::AddModifier {
            id: KNOT.into(),
            stacks,
            target,
        }],
        else_effects: vec![Effect::RemoveModifier {
            id: KNOT.into(),
            from_any_source: false,
            target,
        }],
    }
}

fn mark(target: Target, amount: Expr) -> Vec<Effect> {
    // SetDynamicValue 在接收者上求值，AddModifier 在黄泉上求值。
    vec![
        set(
            target,
            KNOT.name(),
            add(read(SelfUnit, KNOT.name()), amount),
        ),
        sync(target),
    ]
}

fn charge(amount: Expr) -> Effect {
    Effect::UltimateResource {
        target: SelfUnit,
        amount,
    }
}

fn balance() -> Expr {
    Expr::TargetUltimateResource { target: SelfUnit }
}

pub(crate) fn gain(input: &CharacterBuild, target: Target, amount: f64) -> Vec<Effect> {
    receive(input, amount, mark(target, n(1.)))
}

fn receive(input: &CharacterBuild, amount: f64, mut accepted: Vec<Effect>) -> Vec<Effect> {
    accepted.push(charge(n(1.)));
    let mut overflow = vec![];
    if input.traces.b1 {
        overflow.push(OVERFLOW.set(Expr::Minimum {
            left: n(3.).into(),
            right: add(OVERFLOW.read_or(0.), n(1.)).into(),
        }));
    }
    vec![Effect::Repeat {
        count: n(amount),
        effects: vec![Effect::Conditional {
            condition: Condition::Compare {
                left: balance(),
                comparison: Comparison::Less,
                right: n(9.),
            },
            then_effects: accepted,
            else_effects: overflow,
        }],
    }]
}

pub(crate) fn gain_highest(input: &CharacterBuild, amount: f64) -> Vec<Effect> {
    vec![gain_scored(input, amount, KNOT.name())]
}

fn gain_scored(input: &CharacterBuild, amount: f64, key: &str) -> Effect {
    Effect::Conditional {
        condition: Condition::HasSelectableEnemy,
        then_effects: vec![Effect::WithScoredEnemy {
            key: key.into(),
            manual: false,
            effects: gain(input, ContextTarget, amount),
        }],
        else_effects: receive(
            input,
            amount,
            vec![PENDING.set(add(PENDING.read_or(0.), n(1.)))],
        ),
    }
}

/// 暂时无目标时保留待分配层数。三斩期间的转移由原事件负责，收尾后再补领。
pub(super) fn listen_for_pending(scene: &mut CharacterSetup<'_>) {
    scene.add_persistent_listener(
        Condition::All {
            conditions: vec![
                Condition::Compare {
                    left: PENDING.read_or(0.),
                    comparison: Comparison::Greater,
                    right: n(0.),
                },
                Condition::Compare {
                    left: ACTIVE.read_or(0.),
                    comparison: Comparison::Equal,
                    right: n(0.),
                },
                Condition::HasSelectableEnemy,
            ],
        },
        PersistentResponse::Effects {
            id: PENDING.into(),
            effects: vec![distribute()],
        },
    );
}

fn distribute() -> Effect {
    let mut assign = vec![Effect::Repeat {
        count: PENDING.read_or(0.),
        effects: mark(ContextTarget, n(1.)),
    }];
    assign.push(PENDING.set(n(0.)));
    when_positive(PENDING.read_or(0.), vec![select(false, assign)])
}

/// 在终结技收尾时解除施放状态，将溢出层数转回残梦。
pub(super) fn finish() -> Vec<Effect> {
    vec![
        ACTIVE.set(n(0.)),
        PENDING.set(OVERFLOW.read_or(0.)),
        charge(OVERFLOW.read_or(0.)),
        OVERFLOW.set(n(0.)),
        distribute(),
    ]
}

// 一次行动可以多次施加负面。先记下命中过的敌人，收尾时按当前层数排序。
// 候选加 10，超过集真赤上限 9。若候选全部退场，回退到全场层数最高者。
fn settle_debuff(input: &CharacterBuild) -> Effect {
    when_positive(
        DEBUFF_PENDING.read_or(0.),
        vec![
            Effect::WithTargets {
                selection: TargetSelection::new(TargetSide::Opposing),
                effects: vec![set(
                    ContextTarget,
                    DEBUFF_SCORE,
                    add(read(SelfUnit, KNOT.name()), read(SelfUnit, DEBUFF_SCORE)),
                )],
            },
            gain_scored(input, 1., DEBUFF_SCORE),
            DEBUFF_PENDING.set(n(0.)),
            // 评分只对本次行动有效，切阶段中的目标也要清零。
            set(Target::EnemyField, DEBUFF_SCORE, n(0.)),
        ],
    )
}

// 秘技的开波攻击没有普通 ActionStart / ActionEnd。仅包住实际攻击，
// 让同一波次入场时四魂施加的易伤留在计数窗口之外。
pub(super) fn technique(input: &CharacterBuild, attack: Vec<Effect>) -> Vec<Effect> {
    let mut effects = vec![TECHNIQUE.set(n(1.))];
    effects.extend(attack);
    effects.push(TECHNIQUE.set(n(0.)));
    effects.push(settle_debuff(input));
    effects
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    // 集真赤和选敌评分写在各敌人身上，黄泉本人保存待分配层数与施放进度。
    for key in [OVERFLOW, ACTIVE, TECHNIQUE, DEBUFF_PENDING, PENDING] {
        scene.declare_variable(key)?;
    }
    let trigger = |event, subject, effects| Trigger {
        subject,
        ..Trigger::new(input.owner, event, effects)
    };
    let mut opening = vec![
        // 初始残梦由专属资源配置提供，战斗开始时分配对应的集真赤。
        PENDING.set(balance()),
        distribute(),
    ];
    if input.traces.b1 {
        opening.extend(gain_highest(input, 5.));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    let mut rules = vec![
        trigger(BattleEvent::WaveStart, None, vec![distribute()]),
        trigger(BattleEvent::EnemyReinforced, None, vec![distribute()]),
        trigger(
            BattleEvent::EnemyPhaseChanged,
            None,
            vec![sync(EventTarget)],
        ),
        trigger(BattleEvent::ActionEnd, None, vec![settle_debuff(input)]),
        trigger(
            BattleEvent::EnemyDefeated,
            None,
            vec![when_positive(
                read(EventTarget, KNOT.name()),
                vec![
                    PENDING.set(add(PENDING.read_or(0.), read(EventTarget, KNOT.name()))),
                    set(EventTarget, KNOT.name(), n(0.)),
                    distribute(),
                ],
            )],
        ),
        trigger(
            BattleEvent::DebuffApplied,
            None,
            vec![Effect::Conditional {
                condition: Condition::All {
                    conditions: vec![
                        // OnListenDeBuffAdd（8236 行起）要求处于技能施放窗口。
                        // 单纯入场、转阶段补回的负面状态不单独产生残梦。
                        Condition::Any {
                            conditions: vec![
                                Condition::InAction,
                                Condition::Compare {
                                    left: TECHNIQUE.read_or(0.),
                                    comparison: Comparison::Equal,
                                    right: n(1.),
                                },
                            ],
                        },
                        Condition::Not {
                            condition: Condition::EventTargetInTeam.into(),
                        },
                        Condition::Compare {
                            left: ACTIVE.read_or(0.),
                            comparison: Comparison::Equal,
                            right: n(0.),
                        },
                    ],
                },
                then_effects: vec![
                    set(EventTarget, DEBUFF_SCORE, n(10.)),
                    DEBUFF_PENDING.set(n(1.)),
                ],
                else_effects: vec![],
            }],
        ),
    ];
    if input.eidolons >= 2 {
        rules.push(trigger(
            BattleEvent::TurnStart,
            Some(input.owner.into()),
            gain_highest(input, 1.),
        ));
    }
    scene.add_triggers(rules);
    Ok(())
}
