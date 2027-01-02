//! 事件进入时先结清寿命，再开放能派发嵌套事件的回调。
use super::*;
use crate::engine::listeners::TurnExpiry;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn settle_event_clocks(
        &mut self,
        event: BattleEvent,
        subject: Option<Source>,
        _action: Option<EffectOrigin<'_>>,
    ) -> Result<(), String> {
        let batch = self.commit_event_clocks(event, subject)?;

        // 从这里开始允许重入。自然到期先发整批回能，再按旧实例顺序发移除。
        for &notice in &batch.turn {
            match notice {
                TurnExpiry::Banger(actor, change) => self.unit_event(None, change, Some(actor))?,
            }
        }
        for group in &batch.removals {
            self.refund_removals(group)?;
        }
        #[cfg(feature = "diagnostics")]
        if self.trace {
            for &(owner, id) in &batch.expired {
                self.trace_expired(owner, id);
            }
            self.record_expired_weaknesses(&batch.expired, _action);
        }
        for group in &batch.removals {
            self.publish_removals(group, false)?;
        }
        Ok(())
    }
}
