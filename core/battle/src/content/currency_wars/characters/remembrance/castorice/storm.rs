//! 死龙风暴潮。4.8.0 1d1c113d0，GridFightTraitLayer 200602、
//! GridFightFrontSkill 与 GridFightBackBESkillConfig 的 1407029901 至 1407029903。
use crate::{
    content::characters::{n, set, var},
    content::prelude::*,
    expression::Expression as Expr,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

const STORM: VariableKey = VariableKey::new(20, "castorice/storm");
const VITALITY: ModifierKey = ModifierKey::new("castorice.summon_hp");

/// 登记召唤羁绊，返回当前站位和星级下每层龙力给晦翼增加的倍率。
/// 前后台脚本均先叠层再读取层数。龙力保存在主人身上，退场和换波保留。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<f64, String> {
    let tier = scene
        .trait_status()
        .iter()
        .find(|t| t.id == Some(200602))
        .map_or(0, |t| t.active_threshold);
    let (strength, power) = match tier {
        0 => return Ok(0.),
        2 => (0.2, 1.),
        4 => (0.4, 2.),
        6 => (0.8, 3.),
        8 => (1.8, 4.),
        _ => return Err(format!("invalid summon threshold {tier}")),
    };
    let rate = match scene.row() {
        BattleRow::Front => [0.02, 0.04, 0.08],
        BattleRow::Back => [0.04, 0.08, 0.16],
    };
    scene.add_front_strength(strength);
    scene.add_back_strength(strength);
    scene
        .register_modifier(
            VITALITY.name(),
            ModifierDefinition {
                properties: vec![PropertyChange {
                    property: Property::MaxHpRatio,
                    value: n(0.2),
                }],
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
            },
            None,
        )
        .map_err(|id| format!("conflicting Castorice modifier {id}"))?;
    let hp = vec![Effect::AddModifier {
        id: VITALITY.into(),
        target: Target::SelfUnit,
        stacks: n(1.),
    }];
    scene.add_opening(priority::EnterBattle::CharacterBuff, hp.clone());
    scene.add_trigger(Trigger {
        subject: Some(b.owner.clone()),
        ..Trigger::new("", BattleEvent::Revive, hp)
    });
    scene.set_variable(STORM, 0.)?;
    let next = Expr::Add {
        left: var(STORM.name()).into(),
        right: n(1.).into(),
    };
    scene.add_trigger(Trigger {
        subject: Some(format!("{}/dragon", b.owner)),
        ..Trigger::new(
            "",
            BattleEvent::MemospriteEnter,
            vec![set(STORM.name(), next)],
        )
    });
    Ok(rate[usize::from(b.stars - 1)] * power)
}

/// 从当前死龙读取主人的龙力。每段先加上龙力倍率，再结算其他伤害修正。
pub(crate) fn wings(base: f64, per_stack: f64) -> Expr {
    if per_stack == 0. {
        return n(base);
    }
    let stacks = Expr::TargetVariable {
        target: Target::MemospriteOwner,
        key: STORM.into(),
        default: 0.,
    };
    Expr::Add {
        left: n(base).into(),
        right: Expr::Multiply {
            left: stacks.into(),
            right: n(per_stack).into(),
        }
        .into(),
    }
}
