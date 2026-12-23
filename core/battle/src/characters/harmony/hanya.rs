//! Avatar_Hanya_00_Ability，承负按施放次数结算。战技伤害后挂印，秘技在首波挂印。
use crate::{
    characters::{attack_hit, skill_growth_steps as growth},
    elements::Element,
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, EventSource, EventTarget, SelfUnit};

const BURDEN: &str = "hanya.burden";
const CURRENT_TURN: &str = "hanya.current_turn";
const HITS: &str = "hanya.burden_hits";
const REMAINING: &str = "hanya.burden_remaining";
const TALENT: &str = "hanya.talent";
const TALENT_IN_TURN: &str = "hanya.talent_in_turn";
const TRACE: &str = "hanya.b1";
const TRACE_IN_TURN: &str = "hanya.b1_in_turn";
const ADVANCED: &str = "hanya.e1_used";
const HASTE: &str = "hanya.e2";
// 4.7 角色 1215 的速度白值，显式面板白值优先。
const BASE_SPEED: f64 = 110.;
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
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<PropertyChange>,
    ticks: Option<u32>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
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
            None,
        )
        .map_err(|id| format!("conflicting Hanya modifier {id}"))
}
fn basic_speed() -> Expr {
    Expr::Attribute {
        stat: Attribute::Speed,
        read: Read::Basic,
    }
}

fn haste_ratio(multiplier: f64) -> f64 {
    0.2 * multiplier
}

/// 常驻倍率补建时，战技的二魂加速可能仍在生效。它已包含对应的倍率。
pub(crate) fn speed_without_haste(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    multiplier: f64,
) -> Expr {
    if input.eidolons < 2 {
        return basic_speed();
    }
    let haste = scene.ensure_base_speed(BASE_SPEED) * haste_ratio(multiplier);
    Expr::Subtract {
        left: basic_speed().into(),
        right: Expr::Multiply {
            left: Expr::ModifierStacks {
                id: HASTE.into(),
                target: SelfUnit,
            }
            .into(),
            right: n(haste).into(),
        }
        .into(),
    }
}

