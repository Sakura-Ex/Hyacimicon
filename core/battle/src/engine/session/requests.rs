//! 处理已经出队的插入请求、额外回合收尾和亡语。请求的优先级由 State::ready_request 决定。
use super::*;
use operations::CastStart;
use state::TargetPolicy;

impl<F: DamageFormula> SessionCore<'_, F> {
    /// 预选回合在扣费或作废时记录余额，现场选招在回合开始时记录。
    fn record_insert_start(&mut self, _actor: UnitId, _kind: RequestKind, _preselected: bool) {
        trace!(
            self.state,
            if _kind == RequestKind::ExtraTurn {
                "extra_turn_start"
            } else {
                "ultimate_turn_start"
            },
            _actor,
            None,
            None,
            _preselected.then(|| self.state.units[_actor].request_balance(_kind))
        );
    }

    /// 先登记回合持有人，开始监听内触发的动作也能读取本回合归属。
    fn open_extra_turn(
        &mut self,
        actor: UnitId,
        policy: TargetPolicy,
        preselected: bool,
    ) -> Result<(), String> {
        if !preselected {
            self.record_insert_start(actor, RequestKind::ExtraTurn, false);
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
        selected: Option<(ActionId, &Action, Option<UnitId>)>,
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
            && selected.is_none_or(|(slot, action, target)| {
                self.state.action_table(actor).still_binds(slot, action)
                    && self.state.affordable(actor, slot, CastMode::Normal)
                    && (self
                        .state
                        .selection(actor, slot)
                        .required_enemy_mark
                        .is_none()
                        || target.is_none_or(|i| self.state.accepts_primary(actor, slot, i)))
            })
        {
            self.state.extra_tier = 0;
            return Ok(true);
        }
        if selected.is_some() {
            // 作废时记录未付款的余额。
            self.record_insert_start(actor, RequestKind::ExtraTurn, true);
            trace!(self.state, "request_invalid", actor, None);
        }
        if self.state.can_start_action() && policy != TargetPolicy::ResumeTurn {
            self.abort_insert_action(
                actor,
                selected.map(|(_, skill, _)| skill),
                selected.and_then(|(_, _, target)| target),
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
        let request = match request {
            state::Ability::Phase(i) => return self.state.switch_phase(i),
            state::Ability::Unit(p) => p,
        };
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
        if let Some(i) = request.summon {
            debug_assert_eq!(action, ActionId(0));
            self.phase = Phase::Boundary(InsertWindow::Open);
            return self.start_action(ResumeAction::Summon(i), automatic);
        }
        let skill = self.state.action_table(actor).get(action);
        let watched = self.state.request_watch(&request);
        if let Some(index) = watched {
            if !self.state.watch_can_cast(index)? {
                trace!(
                    self.state,
                    "request_invalid",
                    actor,
                    None,
                    skill.id.as_str()
                );
                return self.abort_insert_action(actor, Some(skill), request.primary_target);
            }
        }
        let mut primary = request.primary_target;
        let replay = policy == TargetPolicy::ReplayUltimate;
        if replay {
            primary = primary.filter(|&i| {
                self.state.action_targets(actor, action).selectable(i)
                    && self.state.primary_rule_matches(actor, action, i)
            });
        }
        if let Some(i) = watched.and_then(|i| self.state.listeners.persistent[i].ordered) {
            primary = self.state.ordered_target(i, primary)?;
            if primary.is_none() {
                return self.abort_insert_action(actor, Some(skill), request.primary_target);
            }
        }
        let mode = match kind {
            RequestKind::Ultimate | RequestKind::FollowUp => CastMode::Normal,
            RequestKind::ExtraTurn => CastMode::ExtraTurn(None),
            RequestKind::FreeUltimate => CastMode::FreeUltimate,
            RequestKind::ExtraSkill => CastMode::ExtraSkill {
                copy_can_repeat: policy == TargetPolicy::EnemyOrRandom,
            },
            RequestKind::InsertEffects => unreachable!("pure effects are handled before actions"),
        };
        if mode == CastMode::FreeUltimate && skill.kind != ActionKind::Ultimate {
            return Err("free ultimate requires an ultimate action".into());
        }
        let selection = self.state.selection(actor, action);
        if self
            .state
            .basic_enhancement(actor)
            .is_some_and(|rule| rule.contains(&action))
            || selection.preparation.is_some()
        {
            return Err("a selection control cannot be a requested action".into());
        }
        let reselect = matches!(
            policy,
            TargetPolicy::EnemyOrRandom
                | TargetPolicy::ExtraSkillFromCopy
                | TargetPolicy::AllyCounter {
                    on_invalid: CounterFallback::RandomEnemy,
                    ..
                }
        );
        let marked = selection.required_enemy_mark.is_some();
        if !reselect && primary.is_some_and(|i| !self.state.queued_target_valid(actor, action, i)) {
            trace!(self.state, "request_target_invalid", actor, primary);
            return self.abort_insert_action(actor, Some(skill), primary);
        }
        // 额外回合开始可以补充代付资源，须在支付检查和随机改选之前结算。
        if kind == RequestKind::ExtraTurn {
            if !self.begin_extra_turn(actor, policy, Some((action, skill, primary)), cancel)? {
                return Ok(());
            }
        } else if !self.state.affordable(actor, action, mode) {
            if replay {
                return self.state.request_replay_turn(actor);
            }
            trace!(self.state, "request_invalid", actor, None);
            return self.abort_insert_action(actor, Some(skill), primary);
        }
        // 先核对执行资格，作废的请求不推进随机流。
        if reselect
            && !primary.is_some_and(|i| {
                self.state.units[actor].ally != self.state.units[i].ally
                    && self.state.queued_target_valid(actor, action, i)
            })
        {
            // 额外战技需要在施放前补齐绑定，否则空目标会按无主目标群攻处理。
            primary = if marked {
                self.state.marked_enemy(actor, action)
            } else {
                self.state.forced_or_random_enemy(actor, action)?
            };
            if primary.is_none() {
                trace!(
                    self.state,
                    "request_target_invalid",
                    actor,
                    request.primary_target,
                    skill.id.as_str()
                );
                return self.abort_insert_action(actor, Some(skill), request.primary_target);
            }
        }
        self.phase = Phase::Boundary(InsertWindow::Open);
        let op = BoundOperation { actor, action };
        self.start_action(
            ResumeAction::Request(op, kind, mode, primary, watched),
            automatic,
        )
    }

    pub(super) fn cast_request(
        &mut self,
        op: BoundOperation,
        kind: RequestKind,
        mut mode: CastMode,
        primary: Option<UnitId>,
        watched: Option<usize>,
    ) -> Result<(), String> {
        let BoundOperation { actor, action } = op;
        let skill = self.state.action_table(actor).get(action);
        let inserted = matches!(
            kind,
            RequestKind::Ultimate | RequestKind::FreeUltimate | RequestKind::ExtraTurn
        );
        if inserted {
            // 有复制窗口的预选动作等副本结束后再付费。其余预选沿用既有扣费和记录顺序。
            if mode != CastMode::FreeUltimate && !self.state.can_copy_action(actor, action, mode) {
                let paid = self.state.pay(actor, skill, mode)?;
                mode = if kind == RequestKind::ExtraTurn {
                    CastMode::ExtraTurn(Some(paid))
                } else {
                    CastMode::Prepaid(paid)
                };
            }
            self.record_insert_start(actor, kind, true);
        }
        let start = if kind == RequestKind::ExtraTurn {
            self.assist_turn = false;
            self.state.cast_turn(actor, action, mode, primary)?
        } else if inserted
            && self
                .state
                .try_start_segments(actor, action, mode, primary)?
        {
            return self.finish_turn_action(DecisionPoint::Insert, actor);
        } else {
            if let Some(index) = watched {
                self.state.listeners.persistent[index].running = true;
            }
            let start = self.state.cast_slot(actor, action, mode, primary)?;
            if let Some(index) = watched {
                self.state.listeners.persistent[index].running = false;
            }
            start
        };
        if let CastStart::Invalidated(target) = start {
            // 优先沿用请求选定的主目标，未指定时使用复制窗口打开前绑定的目标。
            self.abort_insert_action(actor, Some(skill), primary.or(target))?;
        }
        if kind == RequestKind::ExtraTurn {
            return self.finish_turn_action(DecisionPoint::ExtraTurn, actor);
        } else if inserted {
            return self.finish_turn_action(DecisionPoint::Insert, actor);
        }
        Ok(())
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
        while let Some(PendingDeathRattle {
            owner,
            action,
            source,
        }) = self.state.death_rattles.pop_front()
        {
            #[cfg(feature = "diagnostics")]
            let action_id = &self.state.units[owner].spec.actions.get(action).id;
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
            // 登记时已确认该动作没有资源消耗或收益。
            let mode = if source.is_some() {
                CastMode::Prepaid(0)
            } else {
                CastMode::UntargetedDeathRattle
            };
            self.state.act(owner, action, mode, source)?;
        }
        Ok(false)
    }
}
