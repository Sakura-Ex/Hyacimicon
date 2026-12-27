//! 黑天鹅的攻击与奥迹结算。组装时选定倍率，每个敌人分别保存奥迹。

mod generated_ai;
use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth, support::*},
    content::prelude::*,
    dynamic_scope::DynamicScope,
    elements::Element::{self, Wind},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
    variables::VariableId,
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("black_swan.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("black_swan.skill");
const ULT: ActionKey = ActionKey::new("black_swan.ultimate");
const ARCANA: ModifierKey = ModifierKey::new("black_swan.arcana");
const REVEAL: ModifierKey = ModifierKey::new("black_swan.epiphany");
const DEF: ModifierKey = ModifierKey::new("black_swan.defense_down");
const IGNORE: ModifierKey = ModifierKey::new("black_swan.arcana_ignore");
const TRACE: ModifierKey = ModifierKey::new("black_swan.trace");
const E1: ModifierKey = ModifierKey::new("black_swan.resistance_down");
const NATURAL: ModifierKey = ModifierKey::new("black_swan.natural");
const RATIO: VariableId = VariableId::new(0);
const COUNT: VariableId = VariableId::new(1);
const SCOPE: DynamicScope = DynamicScope::TaskTemplate;
pub(crate) const DOTS: [Element; 4] = [Wind, Element::Physical, Element::Fire, Element::Thunder];

/// 一套奥迹的伤害、附加概率和形态参数。
#[derive(Clone, Copy)]
pub(crate) struct Arcana {
    pub ratio: f64,
    pub splash: f64,
    pub chance: f64,
    pub e6: bool,
    pub back: bool,
}

pub(crate) fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
pub(crate) fn mul(left: Expr, k: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(k).into(),
    }
}
pub(crate) fn stacks(target: Target) -> Expr {
    Expr::ModifierStacks {
        id: ARCANA.into(),
        target,
    }
}
fn local(id: VariableId) -> Expr {
    Expr::ScopedVariable { scope: SCOPE, id }
}
fn set(id: VariableId, value: Expr) -> Effect {
    Effect::SetScopedDynamicValue {
        scope: SCOPE,
        id,
        value,
    }
}
fn own(id: ModifierKey, target: Target) -> Condition {
    Condition::OwnerHasModifier {
        id: id.into(),
        target,
    }
}
fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}
pub(crate) fn area(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}
pub(crate) fn register(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    turns: Option<u32>,
) -> Result<(), String> {
    let dot = id == ARCANA;
    let definition = ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: if dot { 10000 } else { 1 },
        lifetime: turns.map(|ticks| Lifetime {
            ticks,
            event: if dot {
                BattleEvent::NormalTurnStartEnd
            } else {
                BattleEvent::TurnEnd
            },
            unit: TickUnit::Owner,
        }),
    };
    let status = turns.map(|_| StatusRule {
        kind: StatusKind::Debuff,
        dispellable: !dot,
        chance: None,
    });
    scene
        .register_modifier(id.name(), definition, status)
        .map_err(|id| format!("conflicting Black Swan modifier {id}"))
}

impl Arcana {
    /// 把新层数和单次持续伤害倍率一起写回，避免下一跳重复乘层数。
    fn write(self, total: Expr) -> Vec<Effect> {
        vec![
            set(COUNT, total),
            set(
                RATIO,
                add(n(self.ratio), mul(local(COUNT), self.ratio * 0.05)),
            ),
            grant(IGNORE, SelfUnit),
            Effect::AddModifier {
                id: ARCANA.into(),
                target: ContextTarget,
                stacks: local(COUNT),
            },
            remove(IGNORE, SelfUnit),
        ]
    }

    /// 在目标自己的作用域内判定命中、揭露和星魂追加层数。
    pub(crate) fn apply(self, target: Target, amount: Expr, probability: f64) -> Effect {
        let mut effects = vec![set(
            COUNT,
            mul(amount.clone(), if self.e6 { 2. } else { 1. }),
        )];
        if !self.back {
            effects.push(when(
                own(REVEAL, ContextTarget),
                vec![Effect::Repeat {
                    count: amount,
                    effects: vec![Effect::Chance {
                        chance: Chance::Fixed(0.5),
                        target: ContextTarget,
                        effects: vec![set(COUNT, add(local(COUNT), n(1.)))],
                    }],
                }],
            ));
        }
        effects.extend(self.write(Expr::Minimum {
            left: add(stacks(ContextTarget), local(COUNT)).into(),
            right: n(10000.).into(),
        }));
        Effect::Chance {
            chance: Chance::Base(probability),
            target,
            effects: vec![Effect::WithDynamicScope {
                scope: SCOPE,
                effects,
            }],
        }
    }

