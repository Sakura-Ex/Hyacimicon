//! 按剩余行动距离与速度选择下一行动者，维护轮次 AV 预算。
//! 单位在 TurnEnd 时重排行动距离。
pub(super) mod axis;
mod frames;
mod movement;
mod order;
mod scheduler;
mod scheduling;
mod summons;
pub(super) mod timer;
mod turns;

pub(super) use frames::{TurnSelection, TurnStack};
pub(super) use movement::ShiftTiming;
pub(super) use order::AdvanceOrder;
pub(super) use scheduler::{Ability, PendingQueue, ScheduledRequest};
pub(super) use scheduling::{FormSchedule, IndependentStep, IndependentTurn};
pub(super) use summons::{SummonCast, SummonRequest};
pub(super) use turns::{AxisStart, NaturalTurn};

use super::finite;

/// 普通行动的标准距离，等待 AV 由剩余距离除以速度计算。
pub const DISTANCE: f64 = 10000.0;

/// 实际 AV 时钟及各倒计时轮次的剩余额度。
#[derive(Clone)]
pub struct Timeline {
    /// 实际推进的 AV 时钟。
    pub now: f64,
    /// 当前倒计时轮次的内部索引，从零开始。
    pub cycle: usize,
    /// 各倒计时轮次的初始额度。
    budgets: std::sync::Arc<[f64]>,
    ready: Vec<axis::AxisRef>,
    /// Sum of the later allowances in battle order, validated on cycle entry.
    later_allowances: f64,
}
impl Timeline {
    /// Initialize the clock from a finite total and optional per-cycle allowances.
    pub fn new(max_av: f64, cycles: &[f64]) -> Result<Self, String> {
        if !max_av.is_finite() || max_av < 0.0 {
            return Err("max_av must be finite and non-negative".into());
        }
        let allowances = if cycles.is_empty() {
            std::slice::from_ref(&max_av)
        } else {
            cycles
        };
        if cycles.iter().any(|av| !av.is_finite() || *av < 0.0) {
            return Err("mechanics.cycles must contain finite, non-negative AV".into());
        }
        let (later_allowances, total) = checked_cycle_total(allowances[0], &allowances[1..])?;
        // Allow rounding when adding finite non-negative floating-point allowances.
        let tolerance = f64::EPSILON * max_av.max(total) * allowances.len() as f64;
        if (total - max_av).abs() > tolerance {
            return Err(format!(
                "mechanics.cycles sum to {total} AV, expected max_av {max_av}"
            ));
        }
        Ok(Self {
            now: 0.0,
            cycle: 0,
            budgets: allowances.into(),
            ready: Vec::new(),
            later_allowances,
        })
    }
    /// 返回已实际推进的 AV 时钟。
    pub fn now(&self) -> f64 {
        self.now
    }
    /// 当前轮的初始额度。
    pub fn budget(&self) -> f64 {
        self.budgets[self.cycle]
    }
    /// 当前轮余额与后续轮初始额度之和。
    pub fn remaining_total(&self, current: f64) -> f64 {
        current + self.later_allowances
    }
    /// 推进实际 AV，行动条统一更新各自的距离。
    pub fn advance(&mut self, delta: f64) -> Result<(), String> {
        if delta < 0.0 {
            return Err("AV advance must be non-negative".into());
        }
        self.now = finite(self.now + delta, "elapsed AV")?;
        Ok(())
    }
    /// 存在下一轮时装载其额度并返回 true。
    pub fn next_cycle(&mut self) -> Result<bool, String> {
        let next = self.cycle + 1;
        let Some((&remaining, later)) = self.budgets[next..].split_first() else {
            return Ok(false);
        };
        // When the previous tail starts with zero, its sum already covers this tail.
        if remaining != 0.0 {
            self.later_allowances = checked_cycle_total(remaining, later)?.0;
        }
        self.cycle = next;
        Ok(true)
    }
}

/// Keep the established reporting order and validate the full current allowance.
fn checked_cycle_total(remaining: f64, later: &[f64]) -> Result<(f64, f64), String> {
    let later_allowances = later.iter().sum::<f64>();
    let total = finite(remaining + later_allowances, "mechanics.cycles total AV")?;
    Ok((later_allowances, total))
}
