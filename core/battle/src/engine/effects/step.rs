//! 脚本时点与效果体的共同入口。一次进入只产生一个执行凭证，切换攻击时移交它。
use super::*;
use crate::engine::operations::ControlledHits;

/// 调用方交出整个列表及执行方式。续选输入只交给首项，联合攻击一次取走相邻两项。
pub(in crate::engine) enum Script<'s> {
    Sequence,
    /// 这一层列表对剩余名单逐人执行。某次入选进入的分支只代表当前接收者。
    Selected(&'s [UnitId]),
    /// 动作持有隐式攻击。暂停点之后的列表尚未进入，当前决策只消费一次输入。
    Action {
        input: Option<SegmentInput>,
        following: &'s [Effect],
    },
    Instance,
    Joint,
    Combo,
    Controlled(ControlledHits),
    Iteration {
        may_continue: bool,
    },
}

struct Node<'e> {
    index: usize,
    work: Work<'e>,
}

enum Work<'e> {
    Effect(&'e Effect, Option<SegmentInput>),
    Joint(&'e [Effect]),
    Controlled(&'e Effect, ControlledHits),
}

impl<'s> Script<'s> {
    /// 执行器先登记返回位置，再交出一次性游标。独立攻击从列表起点预告。
    pub(in crate::engine) fn execute<F: DamageFormula>(
        mut self,
        state: &mut State<'_, F>,
        actor: UnitId,
        action: EffectOrigin<'_>,
        cursor: state::ScriptCursor<'_>,
    ) -> Result<(), String> {
        if matches!(self, Self::Instance | Self::Combo)
            && !state.begin_effect_attack(actor, action)?
        {
            // 独立攻击由创建它的帧收尾。连击尚未开段，直接交回执行权。
            return Ok(());
        }
        let segment = match self {
            Self::Combo => state.begin_segment(action),
            _ => None,
        };
        let effects = cursor.effects();
        use state::CastPosition::IndependentTail;
        let outer = state.cast.position;
        let root = matches!(self, Self::Action { .. });
        let mut tail = match self {
            Self::Action { following, .. } => Some(attack::ActionTail::new(effects, following)),
            Self::Sequence
            | Self::Iteration {
                may_continue: false,
            }
            | Self::Selected([_])
                if outer == IndependentTail =>
            {
                Some(attack::ActionTail::new(effects, &[]))
            }
            _ => None,
        };
        state.for_each_active(actor, self.nodes(effects), |state, node| {
            if let Some(tail) = &mut tail {
                tail.arrive(state, actor, action, node.index, root)?;
                if !state.can_resume_effects(actor) {
                    return Ok(());
                }
            }
            let (from, position) = node.continuation(outer, tail.as_mut(), state.rules());
            cursor.enter(state, from);
            state.cast.position = position;
            let result = node.execute(state, actor, action);
            state.cast.position = outer;
            result
        })?;
        if let Some(mut tail) = tail.filter(|_| root) {
            tail.arrive(state, actor, action, effects.len(), true)?;
        }
        state.end_segment(segment, None)
    }

    fn nodes<'e>(
        &mut self,
        effects: &'e [Effect],
    ) -> impl Iterator<Item = Node<'e>> + use<'_, 'e, 's> {
        let mut next = 0;
        std::iter::from_fn(move || {
            let index = next;
            let effect = effects.get(index)?;
            next += 1;
            let work = match self {
                Self::Controlled(control) => Work::Controlled(effect, *control),
                Self::Action { input, .. } if input.is_some() => Work::Effect(effect, input.take()),
                Self::Joint => Work::Effect(effect, None),
                _ if matches!(effect, Effect::AttackInstance { .. })
                    && matches!(effects.get(next), Some(Effect::LinkedAttackInstance { .. })) =>
                {
                    next += 1;
                    Work::Joint(&effects[index..next])
                }
                _ => Work::Effect(effect, None),
            };
            Some(Node { index, work })
        })
    }
}

impl Node<'_> {
    /// 首击预告仍包含当前直接命中。施放可以交权的时点由所在攻击帧和返回后的任务决定。
    fn continuation(
        &self,
        outer: state::CastPosition,
        mut tail: Option<&mut attack::ActionTail<'_>>,
        rules: &Mechanics,
    ) -> (usize, state::CastPosition) {
        use crate::model::EffectSemantics as S;
        use state::CastPosition::{Body, IndependentTail, Outside};
        let effect = match self.work {
            Work::Joint(_) => return (self.index + 2, Outside),
            Work::Controlled(effect, _) | Work::Effect(effect, _) => effect,
        };
        let node = effect.semantics();
        let from = self.index + usize::from(!node.starts_attack());
        // 连击选段本身是施放正文。显式嵌套段和逐击落点只能交还本段。
        let position = match node {
            _ if outer == Outside => Outside,
            S::Segment(_) | S::Bounce(..) => Outside,
            S::Sequence(_)
            | S::OptionalSequence(_)
            | S::Conditional(..)
            | S::Repeat(..)
            | S::Selection { .. }
            | S::Enemies(..)
            | S::TurnSelection(Some(_))
                if tail
                    .as_mut()
                    .is_some_and(|tail| tail.independent_after(rules, self.index + 1)) =>
            {
                IndependentTail
            }
            _ => Body,
        };
        (from, position)
    }

    fn execute<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        match self.work {
            Work::Joint(pair) => state.joint_attack(actor, action, pair),
            Work::Effect(effect, input) => state.enter_node(actor, action, effect, input),
            Work::Controlled(effect, control) => {
                if !control.valid(state, actor) {
                    return Ok(());
                }
                if let Effect::InstantDot {
                    element,
                    ratio,
                    target: Target::AbilityTarget,
                } = *effect
                {
                    state.script_step(actor, action, effect, |state| {
                        control.detonate(state, actor, action, element, ratio)
                    })
                } else {
                    state.enter_node(actor, action, effect, None)
                }
            }
        }
    }
}