    /// 自然回合结算后扩散并按揭露状态保留或折半。引爆仅移除超限层数。
    fn settle(self) -> Effect {
        let cap = if self.e6 { 80. } else { 50. };
        let limit = Expr::Minimum {
            left: stacks(ContextTarget).into(),
            right: n(cap).into(),
        };
        let half = Expr::Floor {
            value: mul(add(limit.clone(), n(1.)), 0.5).into(),
        };
        let trim = when(
            Condition::Compare {
                left: stacks(ContextTarget),
                comparison: Comparison::Greater,
                right: n(cap),
            },
            vec![Effect::WithDynamicScope {
                scope: SCOPE,
                effects: self.write(limit),
            }],
        );
        let splash = area(
            TargetArea::EventSplash,
            vec![Effect::InstantDot {
                element: Wind,
                ratio: self.splash,
                target: ContextTarget,
            }],
        );
        let halve = Effect::WithDynamicScope {
            scope: SCOPE,
            effects: self.write(half),
        };
        let reduce = if self.back {
            halve
        } else {
            Effect::Conditional {
                condition: own(REVEAL, ContextTarget),
                then_effects: vec![trim.clone()],
                else_effects: vec![halve],
            }
        };
        let update = |effect| Effect::Chance {
            chance: Chance::Fixed(1.),
            target: EventTarget,
            effects: vec![effect],
        };
        Effect::Conditional {
            condition: own(NATURAL, EventTarget),
            then_effects: vec![
                revoke(NATURAL),
                update(reduce),
                grant(IGNORE, SelfUnit),
                splash,
                remove(IGNORE, SelfUnit),
            ],
            else_effects: vec![update(trim)],
        }
    }
}

fn defense(target: Target) -> Effect {
    Effect::Chance {
        chance: Chance::Base(1.),
        target,
        effects: vec![grant(DEF, ContextTarget)],
    }
}

/// 战技命中主目标与相邻敌人，减防在攻击伤害后生效。
pub(crate) fn skill(b: &CharacterBuild, ratio: f64, back: bool) -> Action {
    let mut effects = attack_hit(
        Wind,
        AbilityTarget,
        AttackType::Direct,
        n(ratio),
        20.,
        b.break_damage,
    );
    effects.push(area(
        TargetArea::Splash,
        attack_hit(
            Wind,
            ContextTarget,
            AttackType::Direct,
            n(ratio),
            10.,
            b.break_damage,
        ),
    ));
    effects.push(area(TargetArea::Blast, vec![defense(ContextTarget)]));
    effects.push(Effect::AttackFinish);
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: u8::from(!back),
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: if back { 0. } else { 30. },
        effects,
    }
}

pub(crate) fn enemy_aura(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, id: ModifierKey) {
    for event in [BattleEvent::EnemyEntered, BattleEvent::EnemyPhaseChanged] {
        scene.add_trigger(Trigger::new(b.owner, event, vec![grant(id, EventTarget)]));
    }
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(b.owner, BattleEvent::Death, vec![revoke(id)])
    });
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(
            b.owner,
            BattleEvent::Revive,
            vec![grant(id, Target::EnemyAuraRecipients)],
        )
    });
}

