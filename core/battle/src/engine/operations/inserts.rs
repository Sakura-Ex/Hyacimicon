//! 纯插入效果在完整动作之间执行。登记、初检、开始、结算和中止共用一份请求。
//! 普通施放、追击和回合的事件与计数仍由行动入口维护。
use super::*;

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn notify_insert_effect(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        id: &str,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let source = Some(actor.into());
        self.dispatch_event(
            event,
            source,
            Some(id.into()),
            None,
            EventContext {
                source,
                target,
                change: EventResult::None,
            },
        )
    }

    /// 普通请求使用登记时的实例；有序请求从仍合格的候选里选出首位。
    /// 开始通知后若患者变更，结束本次请求，下一次复查再选择新的患者。
    fn inserted_effect_ready(
        &mut self,
        actor: UnitId,
        action: ActionId,
        watched: Option<usize>,
        primary: Option<UnitId>,
    ) -> Result<bool, String> {
        let skill = self.units[actor.index()].spec.actions.get(action);
        if primary
            .is_some_and(|i| i != actor && !self.can_use_bound_target(actor, (&skill.id).into(), i))
        {
            return Ok(false);
        }
        let Some(index) = watched else {
            return Ok(self.can_insert_effects(actor, action));
        };
        if !self.watch_can_cast(index)? {
            return Ok(false);
        }
        if let Some(i) = self.listeners.persistent[index].ordered {
            return Ok(primary.is_some() && self.ordered_target(i, primary)? == primary);
        }
        Ok(true)
    }

    pub(in crate::engine) fn execute_insert_effects(
        &mut self,
        request: Pending,
    ) -> Result<(), String> {
        let actor = request.actor;
        let action = request.action.ok_or("missing inserted effect action")?;
        let skill = self.units[actor.index()].spec.actions.get(action);
        let watched = self.request_watch(&request);
        // 预先绑定的实例也传给中止监听。名单型请求到出队时才选人。
        let primary = match (
            request.primary_target,
            watched.and_then(|w| self.listeners.persistent[w].ordered),
        ) {
            (None, Some(i)) => self.ordered_target(i, None)?,
            (target, _) => target,
        };
        let previous = std::mem::replace(&mut self.bound_target, primary);
        self.pending.active_effect = Some((actor, action));
        let result = (|| {
            if !self.inserted_effect_ready(actor, action, watched, primary)? {
                return Ok(BattleEvent::InsertEffectsAbort);
            }
            let start = BattleEvent::InsertEffectsStart;
            trace!(
                self,
                "insert_effect_start",
                actor,
                primary,
                Some(&skill.id),
                None,
                None
            );
            if self.listeners.observes(start) {
                self.pending.starting_target = primary;
                let notified = self.notify_insert_effect(start, actor, &skill.id, primary);
                self.pending.starting_target = None;
                notified?;
                if self.pending.active_effect != Some((actor, action))
                    || !self.inserted_effect_ready(actor, action, watched, primary)?
                {
                    return Ok(BattleEvent::InsertEffectsAbort);
                }
            }
            if let Some(index) = watched {
                self.record_resolution(Some(actor), &skill.id)?;
                self.listeners.persistent[index].running = true;
            }
            self.apply_effects(actor, (&skill.id).into(), &skill.effects)?;
            Ok::<_, String>(BattleEvent::InsertEffectsFinish)
        })();
        self.pending.active_effect = None;
        self.bound_target = previous;
        if let Some(index) = watched {
            self.listeners.persistent[index].running = false;
        }
        let event = result?;
        trace!(
            self,
            if event == BattleEvent::InsertEffectsFinish {
                "insert_effect_finish"
            } else {
                "insert_effect_abort"
            },
            actor,
            primary,
            Some(&skill.id),
            None,
            None
        );
        if self.listeners.observes(event) {
            self.notify_insert_effect(event, actor, &skill.id, primary)?;
        }
        Ok(())
    }
}
