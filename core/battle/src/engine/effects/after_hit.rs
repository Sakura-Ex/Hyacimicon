//! 命中回调可以把子效果排到本次命中或最外层命中收尾。分摊的各份共用一个边界。
use super::*;

#[derive(Clone)]
enum Origin<'a> {
    Action(std::borrow::Cow<'a, str>),
    Variable(crate::variables::ValueKey),
}

/// 队列仅决定执行顺序。登记时保留的响应负责恢复身份并核对各方生命。
#[derive(Clone)]
pub(in crate::engine) struct HitTask<'a> {
    origin: Origin<'a>,
    effects: std::borrow::Cow<'a, [Effect]>,
    response: context::CapturedResponse,
}

impl HitTask<'_> {
    fn execute<F: DamageFormula>(self, state: &mut State<'_, F>) -> Result<(), String> {
        let origin = match &self.origin {
            Origin::Action(id) => EffectOrigin::Action(id),
            Origin::Variable(key) => EffectOrigin::Variable(key),
        };
        self.response.execute(state, origin, &self.effects)
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 扣盾、付款和代偿期间也可能发生嵌套命中。最外层队列等到结果和通知都确定后执行。
    pub(in crate::engine) fn with_hit_boundary<T>(
        &mut self,
        settle: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        self.with_retained_attacks(|state| {
            state.hit_tasks.push(Default::default());
            let result = settle(state).and_then(|value| {
                // 派发中登记到根命中的任务继续排在队尾，单独限制同一队列的工作量。
                let mut count = 0;
                while let Some(task) = state.hit_tasks.last_mut().and_then(|q| q.pop_front()) {
                    if count == MAX_REPEATS {
                        return Err("hit end task limit exceeded".into());
                    }
                    count += 1;
                    task.execute(state)?;
                }
                Ok(value)
            });
            state.hit_tasks.pop();
            result
        })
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
                return self.run_response(
                    Response::hit_end(self.execution_actor(actor))
                        .with_modifier(self.response_modifier()),
                    self.capture_response_targets(),
                    action,
                    effects,
                );
            }
            return Err("hit end requires a damage callback".into());
        }
        let index = if root { 0 } else { self.hit_tasks.len() - 1 };
        let task = HitTask {
            response: self.capture_response(actor),
            origin: match action {
                EffectOrigin::Action(id) => Origin::Action(self.listeners.names.origin(id)),
                EffectOrigin::Variable(key) => Origin::Variable(key.clone()),
            },
            effects: self.listeners.names.deferred(effects),
        };
        self.hit_tasks[index].push_back(task);
        Ok(())
    }
}
