//! 4.7 dfdfe3337 AvatarSkillConfig、AvatarServantSkillConfig、AvatarRankConfig。
//! Avatar_Hyacine_00_Ability 与 Servant_HyacineServant_00_Ability 决定结算顺序。
mod ica;
mod passives;

pub(crate) use ica::{ica_skill, install_ica, Back};
pub(crate) use passives::eidolons;

use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

use Target::{
    AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, EventTarget, MemospriteOwner,
    OwnedMemosprite, SelfUnit,
};

pub(crate) const HYACINE_BASIC: &str = "hyacine.basic";
pub(crate) const HYACINE_SKILL: &str = "hyacine.skill";
pub(crate) const HYACINE_ULTIMATE: &str = "hyacine.ultimate";
pub(crate) const ICA_SKILL: &str = "ica.skill";
pub(crate) const HEALING: &str = "hyacine.healing";

const SUNNY: &str = "hyacine.sunny";
const ICA: &str = "hyacine.ica";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn mul(left: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(factor).into(),
    }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}

fn apply(id: &str, target: Target) -> Effect {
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

fn each(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        effects,
    }
}

fn front(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Row(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

// 4.7 后台风堇的失血监听排除后台战斗事件，保留前台忆灵。
// AllyHpLost 的事件来源可能是敌人，阵位应读取失血目标。
fn on_ally_loss(back: bool, effect: Effect) -> Effect {
    if back {
        when(
            Condition::EventTargetOnRow {
                row: BattleRow::Front,
            },
            vec![effect],
        )
    } else {
        effect
    }
}

fn others(effects: Vec<Effect>) -> Effect {
    each(vec![when(
        Condition::Not {
            condition: has(ICA, ContextTarget).into(),
        },
        effects,
    )])
}

fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn status(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<PropertyChange>,
    max_stacks: u32,
    lifetime: Option<Lifetime>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
            ModifierDefinition {
                properties,
                max_stacks,
                lifetime,
                burn_ratio: None,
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

fn listen(
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    subject: Option<&str>,
    effects: Vec<Effect>,
) {
    scene.add_trigger(listener(scene.owner(), event, subject, effects));
}

fn listener(
    owner: &str,
    event: BattleEvent,
    subject: Option<&str>,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects,
    }
}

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

fn heal(target: Target, ratio: f64, flat: f64) -> Effect {
    Effect::Heal {
        scale: Scale::MaxHp,
        ratio,
        flat,
        target,
    }
}

// 战技和终结技共用成长曲线，按战技普通目标的千分比和固定值换算。
fn cast(input: &CharacterBuild, ultimate: bool) -> Action {
    let level = if ultimate {
        input.levels.ultimate + 2 * u8::from(input.eidolons >= 3)
    } else {
        input.levels.skill + 2 * u8::from(input.eidolons >= 5)
    };

    let index = usize::from(level - 1);
    // 4.7 AvatarSkillConfig 140902、140903，逐级核对 1–12 级。
    // 战技 2–9 级为 4.5%/5%/5.5%/6%/6.4%/6.8%/7.2%/7.6%。
    // 对应固定值为 64/82/100/112/124/133/142/151。
    // 战技对小伊卡乘 1.25，终结技对普通目标乘 1.25、对小伊卡乘 1.5。
    let ratio = [40., 45., 50., 55., 60., 64., 68., 72., 76., 80., 84., 88.][index] / 1000.;
    let flat = [
        40., 64., 82., 100., 112., 124., 133., 142., 151., 160., 169., 178.,
    ][index];

    let (team, ica) = if ultimate { (1.25, 1.5) } else { (1., 1.25) };

    let mut effects = vec![Effect::SummonMemosprite {
        id: format!("{}/ica", input.owner),
    }];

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

pub(crate) fn install_front(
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

    scene.set_actions(vec![cast(input, false), basic, cast(input, true)]);

    let ratio = 0.02 * f64::from(4 + input.levels.memosprite_skill + e3);
    let clear = if input.eidolons >= 6 { 0.12 } else { 0.5 };

    install_ica(scene, input, ica_skill(input, ratio, clear), None)?;
    passives::traces(scene, input)?;
    eidolons(scene, input, false)?;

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

    let id = format!("{}/ica", input.owner);

    let energy = |amount| Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    };

    // 入场回能只随新实例触发。存活时重复召唤沿用已有小伊卡。
    listen(
        scene,
        BattleEvent::MemospriteEnter,
        Some(&id),
        vec![energy(15.)],
    );

    // 首次召唤的额外回能由主人持有一次性监听，重召后仍保留使用记录。
    scene.add_trigger(Trigger {
        owner: input.owner.clone(),
        event: BattleEvent::MemospriteEnter,
        subject: Some(id.clone()),
        action: None,
        uses: 1,
        duration: 0,
        expires_on: None,
        effects: vec![energy(30.)],
    });

    listen(
        scene,
        BattleEvent::MemospriteExit,
        Some(&id),
        vec![Effect::Advance {
            fraction: 0.3,
            target: SelfUnit,
        }],
    );

    Ok(())
}
