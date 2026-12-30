//! 直接效果在提交数值时登记回执。操作结束后冻结整批统计，按登记顺序执行逐笔分支。
use super::*;
use state::{TargetFrame, UnitLife};

/// 领域结算保存的原始读数。未涉及的数量默认为零。
#[derive(Clone, Copy, Default)]
pub(super) struct OutcomeAmounts {
    /// 操作请求量。
    pub(super) requested: f64,
    /// 已提交的实际变化量。
    pub(super) actual: f64,
    /// 超出上限的量。
    pub(super) overflow: f64,
    /// 低于下限的量。
    pub(super) underflow: f64,
    /// 护盾吸收量。
    pub(super) absorbed: f64,
}

#[derive(Clone, Copy)]
struct Entry {
    target: Option<(UnitLife, TargetFrame)>,
    status: EffectStatus,
    amounts: OutcomeAmounts,
}

#[derive(Clone)]
struct Capture {
    kind: OutcomeKind,
    effect_depth: u32,
    event_depth: u32,
    entries: Vec<Entry>,
    watch_hit: bool,
    resumed: Option<effects::ExecutionActor>,
}

#[derive(Clone)]
struct Report {
    source: effects::ExecutionActor,
    current: Option<Entry>,
    total: OutcomeAmounts,
    count: usize,
    statuses: [usize; 5],
}

fn status_index(status: EffectStatus) -> usize {
    match status {
        EffectStatus::Applied => 0,
        EffectStatus::Resisted => 1,
        EffectStatus::Blocked => 2,
        EffectStatus::Skipped => 3,
        EffectStatus::Interrupted => 4,
    }
}

impl Report {
    fn summarize(source: effects::ExecutionActor, entries: &[Entry]) -> Self {
        let mut report = Self {
            count: entries.len(),
            source,
            current: None,
            total: OutcomeAmounts::default(),
            statuses: [0; 5],
        };
        for entry in entries {
            report.statuses[status_index(entry.status)] += 1;
            report.total.requested += entry.amounts.requested;
            report.total.actual += entry.amounts.actual;
            report.total.overflow += entry.amounts.overflow;
            report.total.underflow += entry.amounts.underflow;
            report.total.absorbed += entry.amounts.absorbed;
        }
        report
    }
}

/// 捕获与读取独立切换。内层操作计算请求量时仍能读取外层分支的回执。
#[derive(Clone, Default)]
pub(super) struct Outcomes {
    capture: Option<Capture>,
    report: Option<Report>,
}

