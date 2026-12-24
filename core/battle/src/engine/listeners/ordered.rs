//! 有序监听只记录目标首次满足条件的顺序。执行权限与调度仍由 RequestWatch 处理。
use super::*;

#[derive(Clone, Copy)]
struct Rule<'a> {
    actor: usize,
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
    targets: Vec<usize>,
}

impl<'a> OrderedWatch<'a> {
    pub(super) fn new(
        actor: usize,
        action: ActionId,
        kind: RequestKind,
        (side, row): (TargetSide, Option<BattleRow>),
        eligible: &'a Condition,
        source: OrderedSource,
    ) -> Result<Self, String> {
        if let OrderedSource::Events {
            fallback: Some(order),
        } = source
        {
            if matches!(
                order,
                TargetOrder::Random
                    | TargetOrder::WeightedScore
                    | TargetOrder::HighestScore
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
    /// 条件检查只临时绑定候选，返回时恢复外层选人上下文，包括错误路径。
    fn qualifies(&mut self, rule: Rule<'a>, i: usize) -> Result<bool, String> {
        let unit = &self.units[i];
        if !unit.alive()
            || (unit.ally == self.units[rule.actor].ally) != (rule.side == TargetSide::Friendly)
            || rule.row.is_some_and(|row| !unit.on_row(row))
        {
            return Ok(false);
        }
        self.with_target_scope(i, self.target_scope(None, 1), |state| {
            state.condition(rule.actor, rule.eligible)
        })
    }

    /// 逐项效果完成和事件回调开始时观察状态。只维护资格，不在回调栈中执行响应。
    pub(in crate::engine) fn refresh_ordered(&mut self) -> Result<(), String> {
        for index in 0..self.listeners.ordered.len() {
            let rule = self.listeners.ordered[index].rule;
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
                let id = &self.units[rule.actor].spec.actions.get(rule.action).id;
                let (targets, _) = self.select_group(rule.actor, id, q)?;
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

    fn observe_target(&mut self, index: usize, i: usize) -> Result<(), String> {
        let watch = &self.listeners.ordered[index];
        if !watch.targets.contains(&i) && self.qualifies(watch.rule, i)? {
            self.listeners.ordered[index].targets.push(i);
        }
        Ok(())
    }

    /// 临时不可选的目标保留位置。判断整轮资格是否消失时也计入这些目标。
    fn fallback_target(
        &mut self,
        rule: Rule<'a>,
        include_hidden: bool,
    ) -> Result<Option<usize>, String> {
        let OrderedSource::Events {
            fallback: Some(order),
        } = rule.source
        else {
            return Ok(None);
        };
        let mut q = TargetSelection::new(rule.side);
        q.area = if include_hidden {
            TargetArea::AllIncludingUnselectable
        } else {
            TargetArea::All
        };
        q.order = order;
        let id = &self.units[rule.actor].spec.actions.get(rule.action).id;
        let (targets, _) = self.select_group(rule.actor, id, q)?;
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
    ) -> Result<Option<usize>, String> {
        let rule = self.listeners.ordered[index].rule;
        for pos in 0..self.listeners.ordered[index].targets.len() {
            let i = self.listeners.ordered[index].targets[pos];
            if self.selectable(rule.actor, i) && self.qualifies(rule, i)? {
                return Ok(Some(i));
            }
        }
        self.fallback_target(rule, false)
    }

    fn ordered_index(&self, actor: usize, id: &str) -> Result<usize, String> {
        self.listeners
            .ordered
            .iter()
            .position(|w| {
                w.rule.actor == actor && self.units[actor].spec.actions.get(w.rule.action).id == id
            })
            .ok_or_else(|| format!("unknown ordered listener {id:?}"))
    }

    /// 先登记再申请执行，受控和同名请求去重都不丢失后续候选。
    pub(in crate::engine) fn request_ordered(
        &mut self,
        actor: usize,
        id: &str,
        target: Option<Target>,
    ) -> Result<(), String> {
        let index = self.ordered_index(actor, id)?;
        let rule = self.listeners.ordered[index].rule;
        if let Some(target) = target {
            for i in self.targets(actor, id, target)? {
                self.observe_target(index, i)?;
            }
        }
        self.enqueue(Pending {
            actor,
            kind: rule.kind,
            action: Some(rule.action),
            summon: None,
            primary_target: None,
            target_policy: state::TargetPolicy::Normal,
        })
    }

    pub(in crate::engine) fn cancel_ordered(
        &mut self,
        actor: usize,
        id: &str,
    ) -> Result<(), String> {
        let index = self.ordered_index(actor, id)?;
        let watch = &mut self.listeners.ordered[index];
        watch.targets.clear();
        self.pending
            .cancel_ordered(actor, watch.rule.action, watch.rule.kind);
        Ok(())
    }

    pub(in crate::engine) fn cancel_owner_inserts(&mut self, actor: usize) {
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