pub(crate) fn speed(ratio: f64) -> PropertyChange {
    PropertyChange {
        property: Property::Snapshot {
            target: Attribute::Speed,
            layer: Layer::Extra,
        },
        value: Expr::Multiply {
            left: basic_speed().into(),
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
    scene: &CharacterSetup<'_>,
    event: BattleEvent,
    own: bool,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: scene.owner().into(),
        event,
        subject: own.then(|| scene.owner().into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}
pub(crate) fn hit(input: &CharacterBuild, target: Target, ratio: f64, amount: f64) -> Vec<Effect> {
    attack_hit(
        Element::Physical,
        target,
        AttackType::Direct,
        n(ratio),
        amount,
        input.break_damage,
    )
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

/// 直接读取本次事件目标身上由自己施加的承负。前序监听可能已打空新阶段的生命，
/// 此时印记仍可保留。击杀也要独立核对印记，防止在清印与清进度之间回点。
fn marked_target() -> Condition {
    Condition::Compare {
        left: Expr::ModifierStacks {
            id: BURDEN.into(),
            target: EventTarget,
        },
        comparison: Comparison::Greater,
        right: n(0.),
    }
}

/// 4.7 本体与后台的 OnListenAfterSkillUse 对本次施放的主副目标求交，允许已经零血。
/// 在原目标结算次数，附伤仍由普通存活判定决定，不能打到下一阶段。
fn settle_burden(input: &CharacterBuild, r: &Rules) -> Effect {
    let mut restore = vec![
        set(HITS, EventTarget, n(0.)),
        set(
            REMAINING,
            EventTarget,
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
            target: EventTarget,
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
        compare(REMAINING, EventTarget, Comparison::LessEqual, 0.),
        vec![remove(BURDEN, EventTarget)],
    ));
    when(
        marked_target(),
        vec![Effect::Conditional {
            condition: compare(HITS, EventTarget, Comparison::Equal, 1.),
            then_effects: restore,
            else_effects: vec![set(HITS, EventTarget, n(1.))],
        }],
    )
}

pub(crate) fn common(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &TeamBuild,
    r: Rules,
) -> Result<(), String> {
    let weights = team
        .scores
        .iter()
        .map(|(id, s)| (id.clone(), s.carry_weight))
        .collect();
    scene.set_ally_target(r.ultimate, Some(weights));
    scene.prefer_strong_enemy(r.skill, BURDEN);
    status(scene, BURDEN, vec![], None)?;
    status(scene, CURRENT_TURN, vec![], Some(1))?;
    scene.add_trigger(trigger(
        scene,
        BattleEvent::TurnStart,
        false,
        vec![when(
            Condition::EventSourceInTeam,
            vec![apply(CURRENT_TURN, EventSource)],
        )],
    ));
    status(
        scene,
        TALENT_IN_TURN,
        vec![bonus(Property::DamageBonus, r.damage_bonus)],
        Some(3),
    )?;
    status(
        scene,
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
    // 首段前发放增伤；全部直接攻击结束后再按本招预告名单计数，包含弹射候选。
    scene.add_trigger(trigger(
        scene,
        BattleEvent::BeforeAttackHit,
        false,
        vec![when(
            Condition::All {
                conditions: vec![supported.clone(), has(BURDEN, EventTarget)],
            },
            vec![grant(TALENT, TALENT_IN_TURN)],
        )],
    ));
    scene.add_trigger(trigger(
        scene,
        BattleEvent::ActionTargetResolved,
        false,
        vec![when(supported, vec![settle_burden(input, &r)])],
    ));
    // 转阶段清除印记时一并作废旧进度，避免后续真正击杀误触发回点行迹。
    scene.add_trigger(trigger(
        scene,
        BattleEvent::EnemyPhaseChanged,
        false,
        vec![when(
            Condition::All {
                conditions: vec![
                    compare(REMAINING, EventTarget, Comparison::Greater, 0.),
                    Condition::Not {
                        condition: Box::new(marked_target()),
                    },
                ],
            },
            vec![
                set(REMAINING, EventTarget, n(0.)),
                set(HITS, EventTarget, n(0.)),
            ],
        )],
    ));
    scene.add_trigger(trigger(
        scene,
        BattleEvent::Death,
        true,
        vec![
            set(REMAINING, Target::EnemyField, n(0.)),
            set(HITS, Target::EnemyField, n(0.)),
            Effect::RevokeModifier { id: BURDEN.into() },
        ],
    ));
    if input.eidolons >= 1 {
        scene.add_trigger(trigger(
            scene,
            BattleEvent::TurnStart,
            true,
            vec![set(ADVANCED, SelfUnit, n(0.))],
        ));
        scene.add_trigger(trigger(
            scene,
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
        scene.ensure_base_speed(BASE_SPEED);
        status(
            scene,
            HASTE,
            vec![bonus(
                Property::SpeedAddedRatio,
                haste_ratio(r.haste_multiplier),
            )],
            // 本次战技之后还有本回合的 TurnEnd，下一次自然回合结束才失效。
            Some(2),
        )?;
        scene.add_trigger(trigger(
            scene,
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

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let e3 = u8::from(input.eidolons >= 3);
    let e5 = 2 * u8::from(input.eidolons >= 5);
    let ult = growth(input.levels.ultimate + e5);
    let talent = 0.15
        + 0.015 * growth(input.levels.talent + e5)
        + if input.eidolons >= 6 { 0.1 } else { 0. };
    common(
        scene,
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
        scene,
        ULT,
        vec![
            speed(0.15 + 0.005 * ult),
            bonus(Property::AttackAddedRatio, 0.36 + 0.024 * ult),
        ],
        Some(2 + u32::from(input.eidolons >= 4)),
    )?;
    if input.traces.b1 {
        status(
            scene,
            TRACE,
            vec![bonus(Property::AttackAddedRatio, 0.1)],
            Some(1),
        )?;
        status(
            scene,
            TRACE_IN_TURN,
            vec![bonus(Property::AttackAddedRatio, 0.1)],
            Some(2),
        )?
    }
    if input.traces.b2 {
        scene.add_trigger(trigger(
            scene,
            BattleEvent::EnemyDefeated,
            false,
            vec![when(
                Condition::All {
                    conditions: vec![
                        marked_target(),
                        compare(REMAINING, EventTarget, Comparison::GreaterEqual, 1.),
                    ],
                },
                vec![Effect::SkillPoints { amount: n(1.) }],
            )],
        ));
    }
    if input.technique {
        scene.add_trigger(trigger(
            scene,
            BattleEvent::BattleStart,
            false,
            vec![Effect::WithEnemyTargets {
                selection: EnemyTargetSelection::RandomUniform,
                effects: mark(ContextTarget, 2.),
            }],
        ));
    }
    scene.prefer_enemy("hanya.basic", BURDEN);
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
        set(REMAINING, Target::EnemyField, n(0.)),
        set(HITS, Target::EnemyField, n(0.)),
        Effect::RevokeModifier { id: BURDEN.into() },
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
    scene.set_actions(vec![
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
    ]);
    Ok(())
}
