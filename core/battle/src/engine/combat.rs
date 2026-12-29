//! 命中公式、伤害结算与韧性变化。
mod damage;
mod formula;
mod toughness;

use super::{AttackType, FinalFormulaType, Target};
pub(super) use damage::{DamageBatch, DamageLife, DamageOrigin, DotTick, DotTrigger};

/// 主动持续伤害和普通攻击预览下一击，附伤、周期结算和击破保留当前序号。
#[derive(Clone, Copy)]
pub(super) enum DamagePreview {
    Attack(AttackType),
    Additional(AttackType),
    Periodic,
    Break,
}

/// 只复查任务明确绑定的存活单位。普通伤害保留原有的亡语、反伤等出手资格。
#[derive(Clone, Copy)]
pub(super) enum LiveBinding {
    Implicit,
    Panel,
    Both,
}

/// 攻击者决定命中、来源标记和随机流。借用面板时单独指定属性与装备的持有者。
#[derive(Clone, Copy)]
pub(super) struct DamageSource {
    pub(super) actor: super::UnitId,
    pub(super) panel: super::UnitId,
    pub(super) binding: LiveBinding,
}

impl DamageSource {
    pub(super) fn available<F: DamageFormula>(self, state: &super::State<'_, F>) -> bool {
        match self.binding {
            LiveBinding::Implicit => true,
            LiveBinding::Panel => state.units[self.panel].alive(),
            LiveBinding::Both => state.units[self.actor].alive() && state.units[self.panel].alive(),
        }
    }
}

impl From<super::UnitId> for DamageSource {
    fn from(actor: super::UnitId) -> Self {
        Self {
            actor,
            panel: actor,
            binding: LiveBinding::Implicit,
        }
    }
}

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
