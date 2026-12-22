use crate::{
    expression::Expression as Expr,
    model::{Effect, Target},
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

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}

fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}
