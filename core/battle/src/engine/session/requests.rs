//! 处理已经出队的插入请求、额外回合收尾和亡语。请求的优先级由 State::ready_request 决定。
use super::*;
use operations::CastStart;
use state::TargetPolicy;

impl<'input, F: DamageFormula> SessionCore<'input, F> {
    /// 先登记回合持有人，开始监听内触发的动作也能读取本回合归属。
    fn open_extra_turn(
        &mut self,
        actor: UnitId,
        policy: TargetPolicy,
        preselected: bool,
    ) -> Result<(), String> {
        if !preselected {
            self.state
                .record_insert_start(actor, RequestKind::ExtraTurn, false);
        }
        self.state.extra_turns.push(state::ExtraTurn {
            owner: actor,
            roster_spent: 0,
            preparations: Vec::new(),
            elation: None,
        });
        if let TargetPolicy::ElationTurn { source, bonus } = policy {
            self.state.start_elation_turn(source, actor, bonus)?;
        }
        self.state
            .dispatch(BattleEvent::ExtraTurnStart, Some(actor), None)
    }

    pub(super) fn start_form_turn(&mut self, automatic: bool) -> Result<(), String> {
        let actor = self.state.begin_form_turn()?;
        self.open_extra_turn(actor, TargetPolicy::Normal, false)?;
        // 回合开始触发的反击先出队，行动后再恢复选招或收尾。
        if !self.state.can_start_action()
            || self.state.has_ready_request()
            || !self.state.death_rattles.is_empty()
            || !self.state.pending_phases.is_empty()
            || self.state.refill_queue()?
        {
            return Ok(());
        }
        self.resume_form_turn(automatic)
    }

    pub(super) fn resume_form_turn(&mut self, automatic: bool) -> Result<(), String> {
        let form = self.state.form.as_mut().ok_or("missing form turn")?;
        form.selecting = false;
        let actor = form.entity;
        if form.remaining == 0 || form.lethal {
            self.state.finish_form()?;
        } else if self.state.can_execute_request(actor) {
            self.state.extra_tier = 0;
            return self.decide_or_pause(DecisionPoint::ExtraTurn, Some(actor), automatic);
        }
        self.close_extra_turn(actor);
        Ok(())
    }

    /// 已出队的请求失效后允许监听清理准备状态。保留原动作名，避免开始监听换表后误认新技能。
    fn abort_insert_action(
        &mut self,
        actor: UnitId,
        skill: Option<&Action>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let event = BattleEvent::InsertActionAbort;
        if !self.state.listeners.observes(event) {
            return Ok(());
        }
        match skill {
            Some(action) => {
                self.state
                    .dispatch_action_event(event, actor.into(), (&action.id).into(), target)
            }
            None => self.state.dispatch(event, Some(actor), None),
        }
    }

    /// 预选和现场选招共用开始事件。开始后失去行动资格的回合仍需配对收尾。
    fn begin_extra_turn(
        &mut self,
        actor: UnitId,
        policy: TargetPolicy,
        selected: Option<&PlannedAction<'input>>,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<bool, String> {
        self.phase = Phase::Boundary(InsertWindow::Open);
        self.open_extra_turn(actor, policy, selected.is_some())?;
        let active = self.settle_turn_start(actor, cancel)?;
        if matches!(self.phase, Phase::Finished(..)) {
            return Ok(false);
        }
        if active
            && self.state.can_execute_request(actor)
            && selected.is_none_or(|plan| self.state.can_resume(plan))
        {
            self.state.extra_tier = 0;
            return Ok(true);
        }
        if selected.is_some() {
            // 作废时记录未付款的余额。
            self.state
                .record_insert_start(actor, RequestKind::ExtraTurn, true);
            trace!(self.state, "request_invalid", actor, None);
        }
        if self.state.can_start_action() && policy != TargetPolicy::ResumeTurn {
            self.abort_insert_action(
                actor,
                selected.map(PlannedAction::definition),
                selected.and_then(PlannedAction::target),
            )?;
        }
        self.close_extra_turn(actor);
        Ok(false)
    }

