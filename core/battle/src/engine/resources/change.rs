//! 一次结算保留写入前后的原值。事件、追踪和后续奖励读取同一笔结果。
//!
//! 增减按有符号点数请求，赋值按目标余额请求。先按缺口计算的治疗、按完整费用
//! 支付的动作和先写余额再量差的回能各自保留原来的浮点运算顺序。
//! 建场、表达式与各资源入口校验原始输入。有限数相加超过浮点范围时，仍按上限结算。

use super::{ResourceOrigin, ShieldMode};

/// 决定如何记账和通知。归还沿用赋值的限幅，已经结算的奖励和变量事件跳过。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) enum ChangeReason {
    Energy(ResourceOrigin),
    /// 只有专属资源的单位可按请求转换普通能量，上溢和下溢均为零。
    ConversionOnly(ResourceOrigin),
    SkillPoints(ResourceOrigin),
    /// 含储备的恢复与补回先检查本次缺口，拒绝已有余额超过上限的输入。
    Recovery,
    /// 溢出的战技点转入独立储备，储备上限按本次效果给定。
    Reserve,
    Payment,
    Capacity,
    Ultimate,
    Assign,
    Restore,
    Healing,
    Supply,
    SetHp,
    Rescue,
    HpCost,
    OpeningLoss,
    Shield(ShieldMode),
    Absorb,
}

/// 余额沿用所属领域的类型。战技点余额为 u8，表达式请求和溢出量可超过 u8。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::engine) struct ValueChange<T = f64> {
    pub(in crate::engine) before: T,
    pub(in crate::engine) after: T,
    /// 增减保留有符号请求，赋值保留目标值，不从两个余额反算。
    pub(in crate::engine) requested: f64,
    /// 本次记账的有符号增减。治疗按实收量，扣费按实付量，其余按余额差。
    pub(in crate::engine) actual: f64,
    /// 因上限未能计入的正值。
    pub(in crate::engine) overflow: f64,
    /// 因下限未能扣除的点数或赋值低于下限的差额，取正值。
    pub(in crate::engine) underflow: f64,
    pub(in crate::engine) reason: ChangeReason,
}

impl ValueChange {
    /// 默认按最终余额差记账。按实收、实付记账的路径在构造时给出实际量。
    fn measured(before: f64, requested: f64, after: f64, reason: ChangeReason) -> Self {
        Self {
            before,
            after,
            requested,
            actual: after - before,
            overflow: 0.,
            underflow: 0.,
            reason,
        }
    }

    /// 先加再截断。按原始缺口计算溢出，避免累加舍入或中间和超过 f64 上限。
    pub(in crate::engine) fn delta(
        before: f64,
        requested: f64,
        maximum: f64,
        reason: ChangeReason,
    ) -> Self {
        let after = (before + requested).clamp(0., maximum);
        Self {
            overflow: (requested - (maximum - before)).max(0.),
            underflow: (-requested - before).max(0.),
            ..Self::measured(before, requested, after, reason)
        }
    }

    /// 专属资源只接收普通能量请求，交给监听器决定转换方式。
    pub(super) fn conversion_only(before: f64, requested: f64, origin: ResourceOrigin) -> Self {
        Self::measured(
            before,
            requested,
            before,
            ChangeReason::ConversionOnly(origin),
        )
    }

    /// 用目标值直接赋值，避免极大余额被小值替换时丢失精度。普通变量允许负数。
    /// 保命和保留较强盾允许旧值超过新上限，此时保留旧值。
    pub(in crate::engine) fn assign(
        before: f64,
        requested: f64,
        maximum: Option<f64>,
        reason: ChangeReason,
    ) -> Self {
        let Some(maximum) = maximum else {
            return Self::measured(before, requested, requested, reason);
        };
        let (after, underflow) = match reason {
            ChangeReason::Rescue | ChangeReason::Shield(ShieldMode::KeepStronger) => {
                // 原值可能高于新上限，先封顶，再记下保留原值补回的差额。
                let capped = requested.min(maximum);
                let after = capped.max(before);
                (after, after - capped)
            }
            // 生命、整层替换和上限回落的输入已有非负约束。
            ChangeReason::SetHp
            | ChangeReason::Capacity
            | ChangeReason::Shield(ShieldMode::Replace) => (requested.min(maximum), 0.),
            _ => (requested.clamp(0., maximum), (-requested).max(0.)),
        };
        Self {
            overflow: (requested - maximum).max(0.),
            underflow,
            ..Self::measured(before, requested, after, reason)
        }
    }

    /// 先取缺口再累加。小额治疗和补给即使未改变浮点余额也计入实收，叠盾按余额差通知。
    pub(in crate::engine) fn replenish(
        before: f64,
        requested: f64,
        maximum: f64,
        reason: ChangeReason,
    ) -> Self {
        let accepted = requested.min((maximum - before).max(0.));
        let after = before + accepted;
        let mut change = Self::measured(before, requested, after, reason);
        change.overflow = requested - accepted;
        if matches!(reason, ChangeReason::Healing | ChangeReason::Supply) {
            change.actual = accepted;
        }
        change
    }

    /// 主动耗血先扣再保底。保留值高于现有生命时，最多保留当前值。
    pub(in crate::engine) fn hp_cost(before: f64, cost: f64, minimum: f64) -> Self {
        let after = (before - cost).max(minimum).min(before);
        Self {
            underflow: (cost - (before - minimum).max(0.)).max(0.),
            ..Self::measured(before, -cost, after, ChangeReason::HpCost)
        }
    }

    /// 盾层与开场损血先按可支付余额确定实扣量，余量可交给下一层。
    pub(in crate::engine) fn debit(before: f64, cost: f64, reason: ChangeReason) -> Self {
        let paid = cost.min(before);
        Self {
            actual: -paid,
            underflow: cost - paid,
            ..Self::measured(before, -cost, before - paid, reason)
        }
    }

    /// 动作已经通过支付检查。直接扣除费用，保留回调应收到的完整点数。
    pub(in crate::engine) fn payment(before: f64, cost: f64) -> Self {
        Self {
            actual: -cost,
            ..Self::measured(before, -cost, before - cost, ChangeReason::Payment)
        }
    }
}

impl ValueChange<u8> {
    /// 动作费用只扣除确认的整数点数。入场余额可暂时超过上限，付款保留剩余量。
    pub(in crate::engine) fn point_payment(before: u8, cost: u8) -> Result<Self, String> {
        let after = before
            .checked_sub(cost)
            .ok_or("insufficient skill points")?;
        let paid = -f64::from(cost);
        Ok(Self {
            before,
            after,
            requested: paid,
            actual: paid,
            overflow: 0.,
            underflow: 0.,
            reason: ChangeReason::Payment,
        })
    }

    /// 余额由上限保证可表示，请求保留表达式提供的完整整数。
    pub(in crate::engine) fn points(
        before: u8,
        requested: f64,
        maximum: u8,
        reason: ChangeReason,
    ) -> Result<Self, String> {
        if !requested.is_finite() || requested.fract() != 0. {
            return Err("skill point change must be an integer".into());
        }
        if reason == ChangeReason::Recovery && before > maximum {
            return Err("skill points exceed maximum".into());
        }
        let result = ValueChange::delta(f64::from(before), requested, f64::from(maximum), reason);
        Ok(Self {
            before,
            after: result.after as u8,
            requested,
            actual: result.actual,
            overflow: result.overflow,
            underflow: result.underflow,
            reason,
        })
    }
}
