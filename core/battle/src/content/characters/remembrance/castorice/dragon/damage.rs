//! 死龙每次命中都按当前目标的生命比例判定一魂，弹射可在同一目标上跨过阈值。
use super::*;
use crate::elements::DamageElement;

/// 动态读取生命上限，让主人临时生命加成同时影响死龙攻击和退场治疗。
pub(super) fn maximum(target: Target) -> Expr {
    Expr::TargetHealth {
        target,
        field: TargetHealthField::MaxHp,
    }
}

/// 伤害来源保留为死龙。主人生命上限仅参与基础伤害计算，六魂允许全额跨弱点削韧。
fn hit(b: &CharacterBuild, rate: Expr, stance: f64) -> Vec<Effect> {
    let damage = |factor| Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(0.),
        flat: mul(maximum(MemospriteOwner), mul(rate.clone(), n(factor))),
        element: DamageElement::Fixed {
            element: Element::Quantum,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target: ContextTarget,
    };
    let mut effects = vec![if b.eidolons >= 1 {
        rank_one(damage)
    } else {
        damage(1.)
    }];
    if let Some(break_damage) = b.break_damage {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Element::Quantum,
            ignore_weakness: if b.eidolons >= 6 { 1. } else { 0. },
            efficiency: 0.,
            super_break: None,
            break_damage,
            target: ContextTarget,
        });
    }
    effects
}

/// 龙爪、吐息和连携均对全体敌人分别结算。
pub(super) fn area(b: &CharacterBuild, rate: Expr) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: hit(b, rate, 10.),
    }
}

/// 龙力与昔涟祝福加到晦翼每一段的生命倍率上，再结算一魂。
pub(super) fn wings(b: &CharacterBuild, talent: f64, power: f64) -> Effect {
    let rate = add(
        storm::wings(0.2 * talent, power),
        blessing::bonus(MemospriteOwner),
    );
    Effect::DynamicBounce {
        hits: n(if b.eidolons >= 6 { 9. } else { 6. }),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit(b, rate, 5.),
    }
}
