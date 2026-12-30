//! 一次结算保留写入前后的原值。事件、追踪和后续奖励读取同一笔结果。
//!
//! 增减按有符号点数请求，赋值按目标余额请求。达到缺口时直接采用已知的端点，
//! 避免由差值反算余额。小额治疗按实收量、动作按完整费用、普通回能按余额差记账。

use super::{Range, Request, ResourceOrigin, ShieldMode};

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
    FormClock,
    Healing,
    Supply,
    SetHp,
    Rescue,
    HpCost,
    Damage,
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
    /// 分批存储的笑点和好活按写入后的合计记账，先于所有收支通知。
    pub(in crate::engine) fn capture(mut self, after: f64) -> Result<Self, String> {
        self.after = super::finite(after, "resource balance")?;
        self.actual = super::finite(after - self.before, "resource change")?;
        Ok(self)
    }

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

    /// 按原始缺口计算溢出。补满时即使相加会舍入或溢出，仍精确写入上限。
    pub(in crate::engine) fn delta(
        before: f64,
        requested: f64,
        maximum: f64,
        reason: ChangeReason,
    ) -> Self {
        Self::bounded(before, Request::Delta(requested), 0., maximum, reason)
    }

    /// 整数余额的两端都能逐点表示，跨零距离却可能大于 2^53。先用宽整数确定落点和缺口。
    pub(super) fn bounded_integer(
        before: f64,
        request: Request,
        minimum: f64,
        maximum: f64,
        reason: ChangeReason,
    ) -> Self {
        let requested = request.value();
        // 给加减端点留出空间。更大的请求必定越界，端点差已小于请求的浮点间距。
        if requested.abs() >= i128::MAX as f64 / 2. {
            return Self::bounded(before, request, minimum, maximum, reason);
        }
        let desired = match request {
            Request::Delta(n) => before as i128 + n as i128,
            Request::Set(n) => n as i128,
        };
        let after = desired.clamp(minimum as i128, maximum as i128);
        Self {
            overflow: (desired - after).max(0) as f64,
            underflow: (after - desired).max(0) as f64,
            ..Self::measured(before, requested, after as f64, reason)
        }
    }

    /// 赋值按端点直接裁剪。增减先比较与端点的距离，保留原请求和未入账的部分。
    pub(super) fn bounded(
        before: f64,
        request: Request,
        minimum: f64,
        maximum: f64,
        reason: ChangeReason,
    ) -> Self {
        let requested = request.value();
        let (lower, upper) = match request {
            Request::Set(_) => (minimum, maximum),
            Request::Delta(_) => (minimum - before, maximum - before),
        };
        let after = match request {
            Request::Set(value) => value.clamp(minimum, maximum),
            Request::Delta(n) if n > 0. && n >= upper => maximum,
            Request::Delta(n) if n < 0. && n <= lower => minimum,
            Request::Delta(n) => (before + n).clamp(minimum, maximum),
        };
        Self {
            overflow: (requested - upper).max(0.),
            underflow: (lower - requested).max(0.),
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
            _ => return Self::bounded(before, Request::Set(requested), 0., maximum, reason),
        };
        Self {
            overflow: (requested - maximum).max(0.),
            underflow,
            ..Self::measured(before, requested, after, reason)
        }
    }

    /// 上限回落时允许原盾层保留旧值。治疗与补给按缺口计入实收，叠盾按余额差通知。
    pub(in crate::engine) fn replenish(
        before: f64,
        requested: f64,
        maximum: f64,
        reason: ChangeReason,
    ) -> Self {
        let maximum = maximum.max(before);
        let mut change = Self::delta(before, requested, maximum, reason);
        if matches!(reason, ChangeReason::Healing | ChangeReason::Supply) {
            change.actual = requested.min(maximum - before);
        }
        change
    }

    /// 主动耗血按实际余额差派发事件。
    pub(in crate::engine) fn hp_cost(before: f64, cost: f64, minimum: f64) -> Self {
        Self::debit_to(before, cost, minimum, ChangeReason::HpCost)
    }

    /// 扣盾和开场损血最多扣至零。
    pub(in crate::engine) fn debit(before: f64, cost: f64, reason: ChangeReason) -> Self {
        Self::debit_to(before, cost, 0., reason)
    }

    /// 足额扣款直接落在保底值上。伤害和盾层按可支付量记账，余量可交给下一层。
    pub(in crate::engine) fn debit_to(
        before: f64,
        cost: f64,
        minimum: f64,
        reason: ChangeReason,
    ) -> Self {
        let floor = minimum.min(before);
        let available = before - floor;
        let paid = cost.min(available);
        let after = if cost >= available {
            floor
        } else {
            before - cost
        };
        let mut change = Self::measured(before, -cost, after, reason);
        change.underflow = cost - paid;
        if reason != ChangeReason::HpCost {
            change.actual = -paid;
        }
        change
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
        Self::point_request(before, Request::Delta(requested), maximum, reason)
    }

    pub(super) fn point_request(
        before: u8,
        request: Request,
        maximum: u8,
        reason: ChangeReason,
    ) -> Result<Self, String> {
        let requested = request.value();
        if !requested.is_finite() || requested.fract() != 0. {
            return Err("skill point change must be an integer".into());
        }
        if reason == ChangeReason::Recovery && before > maximum {
            return Err("skill points exceed maximum".into());
        }
        // 开场可暂时超上限。零增减维持原余额，设值与容量变化仍按现有端点裁剪。
        let maximum = if matches!(
            (request, reason),
            (Request::Delta(0.), ChangeReason::SkillPoints(_))
        ) {
            maximum.max(before)
        } else {
            maximum
        };
        let result = Range::points(maximum).settle(f64::from(before), request, reason)?;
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
