//! 直接效果在提交数值时登记回执。操作结束后冻结整批统计，按登记顺序执行逐笔分支。
use super::*;
use state::{TargetContext, UnitLife};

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
    target: Option<UnitLife>,
    context: TargetContext,
    status: EffectStatus,
    amounts: OutcomeAmounts,
}

#[derive(Clone)]
struct Capture {
    kind: OutcomeKind,
    effect_depth: u32,
    event_depth: u32,
    entries: Vec<Entry>,
}

#[derive(Clone, Default)]
struct Report {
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
    fn summarize(entries: &[Entry]) -> Self {
        let mut report = Self {
            count: entries.len(),
            ..Self::default()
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

    /// 在直接操作确定结果后登记一笔。目标生命由操作开始时的选人决定。
    pub(super) fn record_outcome(
        &mut self,
        kind: OutcomeKind,
        target: Option<UnitLife>,
        status: EffectStatus,
        amounts: OutcomeAmounts,
    ) {
        if !self.captures_outcome(kind) {
            return;
        }
        let context = self.target_context();
        if let Some(capture) = &mut self.outcomes.capture {
            capture.entries.push(Entry {
                target,
                context,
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
            .outcome_kind()
            .ok_or("unsupported effect for WithResult")?;
        let previous = self.outcomes.capture.replace(Capture {
            kind,
            effect_depth: self.effect_depth,
            event_depth: self.event_depth,
            entries: Vec::new(),
        });
        let result = apply(self);
        let capture = std::mem::replace(&mut self.outcomes.capture, previous);
        result?;
        let entries = capture.ok_or("missing direct outcome capture")?.entries;
        let outer = self.outcomes.report.replace(Report::summarize(&entries));
        let result = self.run_result_branches(actor, action, entries, on_each, on_complete);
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
                let Some(life) = entry.target else {
                    // 阵营和全场资源沿用调用者当前选区。
                    return state.apply_effects(actor, action, on_each);
                };
                let context =
                    if entry.context.target == Some(life.id()) && entry.context.frame.is_some() {
                        entry.context
                    } else {
                        TargetContext {
                            target: Some(life.id()),
                            frame: Some(state.target_scope(state.bound_target(), 1)),
                        }
                    };
                state.with_outcome_target(context, Some(life), |state| {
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
