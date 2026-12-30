//! 命中回调可以把子效果排到本次命中或最外层命中收尾。分摊的各份共用一个边界。
use super::*;

#[derive(Clone)]
enum Origin {
    Action(String),
    Variable(crate::variables::ValueKey),
}

// 登记时固定事件读数、临时变量和选人上下文。常驻变量、面板和状态按执行时读取。
#[derive(Clone)]
pub(in crate::engine) struct HitTask {
    // 旁观者可为其他单位的命中登记任务，执行者与事件来源分别绑定。
    executor: combat::DamageLife,
    source: Option<combat::DamageLife>,
    target: Option<combat::DamageLife>,
    origin: Origin,
    effects: Vec<Effect>,
    event: EventContext,
    event_depth: u32,
    reaction: Option<Reaction>,
    target_context: state::TargetContext,
    bound_target: Option<UnitId>,
    current_summon: Option<SummonId>,
    modifier_snapshot: Option<std::sync::Arc<(Element, Stats)>>,
    dynamic_scopes: crate::dynamic_scope::ScopeFrames,
    damage_context: state::DamageContext,
    attack_type_aliases: Vec<(UnitId, AttackType, AttackType)>,
}

impl HitTask {
    fn swap_context<F>(&mut self, state: &mut State<'_, F>) {
        macro_rules! swap {
            ($($field:ident),+ $(,)?) => {
                $(std::mem::swap(&mut self.$field, &mut state.$field);)+
            };
        }
        swap!(
            event,
            event_depth,
            reaction,
            target_context,
            bound_target,
            current_summon,
            modifier_snapshot,
            dynamic_scopes,
            damage_context,
            attack_type_aliases,
        );
    }

    fn execute<F: DamageFormula>(mut self, state: &mut State<'_, F>) -> Result<(), String> {
        let actor = self.executor.victim;
        // 收尾任务可以读取已归零的受击者。只要求执行者存活，其余参与者核对生命和共享池。
        if !state.units[actor].alive()
            || !self.executor.same_life(state)
            || self.source.is_some_and(|source| !source.same_life(state))
            || self.target.is_some_and(|target| !target.same_life(state))
            || self
                .current_summon
                .is_some_and(|id| !state.axes[state.summons[id.0].axis].active(&state.units))
        {
            return Ok(());
        }
        self.swap_context(state);
        let origin = match &self.origin {
            Origin::Action(id) => EffectOrigin::Action(id),
            Origin::Variable(key) => EffectOrigin::Variable(key),
        };
        let result = state.apply_effects(actor, origin, &self.effects);
        self.swap_context(state);
        result
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 扣盾、付款和代偿期间也可能发生嵌套命中。最外层队列等到结果和通知都确定后执行。
    pub(in crate::engine) fn with_hit_boundary<T>(
        &mut self,
        pending_start: usize,
        settle: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        self.hit_tasks.push(Default::default());
        let settled = settle(self);
        // 只释放本层预留，外层仍在等待付款。命中结束任务读取已确认的受击名单。
        self.attack.pending_hits.truncate(pending_start);
        let result = settled.and_then(|value| {
            // 派发中又登记到根命中的任务继续排在队尾。递归深度以外另限同一队列的工作量。
            let mut count = 0;
            while let Some(task) = self.hit_tasks.last_mut().and_then(|q| q.pop_front()) {
                if count == MAX_REPEATS {
                    return Err("hit end task limit exceeded".into());
                }
                count += 1;
                task.execute(self)?;
            }
            Ok(value)
        });
        self.hit_tasks.pop();
        result
    }

    pub(super) fn at_hit_end(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        root: bool,
        effects: &[Effect],
    ) -> Result<(), String> {
        if self.hit_tasks.is_empty() {
            // 整次受击的通知可能已经越过最后一个命中边界。
            if matches!(self.event.change, EventResult::Received(..))
                || matches!(self.reaction, Some(Reaction::Received { .. }))
            {
                return self.apply_effects(actor, action, effects);
            }
            return Err("hit end requires a damage callback".into());
        }
        let index = if root { 0 } else { self.hit_tasks.len() - 1 };
        let task = HitTask {
            executor: self.damage_life(actor),
            source: self
                .event
                .source
                .and_then(|source| source.combatant(self))
                .map(|unit| self.damage_life(unit)),
            target: self.event.target.map(|id| self.damage_life(id)),
            origin: match action {
                EffectOrigin::Action(id) => Origin::Action(id.into()),
                EffectOrigin::Variable(key) => Origin::Variable(key.clone()),
            },
            effects: effects.to_vec(),
            event: self.event,
            event_depth: self.event_depth,
            reaction: None,
            target_context: self.target_context,
            bound_target: self.bound_target,
            current_summon: self.current_summon,
            modifier_snapshot: self.modifier_snapshot.clone(),
            dynamic_scopes: self.dynamic_scopes.clone(),
            damage_context: self.damage_context,
            attack_type_aliases: self.attack_type_aliases.clone(),
        };
        self.hit_tasks[index].push_back(task);
        Ok(())
    }
}
