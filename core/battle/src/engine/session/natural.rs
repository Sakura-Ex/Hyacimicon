//! 自然回合的开始、选招与收尾。独立行动由各自的机制处理排期。
use super::*;

impl<F: DamageFormula> SessionCore<'_, F> {
    /// 行动轴已由时间线选定。开始阶段只结算一次，插入动作结束后从选招处继续。
    pub(super) fn start_axis(
        &mut self,
        due: axis::DueAxis,
        automatic: bool,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<(), String> {
        let turn = match self.state.begin_axis_turn(due)? {
            Some(timeline::AxisStart::Natural(turn)) => turn,
            Some(timeline::AxisStart::Independent(turn)) => {
                return self.start_action(ResumeAction::Independent(turn), automatic);
            }
            None => return Ok(()),
        };
        self.phase = Phase::Boundary(InsertWindow::Open);
        #[cfg(feature = "diagnostics")]
        self.record_axis(
            "normal_turn_start",
            turn.axis(),
            Some(self.state.axes[turn.axis()].remaining()),
        );
        let frozen = self.state.open_natural_effects(turn)?;
        let TurnStart::Select(selection) = self.settle_turn_start(cancel)? else {
            return Ok(());
        };
        if frozen {
            return Ok(());
        }
        if let Some(cast) = turn.summon_cast() {
            return self.start_action(ResumeAction::Summon(cast), automatic);
        }
        // 退出击破也可以触发监听。两次通知都结束后才进入选招，期间仍使用开场后的生命。
        if self.state.recover_toughness(selection.actor())?
            && !matches!(self.settle_turn_start(cancel)?, TurnStart::Select(_))
        {
            return Ok(());
        }
        self.state.turns.select_natural_action();
        self.phase = Phase::AfterInsert(InsertWindow::Open);
        Ok(())
    }

    /// 分派普通回合结束事件并重置距离、应用下次提前。
    pub(super) fn end_normal_turn(&mut self) -> Result<(), String> {
        if self.state.cycle_av() > 0. {
            self.phase = Phase::Boundary(InsertWindow::Observe);
        }
        let _turn = self.state.finish_natural_turn()?;
        #[cfg(feature = "diagnostics")]
        self.record_axis(
            "normal_turn_end",
            _turn.axis(),
            _turn
                .current(&self.state)
                .then(|| self.state.axes[_turn.axis()].remaining()),
        );
        Ok(())
    }
}
