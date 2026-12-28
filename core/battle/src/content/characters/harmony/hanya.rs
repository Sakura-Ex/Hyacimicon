//! 4.8.0 1d1c113d0，Avatar_Hanya_00_Ability 与 Avatar_Hanya_00_ComplexSkillAI。
//! 承负按施放次数结算。战技伤害后挂印，秘技在首波挂印。
mod generated_ai;
mod generated_keys;
mod generated_segments;
mod generated_skills;

use crate::content::characters::support::{grant as apply, has, when};
use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use generated_keys::BASIC;
use Target::{AbilityTarget, ContextTarget, EventSource, EventTarget, SelfUnit};

/// 本体动作对应 121501 至 121503，终结技增益与动作同名、分别登记。
const SKILL: ActionKey = ActionKey::new("hanya.skill");
const ULT: ActionKey = ActionKey::new("hanya.ultimate");
const ULT_BUFF: ModifierKey = ModifierKey::new(ULT.name());
const ULT_IN_TURN: ModifierKey = ModifierKey::new("hanya.ultimate_in_turn");

/// 两种形态共用的承负，供自动战技识别带印目标。
pub(crate) const BURDEN: ModifierKey = ModifierKey::new("hanya.burden");
const CURRENT_TURN: ModifierKey = ModifierKey::new("hanya.current_turn");
/// 承负的奇偶进度与回点额度按敌人分别记录。跨目标读写使用字段键，槽号仅在寒鸦本人登记后有效。
const HITS: VariableKey = VariableKey::new(0, "hanya.burden_hits");
const REMAINING: VariableKey = VariableKey::new(1, "hanya.burden_remaining");
const TALENT: ModifierKey = ModifierKey::new("hanya.talent");
const TALENT_IN_TURN: ModifierKey = ModifierKey::new("hanya.talent_in_turn");
const TRACE: ModifierKey = ModifierKey::new("hanya.b1");
const TRACE_IN_TURN: ModifierKey = ModifierKey::new("hanya.b1_in_turn");
const ADVANCED: VariableKey = VariableKey::new(2, "hanya.e1_used");
const HASTE: ModifierKey = ModifierKey::new("hanya.e2");
// 4.8 角色 1215 的速度白值，显式面板白值优先。
const BASE_SPEED: f64 = 110.;

fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}
/// 在接收者的变量表内求值并写入，供承负与连击率分别累计。
pub(crate) fn set(key: VariableKey, target: Target, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target,
    }
}
fn value(key: VariableKey, target: Target) -> Expr {
    Expr::TargetVariable {
        key: key.into(),
        target,
        default: 0.,
    }
}
fn compare(key: VariableKey, target: Target, comparison: Comparison, amount: f64) -> Condition {
    Condition::Compare {
        left: value(key, target),
        comparison,
        right: n(amount),
    }
}
/// 同来源刷新状态，有限持续时间按持有者的回合结束计数。
pub(crate) fn status(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    ticks: Option<u32>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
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

/// 按施放时寒鸦的基础区速度快照，给接收者增加固定速度。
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
/// 构造固定数值的属性修正。
pub(crate) fn bonus(property: Property, amount: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(amount),
    }
}
/// 按事件来源选择仅监听寒鸦或监听全场，效果归属寒鸦。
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
/// 按寒鸦的物理直伤和削韧配置生成一次命中。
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
/// 新挂承负时写入回点上限，并清空该目标的半次进度。
pub(crate) fn mark(target: Target, charges: f64) -> Vec<Effect> {
    vec![
        apply(BURDEN, target),
        set(REMAINING, target, n(charges)),
        set(HITS, target, n(0.)),
    ]
}

/// 两种形态共享承负和星魂监听，后台回点时按关卡基础攻击力结算附伤。
pub(crate) struct Rules {
    pub haste_multiplier: f64,
    pub ultimate: ActionKey,
    pub damage_bonus: f64,
    pub follow_damage: Option<f64>,
    pub kill_condition: Condition,
}

