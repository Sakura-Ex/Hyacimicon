//! 遐蝶后台形态（140702）。依据 4.8.0 TurnBasedGameData@1d1c113d0 的
//! GridFightRoleStar、GridFightBackBESkillConfig、GridFightBackRoleRank 和
//! BattleEvent_GridFight_S2_Castorice_00_Ability。新蕊由后台事件持有，跨波次保留。
mod dragon;
mod talent;

use super::storm;
use crate::{
    content::characters::{n, remembrance::castorice::NEWBUD, set, var},
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{ContextTarget, MemospriteOwner, OwnedMemosprite, SelfUnit};

const SKILL: ActionKey = ActionKey::new("castorice.skill");
const WINGS: ActionKey = ActionKey::new("castorice.dragon.wings");
const USED: VariableKey = VariableKey::new(1, "castorice/protection_used");
const MEMBERS: VariableKey = VariableKey::new(2, "castorice/members");
const RATIO: VariableKey = VariableKey::new(3, "castorice/ratio");
const QUEUED: VariableKey = VariableKey::new(4, "castorice/queued");
const CYCLING: VariableKey = VariableKey::new(5, "castorice/cycling");
const REFILL: VariableKey = VariableKey::new(6, "castorice/refill");
const MAX: f64 = 120_000.;
const BONUS: ModifierKey = ModifierKey::new("castorice.back.damage");
const PEN: ModifierKey = ModifierKey::new("castorice.back.penetration");
const HEAL: ModifierKey = ModifierKey::new("castorice.back.healing");
const VULNERABLE: ModifierKey = ModifierKey::new("castorice.back.vulnerability");

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn mul(left: Expr, right: Expr) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: right.into(),
    }
}

fn compare(left: Expr, comparison: Comparison, right: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(right),
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
    }
}

/// 后台间接效果覆盖前排角色及其在场忆灵，包含暂时不可选者。
fn front(effect: Effect) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::RowIncludingUnselectable(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![effect],
    }
}

/// 战技按本人生命上限结算，晦翼传入已乘主人生命上限的基础伤害。
fn hit(b: &CharacterBuild, target: Target, base: Expr, toughness: f64, wings: bool) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: if wings { n(0.) } else { base.clone() },
        flat: if wings { base } else { n(0.) },
        element: DamageElement::Fixed {
            element: Element::Quantum,
        },
        // 晦翼的 AttackType 是 Servant，排队出手不令单段伤害获得追加攻击增幅。
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage {
        effects.push(Effect::ElementalToughness {
            amount: toughness,
            element: Element::Quantum,
            ignore_weakness: if wings && b.eidolons >= 6 { 1. } else { 0. },
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

/// 二魂补充量在下一次战技开始时一次性结算，随后逐人扣除当前生命并发动扩散攻击。
fn skill(b: &CharacterBuild, i: usize, dragon: &str) -> Action {
    let mut effects = vec![];
    if b.eidolons >= 2 {
        effects.push(when(
            compare(var(REFILL.name()), Comparison::Equal, 1.),
            vec![
                set(REFILL.name(), n(0.)),
                talent::gain(n(MAX * 0.3), dragon),
            ],
        ));
    }
    effects.push(front(Effect::ConsumeHp {
        cost: HpCost::Current { ratio: 0.15 },
        minimum_hp: 1.,
        target: ContextTarget,
    }));
    effects.extend(hit(
        b,
        Target::AbilityTarget,
        n([0.8, 1., 1.44][i]),
        20.,
        false,
    ));
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(b, ContextTarget, n([0.48, 0.6, 0.864][i]), 10., false),
    });
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

/// 安装一至三星后台遐蝶及常驻死龙。三、五魂分别增幅本人及死龙的伤害。
/// 后台禁用普通能量，死龙按新蕊余额出手。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let strength = [150., 210., 270.][i];
    scene.set_panel_base(Some(strength), Some(strength), 0.25, 0.)?;
    scene.set_automatic();
    scene.disable_energy();
    scene.scale_speed([1.6, 2., 2.4][i]);
    let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
    scene.add_team_multiplier(0.08 * f64::from(ranks), 0.);
    for key in [NEWBUD, USED, MEMBERS, RATIO, QUEUED, CYCLING, REFILL] {
        scene.set_variable(key, 0.)?;
    }
    let id = format!("{}/dragon", scene.owner());
    scene.set_actions(vec![skill(b, i, &id)]);
    // 后台战技按单攻、弱点击破、邻位分别计 10%、20%、70%，再给当前生命最低者加分。
    scene.prefer_weighted_blast_with_lowest_hp(SKILL, Element::Quantum, [10, 20, 70]);
    let step = storm::install(scene, b)?;
    talent::install(scene, b, i, &id)?;
    dragon::install(scene, b, i, &id, step)
}
