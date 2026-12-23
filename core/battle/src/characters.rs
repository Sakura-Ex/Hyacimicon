use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    model::{AttackType, BreakDamage, Effect, Scale, Target},
};

pub(crate) mod abundance {
    pub(crate) mod huohuo;
    pub(crate) mod luocha;
}
pub(crate) mod destruction {
    pub(crate) mod blade;
    pub(crate) mod clara;
    pub(crate) mod imbibitor_lunae;
    pub(crate) mod jingliu;
    pub(crate) mod phainon;
    pub(crate) mod xueyi;
}
pub(crate) mod elation;
pub(crate) mod erudition;
pub(crate) mod hunt;
pub(crate) mod harmony {
    pub(crate) mod hanya;
    pub(crate) mod tribbie;
}
pub(crate) mod nihility {
    pub(crate) mod acheron;
    pub(crate) mod blade_sp;
    pub(crate) mod jiaoqiu;
    pub(crate) mod kafka;
}
pub(crate) mod preservation {
    pub(crate) mod aventurine;
    pub(crate) mod fu_xuan;
}
pub(crate) mod remembrance {
    pub(crate) mod aglaea;
    pub(crate) mod cyrene;
    pub(crate) mod hyacine;
}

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
