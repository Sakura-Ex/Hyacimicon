//! 风堇（1409）本体及货币战争前台共用技能。
//! 依据 4.8.0 1d1c113d0 的 AvatarSkillConfig、AvatarRankConfig、
//! Avatar_Hyacine_00_Ability 与 ComplexSkillAI。
mod generated_ai;
mod ica;
mod passives;

pub(crate) use ica::{ica_skill, install_ica, IcaTalent};
pub(crate) use passives::eidolons;

use crate::{
    content::characters::n,
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

use Target::{
    AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, EventTarget, MemospriteOwner,
    OwnedMemosprite, SelfUnit,
};

pub(crate) const HYACINE_BASIC: ActionKey = ActionKey::new("hyacine.basic");
pub(crate) const HYACINE_SKILL: ActionKey = ActionKey::new("hyacine.skill");
pub(crate) const HYACINE_ULTIMATE: ActionKey = ActionKey::new("hyacine.ultimate");
pub(crate) const ICA_SKILL: ActionKey = ActionKey::new("ica.skill");
/// 风堇持有本场累计治疗量，重召小伊卡时保留。
pub(crate) const HEALING: VariableKey = VariableKey::new(0, "hyacine.healing");

const SUNNY: ModifierKey = ModifierKey::new("hyacine.sunny");
const ICA: ModifierKey = ModifierKey::new("hyacine.ica");

/// 将表达式按技能倍率缩放。
fn mul(left: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(factor).into(),
    }
}

/// 合并比例项与固定项。
fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

/// 在事件结算时判断条件。
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

/// 检查目标身上的指定状态。
fn has(id: ModifierKey, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}

/// 为目标施加一层状态。
fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

/// 移除当前来源施加的状态。
fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}

/// 逐个处理可选友方，保留各自的治疗事件。
fn each(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        effects,
    }
}

/// 按失血者的阵位过滤事件，伤害来源可以是敌人。
fn on_ally_loss(row: Option<BattleRow>, effect: Effect) -> Effect {
    match row {
        Some(row) => when(Condition::EventTargetOnRow { row }, vec![effect]),
        None => effect,
    }
}

/// 对小伊卡以外的友方逐个结算。
fn others(effects: Vec<Effect>) -> Effect {
    each(vec![when(
        Condition::Not {
            condition: has(ICA, ContextTarget).into(),
        },
        effects,
    )])
}

/// 构造数值固定的属性变动。
fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

/// 按来源登记状态，同源单层刷新，多层累加。
fn status(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    max_stacks: u32,
    lifetime: Option<Lifetime>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                max_stacks,
                lifetime,
                stack_mode: if max_stacks > 1 {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
            },
            None,
        )
        .map_err(|id| format!("conflicting Hyacine modifier {id}"))
}

/// 以风堇为监听者登记事件。
fn listen(
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    subject: Option<UnitId>,
    effects: Vec<Effect>,
) {
    scene.add_trigger(listener(scene.owner(), event, subject, effects));
}

/// 构造风堇或小伊卡的监听，可限定触发事件的单位。
fn listener(
    owner: UnitId,
    event: BattleEvent,
    subject: Option<UnitId>,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        subject: subject.map(Into::into),
        ..Trigger::new(owner, event, effects)
    }
}

