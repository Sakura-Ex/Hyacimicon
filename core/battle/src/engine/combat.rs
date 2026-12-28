//! 命中公式、伤害结算与韧性变化。
mod damage;
mod formula;
mod toughness;

pub(super) use damage::{DamageBase, DamageBatch, DamageLife};

/// 攻击者决定命中、来源标记和随机流。借用面板时单独指定属性与装备的持有者。
#[derive(Clone, Copy)]
pub(super) struct DamageSource {
    pub(super) actor: super::UnitId,
    pub(super) panel: super::UnitId,
}

impl From<super::UnitId> for DamageSource {
    fn from(actor: super::UnitId) -> Self {
        Self {
            actor,
            panel: actor,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum DamageSequence {
    Attack(u8),
    Additional { counts_as_hit: bool },
}

/// 首次伤害在写入破韧标记前计算，后续跳伤读取当前韧性状态。
pub(super) enum BreakPhase {
    Initial,
    Additional,
    Periodic,
    Super(f64),
}

pub(super) use formula::{DamageFormula, DamageResult, HitContext, HitKind, StandardDamage};
