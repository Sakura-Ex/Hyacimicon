//! Avatar_Hanya_00_Ability，承负按施放次数结算。战技伤害后挂印，秘技在首波挂印。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit};

const BURDEN: &str = "hanya.burden";
const COUNTED: &str = "hanya.counted";
const ANNOUNCED: &str = "hanya.announced";
const CURRENT_TURN: &str = "hanya.current_turn";
const HITS: &str = "hanya.burden_hits";
const REMAINING: &str = "hanya.burden_remaining";
const TALENT: &str = "hanya.talent";
const TALENT_IN_TURN: &str = "hanya.talent_in_turn";
const TRACE: &str = "hanya.b1";
const TRACE_IN_TURN: &str = "hanya.b1_in_turn";
const ADVANCED: &str = "hanya.e1_used";
const HASTE: &str = "hanya.e2";
const ULT: &str = "hanya.ultimate";

pub(crate) fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
pub(crate) fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn remove(id: &str, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}
fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
pub(crate) fn set(key: &str, target: Target, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target,
    }
}
fn value(key: &str, target: Target) -> Expr {
    Expr::TargetVariable {
        key: key.into(),
        target,
        default: 0.,
    }
}
fn compare(key: &str, target: Target, comparison: Comparison, amount: f64) -> Condition {
    Condition::Compare {
        left: value(key, target),
        comparison,
        right: n(amount),
    }
}
pub(crate) fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
pub(crate) fn status(
    m: &mut Mechanics,
    id: &str,
    properties: Vec<PropertyChange>,
    ticks: Option<u32>,
) -> Result<(), String> {
    if m.status_rules.contains_key(id) || m.modifier_definitions.contains_key(id) {
        return Err(format!("conflicting Hanya modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties,
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            burn_ratio: None,
            lifetime: ticks.map(|ticks| Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks,
            }),
        },
    );
    Ok(())
}
pub(crate) fn speed(ratio: f64) -> PropertyChange {
    PropertyChange {
        property: Property::Snapshot {
            target: Attribute::Speed,
            layer: Layer::Extra,
        },
        value: Expr::Multiply {
            left: Expr::Attribute {
                stat: Attribute::Speed,
                read: Read::Basic,
            }
            .into(),
            right: n(ratio).into(),
        },
    }
}
pub(crate) fn bonus(property: Property, amount: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(amount),
    }
}
pub(crate) fn trigger(
    input: &CharacterBuild,
    event: BattleEvent,
    own: bool,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: input.owner.clone(),
        event,
        subject: own.then(|| input.owner.clone()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}
pub(crate) fn hit(input: &CharacterBuild, target: Target, ratio: f64, amount: f64) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = input.break_damage {
        effects.push(Effect::ElementalToughness {
            amount,
            element: Element::Physical,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        })
    }
    effects
}
pub(crate) fn mark(target: Target, charges: f64) -> Vec<Effect> {
    vec![
        apply(BURDEN, target),
        set(REMAINING, target, n(charges)),
        set(HITS, target, n(0.)),
    ]
}

pub(crate) struct Rules {
    pub haste_multiplier: f64,
    pub skill: &'static str,
    pub ultimate: &'static str,
    pub damage_bonus: f64,
    pub follow_damage: Option<f64>,
    pub kill_buff: &'static str,
}

// 获得增益的当前自然回合不扣时长。跨回合刷新时先移除另一种时长的同一增益。
fn grant(id: &str, in_turn: &str) -> Effect {
    Effect::Conditional {
        condition: has(CURRENT_TURN, EventSource),
        then_effects: vec![remove(id, EventSource), apply(in_turn, EventSource)],
        else_effects: vec![remove(in_turn, EventSource), apply(id, EventSource)],
    }
}

fn on_hit(input: &CharacterBuild, r: &Rules) -> Effect {
    let mut restore = vec![
        set(HITS, ContextTarget, n(0.)),
        set(
            REMAINING,
            ContextTarget,
            Expr::Subtract {
                left: Expr::Variable {
                    key: REMAINING.into(),
                }
                .into(),
                right: n(1.).into(),
            },
        ),
        Effect::SkillPoints { amount: n(1.) },
    ];
    if let Some(flat) = r.follow_damage {
        restore.push(Effect::TraitDamage {
            element: Element::Physical,
            amount: flat,
            target: ContextTarget,
        });
    } else {
        if input.traces.b1 {
            restore.push(grant(TRACE, TRACE_IN_TURN))
        }
        if input.traces.b3 {
            restore.push(Effect::RegenerateEnergy {
                amount: n(2.),
                target: SelfUnit,
            })
        }
    }
    restore.push(when(
        compare(REMAINING, ContextTarget, Comparison::LessEqual, 0.),
        vec![remove(BURDEN, ContextTarget)],
    ));
    // OnListenAfterSkillUse 按施放计数。同一招的多个攻击实例、承负追加伤害共用一次。
    when(
        Condition::All {
            conditions: vec![
                has(BURDEN, ContextTarget),
                has(ANNOUNCED, ContextTarget),
                Condition::Not {
                    condition: Box::new(has(COUNTED, ContextTarget)),
                },
            ],
        },
        vec![
            apply(COUNTED, ContextTarget),
            Effect::Conditional {
                condition: compare(HITS, ContextTarget, Comparison::Equal, 1.),
                then_effects: restore,
                else_effects: vec![set(HITS, ContextTarget, n(1.))],
            },
        ],
    )
}

