//! 花火强化本体（1306）和货币战争 S2 前台共用的动作与监听。
//!
//! 依据 4.8.0（1d1c113d0）Avatar_Advanced_Sparkle_00_Ability、
//! AvatarSkillConfig 1130601 至 1130604、1130607、同组星魂及行迹。
//! 幻相随花火计时，谜诡随各持有者计时。命中时按攻击者的谜诡和当前幻相层数计算额外易伤。

use crate::{
    characters::{attack_hit, n, set, skill_growth_steps as growth, var},
    elements::Element,
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{
    AbilityTarget, AllAllies, ContextTarget, EnemyAuraRecipients, EventSource, SelfUnit,
    TeamAuraRecipients,
};

const BASIC: ActionKey = ActionKey::new("sparkle.basic");
const SKILL: ActionKey = ActionKey::new("sparkle.skill");
const ULTIMATE: ActionKey = ActionKey::new("sparkle.ultimate");
const DREAM: ModifierKey = ModifierKey::new("sparkle.dream");
const PENETRATION: ModifierKey = ModifierKey::new("sparkle.penetration");
const CIPHER: ModifierKey = ModifierKey::new("sparkle.cipher");
const TALENT: ModifierKey = ModifierKey::new("sparkle.talent");
const EXPOSURE: ModifierKey = ModifierKey::new("sparkle.vulnerability");
const HASTE: ModifierKey = ModifierKey::new("sparkle.speed");
const ATTACK: ModifierKey = ModifierKey::new("sparkle.attack");
const FREE: ModifierKey = ModifierKey::new("sparkle.free_skill");
const RESERVE: VariableKey = VariableKey::new(0, "sparkle.reserve");
const SPENT: VariableKey = VariableKey::new(1, "sparkle.spent");

/// 天赋常驻增加两点容量，四魂再加一点。组装时先计入全队上限。
pub(crate) fn skill_point_bonus(input: &CharacterBuild) -> u8 {
    2 + u8::from(input.eidolons >= 4)
}

/// 对指定对象施加一层花火的状态。
pub(crate) fn grant(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        target,
        stacks: n(1.),
    }
}

/// 判断指定对象中是否有人持有该状态。
pub(crate) fn has(key: ModifierKey, target: Target) -> Condition {
    Condition::HasModifier {
        id: key.into(),
        target,
    }
}

/// 条件成立时依次执行本组效果。
pub(crate) fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

/// 读取施加者本人持有的幻相层数，供敌方光环和谜诡共用。
fn stacks() -> Expr {
    Expr::ModifierStacks {
        id: TALENT.into(),
        target: SelfUnit,
    }
}

/// 将施放者的暴伤或当前幻相层数乘以技能倍率。
fn scaled(value: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: value.into(),
        right: n(factor).into(),
    }
}

/// 声明状态每层贡献的固定属性值。
pub(crate) fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

/// 登记花火的状态，按持有者的自然回合结束次数计时。
/// 幻相叠层并刷新持续时间，敌方光环同步当前层数，其他状态同源替换。
pub(crate) fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    turns: Option<u32>,
) -> Result<(), String> {
    let definition = ModifierDefinition {
        properties,
        max_stacks: if key == TALENT || key == EXPOSURE {
            3
        } else {
            1
        },
        stack_mode: if key == TALENT {
            StackMode::AddBySource
        } else {
            StackMode::ReplaceBySource
        },
        lifetime: turns.map(|ticks| Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks,
        }),
    };
    scene
        .register_modifier(key.name(), definition, None)
        .map_err(|id| format!("conflicting Sparkle modifier {id}"))
}

