//! 状态写入形成快照后再发布。回调能换源、撤下原件或重施同名状态。
use super::{control::StatusCheck, *};
use crate::modifiers::{ActiveModifier, ModifierDefinition, ModifierInstance, StackGain};

/// 安装和续期共享分类通知。只有实际施加控制或转移控制时才调用原生控制逻辑。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WriteKind {
    Apply,
    Extend,
    Break,
    Transfer,
}

pub(super) struct StatusWrite {
    pub(super) reference: state::ModifierRef,
    state: ActiveModifier,
    before: Option<u32>,
    kind: Option<StatusKind>,
    defense_down: bool,
}

impl StatusWrite {
    pub(super) fn capture(
        recipient: UnitId,
        summon: Option<SummonId>,
        instance: &ModifierInstance<'_>,
        before: Option<u32>,
        kind: Option<StatusKind>,
    ) -> Self {
        Self {
            reference: state::ModifierRef::capture(recipient, summon, instance),
            state: instance.state,
            before,
            kind,
            defense_down: instance.defense_down(),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 状态生命周期以接收者为主体，按状态名订阅。子任务继续沿用外层动作。
    pub(super) fn modifier_event(
        &mut self,
        moment: ModifierMoment,
        action: Option<EffectOrigin<'_>>,
        context: EventContext,
    ) -> Result<(), String> {
        let event = moment.event();
        if self.listeners.observes(event) {
            self.dispatch_event(
                event,
                context.target.map(Source::Unit),
                action,
                None,
                context,
            )?;
        }
        Ok(())
    }

    /// 已提交写入的唯一通知顺序。替换时先结清旧实例，任务分支等本次通知返回后执行。
    pub(super) fn publish_write(
        &mut self,
        action: EffectOrigin<'_>,
        write: StatusWrite,
        operation: WriteKind,
        step: Option<LifetimeStep>,
    ) -> Result<(), String> {
        let StatusWrite {
            reference,
            state,
            before,
            kind,
            defense_down,
        } = write;
        let recipient = reference.id().holder;
        let unit = reference.id().summon.is_none();
        let context = EventContext::modifier_write(recipient, state, before);
        if unit {
            if let Some(old) = before {
                self.modifier_event(ModifierMoment::Refreshed, Some(action), context)?;
                if state.stacks > old {
                    self.modifier_event(ModifierMoment::Stacked, Some(action), context)?;
                }
            } else {
                self.modifier_event(ModifierMoment::Added, Some(action), context)?;
            }

            if matches!(operation, WriteKind::Apply | WriteKind::Extend)
                && !self.modifier_index[state.id].weaknesses.is_empty()
                && self.listeners.observes(BattleEvent::WeaknessApplied)
            {
                self.dispatch_unit_change(
                    BattleEvent::WeaknessApplied,
                    state.source,
                    recipient,
                    Some(action),
                    EventResult::None,
                )?;
            }
            if let Some(kind) = kind {
                if operation != WriteKind::Transfer {
                    self.publish_class(
                        action,
                        state.source,
                        recipient,
                        state.id,
                        kind,
                        defense_down,
                    )?;
                }
                if kind == StatusKind::Control && operation != WriteKind::Extend {
                    self.control_applied(state.source, recipient, action)?;
                }
            }
        }
        if let Some(step) = step {
            self.step_applied_lifetime(reference, step)?;
        }
        if unit && operation != WriteKind::Transfer {
            self.modifier_event(ModifierMoment::Succeeded, Some(action), context)?;
        }
        Ok(())
    }

    /// 分类按操作来源分派。直接加层的操作者可能与各实例的施加者不同。
    fn publish_class(
        &mut self,
        action: EffectOrigin<'_>,
        actor: UnitId,
        recipient: UnitId,
        key: ModifierId,
        kind: StatusKind,
        defense_down: bool,
    ) -> Result<(), String> {
        let event = match kind {
            StatusKind::Buff => BattleEvent::BuffApplied,
            StatusKind::Debuff | StatusKind::Control => BattleEvent::DebuffApplied,
        };
        let change = EventResult::AppliedModifier {
            key,
            defense_down: kind != StatusKind::Buff && defense_down,
        };
        self.dispatch_unit_change(event, actor, recipient, Some(action), change)
    }

    /// 直接加层按有实际增量的实例通知，每名接收者只产生一次增益分类事件。
    pub(super) fn publish_stack_gains(
        &mut self,
        action: EffectOrigin<'_>,
        actor: UnitId,
        recipient: UnitId,
        key: ModifierId,
        gains: &[StackGain],
    ) -> Result<(), String> {
        if gains.is_empty() {
            return Ok(());
        }
        let mut batch = StatusBatch::default();
        if self.modifier_index[key]
            .definition
            .is_some_and(ModifierDefinition::tracks_hp)
        {
            batch.hp.push(recipient);
        }
        self.update_shared_links(recipient, key, gains, &mut batch.hp);
        self.sync_status_batch(&mut batch)?;
        for gain in gains {
            let context = EventContext::modifier_write(
                recipient,
                gain.state,
                Some(gain.state.stacks - gain.amount),
            );
            self.modifier_event(ModifierMoment::Stacked, Some(action), context)?;
        }
        if self.modifier_index[key]
            .status
            .is_some_and(|r| r.kind == StatusKind::Buff)
        {
            self.publish_class(action, actor, recipient, key, StatusKind::Buff, false)?;
        }
        Ok(())
    }

    /// 固定概率落空只走失败。基础概率未中和免控保护都先报告抵抗，再执行任务的抵抗分支。
    pub(super) fn publish_rejection(
        &mut self,
        action: EffectOrigin<'_>,
        context: Option<EventContext>,
        result: StatusCheck,
        on_resisted: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let notify = |state: &mut Self, moment| match context {
            Some(context) => state.modifier_event(moment, Some(action), context),
            None => Ok(()),
        };
        match result {
            StatusCheck::Immune => notify(self, ModifierMoment::Immune)?,
            StatusCheck::Resisted => {
                notify(self, ModifierMoment::Resisted)?;
                on_resisted(self)?;
            }
            StatusCheck::Failed => {}
            StatusCheck::Passed => return Ok(()),
        }
        notify(self, ModifierMoment::Failed)
    }
}
