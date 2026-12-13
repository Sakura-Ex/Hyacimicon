//! 命中公式、伤害结算与韧性变化。
mod damage;
mod formula;
mod toughness;

pub(super) use formula::{DamageFormula, DamageResult, HitContext, HitKind, StandardDamage};
