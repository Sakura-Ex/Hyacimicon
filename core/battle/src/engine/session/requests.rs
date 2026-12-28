//! 处理已经出队的插入请求、额外回合收尾和亡语。请求的优先级由 State::ready_request 决定。
use super::*;

impl<F: DamageFormula> SessionCore<'_, F> {
    /// 先登记回合持有人，开始监听内触发的动作也能读取本回合归属。
    fn open_extra_turn(
        &mut self,
        actor: UnitId,
        policy: state::TargetPolicy,
    ) -> Result<(), String> {
        self.state.extra_turns.push(state::ExtraTurn {
            owner: actor,
            roster_spent: 0,
            preparations: Vec::new(),
            elation: None,
        });
        if let state::TargetPolicy::ElationTurn { source, bonus } = policy {
            self.state.start_elation_turn(source, actor, bonus)?;
        }
        self.state
            .dispatch(BattleEvent::ExtraTurnStart, Some(actor), None)
    }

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
        self.open_extra_turn(actor, state::TargetPolicy::Normal)?;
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
        actor: UnitId,
        policy: state::TargetPolicy,
        selected: Option<(ActionId, &Action, Option<UnitId>)>,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<bool, String> {
        self.phase = Phase::Boundary(InsertWindow::Open);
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
        self.open_extra_turn(actor, policy)?;
        let active = self.settle_turn_start(actor, cancel)?;
        if matches!(self.phase, Phase::Finished(..)) {
            return Ok(false);
        }
        if active
            && self.state.can_execute_request(actor)
            && selected.is_none_or(|(slot, action, target)| {
                self.state.units[actor.index()]
                    .spec
                    .actions
                    .still_binds(slot, action)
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
            trace!(
                self.state,
                "extra_turn_start",
                actor,
                None,
                None,
                Some(self.state.units[actor.index()].energy),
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
        request: state::Ability,
        automatic: bool,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<(), String> {
        let request = match request {
            state::Ability::Phase(i) => return self.state.switch_phase(i),
            state::Ability::Unit(p) => p,
        };
        let actor = request.actor;
        if request.kind == RequestKind::InsertEffects {
            return self.state.execute_insert_effects(request);
        }
        if let state::TargetPolicy::SaveTurn(key) = request.target_policy {
            if self.state.units[actor.index()].alive()
                && (!self.state.can_execute_request(actor)
                    || !self.state.has_selectable_enemy(actor))
            {
                return self
                    .state
                    .apply_bound_modifier(actor, key, Target::SelfUnit);
            }
        }
        if !self.state.can_execute_request(actor) {
            trace!(self.state, "request_invalid", actor, None, None, None, None);
            return Ok(());
        }

        let Some(action) = request.action else {
            if request.kind != RequestKind::ExtraTurn {
                return Err("request has no preselected action".into());
            }
            if !self.begin_extra_turn(actor, request.target_policy, None, cancel)? {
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
            self.phase = Phase::Boundary(InsertWindow::Open);
            if self.pause_before_action(ResumeAction::Summon(i), automatic)? {
                return Ok(());
            }
            return self.state.act_summon(i);
        }
        let skill = self.state.units[actor.index()].spec.actions.get(action);
        let watched = if let Some(index) = self.state.request_watch(&request) {
            if !self.state.watch_can_cast(index)? {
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
        let mut primary = request.primary_target;
        let replay = request.target_policy == state::TargetPolicy::ReplayUltimate;
        if replay {
            primary = primary.filter(|&i| {
                self.state.selectable_for_action(actor, action, i)
                    && self.state.primary_rule_matches(actor, action, i)
            });
        }
        if let Some(i) = watched.and_then(|i| self.state.listeners.persistent[i].ordered) {
            primary = self.state.ordered_target(i, primary)?;
            if primary.is_none() {
                return Ok(());
            }
        }
        let mode = match request.kind {
            RequestKind::Ultimate | RequestKind::FollowUp => CastMode::Normal,
            RequestKind::ExtraTurn => CastMode::ExtraTurn(None),
            RequestKind::FreeUltimate => CastMode::FreeUltimate,
            RequestKind::ExtraSkill => CastMode::ExtraSkill {
                copy_can_repeat: request.target_policy == state::TargetPolicy::EnemyOrRandom,
            },
            RequestKind::InsertEffects => unreachable!("pure effects are handled before actions"),
        };
        if mode == CastMode::FreeUltimate && skill.kind != ActionKind::Ultimate {
            return Err("free ultimate requires an ultimate action".into());
        }
        if self
            .state
            .basic_enhancement(actor)
            .is_some_and(|rule| rule.contains(&action))
            || self.state.selection(actor, action).preparation.is_some()
        {
            return Err("a selection control cannot be a requested action".into());
        }
        let reselect = matches!(
            request.target_policy,
            state::TargetPolicy::EnemyOrRandom
                | state::TargetPolicy::ExtraSkillFromCopy
                | state::TargetPolicy::AllyCounter {
                    on_invalid: CounterFallback::RandomEnemy,
                    ..
                }
        );
        let marked = self
            .state
            .selection(actor, action)
            .required_enemy_mark
            .is_some();
        if !reselect && primary.is_some_and(|i| !self.state.queued_target_valid(actor, action, i)) {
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
            if !self.begin_extra_turn(
                actor,
                request.target_policy,
                Some((action, skill, primary)),
                cancel,
            )? {
                return Ok(());
            }
        } else if !self.state.affordable(actor, action, mode) {
            if replay {
                return self.state.request_replay_turn(actor);
            }
            trace!(self.state, "request_invalid", actor, None, None, None, None);
            return Ok(());
        }
        // 先核对执行资格，作废的请求不推进随机流。
        if reselect
            && !primary.is_some_and(|i| {
                self.state.units[actor.index()].ally != self.state.units[i.index()].ally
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
                    Some(&skill.id),
                    None,
                    None
                );
                return Ok(());
            }
        }
        self.phase = Phase::Boundary(InsertWindow::Open);
        if !automatic
            && self.state.player_control()
            && self.pause_before_action(
                ResumeAction::Request(request.clone(), action, mode, primary, watched),
                automatic,
            )?
        {
            return Ok(());
        }
        self.cast_request(request, action, mode, primary, watched)
    }

    pub(super) fn cast_request(
        &mut self,
        request: Pending,
        action: ActionId,
        mut mode: CastMode,
        primary: Option<UnitId>,
        watched: Option<usize>,
    ) -> Result<(), String> {
        let actor = request.actor;
        let skill = self.state.units[actor.index()].spec.actions.get(action);
        let inserted = matches!(
            request.kind,
            RequestKind::Ultimate | RequestKind::FreeUltimate | RequestKind::ExtraTurn
        );
        if inserted {
            // 有复制窗口的预选动作等副本结束后再付费。其余预选沿用既有扣费和记录顺序。
            if mode != CastMode::FreeUltimate && !self.state.can_copy_action(actor, action, mode) {
                let paid = self.state.pay(actor, skill, mode)?;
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
                Some(self.state.units[actor.index()].request_balance(request.kind)),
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
    pub(super) fn finish_or_defer_inserted_turn(&mut self, actor: UnitId) {
        if self.state.death_rattles.is_empty() {
            self.end_inserted_turn(actor);
        } else {
            self.phase = Phase::EndInsertedTurn(actor);
        }
    }

    pub(super) fn end_inserted_turn(&mut self, _actor: UnitId) {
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
            let action_id = &self.state.units[owner.index()].spec.actions.get(action).id;
            if source.is_some_and(|i| !self.state.is_primary_enemy(owner, i)) {
                trace!(
                    self.state,
                    "death_rattle_target_invalid",
                    owner,
                    source,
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
                source,
                Some(action_id),
                None,
                None
            );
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
