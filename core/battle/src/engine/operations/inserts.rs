//! 纯效果和追击在动作边界或指定的结算点执行。登记、初检和中止共用一份请求。
//! 普通施放、追击和回合的事件与计数仍由行动入口维护。
use super::*;

impl<'a, F: DamageFormula> State<'a, F> {
    /// 普通请求使用登记时的实例；有序请求从仍合格的候选里选出首位。
    /// 开始通知后若患者变更，结束本次请求，下一次复查再选择新的患者。
    fn inserted_effect_ready(
        &mut self,
        actor: UnitId,
        action: ActionId,
        watched: Option<usize>,
        primary: Option<UnitId>,
    ) -> Result<bool, String> {
        let skill = self.units[actor].spec.actions.get(action);
        if primary
            .is_some_and(|i| i != actor && !self.can_use_bound_target(actor, (&skill.id).into(), i))
        {
            return Ok(false);
        }
        let Some(index) = watched else {
            return self.insert_effect_ready(actor, action);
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
        let outer = std::mem::replace(&mut self.cast.insert, request.origin.clone());
        let result = self.run_insert_effects(request);
        self.cast.insert = outer;
        result
    }

    fn run_insert_effects(&mut self, request: Pending) -> Result<(), String> {
        let actor = request.actor;
        let action = request.action.ok_or("missing inserted effect action")?;
        let skill = self.units[actor].spec.actions.get(action);
        let watched = self.request_watch(&request);
        // 预先绑定的实例也传给中止监听。名单型请求到出队时才选人。
        let primary = match (
            request.primary_target,
            watched.and_then(|w| self.listeners.persistent[w].ordered),
        ) {
            (None, Some(i)) => self.ordered_target(i, None)?,
            (target, None) if request.target_policy == TargetPolicy::FromAttack => {
                if !self.can_insert_effects(actor, action)?
                    || !self.opening_targets_available(actor, action)
                {
                    return self.dispatch_action_event(
                        BattleEvent::InsertEffectsAbort,
                        actor.into(),
                        (&skill.id).into(),
                        target,
                    );
                }
                let retained = target.filter(|&i| self.opening_window(actor, action).retains(i));
                self.bind_opening(actor, action, retained)?.0
            }
            (target, _) => target,
        };
        let result = self.with_active_effect(actor, action, primary, |state| {
            if !state.inserted_effect_ready(actor, action, watched, primary)? {
                return Ok(BattleEvent::InsertEffectsAbort);
            }
            let start = BattleEvent::InsertEffectsStart;
            trace!(
                state,
                "insert_effect_start",
                actor,
                primary,
                skill.id.as_str()
            );
            if state.listeners.observes(start)
                && (!state.notify_insert_start(actor, action, (&skill.id).into(), primary)?
                    || !state.inserted_effect_ready(actor, action, watched, primary)?)
            {
                return Ok(BattleEvent::InsertEffectsAbort);
            }
            if let Some(index) = watched {
                state.record_resolution(Some(actor), &skill.id)?;
                state.listeners.persistent[index].running = true;
            }
            state.apply_effects(actor, (&skill.id).into(), &skill.effects)?;
            Ok::<_, String>(BattleEvent::InsertEffectsFinish)
        });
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
            skill.id.as_str()
        );
        if self.listeners.observes(event) {
            self.dispatch_action_event(event, actor.into(), (&skill.id).into(), primary)?;
        }
        Ok(())
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn request_attack_insert(
        &mut self,
        actor: UnitId,
        name: &str,
    ) -> Result<(), String> {
        let origin = self.capture_insert(actor, None);
        if origin.attack.is_none() {
            return Err("attack insert requires an attack instance".into());
        }
        let table = self.action_table(actor);
        let action = Self::request_action_index(
            table,
            actor,
            name,
            &[ActionKind::FollowUp, ActionKind::InsertEffects],
            "attack insert",
        )?;
        let kind = if table.get(action).kind == ActionKind::InsertEffects {
            RequestKind::InsertEffects
        } else {
            RequestKind::FollowUp
        };
        let primary = origin.primary;
        self.enqueue(Pending {
            origin: Some(origin),
            target_policy: TargetPolicy::FromAttack,
            ..Pending::for_action(actor, kind, action, primary)
        })
    }

    pub(in crate::engine) fn resolve_attack_inserts(
        &mut self,
        actor: UnitId,
    ) -> Result<(), String> {
        if self.effect_depth != 1 || self.event_depth != 0 || self.action_caster() != Some(actor) {
            return Err("attack inserts require a top-level action checkpoint".into());
        }
        let cast = self.cast.id.ok_or("missing active cast")?;
        self.suspend_cast(|state| {
            while state.cycle_allows_insert() {
                let Some(request) = state.pending.pop_for_cast(cast, state.can_start_action())
                else {
                    break;
                };
                if request.kind == RequestKind::InsertEffects {
                    state.execute_insert_effects(request)?;
                } else {
                    state.deliver_attack_insert(request)?;
                }
            }
            Ok(())
        })
    }

    /// 已出队的请求失效后允许监听清理准备状态。保留原动作名，避免开始监听换表后误认新技能。
    pub(in crate::engine) fn abort_insert_action(
        &mut self,
        actor: UnitId,
        skill: Option<&Action>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let event = BattleEvent::InsertActionAbort;
        if !self.listeners.observes(event) {
            return Ok(());
        }
        match skill {
            Some(action) => {
                self.dispatch_action_event(event, actor.into(), (&action.id).into(), target)
            }
            None => self.dispatch(event, Some(actor), None),
        }
    }

    /// 只交付无需选招的追击。沿用动作间窗口的授权、付款与中止事件。
    fn deliver_attack_insert(&mut self, request: Pending) -> Result<(), String> {
        let actor = request.actor;
        let mut target = request.primary_target;
        if self.can_execute_request(actor) {
            if let Some(plan) = self.plan_request(&request)? {
                match self.deliver(plan)? {
                    Delivery::Cast {
                        start: CastStart::Invalidated(locked),
                        ..
                    } => target = target.or(locked),
                    Delivery::Cancelled => {}
                    Delivery::Cast { .. } => return Ok(()),
                    _ => return Err("attack insert cannot select another turn".into()),
                }
            }
        }
        let action = self
            .action_table(actor)
            .get(request.action.ok_or("missing attack insert action")?);
        self.abort_insert_action(actor, Some(action), target)
    }
}