pub(crate) fn common(
    m: &mut Mechanics,
    input: &CharacterBuild,
    team: &TeamBuild,
    r: Rules,
) -> Result<(), String> {
    let owner = &input.owner;
    m.ally_target_actions
        .entry(owner.clone())
        .or_default()
        .insert(r.ultimate.into());
    m.ally_target_weights
        .entry(owner.clone())
        .or_default()
        .insert(
            r.ultimate.into(),
            team.scores
                .iter()
                .map(|(id, s)| (id.clone(), s.carry_weight))
                .collect(),
        );
    m.strong_enemy_targets
        .entry(owner.clone())
        .or_default()
        .insert(r.skill.into(), BURDEN.into());
    status(m, BURDEN, vec![], None)?;
    status(m, COUNTED, vec![], None)?;
    status(m, ANNOUNCED, vec![], None)?;
    status(m, CURRENT_TURN, vec![], Some(1))?;
    m.triggers.push(trigger(
        input,
        BattleEvent::TurnStart,
        false,
        vec![when(
            Condition::EventSourceInTeam,
            vec![apply(CURRENT_TURN, EventSource)],
        )],
    ));
    status(
        m,
        TALENT_IN_TURN,
        vec![bonus(Property::DamageBonus, r.damage_bonus)],
        Some(3),
    )?;
    status(
        m,
        TALENT,
        vec![bonus(Property::DamageBonus, r.damage_bonus)],
        Some(2),
    )?;
    let supported = Condition::All {
        conditions: vec![
            Condition::EventSourceInTeam,
            Condition::Any {
                conditions: [ActionKind::Basic, ActionKind::Skill, ActionKind::Ultimate]
                    .into_iter()
                    .map(|kind| Condition::ActionKind { kind })
                    .collect(),
            },
        ],
    };
    // 技能范围预告包含弹射候选。增伤在首段前施加，收尾时仍按同一范围计数。
    m.triggers.push(trigger(
        input,
        BattleEvent::BeforeAttackHit,
        false,
        vec![when(
            supported.clone(),
            vec![
                apply(ANNOUNCED, EventTarget),
                when(
                    has(BURDEN, EventTarget),
                    vec![grant(TALENT, TALENT_IN_TURN)],
                ),
            ],
        )],
    ));
    m.triggers.push(trigger(
        input,
        BattleEvent::AttackCompleted,
        false,
        vec![when(
            supported,
            vec![Effect::WithEnemyTargets {
                selection: EnemyTargetSelection::All,
                effects: vec![on_hit(input, &r)],
            }],
        )],
    ));
    m.triggers.push(trigger(
        input,
        BattleEvent::ActionEnd,
        false,
        vec![remove(COUNTED, AllEnemies), remove(ANNOUNCED, AllEnemies)],
    ));
    m.triggers.push(trigger(
        input,
        BattleEvent::Death,
        true,
        vec![
            set(REMAINING, AllEnemies, n(0.)),
            remove(BURDEN, AllEnemies),
        ],
    ));
    if input.eidolons >= 1 {
        m.triggers.push(trigger(
            input,
            BattleEvent::TurnStart,
            true,
            vec![set(ADVANCED, SelfUnit, n(0.))],
        ));
        m.triggers.push(trigger(
            input,
            BattleEvent::Kill,
            false,
            vec![when(
                Condition::All {
                    conditions: vec![
                        has(r.kill_buff, EventSource),
                        compare(ADVANCED, SelfUnit, Comparison::Equal, 0.),
                    ],
                },
                vec![
                    set(ADVANCED, SelfUnit, n(1.)),
                    Effect::Advance {
                        fraction: 0.15,
                        target: SelfUnit,
                    },
                ],
            )],
        ));
    }
    if input.eidolons >= 2 {
        status(
            m,
            HASTE,
            vec![bonus(Property::SpeedAddedRatio, 0.2 * r.haste_multiplier)],
            // 本次战技之后还有本回合的 TurnEnd，下一次自然回合结束才失效。
            Some(2),
        )?;
        m.triggers.push(trigger(
            input,
            BattleEvent::ActionEnd,
            true,
            vec![when(
                Condition::ActionKind {
                    kind: ActionKind::Skill,
                },
                vec![apply(HASTE, SelfUnit)],
            )],
        ));
    }
    Ok(())
}

