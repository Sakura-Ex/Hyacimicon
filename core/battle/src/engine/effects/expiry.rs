//! 事件进入时先结清寿命，再开放能派发嵌套事件的回调。
use super::*;
use crate::{engine::listeners::TurnExpiry, entries::Entries};

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn settle_event_clocks(
        &mut self,
        event: BattleEvent,
        subject: Option<Source>,
        _action: Option<EffectOrigin<'_>>,
    ) -> Result<(), String> {
        let entry = self.listeners.by_event[event as usize];
        let unit = subject.and_then(Source::unit);
        let turn = unit.filter(|&i| {
            entry.ticks_turn
                && (event == BattleEvent::TurnEnd
                    || self.acting_unit() == Some(i)
                        && self.rules().turn_ticks_on_actor.contains(&self.rule_id(i)))
        });
        // 好活先自然到期，再按撤销压轴后的上限截断。到期量在全部时钟结清后通知。
        let notices = turn.map_or(Entries::Empty, |actor| self.advance_turn_clocks(actor));
        self.advance_listener_clocks(event, subject);
        let extra = turn.is_some() && event == Action::END;
        let batch = if entry.ticks_modifiers || extra {
            self.advance_modifier_clocks(event, subject, extra)?
        } else {
            Default::default()
        };

        // 从这里开始允许重入。自然到期先发整批回能，再按旧实例顺序发移除。
        for &notice in &notices {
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