/// 在进入节点时固定来源和目标。批次内每次执行各有自己的事件身份。
struct ScriptEvent {
    identity: AttackIdentity,
    executor: ExecutionActor,
    target: Option<state::UnitLife>,
    kind: EffectKind,
}

impl ScriptEvent {
    fn dispatch<F: DamageFormula>(
        &self,
        state: &mut State<'_, F>,
        action: EffectOrigin<'_>,
        event: BattleEvent,
    ) -> Result<(), String> {
        let context = EventContext {
            source: Some(self.identity.source),
            target: self.target.map(|life| life.id()),
            change: EventResult::Effect(self.kind),
        };
        state.dispatch_event(
            event,
            Some(self.identity.subject),
            Some(action),
            None,
            context.with_bindings(EventBindings {
                source: Some(combat::HitSource::effect(Participants::event(
                    self.executor,
                    self.identity.source,
                ))),
                target: self.target,
            }),
        )
    }
}

/// 节点已经通过执行预算和开始响应。字段私有，进入监听攻击时按值转交。
pub(super) struct Entered<'e> {
    effect: &'e Effect,
    order: timeline::AdvanceOrder,
    input: Option<SegmentDecision>,
}

impl<'e> Entered<'e> {
    pub(super) fn direct(
        effect: &'e Effect,
        order: timeline::AdvanceOrder,
        input: Option<SegmentDecision>,
    ) -> Self {
        Self {
            effect,
            order,
            input,
        }
    }

    pub(super) fn effect(&self) -> &'e Effect {
        self.effect
    }

    pub(super) fn into_parts(
        self,
    ) -> (&'e Effect, timeline::AdvanceOrder, Option<SegmentDecision>) {
        (self.effect, self.order, self.input)
    }
}

pub(super) enum Progress {
    Applied,
    Skipped,
}

/// 该节点的面板已经提交。逐人拉条把结束凭证交给批次，排期和后置状态完成后再发布。
pub(super) struct Settled(ScriptEvent);

impl Settled {
    pub(super) fn finish<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        self.0.dispatch(state, action, Effect::END)
    }
}

impl<F: DamageFormula> State<'_, F> {
    fn enter_node(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        input: Option<SegmentInput>,
    ) -> Result<(), String> {
        let direct = effect.direct_operation();
        // 失效帧的下一段连开始事件也跳过。监听器和独立攻击会建立自己的帧。
        if self.attack.is_current(actor, self.event_depth)
            && effect.semantics().starts_attack()
            && !self.attack_source_current()
        {
            return Ok(());
        }
        if self.controlled_opening().pending() && self.event_depth == 0 {
            self.bind_controlled_opening(actor, action, direct)?;
        }
        let order = self.advance_order(direct);
        self.script_step(actor, action, direct, |state| {
            let input = match input {
                Some(choice) => choice.resolve(state, actor, direct)?,
                None => None,
            };
            let entered = Entered {
                effect,
                order,
                input,
            };
            // 即时持续伤害和引爆沿用父攻击的累计值，命中别名从本次监听器开始。
            if state.attack.depth() != state.event_depth
                && matches!(
                    direct,
                    Effect::InstantDot { .. }
                        | Effect::DynamicInstantDot { .. }
                        | Effect::FormulaDamage {
                            attack_type: AttackType::Dot,
                            ..
                        }
                        | Effect::Detonate { .. }
                        | Effect::DetonateRandom { .. }
                )
            {
                return state.with_damage_context(Default::default(), |state| {
                    state.damage_context.begin_attack();
                    state.resolve_effect(actor, action, entered)
                });
            }
            state.resolve_effect(actor, action, entered)
        })
    }

    fn script_step(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        apply: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.run_step(
            actor,
            action,
            effect,
            |state| apply(state).map(|()| Progress::Applied),
            |state, settled| settled.finish(state, action),
        )
    }

    /// 预算包住开始响应、同步工作、面板提交和立即派发的结束响应。
    pub(super) fn run_step(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        apply: impl FnOnce(&mut Self) -> Result<Progress, String>,
        finish: impl FnOnce(&mut Self, Settled) -> Result<(), String>,
    ) -> Result<(), String> {
        self.counted_effect(|state| {
            let mut end = None;
            if state.listeners.observes_any([Effect::START, Effect::END]) {
                let context = state.target_context();
                // 逐笔选区仍在，原生命已经失效。事件不能改用施放主目标。
                let target = if context.frame.is_some() {
                    context.target
                } else {
                    context
                        .target
                        .or(state.event.target)
                        .or(state.bound_target())
                };
                let event = ScriptEvent {
                    identity: state.attack_identity(actor),
                    executor: state.execution_actor(actor),
                    target: target.map(|id| state.unit_life(id)),
                    kind: effect.kind(),
                };
                if state.listeners.observes_effect(Effect::START, event.kind) {
                    event.dispatch(state, action, Effect::START)?;
                    if !event.executor.can_continue(state) {
                        return Ok(());
                    }
                }
                if state.listeners.observes_effect(Effect::END, event.kind) {
                    end = Some(event);
                }
            }
            if matches!(apply(state)?, Progress::Applied) {
                state.settle_live_panel()?;
                if let Some(event) = end {
                    finish(state, Settled(event))?;
                }
            }
            Ok(())
        })
    }
}