impl<F> State<'_, F> {
    pub(super) fn outcome_source_current(&self) -> bool
    where
        F: DamageFormula,
    {
        self.outcomes
            .report
            .as_ref()
            .is_some_and(|report| report.source.living(self))
    }

    /// 逐笔条件匹配当前状态。完成分支和回执以外的作用域返回假。
    pub(super) fn outcome_is(&self, status: EffectStatus) -> bool {
        self.outcomes
            .report
            .as_ref()
            .and_then(|r| r.current)
            .is_some_and(|e| e.status == status)
    }

    /// 两类分支共享整批统计。缺少对应的批次或逐笔记录时返回错误。
    pub(super) fn outcome_value(&self, field: OutcomeField) -> Result<f64, String> {
        use OutcomeField::*;
        let report = self
            .outcomes
            .report
            .as_ref()
            .ok_or("outcome requires a result branch")?;
        let current = || {
            report
                .current
                .map(|e| e.amounts)
                .ok_or("outcome requires on_each")
        };
        Ok(match field {
            Requested => current()?.requested,
            Actual => current()?.actual,
            Overflow => current()?.overflow,
            Underflow => current()?.underflow,
            Absorbed => current()?.absorbed,
            Count => report.count as f64,
            SuccessCount => report.statuses[status_index(EffectStatus::Applied)] as f64,
            StatusCount { status } => report.statuses[status_index(status)] as f64,
            TotalRequested => report.total.requested,
            TotalActual => report.total.actual,
            TotalOverflow => report.total.overflow,
            TotalUnderflow => report.total.underflow,
            TotalAbsorbed => report.total.absorbed,
        })
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 同一领域的监听操作和子列表各自结算，只有当前节点可以向这份回执写入。
    pub(super) fn captures_outcome(&self, kind: OutcomeKind) -> bool {
        self.outcomes.capture.as_ref().is_some_and(|capture| {
            (capture.kind, capture.effect_depth, capture.event_depth)
                == (kind, self.effect_depth, self.event_depth)
        })
    }

    /// 仅在当前伤害操作直接派发 Hit 时观察状态来源。嵌套事件、分摊和其他通知各自处理。
    pub(super) fn hit_callback_actor(&self) -> Option<effects::ExecutionActor> {
        if !self.captures_outcome(OutcomeKind::Damage) || !self.outcomes.capture.as_ref()?.watch_hit
        {
            return None;
        }
        self.modifier_actor()
            .filter(|actor| actor.same_instance(self))
    }

    pub(super) fn finish_hit_callback(&mut self, actor: effects::ExecutionActor) {
        if let Some(next) = actor.after_revival(self) {
            if let Some(capture) = &mut self.outcomes.capture {
                capture.resumed = Some(next);
            }
        }
    }

    /// 在直接操作确定结果后登记一笔。选人时一并保存接收者生命和选区帧，
    /// 使逐笔分支沿用本次选人的落点权限、中心和序号。阵营和全场资源传入 `None`。
    pub(super) fn record_outcome(
        &mut self,
        kind: OutcomeKind,
        target: Option<(UnitLife, TargetFrame)>,
        status: EffectStatus,
        amounts: OutcomeAmounts,
    ) {
        if !self.captures_outcome(kind) {
            return;
        }
        if let Some(capture) = &mut self.outcomes.capture {
            capture.entries.push(Entry {
                target,
                status,
                amounts,
            });
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 复用已进入的脚本节点。直接操作失败时丢弃未完成的回执，所有退出路径均恢复外层作用域。
    pub(super) fn with_result(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        on_each: &[Effect],
        on_complete: &[Effect],
        apply: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let kind = effect
            .direct_operation()
            .outcome_kind()
            .ok_or("unsupported effect for WithResult")?;
        let source = self.execution_actor(actor);
        let previous = self.outcomes.capture.replace(Capture {
            kind,
            effect_depth: self.effect_depth,
            event_depth: self.event_depth,
            entries: Vec::new(),
            watch_hit: matches!(effect, Effect::WithCommittedHit { .. }),
            resumed: None,
        });
        let result = apply(self);
        let capture = std::mem::replace(&mut self.outcomes.capture, previous);
        result?;
        let capture = capture.ok_or("missing direct outcome capture")?;
        let mut entries = capture.entries;
        let outer = self
            .outcomes
            .report
            .replace(Report::summarize(source, &entries));
        // 汇总保留整批事实。换命后只为已提交的记录续行，后续通知再次换命时资格失效。
        let result = if let Some(next) = capture
            .resumed
            .filter(|next| next.id() == actor && next.living(self))
        {
            entries.retain(|entry| entry.status == EffectStatus::Applied);
            if entries.is_empty() {
                Ok(())
            } else {
                self.with_result_actor(next, |state| {
                    state.run_result_branches(actor, action, entries, on_each, on_complete)
                })
            }
        } else {
            self.run_result_branches(actor, action, entries, on_each, on_complete)
        };
        self.outcomes.report = outer;
        result
    }

    fn run_result_branches(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        entries: Vec<Entry>,
        on_each: &[Effect],
        on_complete: &[Effect],
    ) -> Result<(), String> {
        if !on_each.is_empty() {
            self.for_each_active(actor, entries, |state, entry| {
                state
                    .outcomes
                    .report
                    .as_mut()
                    .ok_or("missing outcome report")?
                    .current = Some(entry);
                let Some((life, mut frame)) = entry.target else {
                    // 阵营和全场资源沿用调用者当前选区。
                    return state.apply_effects(actor, action, on_each);
                };
                frame.outcome_life = Some(life);
                state.with_target_scope(life.id(), frame, |state| {
                    state.apply_effects(actor, action, on_each)
                })
            })?;
        }
        self.outcomes
            .report
            .as_mut()
            .ok_or("missing outcome report")?
            .current = None;
        self.apply_effects(actor, action, on_complete)
    }
}