fn growth(level: u8) -> f64 {
    let steps = level - 1;
    f64::from(steps) + 0.25 * f64::from(steps.saturating_sub(5).min(4))
}
pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let m = &mut scene.mechanics;
    let e3 = u8::from(input.eidolons >= 3);
    let e5 = 2 * u8::from(input.eidolons >= 5);
    let ult = growth(input.levels.ultimate + e5);
    let talent = 0.15
        + 0.015 * growth(input.levels.talent + e5)
        + if input.eidolons >= 6 { 0.1 } else { 0. };
    common(
        m,
        input,
        team,
        Rules {
            haste_multiplier: 1.,
            skill: "hanya.skill",
            ultimate: ULT,
            damage_bonus: talent,
            follow_damage: None,
            kill_buff: ULT,
        },
    )?;
    status(
        m,
        ULT,
        vec![
            speed(0.15 + 0.005 * ult),
            bonus(Property::AttackAddedRatio, 0.36 + 0.024 * ult),
        ],
        Some(2 + u32::from(input.eidolons >= 4)),
    )?;
    if input.traces.b1 {
        status(
            m,
            TRACE,
            vec![bonus(Property::AttackAddedRatio, 0.1)],
            Some(1),
        )?;
        status(
            m,
            TRACE_IN_TURN,
            vec![bonus(Property::AttackAddedRatio, 0.1)],
            Some(2),
        )?
    }
    if input.traces.b2 {
        m.triggers.push(trigger(
            input,
            BattleEvent::EnemyDefeated,
            false,
            vec![when(
                compare(REMAINING, EventTarget, Comparison::GreaterEqual, 1.),
                vec![Effect::SkillPoints { amount: n(1.) }],
            )],
        ));
    }
    if input.technique {
        m.triggers.push(trigger(
            input,
            BattleEvent::BattleStart,
            false,
            vec![Effect::WithEnemyTargets {
                selection: EnemyTargetSelection::RandomUniform,
                effects: mark(ContextTarget, 2.),
            }],
        ));
    }
    m.enemy_target_modifiers
        .entry(input.owner.clone())
        .or_default()
        .insert("hanya.basic".into(), BURDEN.into());
    let mut basic = hit(
        input,
        AbilityTarget,
        0.4 + 0.1 * f64::from(input.levels.basic + e3),
        10.,
    );
    basic.push(Effect::AttackFinish);
    let mut skill = hit(
        input,
        AbilityTarget,
        1.2 + 0.12 * growth(input.levels.skill + 2 * e3),
        20.,
    );

    // 同目标重挂保留半次进度，刷新两次回点额度。收尾再计本次战技，
    // 原进度为 1/4 或 3/4 时当场回一点。换目标才清除旧印与进度。
    let mut replace = vec![
        set(REMAINING, AllEnemies, n(0.)),
        set(HITS, AllEnemies, n(0.)),
        remove(BURDEN, AllEnemies),
    ];
    replace.extend(mark(AbilityTarget, 2.));
    skill.push(when(
        Condition::Compare {
            left: Expr::TargetHealth {
                target: AbilityTarget,
                field: TargetHealthField::Hp,
            },
            comparison: Comparison::Greater,
            right: n(0.),
        },
        vec![Effect::Conditional {
            condition: has(BURDEN, AbilityTarget),
            then_effects: vec![set(REMAINING, AbilityTarget, n(2.))],
            else_effects: replace,
        }],
    ));
    skill.push(Effect::AttackFinish);
    scene.allies[index].actions = vec![
        Action {
            id: "hanya.skill".into(),
            kind: ActionKind::Skill,
            energy_gain: 30.,
            energy_cost: 0.,
            sp_gain: 0,
            sp_cost: 1,
            effects: skill,
        },
        Action {
            id: "hanya.basic".into(),
            kind: ActionKind::Basic,
            energy_gain: 20.,
            energy_cost: 0.,
            sp_gain: 1,
            sp_cost: 0,
            effects: basic,
        },
        Action {
            id: ULT.into(),
            kind: ActionKind::Ultimate,
            energy_gain: 5.,
            energy_cost: 140.,
            sp_gain: 0,
            sp_cost: 0,
            effects: vec![apply(ULT, AbilityTarget)],
        },
    ];
    Ok(())
}
