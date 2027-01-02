//! 对外步骤结束后，先结清会改变战果和行动资格的响应，再交还调度权。
use super::*;

/// 本次全灭检查的结果。下一次行动或监听器执行后重新判定。
#[derive(PartialEq, Eq)]
enum FieldStatus {
    Active,
    WaveCleared,
    Finished,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldPoint {
    /// 一次行动、队列请求或结束监听完成。已开始的时刻在补位后优先续放。
    Boundary,
    /// 开始监听或自然恢复结束，准备为当前层取得首次选招资格。
    Opening,
    /// 轮次结束先判战果。补位和补控留在轮次切换后的调度边界。
    CycleEnd,
}

/// 开场后的唯一交接结果。战斗已经结束时，不再进入回合收尾或中止监听。
pub(super) enum TurnStart {
    Select(TurnSelection),
    Close,
    Finished,
}

impl<F: DamageFormula> SessionCore<'_, F> {
    /// 同批阶段切换和亡语互相触发时，等双方都结清后再判战果。
    /// 补控、入场、持续响应都能再触发这一批结算。每次回到队首，重读当前场面。
    fn settle_field(
        &mut self,
        point: FieldPoint,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<FieldStatus, String> {
        let initial_actions = self.state.actions;
        loop {
            self.state.settle_enemy_phases()?;
            while !self.state.death_rattles.is_empty() {
                if self.drain_death_rattles(cancel)? {
                    return Ok(FieldStatus::Finished);
                }
                self.state.settle_enemy_phases()?;
            }
            if point == FieldPoint::CycleEnd {
                return Ok(self.settle_elimination());
            }

            self.state.refresh_control()?;
            if !self.state.death_rattles.is_empty() || !self.state.pending_phases.is_empty() {
                self.budget.check(&self.state)?;
                continue;
            }
            let status = self.settle_elimination();
            if status == FieldStatus::Finished {
                return Ok(status);
            }
            if let Phase::EndInsertedTurn(actor) = self.phase {
                self.end_inserted_turn(actor);
            }
            if status == FieldStatus::WaveCleared {
                return Ok(status);
            }

            // 亡语是独立动作。开场期间若已占用额度，在交还原回合前检查取消。
            // 用完动作数时仍需允许已开始的额外回合派发结束事件。
            if point == FieldPoint::Opening
                && self.state.actions != initial_actions
                && self.state.actions < self.state.input.max_actions
                && cancel()
            {
                self.interrupt(Termination::Cancelled);
                return Ok(FieldStatus::Finished);
            }
            if self.state.refill_queue()? {
                self.budget.check(&self.state)?;
                continue;
            }
            if self.state.independents.paused_moment.is_some() {
                return Ok(status);
            }
            if self.resolve_ready_effects()? {
                self.budget.check(&self.state)?;
                continue;
            }
            if self.state.exhausted {
                self.conclude(
                    Outcome::Defeat,
                    Termination::AvBudgetExhausted,
                    self.state.wave,
                );
                return Ok(FieldStatus::Finished);
            }
            return Ok(status);
        }
    }

    /// 取得当前层的首次选招资格。清场时交回公共边界，旧回合不向下一波选招。
    pub(super) fn settle_turn_start(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<TurnStart, String> {
        Ok(match self.settle_field(FieldPoint::Opening, cancel)? {
            FieldStatus::Active => self
                .state
                .turn_selection()
                .map_or(TurnStart::Close, TurnStart::Select),
            FieldStatus::WaveCleared => TurnStart::Close,
            FieldStatus::Finished => TurnStart::Finished,
        })
    }

    /// 开始选招与行动后沿用同一顺序。一次处理一个就绪效果或解除限制的实体，再重新结算战场。
    fn resolve_ready_effects(&mut self) -> Result<bool, String> {
        if self.state.apply_ready_effects()? {
            return Ok(true);
        }
        // 一次派发一名主体，允许监听改变战场后先收尾，再复查下一名。
        // 待执行追击仍在队列中，角色可以按动作去重。没有订阅时跳过扫描。
        let restored = BattleEvent::FollowUpReadyAfterControl;
        if self.state.listeners.observes(restored) {
            for index in 0..self.state.public_order.len() {
                let actor = self.state.public_order[index];
                let unit = &self.state.units[actor];
                if !unit.modifiers.follow_up_recovered() {
                    continue;
                }
                let alive = unit.alive();
                if alive
                    && (!self.state.can_act(actor)
                        || self.state.mutual_controlled(actor)
                        || !self.state.has_selectable_enemy(actor))
                {
                    continue;
                }
                self.state.units[actor]
                    .modifiers
                    .acknowledge_follow_up_recovery();
                if alive {
                    self.state.dispatch(restored, Some(actor), None)?;
                    return Ok(true);
                }
            }
        }
        self.state.check_persistent_requests()
    }

    // 复活、转阶段和死亡回调结算后才统计击败。分母包含后备与未入场波次。
    fn challenge_reached(&self) -> bool {
        let input = self.state.input;
        let Some(reduction) = input
            .mechanics
            .challenge_reduction
            .as_ref()
            .and_then(|(owner, key)| self.state.ally_value(*owner, key))
            .filter(|&value| 0. < value && value <= 100.)
        else {
            return false;
        };
        let weights = &input.mechanics.challenge_weights;
        let weight = |id: UnitId| {
            if weights.is_empty() {
                1
            } else {
                u64::from(weights[&id])
            }
        };
        let total: u64 = input
            .waves
            .iter()
            .flatten()
            .map(|enemy| weight(enemy.id))
            .sum();
        let defeated: u64 = self
            .state
            .entrants()
            // 总权重按声明计算。首次入场沿用声明编号，重召实例不重复计分。
            .filter(|(id, unit)| !unit.ally && !unit.alive() && *id == unit.spec.rule_id)
            .map(|(id, _)| weight(id))
            .sum();
        total > 0 && 100. * defeated as f64 >= (100. - reduction) * total as f64
    }

    /// 队列中的后备敌人也参与本波判定。
    fn settle_elimination(&mut self) -> FieldStatus {
        let enemies = self.state.enemies_present();
        let more_waves = self.state.wave + 1 < self.state.input.waves.len();
        let (outcome, termination) = match (self.state.allies_present(), enemies) {
            (true, _) if (enemies || more_waves) && self.challenge_reached() => {
                (Outcome::Victory, Termination::ChallengeProgressReached)
            }
            (true, true) => return FieldStatus::Active,
            (true, false) if more_waves => return FieldStatus::WaveCleared,
            (true, false) => (Outcome::Victory, Termination::EnemiesDefeated),
            (false, true) => (Outcome::Defeat, Termination::AlliesDefeated),
            (false, false) => (Outcome::Draw, Termination::BothDefeated),
        };
        let cleared = self.state.wave + usize::from(!enemies);
        self.conclude(outcome, termination, cleared);
        FieldStatus::Finished
    }

    fn end_cycle(&mut self, cancel: &mut impl FnMut() -> bool) -> Result<(), String> {
        #[cfg(feature = "diagnostics")]
        self.record_axis(
            "cycle_end",
            COUNTDOWN,
            Some((self.state.timeline.cycle + 1) as f64),
        );
        self.state.dispatch(BattleEvent::CycleEnd, None, None)?;
        if self.settle_field(FieldPoint::CycleEnd, cancel)? == FieldStatus::Finished {
            return Ok(());
        }
        if self.state.begin_next_cycle()? {
            self.phase = Phase::Boundary(InsertWindow::Open);
            self.state.dispatch(BattleEvent::CycleStart, None, None)?;
        } else {
            self.state.exhausted = true;
        }
        Ok(())
    }

    /// 同一窗口只补问尚未回答的操作。自动队员也在这里检查刚就绪的终结技。
    pub(super) fn has_unanswered_insert(&self, automatic: bool) -> Result<bool, String> {
        self.state
            .has_insert_choice(automatic, &self.declined_inserts)
    }

    /// 倒计时归零时，先处理就绪请求和未回答的插入，再结束回合。
    pub(super) fn has_pending_insert(&self, automatic: bool) -> Result<bool, String> {
        Ok(self.state.request_window().ready() || self.has_unanswered_insert(automatic)?)
    }

    /// 只在倒计时归零时查找同刻行动。已开始的自然回合优先完成收尾。
    fn zero_time_due(&self) -> bool {
        self.state.can_start_action()
            && (self.state.turns.closing()
                || self.state.turns.natural_turn().is_some()
                || self
                    .state
                    .form
                    .as_ref()
                    .is_some_and(|f| f.schedule.due() || f.schedule.selecting())
                || self.state.request_window().ready()
                || self.state.has_due_axis())
    }

    /// 施放成功后允许登记。续放沿用已经消耗的时刻额度。
    fn continue_moment(
        &mut self,
        paused: elation::PausedMoment,
        automatic: bool,
    ) -> Result<(), String> {
        if paused.registration_pending && self.state.can_start_action() {
            self.start_action(ResumeAction::Moment(paused), automatic)
        } else {
            self.state.resume_moment(paused)
        }
    }

    /// 变身收尾和独立施放都要取得新的行动额度。取消时保留当前快照。
    fn run_boundary_action(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
        action: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.stop_before_action(cancel) {
            return Ok(());
        }
        self.phase = Phase::Boundary(InsertWindow::Open);
        action(self)
    }

    /// 行动后的公共边界。亡语、全灭检查、换波、回合收尾和插入按此顺序衔接。
    pub(super) fn advance_boundary(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
        automatic: bool,
    ) -> Result<(), String> {
        // 纯登记仍在同一次时刻内，亡语和空槽补位留到下一次战场结算。
        if let Some(paused) = self
            .state
            .independents
            .paused_moment
            .take_if(|paused| !paused.field_update)
        {
            return self.continue_moment(paused, automatic);
        }
        let before = self.state.actions;
        let status = self.settle_field(FieldPoint::Boundary, cancel)?;
        if status == FieldStatus::Finished {
            return Ok(());
        }
        // 补位等内部结算保留已回答的插入窗口。亡语动作和换波会产生新窗口。
        let unchanged = self.state.actions == before && status == FieldStatus::Active;
        let window = match self.phase {
            Phase::Boundary(window) if unchanged => window,
            _ => InsertWindow::Open,
        };
        if window == InsertWindow::Open {
            self.declined_inserts.clear();
        }
        self.phase = Phase::Boundary(window);
        let input = self.state.input;
        if status == FieldStatus::WaveCleared {
            self.state.retire_enemies();
            self.state.clear_wave_requests()?;
            self.state.wave += 1;
            let wave = input.regular_wave(self.state.wave);
            for (slot, u) in wave.iter().enumerate() {
                self.state.spawn_enemy(u, slot)?;
            }
            self.state.notify_enemy_entries(wave)?;
            return self.state.dispatch(BattleEvent::WaveStart, None, None);
        }
        // 转阶段、换波和补位已经完成。续放属于已开始的行动，即使只剩最后一次额度也要结清。
        if let Some(paused) = self.state.independents.paused_moment.take() {
            return self.continue_moment(paused, automatic);
        }
        let expired = self.state.cycle_av() == 0.;
        let closing = self.state.turns.closing();
        let can_start = self.state.can_start_action();
        if closing && (!can_start || (expired && !self.has_pending_insert(automatic)?)) {
            return self.advance_after_insert(window, cancel, automatic);
        }

        // 变身最后一个回合在开始阶段耗尽本轮额度时，结束监听照常执行。
        // 最后一击单独计数，有下一轮可用时才补上。
        if can_start {
            if let Some(form) =
                self.state.form.as_ref().filter(|f| {
                    !closing && (f.lethal || (f.remaining == 0 && !f.schedule.selecting()))
                })
            {
                let closing = form.schedule.selecting();
                return self.run_boundary_action(cancel, |session| {
                    session.state.finish_form()?;
                    if closing {
                        session.close_extra_turn()?;
                    }
                    Ok(())
                });
            }
            if self.state.independents.paused_finale.is_some()
                || !self.state.independents.requested_elation.is_empty()
            {
                return self.run_boundary_action(cancel, |s| s.state.act_requested_elation());
            }
            if !self.state.independents.extra_moments.is_empty() {
                return self.run_boundary_action(cancel, |s| s.state.act_extra_moment());
            }
            if let Some((actor, index)) = self.state.pending_performance()? {
                return self.run_boundary_action(cancel, |s| s.state.cast_moment(actor, index));
            }
        }
        // 续射登记写入资源，可触发亡语、罚时或换波。结清后再使用行动额度和队首。
        if self.state.queue_resumptions()? {
            return Ok(());
        }
        // 续选要启动另一个动作。没有执行额度时，从内到外完成已打开的额外回合。
        if !can_start {
            if let Some(request) = self.state.pop_ready_request() {
                if cancel() {
                    self.interrupt(Termination::Cancelled);
                    return Ok(());
                }
                return self.execute_request(request, automatic, cancel);
            }
            if self.discard_continuation()? {
                return Ok(());
            }
            if let Some(form) = self.state.form.as_mut().filter(|f| f.schedule.selecting()) {
                form.schedule.end_selection();
                self.close_extra_turn()?;
                return Ok(());
            }
            if expired {
                if self.state.turns.natural_turn().is_some() {
                    return self.end_normal_turn();
                }
                return self.end_cycle(cancel);
            }
            self.stop_before_action(cancel);
            return Ok(());
        }

        // 额外回合打断普通选招时，先开放它自己的终结技窗口，再恢复被打断的选招。
        let selecting = self
            .state
            .turns
            .natural_turn()
            .is_some_and(NaturalTurn::selecting);
        let continuing = self.state.turns.has_continuation() || (closing && selecting);
        let skip_insert =
            self.state.request_window().skips_registration() || (!continuing && selecting);

        if expired && !continuing && !skip_insert {
            if self
                .state
                .turns
                .natural_turn()
                .is_some_and(NaturalTurn::resolving)
                && !closing
                && !self.has_pending_insert(automatic)?
            {
                return self.end_normal_turn();
            }
            if !self.zero_time_due() && !self.has_unanswered_insert(automatic)? {
                return self.end_cycle(cancel);
            }
        }
        if self.stop_before_action(cancel) {
            return Ok(());
        }
        // 续选只补问未回答的终结技。普通会话初次进入窗口时也允许返回空列表。
        if !skip_insert
            && ((!continuing && window != InsertWindow::Answered)
                || self.has_unanswered_insert(automatic)?)
        {
            return self.decide_or_pause(None, automatic);
        }
        self.advance_after_insert(window, cancel, automatic)
    }

    /// 结束监听可能使当前选招失效。先复查战场，再处理请求、恢复选招或推进时间。
    pub(super) fn advance_after_insert(
        &mut self,
        window: InsertWindow,
        cancel: &mut impl FnMut() -> bool,
        automatic: bool,
    ) -> Result<(), String> {
        // 作废和纯效果沿用已回答的窗口。执行请求真正取得行动权时再开新窗口。
        self.phase = Phase::Boundary(window);
        if let Some(request) = self.state.pop_ready_request() {
            return self.execute_request(request, automatic, cancel);
        }
        // 有行动额度时，队首终结技可在收尾前补回回合资源。结束监听可能改变存活与行动权限。
        if self.state.finish_closing_turn()? {
            // 先回到原窗口结清亡语和行动值变化，再决定是否恢复选招。
            return Ok(());
        }
        // 续选和首次选招都复查本层的身份。失效时先释放选招限制，再按队首决定收尾顺序。
        if self.state.turns.resuming() {
            let Some(turn) = self.state.turn_selection() else {
                self.discard_continuation()?;
                return Ok(());
            };
            let actor = turn.actor();
            let point = turn.point();
            if point == DecisionPoint::NormalTurn {
                self.state.turns.select_natural_action();
            }
            if !self.state.mutual_controlled(actor) {
                let protected = self.state.request_window().protected();
                if protected {
                    // 自动登记同样只占队列位置。仍有可用操作时，先完成原回合的施放。
                    if let Some(op) = self.state.forced_insert()? {
                        self.state.register_ultimate(op, None)?;
                    }
                }
                if !self.state.has_turn_action(actor, point)? {
                    if protected {
                        if let Some(request) = self.state.pop_for_stalled_selection() {
                            return self.execute_request(request, automatic, cancel);
                        }
                    }
                    if self.has_unanswered_insert(automatic)? {
                        return self.decide_or_pause(None, automatic);
                    }
                    self.discard_continuation()?;
                    return Ok(());
                }
            }
            self.state.turns.take_continuation();
            self.decide_or_pause(Some(turn), automatic)?;
        } else if let Some(turn) = self.state.turns.natural_turn() {
            if turn.selecting() {
                if let Some(selection) = self.state.turn_selection() {
                    return self.decide_or_pause(Some(selection), automatic);
                }
                self.state.turns.resolve_natural_turn();
            } else {
                self.end_normal_turn()?;
            }
        } else if self
            .state
            .form
            .as_ref()
            .is_some_and(|f| f.schedule.selecting())
        {
            let selection = self.state.turn_selection();
            self.resume_form_turn(selection, automatic)?;
        } else if self.state.form.as_ref().is_some_and(|f| f.schedule.due()) {
            self.start_form_turn(automatic, cancel)?;
        } else if self.state.cycle_av() == 0. && !self.zero_time_due() {
            // 放弃由结束监听新解锁的终结技后，直接结束本轮，避免零时间推进再次询问。
            self.end_cycle(cancel)?;
        } else {
            match self.state.advance_to_next_axis()? {
                axis::Next::Act(axis) => self.start_axis(axis, automatic, cancel)?,
                axis::Next::Boundary => self.phase = Phase::Boundary(InsertWindow::Open),
                axis::Next::Continue => self.phase = Phase::Boundary(InsertWindow::Answered),
            }
        }
        Ok(())
    }
}

/// 续射登记写入资源，奖励又让最后一名队员退场。旧窗口不能插在退场和判负之间。
#[cfg(all(test, feature = "diagnostics"))]
#[test]
fn resume_reward_settles_before_the_next_insert_window() -> Result<(), String> {
    use crate::model::performers::{Counters, ResourceId};
    const RESUME: ResourceId = ResourceId::new(0);
    const RULES: &[DynamicValueRule] = &[DynamicValueRule {
        id: RESUME,
        ultimate_balance: false,
        on_gain: Some(|_, _, _| vec![Effect::ForceDefeatSelf]),
        extend_buffs: None,
        damage_bonus: false,
    }];
    let owner = UnitId(0);
    let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
        "../../../examples/duel.json"
    ))?
    .battle;
    scene
        .mechanics
        .dynamic_values
        .insert(owner, [("resume".into(), 0.)].into());
    let mut session = BattleSession::new(&scene, 42)?;
    let Mode::Standard(core) = &mut session.inner else {
        unreachable!()
    };
    let unit = &mut core.state.units[owner];
    unit.bind_counters(owner, Some(Counters::new(&["resume"])), &scene.mechanics)?;
    unit.value_rules = RULES;
    let mut index = performers::Index::default();
    index.resume.push((owner, |values| {
        Ok((values.value(RESUME) == 0.).then_some((RESUME, 1.)))
    }));
    core.state.listeners.performers = Arc::new(index);
    let BattleStep::Finished(result) = session.advance()? else {
        panic!("unexpected registration after defeat");
    };
    assert_eq!((result.outcome, result.actions), (Outcome::Defeat, 0));
    Ok(())
}