    /// 入队后战场可能改变，按执行时的权限、目标和可用资源结算。
    pub(super) fn execute_request(
        &mut self,
        request: state::Ability,
        automatic: bool,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<(), String> {
        let mut request = match request {
            state::Ability::Phase(i) => return self.state.switch_phase(i),
            state::Ability::Unit(p) => p,
        };
        if !self.state.bind_request_owner(&mut request) {
            return Ok(());
        }
        let actor = request.actor;
        let kind = request.kind;
        let policy = request.target_policy;
        if kind == RequestKind::InsertEffects {
            return self.state.execute_insert_effects(request);
        }
        let can_execute = self.state.can_execute_request(actor);
        if let TargetPolicy::SaveTurn(key) = policy {
            if self.state.units[actor].alive()
                && (!can_execute || !self.state.has_selectable_enemy(actor))
            {
                return self
                    .state
                    .apply_bound_modifier(actor, key, Target::SelfUnit);
            }
        }
        if !can_execute {
            trace!(self.state, "request_invalid", actor, None);
            if request.summon.is_some() || policy == TargetPolicy::ResumeTurn {
                return Ok(());
            }
            let skill = request
                .action
                .map(|slot| self.state.action_table(actor).get(slot));
            return self.abort_insert_action(actor, skill, request.primary_target);
        }

        let Some(action) = request.action else {
            if kind != RequestKind::ExtraTurn {
                return Err("request has no preselected action".into());
            }
            if !self.begin_extra_turn(actor, policy, None, cancel)? {
                return Ok(());
            }
            if policy == TargetPolicy::AssistTurn {
                // 沿用续选窗口，终结技可以先插入，恢复时不重复触发回合开始。
                self.state
                    .continuations
                    .push((DecisionPoint::ExtraTurn, actor, 0, true));
                return Ok(());
            }
            self.assist_turn = false;
            return self.decide_or_pause(DecisionPoint::ExtraTurn, Some(actor), automatic);
        };
        if let Some(summon) = request.summon {
            debug_assert_eq!(action, ActionId(0));
            self.phase = Phase::Boundary(InsertWindow::Open);
            return self.start_action(ResumeAction::Summon(summon.inserted()), automatic);
        }
        let Some(plan) = self.state.plan_request(&request)? else {
            let skill = self.state.action_table(actor).get(action);
            return self.abort_insert_action(actor, Some(skill), request.primary_target);
        };
        if kind == RequestKind::ExtraTurn {
            if !self.begin_extra_turn(actor, policy, Some(&plan), cancel)? {
                return Ok(());
            }
        } else if !self.state.can_resume(&plan) {
            // 已作废的请求直接执行取消或复放策略，不打开新的登记窗口。
            return self.deliver_action(plan);
        }
        self.phase = Phase::Boundary(InsertWindow::Open);
        self.start_action(ResumeAction::Planned(plan), automatic)
    }

    /// 恢复后只处理回合归属和中止通知。动作模块在最后一次资格检查后接管目标与付款。
    pub(super) fn deliver_action(&mut self, plan: PlannedAction<'input>) -> Result<(), String> {
        let turn = plan.turn();
        if let Some((user, DecisionPoint::NormalTurn)) = turn {
            debug_assert!(self
                .state
                .timeline
                .natural_turn()
                .is_some_and(|turn| turn.selecting() && turn.actor() == user));
            self.state.timeline.resolve_natural_turn();
        }
        let actor = plan.operation().actor();
        let skill = plan.definition();
        let primary = plan.target();
        let extra = plan.extra_request();
        if extra {
            self.assist_turn = false;
        }
        match self.state.deliver(plan)? {
            Delivery::Turn(assist) => {
                let (user, point) = turn.ok_or("missing turn selection")?;
                self.pending_assist = assist;
                self.finish_turn_action(point, user)
            }
            Delivery::Cancelled => {
                if let Some((user, point)) = turn {
                    return self.finish_turn_action(point, user);
                }
                if extra {
                    self.state
                        .record_insert_start(actor, RequestKind::ExtraTurn, true);
                }
                self.abort_insert_action(actor, Some(skill), primary)?;
                if extra {
                    self.close_extra_turn(actor);
                }
                Ok(())
            }
            Delivery::ReplayedAsTurn => Ok(()),
            Delivery::Request { point, start } => {
                if let CastStart::Invalidated(target) = start {
                    self.abort_insert_action(actor, Some(skill), primary.or(target))?;
                }
                if let Some(point) = point {
                    return self.finish_turn_action(point, actor);
                }
                Ok(())
            }
        }
    }

    /// 若本次行动触发亡语，等亡语结算后再结束插入回合。
    pub(super) fn finish_or_defer_inserted_turn(&mut self, actor: UnitId) {
        if self.state.death_rattles.is_empty() {
            self.end_inserted_turn(actor);
        } else {
            self.phase = Phase::EndInsertedTurn(actor);
        }
    }

    pub(super) fn end_inserted_turn(&mut self, _actor: UnitId) {
        trace!(self.state, "extra_turn_end", _actor, None);
        self.phase = Phase::Boundary(InsertWindow::Open);
    }

    /// 按入队顺序处理亡语，再检查全灭、补位和后续行动。
    pub(super) fn drain_death_rattles(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<bool, String> {
        while let Some(pending) = self.state.death_rattles.pop_front() {
            let PendingDeathRattle {
                owner,
                action: _action,
                source,
            } = pending;
            #[cfg(feature = "diagnostics")]
            let action_id = &self.state.units[owner].spec.actions.get(_action).id;
            let invalid = source.is_some_and(|i| !self.state.is_primary_enemy(owner, i));
            if !invalid && self.stop_before_action(cancel) {
                return Ok(true);
            }
            trace!(
                self.state,
                if invalid {
                    "death_rattle_target_invalid"
                } else {
                    "death_rattle_start"
                },
                owner,
                source,
                action_id.as_str()
            );
            if invalid {
                continue;
            }
            self.state.cast_death_rattle(pending)?;
        }
        Ok(false)
    }
}
