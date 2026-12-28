//! 娜塔莎本体和 S2 前台。依据 4.8.0 1d1c113d0 的 AvatarSkillConfig 110501–07、
//! AvatarRankConfig、AvatarSkillTreeConfig、Avatar_Natasha_00_Ability 和 ComplexSkillAI。
mod generated_ai;
use super::healing;
use crate::{
    content::characters::{attack_damage, attack_hit, n, skill_growth_steps},
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("natasha.basic");
const SKILL: ActionKey = ActionKey::new("natasha.skill");
const ULTIMATE: ActionKey = ActionKey::new("natasha.ultimate");
const TECHNIQUE: ActionKey = ActionKey::new("natasha.technique");
const RESCUE: ActionKey = ActionKey::new("natasha.rescue");
const USED: VariableKey = VariableKey::new(0, "natasha.rescue_used");
const TALENT: ModifierKey = ModifierKey::new("natasha.talent");
const SKILL_HOT: ModifierKey = ModifierKey::new("natasha.skill_hot");
const ULTIMATE_HOT: ModifierKey = ModifierKey::new("natasha.ultimate_hot");
const FATIGUE: ModifierKey = ModifierKey::new("natasha.fatigue");

/// 注册单层同源覆盖状态，战技与二魂分别计时。
fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    lifetime: Option<Lifetime>,
    status: Option<StatusRule>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                properties,
                max_stacks: 1,
                stack_mode: StackMode::ReplaceBySource,
                lifetime,
            },
            status,
        )
        .map_err(|id| format!("conflicting Natasha modifier {id}"))
}

/// 将状态施加给本次指定的目标。
fn apply(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        target,
        stacks: n(1.),
    }
}

/// 按施放者当前最大生命及固定值直接治疗。
fn heal(target: Target, (ratio, flat): (f64, f64)) -> Effect {
    Effect::Heal {
        target,
        scale: Scale::MaxHp,
        ratio,
        flat,
    }
}

/// 持续治疗在施放时保存来源属性，目标回合开始结算后再扣除一次寿命。
fn periodic(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    (ratio, flat): (f64, f64),
    ticks: u32,
) -> Result<(), String> {
    let value = Expr::Add {
        left: Expr::Multiply {
            left: Expr::MaxHp.into(),
            right: n(ratio).into(),
        }
        .into(),
        right: n(flat).into(),
    };
    define(
        scene,
        key,
        vec![PropertyChange {
            property: Property::PeriodicHealing,
            value,
        }],
        Some(Lifetime {
            event: BattleEvent::NormalTurnStartEnd,
            unit: TickUnit::Owner,
            ticks,
        }),
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance: None,
        }),
    )
}

/// 一魂和二魂都包含恰好 30% 的边界。
fn low_hp(target: Target) -> Condition {
    let health = |field| Expr::TargetHealth { target, field };
    Condition::Compare {
        left: health(TargetHealthField::Hp),
        comparison: Comparison::LessEqual,
        right: Expr::Multiply {
            left: health(TargetHealthField::MaxHp).into(),
            right: n(0.3).into(),
        },
    }
}

/// 六魂按生命上限追加一次物理命中，削韧与回能只计普攻本段。
fn basic(b: &CharacterBuild) -> Action {
    let level = b.levels.basic + u8::from(b.eidolons >= 3);
    let mut effects = attack_hit(
        Element::Physical,
        AbilityTarget,
        AttackType::Direct,
        n(0.4 + 0.1 * f64::from(level)),
        10.,
        b.break_damage,
    );
    if b.eidolons >= 6 {
        effects.push(Effect::ElementalDamage {
            scale: Scale::MaxHp,
            ratio: n(0.4),
            flat: n(0.),
            element: DamageElement::Fixed {
                element: Element::Physical,
            },
            attack_type: AttackType::Direct,
            can_crit: true,
            target: AbilityTarget,
        });
    }
    Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 1,
        energy_cost: 0.,
        energy_gain: 20.,
        effects,
    }
}

/// 战技先解除最新负面效果，再治疗并刷新同源持续治疗。
fn skill(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<Action, String> {
    let level = b.levels.skill + 2 * u8::from(b.eidolons >= 3);
    periodic(
        scene,
        SKILL_HOT,
        healing(level, 48.),
        2 + u32::from(b.traces.b3),
    )?;
    let mut effects = vec![];
    if b.traces.b1 {
        effects.push(Effect::DispelLatest {
            kind: StatusKind::Debuff,
            target: AbilityTarget,
        });
    }
    effects.push(heal(AbilityTarget, healing(level, 70.)));
    effects.push(apply(SKILL_HOT, AbilityTarget));
    scene.set_ally_target(SKILL.name(), None);
    // Base_Natasha_SingleHeal 以目标当前生命比例评分。
    scene.auto_heal(
        SKILL,
        AutoHeal::CompareAttack {
            curve: generated_ai::HEAL.to_vec(),
            attack: BASIC.into(),
        },
    );
    Ok(Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 1,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects,
    })
}