// 获得增益的当前自然回合不扣时长。跨回合刷新时先移除另一种时长的同一增益。
fn grant(id: ModifierKey, in_turn: ModifierKey, target: Target) -> Effect {
    Effect::Conditional {
        condition: has(CURRENT_TURN, target),
        then_effects: vec![remove(id, target), apply(in_turn, target)],
        else_effects: vec![remove(in_turn, target), apply(id, target)],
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

/// 4.8 本体与后台的 OnListenAfterSkillUse 对本次施放的主副目标求交，允许已经零血。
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
            restore.push(grant(TRACE, TRACE_IN_TURN, EventSource))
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

/// Add01_Hanya_BPSkill，按普通、精英和首领的强度取分。
pub(crate) fn burden_score(back: bool) -> EnemyScore {
    EnemyScore {
        strength: generated_ai::STRENGTH,
        unmarked_percent: Some(generated_ai::UNMARKED),
        neighbors: [0.; 3],
        modifier: BURDEN.into(),
        ranges: vec![],
        prefer_lowest_hp: back,
        compare_basic: (!back).then_some(BlastScoring {
            element: Element::Physical,
            single: SingleAttackScoring::Health,
            weights: generated_ai::BASIC_PRE,
            prefer_lowest_hp: false,
        }),
    }
}

/// 登记两种形态的终结技选友、承负结算、天赋增伤和前两层星魂。
pub(crate) fn common(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
    r: Rules,
) -> Result<(), String> {
    let weights = team.carry_weights(|id| scene.line_row(id.index()) == Some(BattleRow::Front));
    scene.set_ally_target(r.ultimate.name(), Some(Default::default()));
    scene.set_ally_random_bonus(r.ultimate, weights, generated_ai::BONUS)?;
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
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
            vec![grant(TALENT, TALENT_IN_TURN, EventSource)],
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
        // 击杀者可以是队友，一魂每回合的触发次数由寒鸦本人记录。
        scene.declare_variable(ADVANCED)?;
        scene.add_trigger(trigger(
            scene,
            BattleEvent::TurnStart,
            true,
            vec![ADVANCED.set(n(0.))],
        ));
        scene.add_trigger(trigger(
            scene,
            BattleEvent::Kill,
            false,
            vec![when(
                Condition::All {
                    conditions: vec![
                        r.kill_condition,
                        Condition::Compare {
                            left: ADVANCED.read_or(0.),
                            comparison: Comparison::Equal,
                            right: n(0.),
                        },
                    ],
                },
                vec![
                    ADVANCED.set(n(1.)),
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

/// 按技能等级、行迹和星魂安装前台寒鸦，战技换目标时撤销旧印。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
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
            ultimate: ULT,
            damage_bonus: talent,
            follow_damage: None,
            kill_condition: Condition::Any {
                conditions: vec![has(ULT_BUFF, EventSource), has(ULT_IN_TURN, EventSource)],
            },
        },
    )?;
    let turns = 2 + u32::from(input.eidolons >= 4);
    for (id, ticks) in [(ULT_BUFF, turns), (ULT_IN_TURN, turns + 1)] {
        status(
            scene,
            id,
            vec![
                speed(0.15 + 0.005 * ult),
                bonus(Property::AttackAddedRatio, 0.36 + 0.024 * ult),
            ],
            Some(ticks),
        )?;
    }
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
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![Effect::WithEnemyTargets {
                selection: EnemyTargetSelection::RandomUniform,
                effects: mark(ContextTarget, 2.),
            }],
        );
    }
    generated_ai::install(scene, BASIC, SKILL);
    scene.set_enemy_score(SKILL, burden_score(false));
    scene.prefer_enemy(BASIC.name(), BURDEN.name());
    scene.register_blast(
        BASIC,
        Element::Physical,
        generated_ai::BASIC_WEIGHTS,
        false,
        SingleAttackScoring::HealthWithMark {
            points: generated_ai::BASIC_MARK,
        },
    );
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
            id: SKILL.into(),
            kind: ActionKind::Skill,
            energy_gain: 30.,
            energy_cost: 0.,
            sp_gain: 0,
            sp_cost: 1,
            effects: skill,
        },
        generated_segments::basic(input),
        Action {
            id: ULT.into(),
            kind: ActionKind::Ultimate,
            energy_gain: 5.,
            energy_cost: 140.,
            sp_gain: 0,
            sp_cost: 0,
            effects: vec![grant(ULT_BUFF, ULT_IN_TURN, AbilityTarget)],
        },
    ]);
    Ok(())
}
