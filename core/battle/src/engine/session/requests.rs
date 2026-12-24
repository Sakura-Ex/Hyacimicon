//! 处理已经出队的插入请求、额外回合收尾和亡语。请求的优先级由 State::ready_request 决定。
use super::*;

impl<F: DamageFormula> SessionCore<'_, F> {
    pub(super) fn start_form_turn(&mut self, automatic: bool) -> Result<(), String> {
        let actor = self.state.begin_form_turn()?;
        trace!(
            self.state,
            "extra_turn_start",
            actor,
            None,
            None,
            None,
            None
        );
        self.state
            .dispatch(BattleEvent::ExtraTurnStart, Some(actor), None)?;
        // 回合开始触发的反击先出队，行动后再恢复选招或收尾。
        if !self.can_start_action()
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
            self.close_extra_turn(actor);
        } else if self.state.can_execute_request(actor) {
            self.state.extra_tier = 0;
            self.decide_or_pause(DecisionPoint::ExtraTurn, Some(actor), automatic)?;
        } else {
            self.close_extra_turn(actor);
        }
        Ok(())
    }

    /// 预选和现场选招共用开始事件。开始后失去行动资格的回合仍需配对收尾。
    fn begin_extra_turn(
        &mut self,
        actor: usize,
        selected: Option<(ActionId, &Action)>,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<bool, String> {
        if selected.is_none() {
            trace!(
                self.state,
                "extra_turn_start",
                actor,
                None,
                None,
                None,
                None
            );
        }
        self.state
            .dispatch(BattleEvent::ExtraTurnStart, Some(actor), None)?;
        let active = self.settle_turn_start(actor, cancel)?;
        if matches!(self.phase, Phase::Finished(..)) {
            return Ok(false);
        }
        if active
            && self.state.can_execute_request(actor)
            && selected.is_none_or(|(slot, action)| {
                self.state.units[actor]
                    .spec
                    .actions
                    .still_binds(slot, action)
                    && self.state.affordable(actor, action, CastMode::Normal)
            })
        {
            self.state.extra_tier = 0;
            return Ok(true);
        }
        if selected.is_some() {
            // 成功的预选沿用付款后的余额。作废时记录未付款的余额。
            trace!(
                self.state,
                "extra_turn_start",
                actor,
                None,
                None,
                Some(self.state.units[actor].energy),
                None
            );
            trace!(self.state, "request_invalid", actor, None, None, None, None);
        }
        self.close_extra_turn(actor);
        Ok(false)
    }

    /// 入队后战场可能改变，按执行时的权限、目标和可用资源结算。
    pub(super) fn execute_request(
        &mut self,
        request: Pending,
        automatic: bool,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<(), String> {
        let actor = request.actor;
        if !self.state.can_execute_request(actor) {
            trace!(self.state, "request_invalid", actor, None, None, None, None);
            return Ok(());
        }

        let Some(action) = request.action else {
            if request.kind != RequestKind::ExtraTurn {
                return Err("request has no preselected action".into());
            }
            if !self.begin_extra_turn(actor, None, cancel)? {
                return Ok(());
            }
            if request.target_policy == state::TargetPolicy::AssistTurn {
                // 沿用续选窗口，终结技可以先插入，恢复时不重复触发回合开始。
                self.state
                    .continuations
                    .push((DecisionPoint::ExtraTurn, actor, 0, true));
                self.phase = Phase::Boundary(InsertWindow::Open);
                return Ok(());
            }
            self.assist_turn = false;
            return self.decide_or_pause(DecisionPoint::ExtraTurn, Some(actor), automatic);
        };
        if let Some(i) = request.summon {
            debug_assert_eq!(action, ActionId(0));
            return self.state.act_summon(i);
        }
        let skill = self.state.units[actor].spec.actions.get(action);
        let watched = if let Some(index) = self.state.request_watch(&request) {
            if !self.state.watch_ready(index)? {
                trace!(
                    self.state,
                    "request_invalid",
                    actor,
                    None,
                    Some(&skill.id),
                    None,
                    None
                );
                return Ok(());
            }
            Some(index)
        } else {
            None
        };
        let mut mode = match request.kind {
            RequestKind::Ultimate | RequestKind::ExtraTurn | RequestKind::FollowUp => {
                CastMode::Normal
            }
            RequestKind::FreeUltimate => CastMode::FreeUltimate,
            RequestKind::ExtraSkill => CastMode::ExtraSkill,
            RequestKind::EmergencyHeal => {
                let caster = &self.state.units[actor];
                if self.state.mutual_controlled(actor)
                    || caster.modifiers.restricted(Permission::FollowUp)
                {
                    return Ok(());
                }
                if request.primary_target.is_some_and(|i| {
                    !self.state.selectable(actor, i)
                        || self.state.units[i].ally != caster.ally
                        || !self.state.units[i].on_row(BattleRow::Front)
                }) {
                    // 锁定目标失效时解除锁定，续接请求只重选一次。
                    return self.state.enqueue(Pending {
                        primary_target: None,
                        ..request
                    });
                }
                let Some(target) = request
                    .primary_target
                    .or_else(|| self.state.emergency_target(actor, action))
                else {
                    return Ok(());
                };
                // 急救只触发效果，避免额外分派战技、追击和动作结束事件。
                if let Some(index) = watched {
                    self.state.record_resolution(caster.spec.id, &skill.id)?;
                    self.state.listeners.persistent[index].running = true;
                }
                let previous = self.state.bound_target.replace(target);
                let result = self.state.apply_effects(actor, &skill.id, &skill.effects);
                self.state.bound_target = previous;
                if let Some(index) = watched {
                    self.state.listeners.persistent[index].running = false;
                }
                return result;
            }
        };
        if mode == CastMode::FreeUltimate && skill.kind != ActionKind::Ultimate {
            return Err("free ultimate requires an ultimate action".into());
        }
        if self
            .state
            .basic_enhancement(actor)
            .is_some_and(|rule| rule.is_control(skill))
        {
            return Err("a selection control cannot be a requested action".into());
        }
        let mut primary = request.primary_target;
        let reselect = matches!(
            request.target_policy,
            state::TargetPolicy::EnemyOrRandom
                | state::TargetPolicy::AllyCounter {
                    on_invalid: CounterFallback::RandomEnemy,
                    ..
                }
        );
        if !reselect && primary.is_some_and(|i| !self.state.selectable(actor, i)) {
            trace!(
                self.state,
                "request_target_invalid",
                actor,
                primary,
                None,
                None,
                None
            );
            return Ok(());
        }
        // 额外回合开始可以补充代付资源，须在支付检查和随机改选之前结算。
        if request.kind == RequestKind::ExtraTurn {
            if !self.begin_extra_turn(actor, Some((action, skill)), cancel)? {
                return Ok(());
            }
        } else if !self.state.affordable(actor, skill, mode) {
            trace!(self.state, "request_invalid", actor, None, None, None, None);
            return Ok(());
        }
        // 先核对执行资格，作废的请求不推进随机流。
        if reselect && !primary.is_some_and(|i| self.state.is_primary_enemy(actor, i)) {
            primary = self
                .state
                .targets(actor, &skill.id, Target::EnemyRandomUniform)?
                .next();
            if primary.is_none() {
                trace!(
                    self.state,
                    "request_target_invalid",
                    actor,
                    request.primary_target,
                    Some(&skill.id),
                    None,
                    None
                );
                return Ok(());
            }
        }
        let inserted = matches!(
            request.kind,
            RequestKind::Ultimate | RequestKind::FreeUltimate | RequestKind::ExtraTurn
        );
        if inserted {
            if mode != CastMode::FreeUltimate {
                let paid = self.state.pay(actor, skill, mode);
                mode = if request.kind == RequestKind::ExtraTurn {
                    CastMode::ExtraTurn(Some(paid))
                } else {
                    CastMode::Prepaid(paid)
                };
            }
            trace!(
                self.state,
                if request.kind != RequestKind::ExtraTurn {
                    "ultimate_turn_start"
                } else {
                    "extra_turn_start"
                },
                actor,
                None,
                None,
                Some(self.state.units[actor].request_balance(request.kind)),
                None
            );
        }
        if request.kind == RequestKind::ExtraTurn {
            self.assist_turn = false;
            self.state.act_turn(actor, action, mode, primary)?;
            self.finish_turn_action(DecisionPoint::ExtraTurn, actor);
            return Ok(());
        }
        if let Some(rule) = self.state.combo(actor, action).filter(|_| inserted) {
            self.state.start_combo(actor, action, mode, primary, rule)?;
            if self.state.segment.is_some() {
                self.phase = Phase::Segment;
                return Ok(());
            }
        } else if inserted && self.state.charge_sequence(actor, action).is_some() {
            self.state.start_sequence(actor, action, mode)?;
            if self.state.segment.is_some() {
                self.phase = Phase::Segment;
                return Ok(());
            }
        } else if let Some(first) = skill.next_target_segment(0).filter(|_| inserted) {
            self.state.start_segments(actor, action, mode, first)?;
            if self.state.segment.is_some() {
                self.phase = Phase::Segment;
                return Ok(());
            }
        } else {
            if let Some(index) = watched {
                self.state.listeners.persistent[index].running = true;
            }
            self.state.act(actor, action, mode, primary)?;
            if let Some(index) = watched {
                self.state.listeners.persistent[index].running = false;
            }
        }
        if inserted {
            self.finish_or_defer_inserted_turn(actor);
        }
        Ok(())
    }

    /// 若本次行动触发亡语，等亡语结算后再结束插入回合。
    pub(super) fn finish_or_defer_inserted_turn(&mut self, actor: usize) {
        if self.state.death_rattles.is_empty() {
            self.end_inserted_turn(actor);
        } else {
            self.phase = Phase::EndInsertedTurn(actor);
        }
    }

    pub(super) fn end_inserted_turn(&mut self, _actor: usize) {
        trace!(self.state, "extra_turn_end", _actor, None, None, None, None);
        self.phase = Phase::Boundary(InsertWindow::Open);
    }

    /// 按入队顺序处理亡语，再检查全灭、补位和后续行动。
    pub(super) fn drain_death_rattles(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<bool, String> {
        while let Some(request) = self.state.death_rattles.pop_front() {
            let PendingDeathRattle {
                owner,
                action,
                source,
            } = request;
            #[cfg(feature = "diagnostics")]
            let action_id = &self.state.units[owner].spec.actions.get(action).id;
            if !self.state.is_primary_enemy(owner, source) {
                trace!(
                    self.state,
                    "death_rattle_target_invalid",
                    owner,
                    Some(source),
                    Some(action_id),
                    None,
                    None
                );
                continue;
            }
            if self.stop_before_action(cancel) {
                return Ok(true);
            }
            trace!(
                self.state,
                "death_rattle_start",
                owner,
                Some(source),
                Some(action_id),
                None,
                None
            );
            // 登记时已确认该动作没有资源消耗或收益。
            self.state
                .act(owner, action, CastMode::Prepaid(0), Some(source))?;
        }
        Ok(false)
    }
}
