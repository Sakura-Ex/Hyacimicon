//! 导出单场执行结果，整局入账由局面运营层处理。
use super::*;

/// 批量统计和完整结果共用同一份结算数值。
#[derive(Clone, Copy)]
pub(crate) struct BattleSummary {
    pub(crate) outcome: Outcome,
    pub(crate) termination: Termination,
    pub(crate) elapsed_av: f64,
    pub(crate) remaining_av: f64,
    pub(crate) penalty_av: f64,
    pub(crate) actions: u32,
    pub(crate) waves_cleared: usize,
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn summary(
        &self,
        outcome: Outcome,
        termination: Termination,
        waves_cleared: usize,
    ) -> BattleSummary {
        BattleSummary {
            remaining_av: self.timeline.remaining_total(self.cycle_av()),
            outcome,
            termination,
            elapsed_av: self.timeline.now(),
            penalty_av: self.revival_penalty(),
            actions: self.actions,
            waves_cleared,
        }
    }

    /// 单场调用者读取完整结果时再生成单位、队列和召唤物快照。
    pub(super) fn finish(
        &mut self,
        summary: BattleSummary,
        units: Vec<UnitResult>,
    ) -> Result<BattleResult, String> {
        let queue = self.queue_result();
        let summon_axes = self.summon_snapshots();
        Ok(BattleResult {
            queue,
            cycle: self.timeline.cycle + 1,
            cycle_remaining_av: self.cycle_av(),
            enemy_timeline_suspension: self.enemy_timeline_suspension,
            cycle_suspension: self.cycle_suspension,
            remaining_av: summary.remaining_av,
            outcome: summary.outcome,
            termination: summary.termination,
            elapsed_av: summary.elapsed_av,
            penalty_av: summary.penalty_av,
            actions: summary.actions,
            waves_cleared: summary.waves_cleared,
            ally_skill_points: self.sp[0],
            enemy_skill_points: self.sp[1],
            units: self.take_unit_snapshots(units)?,
            summon_axes,
            #[cfg(feature = "diagnostics")]
            // 分段记录留在会话中，终局仍可读取最后一段。
            events: if self.interval_trace { Vec::new() } else { std::mem::take(&mut self.events) },
            #[cfg(feature = "diagnostics")]
            trace_truncated: self.trace_truncated,
        })
    }
}
