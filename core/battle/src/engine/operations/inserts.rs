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
        if self.rescue_ability(actor, action) {
            let Some(life) = self.cast.insert.as_ref().and_then(|i| i.selected) else {
                return Ok(false);
            };
            let patient = &self.units[life.pool()];
            if primary != Some(life.id())
                || !life.same_life(self)
                || patient.ally != self.units[actor].ally
                || !self.pending_target_on_field(life.id())
                || self.cast.insert.as_ref().and_then(|i| i.rescue) != Some(patient.zero_serial)
            {
                return Ok(false);
            }
        } else if primary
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
        self.with_insert_context(request.actor, request.origin.clone(), |s| {
            s.run_insert_effects(request)
        })
    }

    pub(in crate::engine) fn rescue_ability(&self, actor: UnitId, action: ActionId) -> bool {
        self.selection(actor, action)
            .ability
            .is_some_and(|rule| rule.priority == crate::model::InsertAbilityPriority::ReviveAlly)
    }

    /// 救援只绑定本次归零。即使同一条生命再次归零，也要重新申请。
    pub(in crate::engine) fn bind_rescue(&self, request: &mut Pending) -> bool {
        let Some(target) = request.primary_target else {
            return false;
        };
        let Some(origin) = request.origin.as_mut() else {
            return false;
        };
        let snapshot = std::sync::Arc::make_mut(origin);
        let life = snapshot.selected.unwrap_or_else(|| self.unit_life(target));
        if life.id() != target
            || !life.same_life(self)
            || !self.pending_target_on_field(target)
            || self.units[life.pool()].ally != self.units[request.actor].ally
        {
            return false;
        }
        snapshot.selected = Some(life);
        snapshot.rescue = Some(self.units[life.pool()].zero_serial);
        true
    }

    pub(super) fn with_insert_context<T>(
        &mut self,
        actor: UnitId,
        origin: Option<std::sync::Arc<state::InsertOrigin>>,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let Some(origin) = origin else {
            return run(self);
        };
        let outer = self.cast.insert.replace(origin.clone());
        let scoped = !origin.arguments.is_empty();
        let scope = crate::dynamic_scope::DynamicScope::Ability;
        if scoped {
            self.dynamic_scopes.push(actor, scope);
        }
        let result = origin
            .arguments
            .iter()
            .try_for_each(|&(id, value)| self.dynamic_scopes.set(actor, scope, id, value))
            .and_then(|()| run(self));
        if scoped {
            self.dynamic_scopes.pop();
        }
        self.cast.insert = outer;
        result
    }

    fn run_insert_effects(&mut self, request: Pending) -> Result<(), String> {
        let actor = request.actor;
        let action = request.action.ok_or("missing inserted effect action")?;
        let skill = self.units[actor].spec.actions.get(action);
        let watched = self.request_watch(&request);
        let rescue = self.rescue_ability(actor, action);
        if request
            .origin
            .as_ref()
            .and_then(|o| o.performer)
            .is_some_and(|life| !life.living(self))
        {
            return self.dispatch_action_event(
                BattleEvent::InsertEffectsAbort,
                actor.into(),
                (&skill.id).into(),
                request.primary_target,
            );
        }
        // 预先绑定的实例也传给中止监听。名单型请求到出队时才选人。
        let primary = match (
            request.primary_target,
            watched.and_then(|w| self.listeners.persistent[w].ordered),
        ) {
            (target, _) if rescue => target,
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
                let retained = target.filter(|&i| {
                    request
                        .origin
                        .as_ref()
                        .and_then(|o| o.selected)
                        .is_none_or(|life| life.living(self))
                        && self.opening_window(actor, action).retains(i)
                });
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
            let outer = if rescue { state.reaction.take() } else { None };
            if rescue {
                let recipient = state.hp_recipient(primary.ok_or("missing rescue recipient")?);
                state.reaction = Some(Reaction::Prevention {
                    recipient,
                    form_heal: None,
                });
            }
            let applied = state.apply_effects(actor, (&skill.id).into(), &skill.effects);
            if rescue {
                state.reaction = outer;
            }
            applied?;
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
        requester: UnitId,
        source: EffectOrigin<'_>,
        name: &str,
        performer: Option<Target>,
        primary: Option<Target>,
        arguments: &std::collections::BTreeMap<u16, crate::expression::Expression>,
    ) -> Result<(), String> {
        let mut origin = self.capture_insert(requester, None);
        if origin.attack.is_none() {
            return Err("attack insert requires an attack instance".into());
        }
        let single = |state: &mut Self, target| -> Result<Option<UnitId>, String> {
            match state.targets(requester, source, target)?.as_slice() {
                [] => Ok(None),
                [i] => Ok(Some(*i)),
                _ => Err("attack insert needs one unit".into()),
            }
        };
        let actor = if let Some(target) = performer {
            let Some(id) = single(self, target)? else {
                return Ok(());
            };
            id
        } else {
            requester
        };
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
        let rescue = self.rescue_ability(actor, action);
        let snapshot = std::sync::Arc::make_mut(&mut origin);
        snapshot.performer = Some(self.unit_life(actor));
        snapshot.selected = if let Some(target) = primary {
            let selected = if rescue {
                self.effect_values(requester, source).unit_binding(
                    requester,
                    target,
                    Some("rescue"),
                )?
            } else {
                single(self, target)?
            };
            let Some(id) = selected else { return Ok(()) };
            Some(self.unit_life(id))
        } else {
            snapshot.primary
        };
        let primary = snapshot.selected.map(state::UnitLife::id);
        for (&slot, value) in arguments {
            snapshot.arguments.push((
                crate::variables::VariableId::new(slot),
                self.effect_value(requester, source, value)?,
            ));
        }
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
        let cast = self
            .checkpoint_cast(actor)
            .ok_or("attack inserts require an active action checkpoint")?;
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
