//! 有序监听可以维护候选名单，也可以在申请时按指定顺序绑定一名目标。
use super::*;

#[derive(Clone, Copy)]
struct Rule<'a> {
    actor: UnitId,
    action: ActionId,
    kind: RequestKind,
    side: TargetSide,
    row: Option<BattleRow>,
    eligible: &'a Condition,
    source: OrderedSource,
}

#[derive(Clone)]
pub(super) struct OrderedWatch<'a> {
    rule: Rule<'a>,
    targets: Vec<UnitId>,
}

impl OrderedSource {
    fn fallback_order(self) -> Option<TargetOrder> {
        match self {
            Self::Events { fallback } => fallback,
            Self::Ranked { order, .. } => Some(order),
            Self::State => None,
        }
    }
}

impl<'a> OrderedWatch<'a> {
    pub(super) fn new(
        actor: UnitId,
        action: ActionId,
        kind: RequestKind,
        (side, row): (TargetSide, Option<BattleRow>),
        eligible: &'a Condition,
        source: OrderedSource,
    ) -> Result<Self, String> {
        if let Some(order) = source.fallback_order() {
            if matches!(
                order,
                TargetOrder::Random
                    | TargetOrder::WeightedScore
                    | TargetOrder::HighestScore
                    | TargetOrder::HighestFrontPowerScore
                    | TargetOrder::LowestShield
            ) {
                return Err("ordered fallback must be deterministic".into());
            }
        }
        Ok(Self {
            rule: Rule {
                actor,
                action,
                kind,
                side,
                row,
                eligible,
                source,
            },
            targets: Vec::new(),
        })
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 所有有序请求都要求有符合条件的目标。按当前状态排序的请求固定本次实例，
    /// 按事件登记的请求保留名单，直到出队才取首个可选目标。
    pub(in crate::engine) fn prepare_ordered(
        &mut self,
        index: usize,
        request: &mut Pending,
    ) -> Result<bool, String> {
        let Some(target) = self.ordered_target(index, None)? else {
            return Ok(false);
        };
        request.primary_target = matches!(
            self.listeners.ordered[index].rule.source,
            OrderedSource::Ranked { .. }
        )
        .then_some(target);
        Ok(true)
    }

    /// 条件检查只临时绑定候选，返回时恢复外层选人上下文，包括错误路径。
    fn qualifies(&mut self, rule: Rule<'a>, i: UnitId) -> Result<bool, String> {
        let unit = &self.units[i];
        if !unit.alive()
            || (unit.ally == self.units[rule.actor].ally) != (rule.side == TargetSide::Friendly)
            || rule.row.is_some_and(|row| !unit.on_row(row))
            || (matches!(
                rule.source,
                OrderedSource::Ranked {
                    roster_only: true,
                    ..
                }
            ) && !self.is_participating_character(i))
        {
            return Ok(false);
        }
        self.with_target_scope(i, self.target_scope(None, 1), |state| {
            state.condition(rule.actor, rule.eligible)
        })
    }

    /// 一笔写入可能改变其他单位的速度和生命上限。整批结清后再观察资格，
    /// 使始终合格的目标保留原来的排队位置。
    pub(in crate::engine) fn settle_live_panel(&mut self) -> Result<(), String> {
        if !self.speed_targets.is_empty() {
            self.sync_speeds()?;
        }
        self.refresh_ordered()
    }

    /// 逐项效果完成和事件回调开始时观察状态。只维护资格，不在回调栈中执行响应。
    pub(in crate::engine) fn refresh_ordered(&mut self) -> Result<(), String> {
        for index in 0..self.listeners.ordered.len() {
            let rule = self.listeners.ordered[index].rule;
            if matches!(rule.source, OrderedSource::Ranked { .. }) {
                continue;
            }
            let mut pos = 0;
            let had_targets = !self.listeners.ordered[index].targets.is_empty();
            while pos < self.listeners.ordered[index].targets.len() {
                let i = self.listeners.ordered[index].targets[pos];
                if self.qualifies(rule, i)? {
                    pos += 1;
                } else {
                    self.listeners.ordered[index].targets.remove(pos);
                }
            }
            if matches!(rule.source, OrderedSource::State) && self.units[rule.actor].alive() {
                let mut q = TargetSelection::new(rule.side);
                q.area = TargetArea::AllIncludingUnselectable;
                let (targets, _) = self.select_group(rule.actor, self.ordered_origin(rule), q)?;
                for i in targets {
                    self.observe_target(index, i)?;
                }
            }
            if had_targets
                && self.listeners.ordered[index].targets.is_empty()
                && self.fallback_target(rule, true)?.is_none()
            {
                self.pending
                    .cancel_ordered(rule.actor, rule.action, rule.kind);
            }
        }
        Ok(())
    }

    fn observe_target(&mut self, index: usize, i: UnitId) -> Result<(), String> {
        let watch = &self.listeners.ordered[index];
        if !watch.targets.contains(&i) && self.qualifies(watch.rule, i)? {
            self.listeners.ordered[index].targets.push(i);
        }
        Ok(())
    }

    fn ordered_origin(&self, rule: Rule<'_>) -> EffectOrigin<'a> {
        self.units[rule.actor]
            .spec
            .actions
            .get(rule.action)
            .id
            .as_str()
            .into()
    }

    /// 临时不可选的目标保留位置。判断整轮资格是否消失时也计入这些目标。
    fn fallback_target(
        &mut self,
        rule: Rule<'a>,
        include_hidden: bool,
    ) -> Result<Option<UnitId>, String> {
        let Some(order) = rule.source.fallback_order() else {
            return Ok(None);
        };
        let mut q = TargetSelection::new(rule.side);
        if include_hidden {
            q.area = TargetArea::AllIncludingUnselectable;
        }
        q.order = order;
        let (targets, _) = self.select_group(rule.actor, self.ordered_origin(rule), q)?;
        for i in targets {
            if self.qualifies(rule, i)? {
                return Ok(Some(i));
            }
        }
        Ok(None)
    }

    pub(in crate::engine) fn ordered_target(
        &mut self,
        index: usize,
        bound: Option<UnitId>,
    ) -> Result<Option<UnitId>, String> {
        let rule = self.listeners.ordered[index].rule;
        if let (OrderedSource::Ranked { .. }, Some(i)) = (rule.source, bound) {
            let id = self.ordered_origin(rule);
            return Ok((self.can_use_bound_target(rule.actor, id, i)
                && self.qualifies(rule, i)?)
            .then_some(i));
        }
        for pos in 0..self.listeners.ordered[index].targets.len() {
            let i = self.listeners.ordered[index].targets[pos];
            if self.selectable(rule.actor, i) && self.qualifies(rule, i)? {
                return Ok(Some(i));
            }
        }
        self.fallback_target(rule, false)
    }

    fn ordered_index(&self, actor: UnitId, id: &str) -> Result<usize, String> {
        self.listeners
            .ordered
            .iter()
            .position(|w| {
                w.rule.actor == actor && self.action_table(actor).named(id).contains(&w.rule.action)
            })
            .ok_or_else(|| format!("unknown ordered listener {id:?}"))
    }

    /// 先登记再申请执行，受控和同名请求去重都不丢失后续候选。
    pub(in crate::engine) fn request_ordered(
        &mut self,
        actor: UnitId,
        id: &str,
        target: Option<Target>,
    ) -> Result<(), String> {
        let index = self.ordered_index(actor, id)?;
        let rule = self.listeners.ordered[index].rule;
        if let Some(target) = target {
            if matches!(rule.source, OrderedSource::Ranked { .. }) {
                return Err("ranked listeners select their own targets".into());
            }
            for i in self.targets(actor, id.into(), target)? {
                self.observe_target(index, i)?;
            }
        }
        self.enqueue(Pending::for_action(actor, rule.kind, rule.action, None))
    }

    pub(in crate::engine) fn cancel_ordered(
        &mut self,
        actor: UnitId,
        id: &str,
    ) -> Result<(), String> {
        let index = self.ordered_index(actor, id)?;
        let watch = &mut self.listeners.ordered[index];
        watch.targets.clear();
        self.pending
            .cancel_ordered(actor, watch.rule.action, watch.rule.kind);
        Ok(())
    }

    pub(in crate::engine) fn cancel_inserts_on_death(&mut self, actor: UnitId) {
        self.pending.clear_inserts(actor);
        for watch in &mut self.listeners.ordered {
            if watch.rule.actor == actor {
                watch.targets.clear();
                self.pending
                    .cancel_ordered(actor, watch.rule.action, watch.rule.kind);
            }
        }
    }
}
