//! 可暂停的战斗推进：引擎产生决策，调用方选招，再单独提交执行。
use super::*;
use operations::DecisionBuffers;
use result::BattleSummary;
use state::NaturalTurn;

/// 推进到的外部可见边界。借用结束后可以向同一会话提交选择。
#[derive(Debug)]
pub enum BattleStep<'session> {
    /// 等待调用方回答的决策引用。
    Decision(&'session Decision),
    /// 已经完成的战斗结果。
    Finished(&'session BattleResult),
}

/// 本场推进阶段；决策、完成结果与失败互斥。
enum Phase {
    /// 公共调度边界。
    Boundary,
    /// 插入选择提交后恢复排队请求或普通行动。
    AfterInsert,
    /// A completed inserted action queued death rattles before its turn can end.
    EndInsertedTurn(usize),
    /// 等待外部策略提交的决策。
    Awaiting(Decision),
    /// 统计只取摘要。分步调用首次取得完整结果后，重复读取共用同一份快照。
    Finished(BattleSummary, Option<Box<BattleResult>>),
    /// 执行失败的原始原因，后续调用继续返回错误。
    Failed(String),
}

/// 保存随机流与运行状态的单场会话，供推理和训练逐步驱动。
///
/// `advance`推进到下一个决策或结果；`submit`验证并执行选择。
/// 等待外部推理期间，读取同一决策保持AV、资源和随机流不变。
pub struct BattleSession<'input> {
    inner: Mode<'input>,
}

enum Mode<'a> {
    Standard(SessionCore<'a, StandardDamage>),
    CurrencyWars(SessionCore<'a, CurrencyWarsDamage<'a>>),
}

// 只在会话入口选择具体实现，自动战斗在一次分派中完成整场。
macro_rules! dispatch {
    ($inner:expr, $method:ident($($arg:expr),*)) => {
        match $inner {
            Mode::Standard(core) => core.$method($($arg),*),
            Mode::CurrencyWars(core) => core.$method($($arg),*),
        }
    };
}

impl<'input> BattleSession<'input> {
    /// 创建独立状态，执行开战与首波事件，暂不调用任何选招策略。
    pub fn new(input: &'input Scenario, seed: u64) -> Result<Self, String> {
        Self::create(
            input,
            seed,
            #[cfg(feature = "diagnostics")]
            false,
            #[cfg(feature = "diagnostics")]
            None,
        )
    }