/// 登记前后台共用的奥迹状态和入场、攻击、持续伤害监听。
pub(crate) fn install_arcana(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    dot: Arcana,
    def: f64,
) -> Result<(), String> {
    register(
        scene,
        ARCANA,
        vec![
            PropertyChange {
                property: Property::UnscaledDot(Wind),
                value: local(RATIO),
            },
            change(Property::AllDotStatuses, 1.),
        ],
        Some(u32::MAX),
    )?;
    register(scene, NATURAL, vec![], None)?;
    register(
        scene,
        IGNORE,
        vec![change(Property::Bonus(Attribute::DefenseIgnore), 0.2)],
        None,
    )?;
    register(
        scene,
        DEF,
        vec![change(Property::DefenseReductionTaken, def)],
        Some(3),
    )?;
    if b.eidolons >= 1 {
        register(
            scene,
            E1,
            DOTS.into_iter()
                .map(|element| change(Property::ResistanceDeltaIfDot(element), -0.25))
                .collect(),
            None,
        )?;
        enemy_aura(scene, b, E1);
    }
    let mut entry = vec![];
    if b.eidolons >= 2 {
        entry.push(dot.apply(ContextTarget, n(30.), 1.));
    }
    if dot.back || b.traces.b2 {
        entry.push(dot.apply(ContextTarget, n(1.), if dot.back { 1. } else { 0.65 }));
        if !dot.back {
            entry.push(defense(ContextTarget));
        }
    }
    if !entry.is_empty() {
        let new_enemy = Effect::Chance {
            chance: Chance::Fixed(1.),
            target: EventTarget,
            effects: entry.clone(),
        };
        let on_entry = if dot.back {
            new_enemy
        } else {
            const INITIAL: ModifierKey = ModifierKey::new("black_swan.initial_enemy");
            register(scene, INITIAL, vec![], None)?;
            entry.push(grant(INITIAL, ContextTarget));
            scene.add_opening(
                priority::EnterBattle::CharacterBuff,
                vec![area(TargetArea::AllIncludingUnselectable, entry)],
            );
            Effect::Conditional {
                condition: own(INITIAL, EventTarget),
                then_effects: vec![remove(INITIAL, EventTarget)],
                else_effects: vec![new_enemy],
            }
        };
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::EnemyEntered,
            vec![on_entry],
        ));
    }
    let mut on_attack = vec![];
    if dot.back || b.traces.b1 {
        on_attack.push(dot.apply(ContextTarget, n(5.), if dot.back { 1. } else { 0.65 }));
    }
    if !dot.back && b.traces.b2 {
        on_attack.push(when(
            Condition::Any {
                conditions: [ActionKind::Basic, ActionKind::Ultimate]
                    .into_iter()
                    .map(|kind| Condition::ActionKind { kind })
                    .collect(),
            },
            vec![defense(ContextTarget)],
        ));
    }
    if !on_attack.is_empty() {
        scene.add_trigger(Trigger {
            subject: Some(b.owner.into()),
            ..Trigger::new(
                b.owner,
                BattleEvent::AfterAttack,
                vec![Effect::ForEachAttackTarget { effects: on_attack }],
            )
        });
    }
    if dot.e6 {
        let condition = if dot.back {
            Condition::AlliedSource { row: None }
        } else {
            Condition::EventSourceIsTeammate
        };
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::BeforeFirstHit,
            vec![when(condition, vec![dot.apply(EventTarget, n(1.), 0.65)])],
        ));
    }
    scene.add_trigger(Trigger {
        action: Some(ARCANA.into()),
        ..Trigger::new(
            b.owner,
            BattleEvent::BeforeDotDamage,
            vec![when(
                Condition::EventFlag {
                    flag: EventFlag::SourceIsSelf,
                },
                vec![grant(NATURAL, EventTarget)],
            )],
        )
    });
    scene.add_trigger(Trigger {
        action: Some(ARCANA.into()),
        subject: Some(b.owner.into()),
        ..Trigger::new(
            b.owner,
            BattleEvent::DamageResolved,
            vec![when(
                Condition::Not {
                    condition: Condition::EventFlag {
                        flag: EventFlag::SharedDamage,
                    }
                    .into(),
                },
                vec![dot.settle()],
            )],
        )
    });
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::DamageResolved,
        vec![when(
            dot_hit(),
            vec![dot.apply(EventTarget, n(1.), dot.chance)],
        )],
    ));
    Ok(())
}

/// 识别己方造成的持续伤害，排除同一次伤害产生的分摊份额。
fn dot_hit() -> Condition {
    Condition::All {
        conditions: vec![
            Condition::TeamDamageToEnemy,
            Condition::Not {
                condition: Condition::EventFlag {
                    flag: EventFlag::SharedDamage,
                }
                .into(),
            },
            Condition::Any {
                conditions: DOTS
                    .into_iter()
                    .map(|element| Condition::DotElement { element })
                    .collect(),
            },
        ],
    }
}

/// 逐敌进行秘技判定，失败后停止该目标的后续抽取。
fn technique(dot: Arcana) -> Effect {
    let rolling = VariableId::new(2);
    let mut effects = vec![set(rolling, n(1.))];
    for i in 0..99 {
        effects.push(when(
            Condition::Compare {
                left: local(rolling),
                comparison: Comparison::Equal,
                right: n(1.),
            },
            vec![
                set(rolling, n(0.)),
                Effect::Chance {
                    chance: Chance::Base(1.5 * 0.5_f64.powi(i)),
                    target: ContextTarget,
                    effects: vec![
                        set(rolling, n(1.)),
                        Effect::WithDynamicScope {
                            scope: SCOPE,
                            effects: dot
                                .write(add(stacks(ContextTarget), n(if dot.e6 { 2. } else { 1. }))),
                        },
                    ],
                },
            ],
        ));
    }
    Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects: vec![Effect::WithDynamicScope {
            scope: SCOPE,
            effects,
        }],
    }
}

