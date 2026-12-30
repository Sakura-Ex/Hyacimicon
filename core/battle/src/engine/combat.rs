//! 命中公式、伤害结算与韧性变化。
mod damage;
mod formula;
mod toughness;
#[cfg(feature = "diagnostics")]
pub(super) use damage::DamageReceipt;

use super::{AttackType, FinalFormulaType, Target};
pub(super) use damage::{
    AppliedHit, AttackEnd, AttackRef, Attacks, Charge, DamageBatch, DamageLife, DamageReport,
    DotTick, DotTrigger, HitSource, IndependentDamage, PendingHit, Receipt,
};

/// 主动持续伤害和普通攻击预览下一击，附伤、周期结算和击破保留当前序号。
#[derive(Clone, Copy)]
pub(super) enum DamagePreview<'a> {
    Attack(AttackType, &'a PendingHit, &'a DamageBatch),
    Additional(AttackType, HitSource),
    Periodic(HitSource),
    Break(DamageSource),
}

// 战斗公式和逐击条件共用效果在选人前绑定的参与者。
pub(super) use super::effects::Participants as DamageSource;

/// 动态段与收尾附伤已经选好单个目标，交给外层批次统一结算。
pub(super) enum DamageSequence<'b> {
    Attack(Target, u8),
    /// 仅本段命中不致死，后续与嵌套命中独立处理。
    Nonlethal(Target),
    Additional {
        target: Target,
        counts_as_hit: bool,
    },
    Dynamic(&'b mut DamageBatch),
    LinkedAdditional(&'b mut DamageBatch),
}

/// 固定暴击只作用于这一击。基础量和纯伤害跳过普通面板与暴击抽取。
#[derive(Clone, Copy)]
pub(super) enum DamageRoll {
    Normal { can_crit: bool },
    Critical(f64),
    Base,
    Pure,
}

impl DamageRoll {
    pub(super) fn formula(formula: FinalFormulaType, can_crit: bool) -> Self {
        match formula {
            FinalFormulaType::Default => Self::Normal { can_crit },
            FinalFormulaType::ByBaseDamage => Self::Base,
            FinalFormulaType::ByPureDamage => Self::Pure,
        }
    }
}

/// 首次伤害在写入破韧标记前计算，后续跳伤读取当前韧性状态。
pub(super) enum BreakPhase {
    Initial,
    Additional,
    Periodic,
    Super(f64),
}

pub(super) use formula::{DamageFormula, DamageResult, HitContext, HitKind, StandardDamage};