    /// 创建开发会话；trace 指定是否收集回放，规则执行与正式入口共用。
    #[cfg(feature = "diagnostics")]
    pub fn with_trace(input: &'input Scenario, seed: u64, trace: bool) -> Result<Self, String> {
        Self::create(input, seed, trace, None)
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn with_recorded_random(
        input: &'input Scenario,
        seed: u64,
        draws: Option<Vec<RecordedDraw>>,
    ) -> Result<Self, String> {
        Self::create(input, seed, true, draws)
    }

    fn create(
        input: &'input Scenario,
        seed: u64,
        #[cfg(feature = "diagnostics")] trace: bool,
        #[cfg(feature = "diagnostics")] draws: Option<Vec<RecordedDraw>>,
    ) -> Result<Self, String> {
        let inner = if input.mechanics.currency_wars.is_empty() {
            Mode::Standard(SessionCore::create(
                input,
                seed,
                StandardDamage,
                #[cfg(feature = "diagnostics")]
                trace,
                #[cfg(feature = "diagnostics")]
                draws,
            )?)
        } else {
            let formula = CurrencyWarsDamage::new(input)?;
            Mode::CurrencyWars(SessionCore::create(
                input,
                seed,
                formula,
                #[cfg(feature = "diagnostics")]
                trace,
                #[cfg(feature = "diagnostics")]
                draws,
            )?)
        };
        Ok(Self { inner })
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn set_random_step(&mut self, step: usize) {
        dispatch!(&mut self.inner, set_random_step(step))
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn check_random_interval(&self, terminal: bool) -> Result<(), String> {
        dispatch!(&self.inner, check_random_interval(terminal))
    }

    /// 从当前合法操作读取单位和动作标识，供诊断脚本比对。
    #[cfg(feature = "diagnostics")]
    pub(crate) fn operation_names(&self, op: &Operation) -> (&str, &str) {
        dispatch!(&self.inner, operation_names(op))
    }

    /// 读取当前波次编号，首波为 1。
    #[cfg(feature = "diagnostics")]
    pub(crate) fn replay_wave(&self) -> usize {
        dispatch!(&self.inner, replay_wave())
    }

    /// Read the finished snapshot without advancing or copying the event trace.
    #[cfg(feature = "diagnostics")]
    pub(crate) fn replay_result(&self) -> Option<&BattleResult> {
        dispatch!(&self.inner, replay_result())
    }

    /// 读取已记录的诊断事件。终局时事件已经移入结果。
    #[cfg(feature = "diagnostics")]
    pub(crate) fn replay_trace(&self) -> Result<&[crate::diagnostics::Event], String> {
        dispatch!(&self.inner, replay_trace())
    }

    /// 推进到决策或结果。等待中的决策重复读取时保持状态不变。
    pub fn advance(&mut self) -> Result<BattleStep<'_>, String> {
        dispatch!(&mut self.inner, advance())
    }

    /// 在动作边界检查取消；等待决策及提交插入后恢复推进时也检查取消。
    ///
    /// 已完成的结果优先返回。取消产生`Incomplete/Cancelled`快照，
    /// 完整Action执行期间保持原子性。运行错误结束会话并保留错误原因。
    pub fn advance_cancellable(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleStep<'_>, String> {
        dispatch!(&mut self.inner, advance_cancellable(cancel))
    }

    /// 默认策略持续推进到结算或取消，沿用分步执行的调度与动作结算。
    pub(crate) fn run_automatic(
        self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleResult, String> {
        dispatch!(self.inner, run_automatic(cancel))
    }

    /// 批量评估使用相同的自动战斗，省去逐场结果快照。
    pub(crate) fn run_trial(
        self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleSummary, String> {
        dispatch!(self.inner, run_trial(cancel))
    }

    /// 同步适配器连续选招后恢复原调度，沿用连续运行的边界取消轮询。
    /// 公开分步入口在调用本函数前另检查外部暂停期间的取消信号。
    pub(super) fn advance_continuous(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleStep<'_>, String> {
        dispatch!(&mut self.inner, advance_continuous(cancel))
    }

    /// 提交当前决策的选择。非法、过期和重复提交在修改状态前返回错误。
    ///
    /// 普攻或战技执行一个完整动作。选招期间或插入窗口选择终结技时先排队，
    /// 下一次推进在其实际入Turn时支付能量。`None`仅用于放弃插入机会。
    /// 执行中的错误使会话进入失败状态，调用方应重新建立会话。
    pub fn submit(&mut self, decision_id: u64, choice: Option<Operation>) -> Result<(), String> {
        dispatch!(&mut self.inner, submit(decision_id, choice))
    }

    /// List unambiguous selectable IDs on the action’s target side for a legal action that binds a primary target.
    pub fn legal_primary_targets(
        &self,
        decision_id: u64,
        choice: &Operation,
    ) -> Result<Vec<&str>, String> {
        dispatch!(&self.inner, legal_primary_targets(decision_id, choice))
    }

    /// Submit a legal operation with a primary target identified by its unit ID.
    /// Validation leaves the current decision intact on error. An inserted
    /// ultimate retains the selected instance until it reaches the queue head.
    pub fn submit_targeted(
        &mut self,
        decision_id: u64,
        choice: Operation,
        target: &str,
    ) -> Result<(), String> {
        dispatch!(
            &mut self.inner,
            submit_targeted(decision_id, choice, target)
        )
    }

    /// 取出完成结果。尚在运行或等待决策时返回错误；失败返回原始原因。
    pub fn into_result(self) -> Result<BattleResult, String> {
        dispatch!(self.inner, into_result())
    }
}

struct SessionCore<'input, F> {
    /// 所属对象的当前运行状态。
    state: State<'input, F>,
    /// 下一个会话内递增决策编号。
    next_decision_id: u64,
    /// 当前互斥推进阶段。
    phase: Phase,
    buffers: DecisionBuffers,
}

impl<'input, F: DamageFormula> SessionCore<'input, F> {
    #[cfg(feature = "diagnostics")]
    fn set_random_step(&mut self, step: usize) {
        if let Some(recorded) = &mut self.state.recorded_random {
            recorded.set_step(step);
        }
    }

    #[cfg(feature = "diagnostics")]
    fn check_random_interval(&self, terminal: bool) -> Result<(), String> {
        self.state
            .recorded_random
            .as_ref()
            .map_or(Ok(()), |recorded| recorded.check_remaining(terminal))
    }

    #[cfg(feature = "diagnostics")]
    fn operation_names(&self, op: &Operation) -> (&str, &str) {
        let unit = &self.state.units[self.state.runtime_actor_index(op.actor)].spec;
        (unit.id, &unit.actions[op.action].id)
    }

    #[cfg(feature = "diagnostics")]
    fn replay_wave(&self) -> usize {
        self.state.wave + 1
    }

    #[cfg(feature = "diagnostics")]
    fn replay_result(&self) -> Option<&BattleResult> {
        match &self.phase {
            Phase::Finished(_, Some(result)) => Some(result),
            _ => None,
        }
    }

    #[cfg(feature = "diagnostics")]
    fn replay_trace(&self) -> Result<&[crate::diagnostics::Event], String> {
        let (events, truncated) = match &self.phase {
            Phase::Finished(_, Some(result)) => (&result.events, result.trace_truncated),
            _ => (&self.state.events, self.state.trace_truncated),
        };
        if truncated {
            return Err("battle trace was truncated".into());
        }
        Ok(events)
    }

    /// 初始化本场状态和开战事件，诊断选项在正式构建中被排除。
    fn create(
        input: &'input Scenario,
        seed: u64,
        formula: F,
        #[cfg(feature = "diagnostics")] trace: bool,
        #[cfg(feature = "diagnostics")] draws: Option<Vec<RecordedDraw>>,
    ) -> Result<Self, String> {
        let mut state = State::new(
            input,
            seed,
            formula,
            #[cfg(feature = "diagnostics")]
            trace,
        )?;
        #[cfg(feature = "diagnostics")]
        {
            state.recorded_random = draws.map(super::recorded_rng::RecordedRandom::new);
        }
        for enemy in input.allies.len()..state.units.len() {
            state.initialize_enemy_distance(enemy)?;
        }
        state.apply_opening_effects()?;
        state.spawn_opening_summons()?;
        state.spawn_independents()?;
        state.dispatch(BattleEvent::BattleStart, None, None)?;
        state.dispatch(BattleEvent::CycleStart, None, None)?;
        state.dispatch(BattleEvent::WaveStart, None, None)?;
        state.queue_opening_battle_event()?;
        Ok(Self {
            state,
            next_decision_id: 0,
            phase: Phase::Boundary,
            buffers: DecisionBuffers::default(),
        })
    }

    fn advance(&mut self) -> Result<BattleStep<'_>, String> {
        self.advance_cancellable(&mut || false)
    }

    fn advance_cancellable(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleStep<'_>, String> {
        // 已放弃插入且仅剩到期回合收尾时，先完成TurnEnd/CycleEnd。
        // 其他恢复点仍在推进时间或执行新Action前观察暂停期间的取消。
        let finishing_turn = matches!(self.phase, Phase::AfterInsert)
            && self.state.cycle_av() == 0.0
            && matches!(self.state.turn, Some(NaturalTurn::Resolving(_)))
            && !self.state.has_ready_request();
        if !finishing_turn
            && matches!(self.phase, Phase::Awaiting(_) | Phase::AfterInsert)
            && cancel()
        {
            self.conclude(Outcome::Incomplete, Termination::Cancelled);
        }
        self.advance_continuous(cancel)
    }

    fn run_trial(mut self, cancel: &mut impl FnMut() -> bool) -> Result<BattleSummary, String> {
        self.advance_inner(cancel, true)?;
        match self.phase {
            Phase::Finished(summary, _) => Ok(summary),
            Phase::Failed(error) => Err(error),
            _ => Err("battle has not finished".into()),
        }
    }

    fn run_automatic(mut self, cancel: &mut impl FnMut() -> bool) -> Result<BattleResult, String> {
        self.advance_inner(cancel, true)?;
        self.into_result()
    }

    fn advance_continuous(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleStep<'_>, String> {
        if let Err(error) = self.advance_inner(cancel, false) {
            self.phase = Phase::Failed(error.clone());
            return Err(error);
        }
        match &mut self.phase {
            Phase::Awaiting(decision) => Ok(BattleStep::Decision(decision)),
            Phase::Finished(summary, result) => {
                let result = result.get_or_insert_with(|| {
                    let units = std::mem::take(&mut self.buffers).units;
                    Box::new(self.state.finish(*summary, units))
                });
                Ok(BattleStep::Finished(result))
            }
            Phase::Failed(error) => Err(error.clone()),
            Phase::Boundary | Phase::AfterInsert | Phase::EndInsertedTurn(_) => {
                unreachable!("advance_inner returns only at a decision or result")
            }
        }
    }

    fn submit(&mut self, decision_id: u64, choice: Option<Operation>) -> Result<(), String> {
        self.submit_choice(decision_id, choice, None)
    }

    fn legal_primary_targets(
        &self,
        decision_id: u64,
        choice: &Operation,
    ) -> Result<Vec<&str>, String> {
        let decision = self.awaiting_decision(decision_id)?;
        if !decision.legal.contains(choice) {
            return Err("policy returned an illegal operation".into());
        }
        let actor = self.state.runtime_actor_index(choice.actor);
        let mut names = std::collections::BTreeMap::new();
        for (_, name) in self.state.primary_candidates(actor, choice.action)? {
            names
                .entry(name)
                .and_modify(|unique| *unique = false)
                .or_insert(true);
        }
        Ok(names
            .into_iter()
            .filter_map(|(name, unique)| unique.then_some(name))
            .collect())
    }

    fn submit_targeted(
        &mut self,
        decision_id: u64,
        choice: Operation,
        target: &str,
    ) -> Result<(), String> {
        self.submit_choice(decision_id, Some(choice), Some(target))
    }

    fn awaiting_decision(&self, decision_id: u64) -> Result<&Decision, String> {
        let Phase::Awaiting(decision) = &self.phase else {
            return Err("battle is not awaiting a decision".into());
        };
        if decision.id != decision_id {
            return Err("stale decision id".into());
        }
        Ok(decision)
    }

    fn submit_choice(
        &mut self,
        decision_id: u64,
        choice: Option<Operation>,
        target: Option<&str>,
    ) -> Result<(), String> {
        let decision = self.awaiting_decision(decision_id)?;
        if choice
            .as_ref()
            .is_some_and(|op| !decision.legal.contains(op))
        {
            return Err("policy returned an illegal operation".into());
        }
        if choice.is_none() && decision.point != DecisionPoint::Insert {
            return Err("turn policy declined all legal actions".into());
        }
        let point = decision.point;
        let primary_target = if let (Some(op), Some(target)) = (&choice, target) {
            let actor = self.state.runtime_actor_index(op.actor);
            let mut matches = self
                .state
                .primary_candidates(actor, op.action)?
                .filter(|(_, name)| *name == target);
            let (index, _) = matches.next().ok_or_else(|| {
                let action = &self.state.units[actor].spec.actions[op.action];
                let side = if self.state.targets_allies(actor, action) {
                    "ally"
                } else {
                    "enemy"
                };
                format!("primary target {target:?} is not an active living {side}")
            })?;
            if matches.next().is_some() {
                return Err(format!("ambiguous primary target {target:?}"));
            }
            Some(index)
        } else {
            None
        };
        // 在选择和主目标都通过校验后回收，失败重试仍能读取原决策。
        if let Phase::Awaiting(decision) = &mut self.phase {
            self.buffers = DecisionBuffers::take(decision);
        }
        let result = self.execute_choice(point, choice, primary_target);
        if let Err(error) = result {
            self.phase = Phase::Failed(error.clone());
            return Err(error);
        }
        Ok(())
    }

    fn into_result(mut self) -> Result<BattleResult, String> {
        match self.phase {
            Phase::Finished(_, Some(result)) => Ok(*result),
            Phase::Finished(summary, None) => Ok(self.state.finish(summary, self.buffers.units)),
            Phase::Failed(error) => Err(error),
            _ => Err("battle has not finished".into()),
        }
    }

    /// 自然回合选招时登记终结技会保留原选招进度。
    fn execute_choice(
        &mut self,
        point: DecisionPoint,
        choice: Option<Operation>,
        primary_target: Option<usize>,
    ) -> Result<(), String> {
        let choice = choice.map(|op| Operation {
            actor: self.state.runtime_actor_index(op.actor),
            ..op
        });
        let interrupt = point == DecisionPoint::NormalTurn
            && choice.as_ref().is_some_and(|op| {
                self.state.units[op.actor].spec.actions[op.action].kind == ActionKind::Ultimate
            });
        if point == DecisionPoint::Insert || interrupt {
            if let Some(op) = choice {
                self.state.enqueue(Pending {
                    summon: None,
                    actor: op.actor,
                    kind: RequestKind::Ultimate,
                    action: Some(op.action),
                    primary_target,
                    is_counter: false,
                })?;
            }
            self.phase = Phase::AfterInsert;
        } else if let Some(op) = choice {
            if point == DecisionPoint::NormalTurn {
                let axis = self.state.primary(op.actor);
                debug_assert!(
                    matches!(self.state.turn, Some(NaturalTurn::Selecting(i)) if i == axis)
                );
                self.state.turn = Some(NaturalTurn::Resolving(axis));
            }
            self.state.act(op.actor, op.action, false, primary_target)?;
            if point == DecisionPoint::ExtraTurn {
                self.finish_or_defer_inserted_turn(op.actor);
            } else {
                self.phase = Phase::Boundary;
            }
        }
        Ok(())
    }

    /// Finish an inserted turn immediately unless its action queued death rattles.
    fn finish_or_defer_inserted_turn(&mut self, actor: usize) {
        if self.state.death_rattles.is_empty() {
            self.end_inserted_turn(actor);
        } else {
            self.phase = Phase::EndInsertedTurn(actor);
        }
    }

    fn end_inserted_turn(&mut self, _actor: usize) {
        trace!(self.state, "extra_turn_end", _actor, None, None, None, None);
        self.phase = Phase::Boundary;
    }

    /// 自动选招只读取合法操作。外部调用者在同一位置取得完整观测。
    fn decide_or_pause(
        &mut self,
        point: DecisionPoint,
        actor: Option<usize>,
        automatic: bool,
    ) -> Result<(), String> {
        if let Some(i) = actor {
            if !self.state.can_act(i)
                || (self.state.units[i].modifiers.restricted(Permission::Skill)
                    && self.state.turn_actions(i).next().is_none())
            {
                if point == DecisionPoint::ExtraTurn {
                    self.end_inserted_turn(i);
                } else {
                    self.state.turn = Some(NaturalTurn::Resolving(self.state.primary(i)));
                    self.phase = Phase::Boundary;
                }
                return Ok(());
            }
        }
        if automatic {
            let choice = self.state.legal_operations(point, actor).next();
            if choice.is_none() && point != DecisionPoint::Insert {
                return Err("turn policy declined all legal actions".into());
            }
            return self.execute_choice(point, choice, None);
        }
        let id = self.next_decision_id;
        self.next_decision_id = id.checked_add(1).ok_or("decision sequence exhausted")?;
        self.phase = Phase::Awaiting(self.state.decision(
            point,
            actor,
            id,
            std::mem::take(&mut self.buffers),
        ));
        Ok(())
    }

    /// 保存完成结果并结束本场推进。
    fn conclude(&mut self, outcome: Outcome, termination: Termination) {
        // A terminal or safety stop can interrupt a natural turn without running TurnEnd rules.
        #[cfg(feature = "diagnostics")]
        if let Some(actor) = self
            .state
            .turn
            .map(NaturalTurn::axis)
            .filter(|&actor| self.state.axes[actor].summon().is_some())
        {
            trace!(
                self.state,
                "normal_turn_interrupted",
                TraceAxis(actor),
                None,
                None,
                None,
                None
            );
        }
        let cleared = self.state.wave + usize::from(!self.state.enemies_present());
        self.phase = Phase::Finished(self.state.summary(outcome, termination, cleared), None);
    }

    /// 清场/全灭独立触发结算；未来波次或尚未入场的队列仍参与敌方存在判断。
    fn settle_elimination(&mut self) -> bool {
        let allies = self.state.allies_present();
        let enemies = self.state.enemies_present();
        let end = match (allies, enemies) {
            (false, false) => Some((Outcome::Draw, Termination::BothDefeated)),
            (false, true) => Some((Outcome::Defeat, Termination::AlliesDefeated)),
            (true, false) if self.state.wave + 1 == self.state.input.waves.len() => {
                Some((Outcome::Victory, Termination::EnemiesDefeated))
            }
            _ => None,
        };
        if let Some((outcome, termination)) = end {
            self.conclude(outcome, termination);
            true
        } else {
            false
        }
    }

    /// Complete queued death reactions before other actions, refill or elimination.
    fn drain_death_rattles(&mut self, cancel: &mut impl FnMut() -> bool) -> Result<bool, String> {
        while let Some(request) = self.state.death_rattles.pop_front() {
            let PendingDeathRattle {
                owner,
                action,
                source,
            } = request;
            #[cfg(feature = "diagnostics")]
            let action_id = &self.state.units[owner].spec.actions[action].id;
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
            // Registration verifies that this action has no costs or gains.
            self.state.act(owner, action, true, Some(source))?;
        }
        Ok(false)
    }

    /// Check the shared safety stops before entering another complete action.
    fn stop_before_action(&mut self, cancel: &mut impl FnMut() -> bool) -> bool {
        if cancel() {
            self.conclude(Outcome::Incomplete, Termination::Cancelled);
        } else if self.state.actions >= self.state.input.max_actions {
            self.conclude(Outcome::Incomplete, Termination::ActionLimit);
        } else {
            return false;
        }
        true
    }

    /// Finish the actions and refill before an already-entered turn proceeds.
    fn settle_turn_opening_death_rattles(
        &mut self,
        actor: usize,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<bool, String> {
        if self.drain_death_rattles(cancel)? || self.settle_elimination() {
            return Ok(true);
        }
        // A defeated turn owner cannot take another action. Leave its ordinary
        // turn and cycle bookkeeping to the usual boundary, even at zero AV.
        if self.state.units[actor].alive() && self.state.enemies_present() {
            if self.stop_before_action(cancel) {
                return Ok(true);
            }
            self.state.refill_queue()?;
        }
        Ok(false)
    }

    /// 分派普通回合结束事件并重置距离、应用下次提前。
    fn end_normal_turn(&mut self, axis: usize) -> Result<(), String> {
        self.state.dispatch_turn(BattleEvent::TurnEnd, axis)?;
        let unit = &self.state.axes[axis];
        if unit.summon().is_none() || unit.active(&self.state.units) {
            let distance = (DISTANCE - unit.next_shift).max(0.0);
            self.state
                .check_enemy_spawn_axis(unit.unit(), distance, unit.speed)?;
            self.state.axes[axis].remaining = distance;
        }
        self.state.axes[axis].next_shift = 0.0;
        self.state.turn = None;
        trace!(
            self.state,
            "normal_turn_end",
            TraceAxis(axis),
            None,
            None,
            Some(self.state.axes[axis].remaining),
            None,
        );
        Ok(())
    }

    /// 按战斗边界推进换波、倒计时、插入及普通行动，直到暂停或结束。
    fn advance_inner(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
        automatic: bool,
    ) -> Result<(), String> {
        let input = self.state.input;
        loop {
            if let Phase::EndInsertedTurn(actor) = self.phase {
                if self.drain_death_rattles(cancel)? || self.settle_elimination() {
                    return Ok(());
                }
                self.end_inserted_turn(actor);
            }
            if matches!(self.phase, Phase::Boundary) {
                if self.drain_death_rattles(cancel)? || self.settle_elimination() {
                    return Ok(());
                }
                if !self.state.enemies_present() {
                    if self.state.wave == 0 {
                        self.state.expire_opening_battle_event();
                    }
                    self.state.retire_enemies();
                    self.state.wave += 1;
                    for (slot, u) in input.waves[self.state.wave].iter().enumerate() {
                        self.state.spawn_enemy(u, slot)?;
                    }
                    self.state.dispatch(BattleEvent::WaveStart, None, None)?;
                    continue;
                }
                // 插入动作可以改变资源、存活单位与敌方槽位。恢复时重新选招，保持自然回合的开始阶段已完成。
                if let Some(NaturalTurn::Selecting(axis)) = self.state.turn {
                    if self.state.can_act(self.state.axes[axis].unit()) {
                        if self.stop_before_action(cancel) {
                            return Ok(());
                        }
                        self.state.refill_queue()?;
                        self.phase = Phase::AfterInsert;
                        continue;
                    }
                    self.state.turn = Some(NaturalTurn::Resolving(axis));
                }
                // 负责人确认（2026-11-17）：清场/全灭与倒计时回合结束是独立
                // 结算触发。额度归零时，已进入的单位Turn先完成收尾。
                if self.state.cycle_av() == 0.0 {
                    if let Some(NaturalTurn::Resolving(actor)) = self.state.turn {
                        // 完整Action后的补位先于TurnEnd，也先于新入场单位的插入检查。
                        self.state.refill_queue()?;
                        let insert_first = input.mechanics.unit_before_cycle
                            && (self.state.has_ready_request()
                                || self
                                    .state
                                    .legal_operations(DecisionPoint::Insert, None)
                                    .next()
                                    .is_some());
                        if !insert_first {
                            self.end_normal_turn(actor)?;
                            continue;
                        }
                    }
                }
                if self.state.exhausted {
                    self.conclude(Outcome::Defeat, Termination::AvBudgetExhausted);
                    return Ok(());
                }
                let zero_time_due = input.mechanics.unit_before_cycle
                    && (self.state.turn.is_some()
                        || self.state.has_ready_request()
                        || self.state.active_axes().any(|(_, u)| {
                            u.remaining == 0.0
                                && !(self.state.shackle_coffin.active()
                                    && u.is_enemy(&self.state.units))
                        }));
                if self.state.cycle_av() == 0.0 && !zero_time_due {
                    trace!(
                        self.state,
                        "cycle_end",
                        TraceAxis(COUNTDOWN),
                        None,
                        None,
                        Some((self.state.timeline.cycle + 1) as f64),
                        None,
                    );
                    self.state.dispatch(BattleEvent::CycleEnd, None, None)?;
                    if self.drain_death_rattles(cancel)? || self.settle_elimination() {
                        return Ok(());
                    }
                    if self.state.timeline.next_cycle()? {
                        self.state.axes[COUNTDOWN].remaining = self.state.timeline.budget();
                        self.state.dispatch(BattleEvent::CycleStart, None, None)?;
                    } else {
                        self.state.exhausted = true;
                    }
                    continue;
                }
                if self.stop_before_action(cancel) {
                    return Ok(());
                }
                self.state.refill_queue()?;
                self.decide_or_pause(DecisionPoint::Insert, None, automatic)?;
                continue;
            }
            if !matches!(self.phase, Phase::AfterInsert) {
                return Ok(());
            }
            self.phase = Phase::Boundary;
            if let Some(request) = self.state.pop_ready_request() {
                let actor = request.actor;
                if !self.state.can_execute_request(actor) {
                    trace!(self.state, "request_invalid", actor, None, None, None, None);
                    continue;
                }

                if request.kind == RequestKind::ExtraTurn && request.action.is_none() {
                    trace!(
                        self.state,
                        "extra_turn_start",
                        actor,
                        None,
                        None,
                        None,
                        None
                    );
                    self.decide_or_pause(DecisionPoint::ExtraTurn, Some(actor), automatic)?;
                    continue;
                }
                let action = request.action.ok_or("request has no preselected action")?;
                if let Some(i) = request.summon {
                    debug_assert_eq!(action, 0);
                    self.state.act_summon(i)?;
                    continue;
                }
                if let Some(_target) = request
                    .primary_target
                    .filter(|&target| !self.state.selectable(actor, target))
                {
                    trace!(
                        self.state,
                        "request_target_invalid",
                        actor,
                        Some(_target),
                        None,
                        None,
                        None
                    );
                    continue;
                }
                if !self
                    .state
                    .affordable(actor, &self.state.units[actor].spec.actions[action])
                {
                    trace!(self.state, "request_invalid", actor, None, None, None, None);
                    continue;
                }
                let inserted = request.kind != RequestKind::FollowUp;
                if inserted {
                    self.state
                        .pay(actor, &self.state.units[actor].spec.actions[action]);
                    trace!(
                        self.state,
                        if request.kind == RequestKind::Ultimate {
                            "ultimate_turn_start"
                        } else {
                            "extra_turn_start"
                        },
                        actor,
                        None,
                        None,
                        Some(self.state.units[actor].energy),
                        None
                    );
                }
                self.state
                    .act(actor, action, inserted, request.primary_target)?;
                if inserted {
                    self.finish_or_defer_inserted_turn(actor);
                }
                continue;
            }
            if let Some(turn) = self.state.turn {
                match turn {
                    NaturalTurn::Selecting(axis) => self.decide_or_pause(
                        DecisionPoint::NormalTurn,
                        Some(self.state.axes[axis].unit()),
                        automatic,
                    )?,
                    NaturalTurn::Resolving(axis) => self.end_normal_turn(axis)?,
                }
                continue;
            }
            let axis::Next::Act(axis) = self.state.advance_to_next_axis()? else {
                continue;
            };
            let (actor, summon) = match self.state.axes[axis].kind {
                AxisKind::Normal(unit) => (unit.0, None),
                AxisKind::Summon { owner, summon } => (owner.0, Some(summon)),
                AxisKind::Independent(id) => {
                    self.state.act_independent(id, axis)?;
                    self.state.axes[axis].remaining = DISTANCE;
                    continue;
                }
                AxisKind::Countdown => unreachable!("countdown returns Next::Boundary"),
            };
            self.state.turn = Some(NaturalTurn::Resolving(axis));
            trace!(
                self.state,
                "normal_turn_start",
                TraceAxis(axis),
                None,
                None,
                Some(self.state.axes[axis].remaining),
                None,
            );
            if summon.is_none() {
                self.state.tick_shields(actor)?;
                self.state.opening_turn = Some(actor);
            }
            self.state.dispatch_turn(BattleEvent::TurnStart, axis)?;
            if self.state.has_normal_turn_start_end && summon.is_none() {
                self.state.resolve_dots(actor, None)?;
            }
            let frozen = summon.is_none()
                && self.state.has_normal_turn_start_end
                && self.state.tick_breaks(actor)?;
            self.state.opening_turn = None;
            if self.state.has_normal_turn_start_end {
                self.state
                    .dispatch_turn(BattleEvent::NormalTurnStartEnd, axis)?;
            }
            let has_death_rattles = !self.state.death_rattles.is_empty();
            if has_death_rattles {
                if self.settle_turn_opening_death_rattles(actor, cancel)? {
                    return Ok(());
                }
            } else if self.settle_elimination() {
                return Ok(());
            }
            if frozen || !self.state.enemies_present() || !self.state.can_act(actor) {
                continue;
            }
            if let Some(i) = summon {
                self.state.act_summon(i)?;
                continue;
            }
            self.state.recover_toughness(actor)?;
            self.state.turn = Some(NaturalTurn::Selecting(axis));
            self.phase = Phase::AfterInsert;
        }
    }
}