/// 战技取施放时花火的暴伤基本区，避免自选或多次刷新把上次转化再次计入。
fn statuses(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let skill = growth(b.levels.skill + 2 * u8::from(b.eidolons >= 3));
    let boost = 2 * u8::from(b.eidolons >= 5);
    let ultimate = growth(b.levels.ultimate + boost);
    let talent = growth(b.levels.talent + boost);
    let ratio = 0.12 + 0.012 * skill + if b.eidolons >= 6 { 0.3 } else { 0. };
    let dream = vec![PropertyChange {
        property: Property::Snapshot {
            target: Attribute::CritDamage,
            layer: Layer::Extra,
        },
        value: Expr::Add {
            left: scaled(
                Expr::Attribute {
                    stat: Attribute::CritDamage,
                    read: Read::Basic,
                },
                ratio,
            )
            .into(),
            right: n(0.27 + 0.018 * skill).into(),
        },
    }];
    if b.traces.b3 {
        define(
            scene,
            PENETRATION,
            vec![change(
                Property::Snapshot {
                    target: Attribute::ResistancePenetration,
                    layer: Layer::Extra,
                },
                0.1,
            )],
            Some(2),
        )?;
        define(
            scene,
            ATTACK,
            vec![change(Property::AttackAddedRatio, 0.45)],
            None,
        )?;
    }
    define(scene, DREAM, dream, Some(2))?;
    let mut cipher = vec![PropertyChange {
        property: Property::Conversion {
            target: Attribute::OutgoingVulnerability,
            layer: Layer::Extra,
        },
        value: scaled(stacks(), 0.036 + 0.0024 * ultimate),
    }];
    if b.eidolons >= 1 {
        scene.ensure_base_speed(101.);
        define(
            scene,
            HASTE,
            vec![change(Property::SpeedAddedRatio, 0.15)],
            Some(2),
        )?;
        cipher.push(change(Property::AttackAddedRatio, 0.4));
    }
    define(scene, CIPHER, cipher, Some(3))?;
    define(scene, TALENT, vec![], Some(2))?;
    let mut exposure = vec![change(Property::Vulnerability, 0.02 + 0.002 * talent)];
    if b.eidolons >= 2 {
        exposure.push(change(Property::DefenseReductionTaken, 0.1));
    }
    define(scene, EXPOSURE, exposure, None)?;
    if b.traces.b2 {
        define(scene, FREE, vec![], None)?;
        scene.set_variable(SPENT, 0.)?;
        scene.free_skill_while(FREE);
    }
    scene.set_variable(RESERVE, 0.)?;
    scene.refill_skill_points_on_turn_end(RESERVE);
    Ok(())
}

/// 撤销该花火施加的全部同名状态，包括暂时离场的持有者。
pub(crate) fn revoke(key: ModifierKey) -> Effect {
    Effect::RevokeModifier { id: key.into() }
}

/// 用花火此刻的幻相层数覆盖敌方光环，重复同步时保持相同层数。
fn exposure(target: Target) -> Effect {
    Effect::AddModifier {
        id: EXPOSURE.into(),
        target,
        stacks: stacks(),
    }
}

