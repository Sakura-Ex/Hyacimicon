use crate::{
    content::prelude::{AttackType, BreakDamage, Effect, Scale, Target},
    elements::{DamageElement, Element},
    expression::Expression as Expr,
};

pub(crate) mod abundance {
    pub(crate) mod bailu;
    pub(crate) mod huohuo;
    pub(crate) mod luocha;
    pub(crate) mod natasha;

    /// 丰饶角色共用的生命治疗成长表。输入一级固定值，返回生命倍率与固定值。
    pub(super) fn healing(level: u8, base: f64) -> (f64, f64) {
        let i = usize::from(level - 1);
        let ratio = [
            1., 1.0625, 1.125, 1.1875, 1.25, 1.3, 1.35, 1.4, 1.45, 1.5, 1.55, 1.6,
        ][i];
        let flat = [
            1., 1.6, 2.05, 2.5, 2.8, 3.1, 3.325, 3.55, 3.775, 4., 4.225, 4.45,
        ][i];
        (base * ratio / 1000., base * flat)
    }
}
pub(crate) mod destruction {
    pub(crate) mod blade;
    pub(crate) mod clara;
    pub(crate) mod firefly;
    pub(crate) mod imbibitor_lunae;
    pub(crate) mod jingliu;
    pub(crate) mod mydei;
    pub(crate) mod phainon;
    pub(crate) mod xueyi;
    pub(crate) mod yunli;
}
pub(crate) mod elation;
pub(crate) mod erudition;
pub(crate) mod hunt;
pub(crate) mod harmony {
    pub(crate) mod hanya;
    pub(crate) mod robin;
    pub(crate) mod sparkle;
    pub(crate) mod sunday;
    pub(crate) mod tribbie;
}
pub(crate) mod support;
pub(crate) mod nihility {
    pub(crate) mod acheron;
    pub(crate) mod blade_sp;
    pub(crate) mod cipher;
    pub(crate) mod dahlia;
    pub(crate) mod hysilens;
    pub(crate) mod jiaoqiu;
    pub(crate) mod kafka;
}
pub(crate) mod preservation {
    pub(crate) mod aventurine;
    pub(crate) mod fu_xuan;
    pub(crate) mod permansor_terrae;
}
pub(crate) mod remembrance;

/// 升到 7 至 10 级时每级计 1.25 步，其余每级计 1 步。
pub(crate) fn skill_growth_steps(level: u8) -> f64 {
    let steps = level - 1;
    f64::from(steps) + 0.25 * f64::from(steps.saturating_sub(5).min(4))
}

/// 构造技能和玩法共用的常量表达式。
pub(crate) fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

pub(crate) fn attack_damage(
    element: Element,
    target: Target,
    attack_type: AttackType,
    ratio: Expr,
) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio,
        flat: n(0.),
        element: DamageElement::Fixed { element },
        attack_type,
        can_crit: true,
        target,
    }
}

fn attack_toughness(
    element: Element,
    target: Target,
    amount: f64,
    break_damage: BreakDamage,
) -> Effect {
    Effect::ElementalToughness {
        amount,
        element,
        ignore_weakness: 0.,
        efficiency: 0.,
        super_break: None,
        break_damage,
        target,
    }
}

/// 单段先结算攻击力伤害，再按传入的击破配置削韧。攻击分组和收尾由技能决定。
pub(crate) fn attack_hit(
    element: Element,
    target: Target,
    attack_type: AttackType,
    ratio: Expr,
    amount: f64,
    break_damage: Option<BreakDamage>,
) -> Vec<Effect> {
    let mut effects = vec![attack_damage(element, target, attack_type, ratio)];
    if let Some(break_damage) = break_damage {
        effects.push(attack_toughness(element, target, amount, break_damage));
    }
    effects
}

/// 读取当前施放者的动态变量。
pub(crate) fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}

/// 计算表达式并将结果写入本人变量。
pub(crate) fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}
