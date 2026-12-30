//! 执行中的绑定与返回地址。预告只读真实调用栈，不从父效果反推子任务的作用域。
use super::*;
use crate::engine::{
    effects::{EventBindings, PreviewTarget, Response, Script},
    operations::PrimaryChoice,
};

#[derive(Clone, Copy, Default)]
struct Bindings {
    primary: Option<UnitId>,
    opening: ControlledOpening,
    context: TargetContext,
}

impl Bindings {
    fn apply_opening(&mut self, opening: ControlledOpening) {
        if let ControlledOpening::Resolved { primary, .. } = opening {
            self.primary = primary;
            self.opening = opening;
            self.resolve_frame();
        }
    }

    fn resolve_frame(&mut self) {
        if let Some(frame) = &mut self.context.frame {
            self.opening.resolve(frame);
        }
    }
}

/// 延迟响应只捕获当前接收者、序号和主目标。响应独立选人，不能消耗调用方的受控首读。
#[derive(Clone, Copy)]
pub(in crate::engine) struct ResponseTargets {
    primary: Option<UnitId>,
    context: TargetContext,
}

#[derive(Clone, Copy)]
enum Exit {
    /// 正常返回时，逐人和空名单子任务把首读结果交回本段，显式重选留在子任务。
    ShareOpening,
    /// 独立响应和临时点名完整恢复调用方。
    Restore,
}

#[derive(Clone, Copy)]
struct ReturnPoint {
    caller: Bindings,
    exit: Exit,
}

impl ReturnPoint {
    fn resume(self, child: Bindings, success: bool) -> Bindings {
        let mut caller = self.caller;
        if success && matches!(self.exit, Exit::ShareOpening) && caller.opening.pending() {
            caller.apply_opening(child.opening);
        }
        caller
    }
}

#[derive(Clone)]
enum Frame {
    List {
        steps: Vec<PreviewTarget>,
        next: usize,
        independent: bool,
        repeat_may_reselect: bool,
        selected: Vec<UnitId>,
    },
    Scope(ReturnPoint),
}

#[derive(Clone, Default)]
pub(in crate::engine::state) struct Execution {
    active: Bindings,
    stack: Vec<Frame>,
    event: EventBindings,
    response: Option<Response>,
}

/// 只能在列表登记后交给节点执行器。没有预告监听者时，列表按相同顺序执行。
pub(in crate::engine) struct ScriptCursor<'e> {
    effects: &'e [Effect],
    address: Option<usize>,
}

impl<'e> ScriptCursor<'e> {
    pub(in crate::engine) fn effects(&self) -> &'e [Effect] {
        self.effects
    }

    pub(in crate::engine) fn enter<F>(&self, state: &mut State<'_, F>, remaining: usize) {
        if let Some(address) = self.address {
            let Frame::List { next, .. } = &mut state.execution.stack[address] else {
                unreachable!("run_script owns the list at its entry address")
            };
            *next = remaining;
        }
    }
}

