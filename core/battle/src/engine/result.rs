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
            penalty_av: self.timeline.penalty(),
            actions: self.actions,
            waves_cleared,
        }
    }

    /// 单场调用者读取完整结果时再生成单位、队列和召唤物快照。
    pub(super) fn finish(
        &mut self,
        summary: BattleSummary,
        units: Vec<UnitResult>,
    ) -> BattleResult {
        let queue = self
            .input
            .mechanics
            .queue_capacity
            .map(|capacity| QueueResult {
                capacity,
                active_slots: self
                    .queue_slots
                    .iter()
                    .map(|i| {
                        i.filter(|&i| self.units[i].alive())
                            .map(|i| self.units[i].spec.id.to_owned())
                    })
                    .collect(),
                remaining_ids: self.input.waves[0][self.queue_next..]
                    .iter()
                    .map(|u| u.id.clone())
                    .collect(),
            });
        let summon_axes = self.summon_snapshots();
        BattleResult {
            queue,
            cycle: self.timeline.cycle + 1,
            cycle_remaining_av: self.cycle_av(),
            shackle_coffin: self.shackle_coffin,
            remaining_av: summary.remaining_av,
            outcome: summary.outcome,
            termination: summary.termination,
            elapsed_av: summary.elapsed_av,
            penalty_av: summary.penalty_av,
            actions: summary.actions,
            waves_cleared: summary.waves_cleared,
            ally_skill_points: self.sp[0],
            enemy_skill_points: self.sp[1],
            units: self.take_unit_snapshots(units),
            summon_axes,
            #[cfg(feature = "diagnostics")]
            events: std::mem::take(&mut self.events),
            #[cfg(feature = "diagnostics")]
            trace_truncated: self.trace_truncated,
        }
    }
}
