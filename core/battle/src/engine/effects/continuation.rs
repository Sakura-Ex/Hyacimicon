//! 回调返回后，按发起工作的那一层核对执行资格。回调已经写入的战场变化由战场保留。
use super::*;

/// 一次执行持有的单位生命、共享生命池和可选的召唤施放身份。
/// 在交出控制权前取得，返回后按这项工作是否要求存活选择复查方法。
#[derive(Clone, Copy)]
pub(in crate::engine) struct ExecutionActor {
    pub(super) life: state::UnitLife,
    pub(super) summon: Option<timeline::SummonCast>,
}

impl ExecutionActor {
    pub(super) fn unit(life: state::UnitLife) -> Self {
        Self { life, summon: None }
    }

    pub(in crate::engine) fn id(self) -> UnitId {
        self.life.id()
    }

    pub(in crate::engine) fn after_revival<F: DamageFormula>(
        self,
        state: &State<'_, F>,
    ) -> Option<Self> {
        let next = Self {
            life: state.unit_life(self.id()),
            ..self
        };
        (self.life.revived_as(next.life) && next.living(state)).then_some(next)
    }

    /// 亡语、状态来源和已经提交的命中可以沿用倒下的原生命。
    pub(in crate::engine) fn same_instance<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.life.same_life(state)
            && self.summon.is_none_or(|cast| {
                // 原部署仍可归因。即时模板没有部署，按其独立施放资格判断。
                cast.axis(state).is_some() || cast.owner(state).is_some()
            })
    }

    /// 脚本和攻击的开始响应可以撤销这次出手。外层响应的条件也必须仍然成立。
    pub(super) fn can_continue<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.same_instance(state) && state.can_resume_effects(self.id())
    }

    /// 新的主动操作和命中末尾任务还要求执行者存活在场。
    pub(in crate::engine) fn living<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.life.living(state) && self.summon.is_none_or(|cast| cast.owner(state).is_some())
    }
}

/// 同一次通知的所有监听器共用这份身份。伤害通知直接借用命中生成时的参与者。
#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct EventBindings {
    pub(super) source: Option<combat::HitSource>,
    pub(super) target: Option<state::UnitLife>,
}

impl EventBindings {
    pub(super) fn participants(self) -> Option<Participants> {
        self.source.and_then(combat::HitSource::participants)
    }

    fn current<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.participants().is_none_or(|source| {
            source.executor().same_instance(state) && source.retains_roles(state)
        }) && self.target.is_none_or(|life| life.same_life(state))
    }
}

/// 效果入口指定续行规则，当前执行层持有它。嵌套事件和独立响应返回时恢复上层规则。
#[derive(Clone, Copy)]
pub(in crate::engine) struct Response {
    continuation: Continuation,
    pub(in crate::engine) modifier: Option<state::ModifierBinding>,
}

#[derive(Clone, Copy)]
enum Continuation {
    /// 付款已经完成，回执中的后续工作仍归同一付款单位。
    Committed(UnitId),
    /// 监听器、挂载和解除沿用触发时的生命。亡语和状态响应允许来源倒下。
    Immediate(ExecutionActor),
    /// 命中末尾任务还依赖原来源、目标、明确借用的面板和存活的执行者。
    HitEnd(ExecutionActor),
}

impl Response {
    pub(super) fn committed(actor: UnitId) -> Self {
        Self {
            continuation: Continuation::Committed(actor),
            modifier: None,
        }
    }

    pub(super) fn immediate(actor: ExecutionActor) -> Self {
        Self {
            continuation: Continuation::Immediate(actor),
            modifier: None,
        }
    }

    pub(super) fn hit_end(actor: ExecutionActor) -> Self {
        Self {
            continuation: Continuation::HitEnd(actor),
            modifier: None,
        }
    }

    pub(super) fn with_modifier(mut self, modifier: Option<state::ModifierBinding>) -> Self {
        self.modifier = modifier;
        self
    }

    /// 已提交命中的续行仅更新本次响应的执行者。状态仍指向触发时的实例。
    pub(in crate::engine) fn with_revived_actor(mut self, actor: ExecutionActor) -> Self {
        self.continuation = Continuation::Immediate(actor);
        self
    }

    pub(in crate::engine) fn modifier_actor(self) -> Option<ExecutionActor> {
        match self.continuation {
            Continuation::Immediate(actor) if self.modifier.is_some() => Some(actor),
            _ => None,
        }
    }

    pub(in crate::engine) fn actor(self) -> UnitId {
        match self.continuation {
            Continuation::Committed(id) => id,
            Continuation::Immediate(actor) | Continuation::HitEnd(actor) => actor.id(),
        }
    }

    pub(in crate::engine) fn current<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        match self.continuation {
            Continuation::Committed(_) => true,
            Continuation::Immediate(actor) => actor.same_instance(state),
            Continuation::HitEnd(actor) => {
                actor.living(state) && state.event_bindings().current(state)
            }
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 在付款、复制、开始响应等可重入步骤之前记录原执行者。
    pub(in crate::engine) fn execution_actor(&self, actor: UnitId) -> ExecutionActor {
        self.cast_executor(actor, self.current_summon)
    }

    /// 动作授权持有召唤部署，直到开始响应返回后才将部署交给技能脚本。
    pub(in crate::engine) fn cast_executor(
        &self,
        actor: UnitId,
        summon: Option<timeline::SummonCast>,
    ) -> ExecutionActor {
        ExecutionActor {
            life: self.unit_life(actor),
            summon,
        }
    }

    /// 派生真伤沿用原来出手的角色或独立轴。换命撤销派生，倒下的原来源仍可结算。
    pub(super) fn response_hit_source(&self) -> Result<Option<combat::HitSource>, String> {
        let bindings = self.event_bindings();
        let source = bindings.source.ok_or("missing damage source")?;
        Ok(bindings.current(self).then_some(source))
    }

    /// 显式引用事件来源时保留它的原生命和部署。其他选择器本次独立绑定。
    pub(super) fn selected_actor(&self, target: Target, id: UnitId) -> ExecutionActor {
        let bindings = self.event_bindings();
        match target {
            Target::EventSource => {
                if let Some(source) = bindings.participants() {
                    return source.executor();
                }
            }
            Target::EventTarget => {
                if let Some(life) = bindings.target.filter(|life| life.id() == id) {
                    return ExecutionActor::unit(life);
                }
            }
            _ => {}
        }
        ExecutionActor::unit(self.unit_life(id))
    }
}