/// 普攻按生命上限、忆灵技按累计治疗量造成风伤，两者共用削韧规则。
fn hit(input: &CharacterBuild, target: Target, ratio: f64, flat: Expr) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat,
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    }];

    if let Some(break_damage) = input.break_damage {
        effects.push(Effect::ElementalToughness {
            amount: 10.,
            element: Element::Wind,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

/// 按施放者的生命上限和固定值治疗。
fn heal(target: Target, ratio: f64, flat: f64) -> Effect {
    Effect::Heal {
        scale: Scale::MaxHp,
        ratio,
        flat,
        target,
    }
}

/// 战技和终结技先召唤并分组治疗，终结技随后进入雨过天晴。
fn cast(input: &CharacterBuild, id: UnitId, ultimate: bool) -> Action {
    let level = if ultimate {
        input.levels.ultimate + 2 * u8::from(input.eidolons >= 3)
    } else {
        input.levels.skill + 2 * u8::from(input.eidolons >= 5)
    };

    let index = usize::from(level - 1);
    // 4.8 AvatarSkillConfig 140902、140903，逐级核对 1–12 级。
    // 战技 2–9 级为 4.5%/5%/5.5%/6%/6.4%/6.8%/7.2%/7.6%。
    // 对应固定值为 64/82/100/112/124/133/142/151。
    // 战技对小伊卡乘 1.25，终结技对普通目标乘 1.25、对小伊卡乘 1.5。
    let ratio = [40., 45., 50., 55., 60., 64., 68., 72., 76., 80., 84., 88.][index] / 1000.;
    let flat = [
        40., 64., 82., 100., 112., 124., 133., 142., 151., 160., 169., 178.,
    ][index];

    let (team, ica) = if ultimate { (1.25, 1.5) } else { (1., 1.25) };

    let mut effects = vec![Effect::SummonMemosprite { id }];

    if input.traces.b2 {
        effects.push(Effect::Dispel {
            kind: StatusKind::Debuff,
            count: Some(1),
            target: AllAllies,
        });
    }

    effects.push(others(vec![heal(ContextTarget, ratio * team, flat * team)]));

    effects.push(heal(OwnedMemosprite, ratio * ica, flat * ica));

    if ultimate {
        effects.push(apply(SUNNY, AllAllies));
    }

    Action {
        id: if ultimate {
            HYACINE_ULTIMATE
        } else {
            HYACINE_SKILL
        }
        .into(),
        kind: if ultimate {
            ActionKind::Ultimate
        } else {
            ActionKind::Skill
        },
        sp_cost: if ultimate { 0 } else { 1 },
        sp_gain: 0,
        energy_cost: if ultimate { 140. } else { 0. },
        energy_gain: if ultimate { 5. } else { 30. },
        effects,
    }
}

/// 安装本体或 S2 前台的技能、行迹、星魂及小伊卡的出入场效果。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let e3 = u8::from(input.eidolons >= 3);

    let basic = Action {
        id: HYACINE_BASIC.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 1,
        energy_cost: 0.,
        energy_gain: 20.,
        effects: hit(
            input,
            AbilityTarget,
            0.05 * f64::from(4 + input.levels.basic + e3),
            n(0.),
        ),
    };

    // 普攻按普通单攻与弱点击破评分，BaseWeight 对所有候选相同。
    generated_ai::install(scene, HYACINE_BASIC, HYACINE_SKILL, Element::Wind);
    scene.auto_heal(
        HYACINE_SKILL,
        AutoHeal::SummonOrCleanse {
            attack: HYACINE_BASIC.into(),
        },
    );
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    let id = scene.next_memosprite_id();
    scene.set_actions(vec![cast(input, id, false), basic, cast(input, id, true)]);

    let ratio = 0.02 * f64::from(4 + input.levels.memosprite_skill + e3);

    install_ica(scene, id, ica_skill(input, ratio), ica::talent(input))?;
    passives::traces(scene, input)?;
    if input.eidolons >= 2 {
        scene.prepare_ally_speeds();
    }
    eidolons(scene, input, has(SUNNY, SelfUnit), None, others)?;

    let level = usize::from(input.levels.ultimate + 2 * e3 - 1);

    // 140903 ParamList[2..=3]。晴天生命上限有独立成长曲线。
    // 7–9 级分别为 24.375%+498.75、26.25%+532.5、28.125%+566.25。
    let hp = [
        0.15, 0.165, 0.18, 0.195, 0.21, 0.225, 0.24375, 0.2625, 0.28125, 0.3, 0.315, 0.33,
    ][level];

    let flat = [
        150., 240., 307.5, 375., 420., 465., 498.75, 532.5, 566.25, 600., 633.75, 667.5,
    ][level];

    status(
        scene,
        SUNNY,
        vec![
            change(
                Property::MaxHpRatio,
                hp + if input.eidolons >= 1 { 0.5 } else { 0. },
            ),
            change(Property::MaxHpFlat, flat),
        ],
        1,
        Some(Lifetime {
            event: BattleEvent::TurnStart,
            unit: TickUnit::Source,
            ticks: 3,
        }),
    )?;

    let energy = |amount| Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    };

    // 入场回能只随新实例触发。存活时重复召唤沿用已有小伊卡。
    listen(
        scene,
        BattleEvent::MemospriteEnter,
        Some(id),
        vec![energy(15.)],
    );

    // 首次召唤的额外回能由主人持有一次性监听，重召后仍保留使用记录。
    scene.add_trigger(Trigger {
        uses: 1,
        ..listener(
            input.owner,
            BattleEvent::MemospriteEnter,
            Some(id),
            vec![energy(30.)],
        )
    });

    listen(
        scene,
        BattleEvent::MemospriteExit,
        Some(id),
        vec![Effect::Advance {
            fraction: 0.3,
            target: SelfUnit,
        }],
    );

    Ok(())
}
