//! 云璃 S2 后台（122102，战斗事件 62518）及前后台共用的装备倍率。
//!
//! 星级与星魂取自 4.8.0（1d1c113d0）的 GridFightRoleStar、GridFightBackBESkillConfig
//! 和 GridFightBackRoleRank。攻击及回能顺序按 BattleEvent_GridFight_S2_Yunli_00_Ability
//! 执行，技能参数由同名战斗事件配置绑定。

use crate::{
    content::characters::{
        destruction::yunli::{blast, cull},
        n,
    },
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{SelfUnit, TeamAuraRecipients};

const COUNTER: ActionKey = ActionKey::new("yunli.back.counter");
const ULTIMATE: ActionKey = ActionKey::new("yunli.back.ultimate");
const CHARGE: VariableKey = VariableKey::new(0, "yunli.back.charge");
const PASSIVE: ModifierKey = ModifierKey::new("yunli.back.passive");
const EQUIPMENT: ModifierKey = ModifierKey::new("yunli.back.equipment");
const RESIST: ModifierKey = ModifierKey::new("yunli.back.resist");
const IGNORE: ModifierKey = ModifierKey::new("yunli.back.ignore");

/// 每段追加攻击重读普通装备件数。前三件分别增加原伤害的 20%、30%、50%。
pub(super) fn front_ratio(b: &CharacterBuild) -> Expr {
    [0.2, 0.3, 0.5]
        .into_iter()
        .enumerate()
        .fold(n(1.), |sum, (i, step)| {
            let count = Expr::TargetVariable {
                target: SelfUnit,
                key: CURRENCY_WARS_NORMAL_EQUIPMENT_COUNT.into(),
                default: b.normal_equipment_count() as f64,
            };
            let active = Expr::Minimum {
                left: n(1.).into(),
                right: Expr::Maximum {
                    left: n(0.).into(),
                    right: Expr::Subtract {
                        left: count.into(),
                        right: n(i as f64).into(),
                    }
                    .into(),
                }
                .into(),
            };
            Expr::Add {
                left: sum.into(),
                right: Expr::Multiply {
                    left: active.into(),
                    right: n(step).into(),
                }
                .into(),
            }
        })
}

/// 把普通装备倍率乘入反击各段的攻击力系数。
fn scaled(b: &CharacterBuild, ratio: f64) -> Expr {
    Expr::Multiply {
        left: front_ratio(b).into(),
        right: n(ratio).into(),
    }
}

/// 构造固定数值的属性变化。
fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

/// 登记同来源覆盖的状态，重复入场和复活时保持单层。
fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                properties,
                max_stacks: 1,
                stack_mode: StackMode::ReplaceBySource,
                lifetime: None,
            },
            None,
        )
        .map_err(|id| format!("conflicting Yunli modifier {id:?}"))
}

/// 由后台云璃向指定目标施加一层状态。
fn apply(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        target,
        stacks: n(1.),
    }
}

/// 撤销云璃自己施加在身上的状态，保留其他来源。
fn remove(key: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: key.into(),
        target: SelfUnit,
        from_any_source: false,
    }
}

/// 小队装备光环排除云璃本人，四魂效果抵抗覆盖本人和队友。
fn passives(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let mut stats = vec![change(Property::AttackAddedRatio, 0.3)];
    if b.eidolons >= 1 {
        stats.push(change(Property::DamageBonus, 0.2));
    }
    if b.eidolons >= 2 {
        define(
            scene,
            IGNORE,
            vec![change(Property::Bonus(Attribute::DefenseIgnore), 0.2)],
        )?;
    }
    if b.eidolons >= 6 {
        stats.extend([
            change(Property::Bonus(Attribute::CritRate), 0.15),
            change(Property::Bonus(Attribute::ResistancePenetration), 0.2),
        ]);
    }
    define(scene, PASSIVE, stats)?;
    define(
        scene,
        EQUIPMENT,
        vec![
            change(Property::EquipmentDamageBonus { pieces: 1 }, 0.05),
            change(Property::EquipmentDamageBonus { pieces: 2 }, 0.1),
            change(Property::EquipmentDamageBonus { pieces: 3 }, 0.2),
        ],
    )?;
    let mut aura = vec![apply(EQUIPMENT, TeamAuraRecipients), remove(EQUIPMENT)];
    if b.eidolons >= 4 {
        define(scene, RESIST, vec![change(Property::EffectRes, 0.25)])?;
        aura.push(apply(RESIST, TeamAuraRecipients));
    }
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::MemospriteEnter,
        aura.clone(),
    ));
    aura.push(apply(PASSIVE, SelfUnit));
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::Revive,
        aura.clone(),
    ));
    scene.add_opening(priority::EnterBattle::CharacterBuff, aura);
    Ok(())
}