/// 按强化后的本体规则安装战技、普攻、终结技和行迹。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let e3 = 2 * u8::from(b.eidolons >= 3);
    let e5 = u8::from(b.eidolons >= 5);
    let talent = b.levels.talent + e3;
    let ratio = [
        0.96, 1.1184, 1.2768, 1.4352, 1.5936, 1.752, 1.896, 2.04, 2.22, 2.4, 2.52, 2.64, 2.76,
        2.88, 3.,
    ][usize::from(talent - 1)];
    let skill_step = growth(b.levels.skill + e3);
    let ult_step = growth(b.levels.ultimate + 2 * e5);
    let dot = Arcana {
        ratio,
        splash: 0.75 * ratio,
        chance: 0.5 + 0.015 * growth(talent),
        e6: b.eidolons >= 6,
        back: false,
    };
    install_arcana(scene, b, dot, 0.148 + 0.006 * skill_step)?;
    let extra = if b.eidolons >= 4 { 0.2 } else { 0. };
    register(
        scene,
        REVEAL,
        vec![change(
            Property::Vulnerability,
            0.15 + 0.01 * ult_step + extra,
        )],
        Some(2),
    )?;
    if b.eidolons >= 4 {
        for (event, target) in [
            (BattleEvent::TurnStart, EventSource),
            (BattleEvent::EnemyDefeated, EventTarget),
        ] {
            scene.add_trigger(Trigger::new(
                b.owner,
                event,
                vec![when(
                    own(REVEAL, target),
                    vec![Effect::RegenerateEnergy {
                        amount: n(8.),
                        target: SelfUnit,
                    }],
                )],
            ));
        }
    }
    if b.traces.b3 {
        register(
            scene,
            TRACE,
            vec![PropertyChange {
                property: Property::conversion(Attribute::DamageBonus),
                value: Expr::Minimum {
                    left: mul(Expr::attribute(Attribute::EffectHit), 0.6).into(),
                    right: n(0.72).into(),
                },
            }],
            None,
        )?;
        let share = grant(TRACE, Target::TeamAuraRecipients);
        scene.add_opening(priority::EnterBattle::CharacterBuff, vec![share.clone()]);
        for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
            scene.add_trigger(Trigger::new(b.owner, event, vec![share.clone()]));
        }
        scene.add_trigger(Trigger {
            subject: Some(b.owner.into()),
            ..Trigger::new(b.owner, BattleEvent::Death, vec![revoke(TRACE)])
        });
    }
    if b.technique {
        scene.add_opening(priority::EnterBattle::CharacterDamage, vec![technique(dot)]);
    }
    let basic = 0.5 + 0.1 * f64::from(b.levels.basic + e5 - 1);
    let mut ultimate = vec![grant(REVEAL, AllEnemies)];
    ultimate.extend(attack_hit(
        Wind,
        AllEnemies,
        AttackType::Ultimate,
        n(0.72 + 0.048 * ult_step),
        20.,
        b.break_damage,
    ));
    scene.set_actions(vec![
        skill(b, 0.45 + 0.045 * skill_step, false),
        Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: attack_hit(
                Wind,
                AbilityTarget,
                AttackType::Direct,
                n(basic),
                10.,
                b.break_damage,
            ),
        },
        Action {
            id: ULT.into(),
            kind: ActionKind::Ultimate,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 120.,
            energy_gain: 5.,
            effects: ultimate,
        },
    ]);
    generated_ai::install(scene, BASIC, SKILL).skill_point_gate = Some(generated_ai::MIN_SP);
    scene.register_blast(
        BASIC,
        Wind,
        generated_ai::BASIC_WEIGHTS,
        false,
        SingleAttackScoring::StrengthWithDotTypes {
            fixed: generated_ai::BASIC_FIXED,
            per_type: generated_ai::DOT_BONUS,
        },
    );
    target_skill(scene, false);
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    Ok(())
}

/// 两种站位都按持续伤害种类、弱点击破、强度和邻位评分。后台额外标出最低生命敌人。
pub(crate) fn target_skill(scene: &mut CharacterSetup<'_>, back: bool) {
    if back {
        scene.auto_precheck(&[], &[SKILL], false);
    }
    scene.register_blast(
        SKILL,
        Wind,
        generated_ai::SKILL_WEIGHTS,
        back,
        SingleAttackScoring::StrengthWithDotTypes {
            fixed: 0,
            per_type: generated_ai::DOT_BONUS,
        },
    );
}