/// 一次扣费按实付点数叠幻相。行迹一按扣费事件回能，行迹二在回合结束时检查总额。
fn reactions(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) {
    let owner = scene.owner().to_owned();
    let listen = |event, own: bool, effects| Trigger {
        subject: own.then(|| owner.clone()),
        ..Trigger::new(&owner, event, effects)
    };
    let amount = || Expr::Event {
        field: EventValue::ResourceAmount,
    };
    let mut spent = vec![];
    if b.traces.b2 {
        spent.push(set(
            SPENT.name(),
            Expr::Add {
                left: var(SPENT.name()).into(),
                right: amount().into(),
            },
        ));
        for event in [BattleEvent::TurnStart, BattleEvent::ExtraTurnStart] {
            scene.add_trigger(listen(event, false, vec![set(SPENT.name(), n(0.))]));
        }
        for event in [BattleEvent::TurnEnd, BattleEvent::ExtraTurnEnd] {
            scene.add_trigger(listen(
                event,
                false,
                vec![
                    when(
                        Condition::All {
                            conditions: vec![
                                Condition::EventSourceInTeam,
                                Condition::Any {
                                    conditions: [BattleRow::Front, BattleRow::Back]
                                        .map(|row| Condition::EventSourceOnRow {
                                            row,
                                            roster_only: true,
                                        })
                                        .into(),
                                },
                                Condition::Compare {
                                    left: var(SPENT.name()),
                                    comparison: Comparison::GreaterEqual,
                                    right: n(3.),
                                },
                            ],
                        },
                        vec![grant(FREE, SelfUnit)],
                    ),
                    set(SPENT.name(), n(0.)),
                ],
            ));
        }
    }
    if b.traces.b1 {
        spent.push(when(
            has(DREAM, EventSource),
            vec![Effect::RegenerateEnergy {
                amount: n(1.),
                target: SelfUnit,
            }],
        ));
    }
    spent.push(Effect::AddModifier {
        id: TALENT.into(),
        target: SelfUnit,
        stacks: amount(),
    });
    spent.push(exposure(EnemyAuraRecipients));
    scene.add_trigger(listen(
        BattleEvent::SkillPointsSpent,
        false,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::EventSourceInTeam,
                    Condition::EventTargetIsCharacter,
                ],
            },
            spent,
        )],
    ));
    // 新入场的敌人只继承当前层数。到期由花火统一撤销，增援不会延长持续时间。
    for event in [
        BattleEvent::EnemyEntered,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::Revive,
    ] {
        scene.add_trigger(listen(
            event,
            false,
            vec![when(
                Condition::All {
                    conditions: vec![
                        has(TALENT, SelfUnit),
                        Condition::Not {
                            condition: Box::new(Condition::EventTargetInTeam),
                        },
                    ],
                },
                vec![exposure(Target::EventTarget)],
            )],
        ));
    }
    scene.add_trigger(listen(
        BattleEvent::TurnEnd,
        true,
        vec![when(
            Condition::Not {
                condition: Box::new(has(TALENT, SelfUnit)),
            },
            vec![revoke(EXPOSURE)],
        )],
    ));
    let mut cleanup = vec![revoke(EXPOSURE), revoke(TALENT)];
    if b.traces.b3 {
        cleanup.push(revoke(ATTACK));
        for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
            scene.add_trigger(listen(
                event,
                false,
                vec![grant(ATTACK, TeamAuraRecipients)],
            ));
        }
    }
    scene.add_trigger(listen(BattleEvent::Death, true, cleanup));
}

/// 战技主目标始终得到暴伤。六魂把相同增益给持有谜诡的队友，
/// 终结技扩散时排除花火本人。行迹三的穿透仅赋予阵容角色。
fn spread(b: &CharacterBuild, from_skill: bool, exclude_self: bool) -> Effect {
    let mut eligible = vec![];
    if from_skill {
        eligible.push(Condition::Compare {
            left: Expr::TargetContext {
                field: TargetContextField::IsPrimary,
            },
            comparison: Comparison::Equal,
            right: n(1.),
        });
    }
    if b.eidolons >= 6 {
        eligible.push(has(CIPHER, ContextTarget));
    }
    let mut effects = vec![grant(DREAM, ContextTarget)];
    if b.traces.b3 {
        effects.push(when(
            Condition::ContextTargetIsCharacter,
            vec![grant(PENETRATION, ContextTarget)],
        ));
    }
    Effect::WithTargets {
        selection: TargetSelection {
            exclude_self,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![when(
            Condition::Any {
                conditions: eligible,
            },
            effects,
        )],
    }
}

/// 战技对自己施放时保留增益，行动提前只作用于选中的其他单位。
fn skill(b: &CharacterBuild) -> Action {
    let mut effects = vec![];
    if b.eidolons >= 1 {
        effects.push(grant(HASTE, SelfUnit));
    }
    // 六魂对队友施放时，持有谜诡的花火本人不属于扩散对象。
    if b.eidolons >= 6 {
        effects.push(Effect::Conditional {
            condition: Condition::AbilityTargetIsSelf,
            then_effects: vec![spread(b, true, false)],
            else_effects: vec![spread(b, true, true)],
        });
    } else {
        effects.push(spread(b, true, false));
    }
    effects.push(when(
        Condition::Not {
            condition: Box::new(Condition::AbilityTargetIsSelf),
        },
        vec![Effect::Advance {
            fraction: 0.5,
            target: AbilityTarget,
        }],
    ));
    if b.traces.b2 {
        effects.push(revoke(FREE));
    }
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        energy_cost: 0.,
        energy_gain: 30.,
        sp_cost: 1,
        sp_gain: 0,
        effects,
    }
}