/// 读取尚可消耗的锋还层数。
fn charge() -> Expr {
    Expr::Variable { key: CHARGE.into() }
}

/// 反击出手时扣一层，终结技收尾时补层，上限为三层。
fn adjust_charge(delta: f64) -> Effect {
    Effect::SetDynamicValue {
        key: CHARGE.into(),
        target: SelfUnit,
        value: Expr::Minimum {
            left: n(3.).into(),
            right: Expr::Add {
                left: charge().into(),
                right: n(delta).into(),
            }
            .into(),
        },
    }
}

/// 完整攻击只结算一次回能。六魂的额外回能与原回能分别结算。
fn recharge(condition: Condition, amount: f64, sixth: bool) -> Effect {
    let gain = |amount| Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    };
    let mut effects = vec![gain(amount)];
    if sixth {
        effects.push(gain(3.));
    }
    Effect::Conditional {
        condition,
        then_effects: effects,
        else_effects: vec![],
    }
}

/// 前台角色遭敌方攻击后请求反击。群攻与多段攻击共用一次请求，攻击者退场时随机补选。
fn listen(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) {
    let counter = Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::EnemyAttackHitFrontCharacter,
                Condition::Compare {
                    left: charge(),
                    comparison: Comparison::Greater,
                    right: n(0.),
                },
            ],
        },
        then_effects: vec![Effect::RequestReactiveFollowUp {
            action: COUNTER.into(),
            prefer_source: true,
        }],
        else_effects: vec![],
    };
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::AttackCompleted,
        vec![
            counter,
            recharge(Condition::EventSourceIsTeammate, 5., b.eidolons >= 6),
            recharge(Condition::EventSourceIsEnemy, 15., b.eidolons >= 6),
        ],
    ));
    scene.add_trigger(Trigger {
        subject: Some(scene.owner().into()),
        ..Trigger::new(
            scene.owner(),
            BattleEvent::HpLost,
            vec![Effect::RestoreEventHp { fraction: 0.001 }],
        )
    });
}

/// 二魂无视防御仅覆盖反击伤害。勘破·灭保留追加攻击分类，同时视为终结技伤害。
fn action(b: &CharacterBuild, key: ActionKey, hits: Vec<Effect>) -> Action {
    let ultimate = key == ULTIMATE;
    let mut effects = vec![];
    if !ultimate {
        effects.push(adjust_charge(-1.));
    }
    if b.eidolons >= 2 {
        effects.push(apply(IGNORE, SelfUnit));
    }
    if ultimate {
        effects.push(Effect::WithAttackTypeAlias {
            original: AttackType::Insert,
            regarded_as: AttackType::Ultimate,
            effects: hits,
        });
    } else {
        effects.extend(hits);
    }
    if b.eidolons >= 2 {
        effects.push(remove(IGNORE));
    }
    effects.push(Effect::AttackFinish);
    if ultimate {
        effects.push(adjust_charge(if b.stars >= 3 { 3. } else { 2. }));
    }
    Action {
        id: key.into(),
        kind: if ultimate {
            ActionKind::Ultimate
        } else {
            ActionKind::FollowUp
        },
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: if ultimate { 120. } else { 0. },
        energy_gain: 0.,
        effects,
    }
}

/// 安装后台专用能量条、自动终结技、反击、装备光环和星魂效果。
/// 云璃开场持有一层锋还，后台没有自然回合。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    _team: &Team,
) -> Result<(), String> {
    let (power, counter, main) = match b.stars {
        1 => (125., 2.4, 6.),
        2 => (200., 3., 7.5),
        3 => (275., 4.32, 10.8),
        4 => (350., 6.72, 16.8),
        _ => return Err("Yunli requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some(power), Some(power), 1.75, 0.05)?;
    scene.set_energy_pool(120., b.initial_energy.unwrap_or(60.))?;
    scene.set_automatic();
    scene.set_inactive_turns();
    scene.set_variable(CHARGE, 1.)?;
    scene.set_insert_ability_priority(COUNTER.name(), InsertAbilityPriority::Attack);
    scene.prefer_common_attack(ULTIMATE, Element::Physical, [0, 20], true);
    let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
    scene.add_team_multiplier(0.08 * f64::from(ranks), 0.);
    passives(scene, b)?;
    listen(scene, b);
    let hits = blast(
        b,
        AttackType::Insert,
        scaled(b, counter),
        scaled(b, counter / 2.),
        [10., 10.],
    );
    let enhanced = cull(
        b,
        scaled(b, main),
        scaled(b, main / 2.),
        scaled(b, counter),
        if b.eidolons >= 1 { 9. } else { 6. },
    );
    scene.set_actions(vec![
        action(b, ULTIMATE, enhanced),
        action(b, COUNTER, hits),
    ]);
    Ok(())
}