/// 二魂在群疗前逐个判断低血目标，符合者在下次自然回合额外回复一次。
fn ultimate(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<Action, String> {
    let level = b.levels.ultimate + 2 * u8::from(b.eidolons >= 5);
    let mut effects = vec![];
    if b.eidolons >= 2 {
        periodic(scene, ULTIMATE_HOT, (0.06, 160.), 1)?;
        effects.push(Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Friendly),
            effects: vec![Effect::Conditional {
                condition: low_hp(ContextTarget),
                then_effects: vec![apply(ULTIMATE_HOT, ContextTarget)],
                else_effects: vec![],
            }],
        });
    }
    effects.push(heal(AllAllies, healing(level, 92.)));
    scene.auto_heal(ULTIMATE, AutoHeal::AtMost(generated_ai::CUTOFF));
    Ok(Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 90.,
        energy_gain: 5.,
        effects,
    })
}

/// 受击按整次攻击结算。自救实际出队后才消耗全场一次的机会。
fn on_hit(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<Action, String> {
    scene.set_variable(USED, 0.)?;
    let available = Condition::Compare {
        left: USED.read(),
        comparison: Comparison::Equal,
        right: n(0.),
    };
    let mut effects = vec![];
    if b.eidolons >= 4 {
        effects.push(Effect::RegenerateEnergy {
            target: SelfUnit,
            amount: n(5.),
        });
    }
    effects.push(Effect::Conditional {
        condition: Condition::All {
            conditions: vec![available.clone(), low_hp(SelfUnit)],
        },
        then_effects: vec![Effect::request_insert_effects(RESCUE)],
        else_effects: vec![],
    });
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        subject: Some(scene.owner().into()),
        event: BattleEvent::AfterBeingAttacked,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
    scene
        .set_insert_ability_priority(RESCUE.name(), InsertAbilityPriority::HealSelf)
        .keep_unselectable_target = true;
    Ok(Action::insert_effects(
        RESCUE,
        vec![Effect::Conditional {
            condition: available,
            then_effects: vec![USED.set(n(1.)), heal(SelfUnit, (0.15, 400.))],
            else_effects: vec![],
        }],
    ))
}

/// 秘技在第一波随机命中一人，随后对全体分别判定虚弱。
fn technique(scene: &mut CharacterSetup<'_>) -> Result<Action, String> {
    define(
        scene,
        FATIGUE,
        vec![PropertyChange {
            property: Property::Fatigue,
            value: n(0.3),
        }],
        Some(Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks: 1,
        }),
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: Some(Chance::Base(1.)),
        }),
    )?;
    scene.add_opening(
        priority::EnterBattle::CharacterDamage,
        vec![Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some(TECHNIQUE.into()),
            target: SelfUnit,
        }],
    );
    Ok(Action {
        id: TECHNIQUE.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![
            Effect::WithTargets {
                selection: TargetSelection {
                    order: TargetOrder::Random,
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![attack_damage(
                    Element::Physical,
                    ContextTarget,
                    AttackType::Maze,
                    n(0.8),
                )],
            },
            Effect::AttackFinish,
            apply(FATIGUE, AllEnemies),
        ],
    })
}

/// 安装娜塔莎本体。静态小行迹由入场面板提供，大行迹和星魂按配置启用。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let level = b.levels.talent + 2 * u8::from(b.eidolons >= 5);
    let mut properties = vec![PropertyChange {
        property: Property::HealingBonusBelowThirtyPercent,
        value: n(0.25 + 0.025 * skill_growth_steps(level)),
    }];
    if b.traces.b2 {
        properties.push(PropertyChange {
            property: Property::Bonus(Attribute::HealingBonus),
            value: n(0.1),
        });
    }
    define(scene, TALENT, properties, None, None)?;
    scene.add_opening(
        priority::EnterBattle::CharacterBuff,
        vec![apply(TALENT, SelfUnit)],
    );
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        subject: Some(scene.owner().into()),
        event: BattleEvent::Revive,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![apply(TALENT, SelfUnit)],
    });
    generated_ai::install(scene, BASIC, SKILL, Element::Physical);
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);

    let mut actions = vec![skill(scene, b)?, basic(b), ultimate(scene, b)?];
    if b.eidolons >= 1 {
        actions.push(on_hit(scene, b)?);
    }
    if b.technique {
        actions.push(technique(scene)?);
    }
    scene.set_actions(actions);
    Ok(())
}