/// 终结技先恢复战技点并记录溢出，再授予谜诡和玩法增益，最后处理六魂扩散。
fn ultimate(b: &CharacterBuild, mut extra: Vec<Effect>) -> Action {
    let mut effects = vec![
        Effect::RecoverSkillPoints {
            amount: 6 + u8::from(b.eidolons >= 4),
            reserve: RESERVE.into(),
            cap: 10,
        },
        grant(CIPHER, AllAllies),
    ];
    effects.append(&mut extra);
    if b.eidolons >= 6 {
        effects.push(when(has(DREAM, AllAllies), vec![spread(b, false, true)]));
    }
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        energy_cost: 110.,
        energy_gain: 5.,
        sp_cost: 0,
        sp_gain: 0,
        effects,
    }
}

/// 按基础版 ComplexSkillAI 的输出权重抽选队友，使用队伍已合并的战力权重。
/// 强化版评分组为空。缺少权重时优先队友，再按输出标签和当前攻击力排序。
fn targeting(scene: &mut CharacterSetup<'_>, team: &Team) -> Result<(), String> {
    let mut weights = std::collections::BTreeMap::new();
    let mut draw = std::collections::BTreeMap::new();
    for (i, unit) in scene.participants() {
        let score = team.input.scores.get(&unit.id).copied().unwrap_or_default();
        weights.insert(
            unit.id.clone(),
            if i == scene.index() {
                -1.
            } else {
                score.damage_carry
            },
        );
        draw.insert(unit.id.clone(), score.carry_weight);
    }
    scene.set_ally_preference(SKILL, weights, None);
    if draw.values().any(|&w| w > 0.) {
        scene.set_ally_random_bonus(SKILL, draw, 100.)?;
    }
    Ok(())
}

/// 安装强化本体。S2 传入的终结技效果在恢复战技点、施加谜诡后执行，
/// 之后再按六魂检查是否已有战技增益可扩散。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    ultimate_extra: Vec<Effect>,
) -> Result<(), String> {
    // PassiveSkill_Listen.OnDestroy 仅取天赋第三参数的负值，四魂额外一点未列入撤回量。
    scene.lose_skill_point_capacity_on_exit(2);
    statuses(scene, b)?;
    reactions(scene, b);
    targeting(scene, team)?;
    scene.prefer_common_attack(BASIC, Element::Quantum, [20, 40], false);
    scene.set_auto_ultimate_priority(priority::AutoUltimate::Buff);
    let mut opening = vec![];
    if b.eidolons >= 1 {
        opening.push(grant(HASTE, SelfUnit));
    }
    if b.traces.b3 {
        opening.push(grant(ATTACK, TeamAuraRecipients));
    }
    if b.technique {
        opening.push(Effect::SkillPoints { amount: n(3.) });
        opening.push(Effect::RegenerateEnergy {
            amount: n(20.),
            target: SelfUnit,
        });
    }
    if !opening.is_empty() {
        scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    }
    let level = b.levels.basic + u8::from(b.eidolons >= 3);
    let mut effects = attack_hit(
        Element::Quantum,
        AbilityTarget,
        AttackType::Direct,
        n(0.4 + 0.1 * f64::from(level)),
        10.,
        b.break_damage,
    );
    effects.push(Effect::AttackFinish);
    let basic = Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        energy_gain: if b.traces.b1 { 30. } else { 20. },
        energy_cost: 0.,
        sp_cost: 0,
        sp_gain: 1,
        effects,
    };
    scene.set_actions(vec![skill(b), basic, ultimate(b, ultimate_extra)]);
    Ok(())
}