impl<F> State<'_, F> {
    pub(in crate::engine) fn bound_target(&self) -> Option<UnitId> {
        self.execution.active.primary
    }

    pub(in crate::engine) fn controlled_opening(&self) -> ControlledOpening {
        self.execution.active.opening
    }

    pub(in crate::engine) fn target_context(&self) -> TargetContext
    where
        F: DamageFormula,
    {
        let mut context = self.execution.active.context;
        if context
            .frame
            .and_then(|frame| frame.outcome_life)
            .is_some_and(|life| !life.living(self))
        {
            context.target = None;
        }
        context
    }

    pub(in crate::engine) fn response_modifier(&self) -> Option<ModifierBinding> {
        self.execution
            .response
            .and_then(|response| response.modifier)
    }

    pub(in crate::engine) fn in_target_response(&self) -> bool {
        self.execution.response.is_some()
    }

    pub(in crate::engine) fn commit_primary(&mut self, choice: PrimaryChoice) {
        self.execution.active.primary = choice.into_target();
    }

    pub(in crate::engine) fn await_controlled_primary(&mut self) {
        self.execution.active.opening = ControlledOpening::Pending;
    }

    pub(in crate::engine) fn commit_opening(&mut self, choice: PrimaryChoice) {
        let primary = choice.into_target();
        self.execution
            .active
            .apply_opening(ControlledOpening::Resolved {
                primary,
                anchor: primary.and_then(|id| self.units[id].position),
            });
    }

    pub(in crate::engine) fn close_opening(&mut self) {
        self.execution.active.opening = ControlledOpening::Closed;
    }

    pub(in crate::engine) fn release_action_targets(&mut self) {
        self.execution.active.primary = None;
        self.close_opening();
    }

    #[cfg(all(test, feature = "diagnostics"))]
    pub(in crate::engine) fn fixture_primary(&mut self, primary: Option<UnitId>) {
        self.execution.active.primary = primary;
    }

    #[cfg(all(test, feature = "diagnostics"))]
    pub(in crate::engine) fn fixture_context(&mut self, context: TargetContext) {
        self.execution.active.context = context;
    }

    pub(in crate::engine) fn capture_response_targets(&self) -> ResponseTargets
    where
        F: DamageFormula,
    {
        ResponseTargets {
            primary: self.bound_target(),
            context: self.target_context(),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn event_bindings(&self) -> EventBindings {
        self.execution.event
    }

    /// 新事件先切断调用方的续行条件。时钟和嵌套事件有自己的响应资格。
    pub(in crate::engine) fn with_event_bindings<T>(
        &mut self,
        event: EventBindings,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = std::mem::replace(&mut self.execution.event, event);
        let response = self.execution.response.take();
        let result = run(self);
        self.execution.response = response;
        self.execution.event = previous;
        result
    }

    /// 响应和原目标共同构成一个返回位置。子任务报错或换命也会归还调用方的局部绑定。
    pub(in crate::engine) fn with_response(
        &mut self,
        response: Response,
        targets: ResponseTargets,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if !response.current(self) {
            return Ok(());
        }
        let next = Bindings {
            primary: targets.primary,
            context: targets.context,
            opening: ControlledOpening::Closed,
        };
        // 预告只模拟目标返回位置，执行资格始终归正在运行的响应所有。
        let outer = self.execution.response.replace(response);
        let result = self.with_bindings(next, Exit::Restore, run);
        self.execution.response = outer;
        result
    }

    pub(in crate::engine) fn modifier_actor(
        &self,
    ) -> Option<crate::engine::effects::ExecutionActor> {
        self.execution.response.and_then(Response::modifier_actor)
    }

    /// 只替换本层执行资格，保留监听实例、来源面板、事件和选区。返回时恢复外层生命检查。
    pub(in crate::engine) fn with_result_actor(
        &mut self,
        actor: crate::engine::effects::ExecutionActor,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let outer = self.execution.response;
        self.execution.response = outer.map(|response| response.with_revived_actor(actor));
        let result = run(self);
        self.execution.response = outer;
        result
    }

    pub(in crate::engine) fn run_response(
        &mut self,
        response: Response,
        targets: ResponseTargets,
        action: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        self.with_response(response, targets, |state| {
            state.apply_effects(response.actor(), action, effects)
        })
    }

    /// 普通列表由调用者决定是否收尾。联动者须能行动，响应始终沿用入口时的原执行者。
    pub(in crate::engine) fn can_resume_effects(&self, actor: UnitId) -> bool {
        self.execution
            .response
            .is_none_or(|response| response.current(self))
            && (!self.is_linked_actor(actor) || self.can_act(actor))
    }

    /// 进入、正常返回、出错退出和预告跨层都使用同一份返回约定。
    fn with_bindings<T>(
        &mut self,
        next: Bindings,
        exit: Exit,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let point = ReturnPoint {
            caller: std::mem::replace(&mut self.execution.active, next),
            exit,
        };
        let address = self.execution.stack.len();
        if address != 0 && self.attack.snapshot().is_none() {
            self.execution.stack.push(Frame::Scope(point));
        }
        let result = run(self);
        self.execution.stack.truncate(address);
        self.execution.active = point.resume(self.execution.active, result.is_ok());
        result
    }

    pub(in crate::engine) fn with_bound_target<T>(
        &mut self,
        primary: Option<UnitId>,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let next = Bindings {
            primary,
            opening: ControlledOpening::Closed,
            ..self.execution.active
        };
        self.with_bindings(next, Exit::Restore, run)
    }

    pub(in crate::engine) fn with_target_context<T>(
        &mut self,
        context: TargetContext,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut next = Bindings {
            context,
            ..self.execution.active
        };
        next.resolve_frame();
        self.with_bindings(next, Exit::ShareOpening, run)
    }

    pub(in crate::engine) fn with_target_scope<T>(
        &mut self,
        target: UnitId,
        frame: TargetFrame,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        self.with_target_context(
            TargetContext {
                target: Some(target),
                frame: Some(frame),
            },
            run,
        )
    }

    /// 在独立攻击或子动作开帧前登记列表。普通效果到达首击时只剩当前命中和各层后缀。
    pub(in crate::engine) fn run_script(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
        script: Script<'_>,
    ) -> Result<(), String> {
        let independent = matches!(script, Script::Instance);
        let track = self.attack.snapshot().is_none()
            && self.event_depth == 0
            && self.attack.owner() == Some(actor)
            && self.observes_selection()
            && (independent
                || self
                    .caster_action(actor)
                    .is_some_and(|active| !matches!(active.mode, CastMode::Controlled(_))));
        let address = self.execution.stack.len();
        if track {
            let repeat_may_reselect = matches!(script, Script::Iteration { may_continue: true })
                && ActionTargets::analyze(effects).may_reselect();
            self.execution.stack.push(Frame::List {
                steps: PreviewTarget::list(effects, 0),
                next: 0,
                independent,
                repeat_may_reselect,
                selected: match &script {
                    Script::Selected(roster) => roster.to_vec(),
                    _ => Vec::new(),
                },
            });
        }
        let cursor = ScriptCursor {
            effects,
            address: track.then_some(address),
        };
        let result = script.execute(self, actor, action, cursor);
        self.execution.stack.truncate(address);
        result
    }

    /// 已进入的作用域提供返回位置。尚未执行的分支保留重选的不确定性。
    pub(in crate::engine) fn announce_attack_selection(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        let stack = std::mem::take(&mut self.execution.stack);
        let result = self.announce_continuation(actor, action, &stack);
        self.execution.stack = stack;
        result
    }

    fn announce_continuation(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        stack: &[Frame],
    ) -> Result<(), String> {
        let mut active = self.execution.active;
        let mut known = active.primary.is_some();
        for frame in stack.iter().rev() {
            match frame {
                Frame::Scope(point) => {
                    active = point.resume(active, true);
                    known = active.primary.is_some();
                }
                Frame::List {
                    steps,
                    next,
                    independent,
                    repeat_may_reselect,
                    selected,
                } => {
                    self.with_bindings(active, Exit::Restore, |state| {
                        state.announce_targets(actor, action, &steps[*next..], &mut known, selected)
                    })?;
                    if *independent {
                        break;
                    }
                    if *repeat_may_reselect {
                        known = false;
                    }
                }
            }
        }
        Ok(())
    }
}
