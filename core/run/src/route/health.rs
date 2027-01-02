//! 普通计时节点的生命预览。用 [`TimedNodeHpInput`] 给出已知信息，调用 [`preview_ordinary_timed_node_hp`] 查看逐项变化。

/// 普通计时节点的基础失血和进度系数。遭遇、首领等门槛惩罚由正式路线结算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrdinaryTimedNodeHpRule {
    /// 实际进度未满 100% 时扣除的固定点数。
    pub base_loss: u32,
    /// 未完成比例乘以此系数，按半点向上取整得到进度失血。
    pub progress_loss_coefficient: u32,
}

impl OrdinaryTimedNodeHpRule {
    pub(crate) fn losses(self, progress: f64) -> (u32, u32) {
        if progress == 100.0 {
            return (0, 0);
        }
        let coefficient = f64::from(self.progress_loss_coefficient);
        if coefficient == 0.0 {
            return (self.base_loss, 0);
        }
        let whole = ((100.0 - progress) * coefficient / 100.0).floor();
        // 在输入进度上比较半点分界，避免 97.2% 对应的 3.5 被减法误差压低。
        let boundary = (coefficient - whole - 0.5) * 100.0 / coefficient;
        (
            self.base_loss,
            (whole as u32).saturating_add(u32::from(progress <= boundary)),
        )
    }
}

/// 扣血可暂时产生负值。回血后才判定是否触发保险或结束对局。
pub(crate) fn final_health(
    after_loss: i64,
    healing: u32,
    cap: u32,
    insurance: bool,
) -> (u32, bool) {
    let net = after_loss + i64::from(healing);
    if net <= 0 {
        (u32::from(insurance), insurance)
    } else {
        (net.min(i64::from(cap)) as u32, false)
    }
}

/// 调用方已确认的战前生命、结算进度和战后回复。尚未得到的结果可以留空。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedNodeHpInput {
    /// 节点结算前的小队生命，范围为零到 `hp_cap`。
    pub hp_before: u32,
    /// 结算时的生命上限，至少为 1。
    pub hp_cap: u32,
    /// 本节点实际采用的失血参数。
    pub rule: OrdinaryTimedNodeHpRule,
    /// 调整后的实际进度百分数，已知时取 `0.0..=100.0`，保留小数。
    pub progress_percent: Option<f64>,
    /// 战后回复点数。`Some(0)` 表示确定无回复，`None` 表示回复量待定。
    pub post_battle_healing: Option<u32>,
    /// 战后恢复仍不足以存活时，是否可用保险保留一点生命。
    pub insurance_available: bool,
}

/// 一次生命变化的点数，以正值记录扣除量或回复量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HpChange {
    /// 规则计算的点数。
    pub requested: u32,
    /// 实际扣除或回复的点数。扣血允许暂时为负，回复受生命上限约束。
    pub applied: u32,
}

/// 按基础失血、进度失血的顺序计算，保留回复前的生命。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SquadHpLosses {
    /// 本节点的固定扣血。
    pub base: HpChange,
    /// 基础扣血之后按未完成比例计算的扣血。
    pub progress: HpChange,
    /// 两项扣血之后、战后回复之前的生命，可能为负。
    pub hp_after_losses: i64,
}

/// 普通计时节点的生命预览。按已知信息区分进度待定、回复待定和结算完成。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimedNodeHpSettlement {
    /// 预留给战斗尚未产生结果的模拟。预览函数对缺失进度返回 [`Self::ProgressUnknown`]。
    Incomplete,
    /// 尚无实际进度，需补齐进度后才能试算失血。
    ProgressUnknown,
    /// 已有扣血结果，仍需补入战后回复。
    RecoveryUnknown {
        /// 已知的扣血明细和回复前生命。
        losses: SquadHpLosses,
    },
    /// 已结清扣血、回复和保险的预览。
    Settled {
        /// 本次失血明细和回复前生命。
        losses: SquadHpLosses,
        /// 按生命上限截取的回复点数。
        recovery: HpChange,
        /// 本次预览是否需要消耗保险才能存活。
        insurance_used: bool,
        /// 计入回复和保险后的生命。零表示小队未能存活。
        hp_after: u32,
    },
}

/// 按实际进度和回复量预览普通计时节点的小队生命变化，保留当前运营状态。
///
/// 先扣除基础和进度失血，计入战后回复后再判定保险。进度或回复未知时，
/// 返回 [`TimedNodeHpSettlement`] 中相应的阶段，待信息补齐后可重新计算。
///
/// # 错误
///
/// 生命上限为零、初始生命超过上限或进度超出 `0.0..=100.0` 时返回错误。
///
/// # 示例
///
/// ```
/// use run_core::route::health::{
///     OrdinaryTimedNodeHpRule, TimedNodeHpInput, TimedNodeHpSettlement,
///     preview_ordinary_timed_node_hp,
/// };
///
/// let input = TimedNodeHpInput {
///     hp_before: 5,
///     hp_cap: 100,
///     rule: OrdinaryTimedNodeHpRule { base_loss: 5, progress_loss_coefficient: 10 },
///     progress_percent: Some(85.0),
///     post_battle_healing: Some(2),
///     insurance_available: true,
/// };
/// let TimedNodeHpSettlement::Settled { losses, insurance_used, hp_after, .. } =
///     preview_ordinary_timed_node_hp(input)?
/// else { unreachable!() };
/// assert_eq!(losses.hp_after_losses, -2);
/// assert!(insurance_used);
/// assert_eq!(hp_after, 1);
/// # Ok::<(), &'static str>(())
/// ```
pub fn preview_ordinary_timed_node_hp(
    input: TimedNodeHpInput,
) -> Result<TimedNodeHpSettlement, &'static str> {
    if input.hp_cap == 0 || input.hp_before > input.hp_cap {
        return Err("squad HP must fit within a positive HP cap");
    }
    let Some(progress) = input.progress_percent else {
        return Ok(TimedNodeHpSettlement::ProgressUnknown);
    };
    if !(0.0..=100.0).contains(&progress) {
        return Err("effective progress must be between 0 and 100 percent");
    }
    let (base_requested, progress_requested) = input.rule.losses(progress);
    let hp_after_losses =
        i64::from(input.hp_before) - i64::from(base_requested) - i64::from(progress_requested);
    let losses = SquadHpLosses {
        base: HpChange {
            requested: base_requested,
            applied: base_requested,
        },
        progress: HpChange {
            requested: progress_requested,
            applied: progress_requested,
        },
        hp_after_losses,
    };

    let Some(recovery_requested) = input.post_battle_healing else {
        return Ok(TimedNodeHpSettlement::RecoveryUnknown { losses });
    };
    let recovery_applied =
        i64::from(recovery_requested).min(i64::from(input.hp_cap) - hp_after_losses) as u32;
    let (hp_after, insurance_used) = final_health(
        hp_after_losses,
        recovery_requested,
        input.hp_cap,
        input.insurance_available,
    );
    Ok(TimedNodeHpSettlement::Settled {
        losses,
        recovery: HpChange {
            requested: recovery_requested,
            applied: recovery_applied,
        },
        insurance_used,
        hp_after,
    })
}
