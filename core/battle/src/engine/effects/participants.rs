//! 伤害和治疗先绑定施放者、出手者和面板，逐击和逐人结算沿用同一份绑定。
//! 施放者是当前效果的执行单位。联合攻击的原动作施放者由 `ActionCaster` 单独查询。
//! 目标在选人流程中确定，出手身份切换保留该动作的主目标。
use super::*;

/// 绑定方式决定回调后复查谁，以及附伤是否沿用外层召唤轴和状态面板。
#[derive(Clone, Copy)]
enum Binding {
    /// 沿用执行者的资格，包括亡语与反伤。
    Inherited(Source),
    /// 只指定面板，出手资格仍由外层攻击管理。
    Panel(Source),
    /// 显式指定的出手者和面板都须存活，即使二者恰好指向同一单位。
    Assigned,
    /// 上下文单位同时提供倍率变量、出手身份和面板。
    Context,
    /// 委托治疗和令使伤害沿用各自的执行资格，由指定单位提供面板和事件来源。
    Delegated,
}

/// 面板只依赖提供者的生命和部署。消费自然回合的权限留给执行者。
#[derive(Clone, Copy)]
struct Panel {
    life: state::UnitLife,
    deployment: Option<timeline::SummonRequest>,
}

impl From<ExecutionActor> for Panel {
    fn from(actor: ExecutionActor) -> Self {
        Self {
            life: actor.life,
            deployment: actor.summon.map(timeline::SummonCast::request),
        }
    }
}

impl Panel {
    fn living<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.life.living(state)
            && self
                .deployment
                .is_none_or(|request| request.owner(state).is_some())
    }
}

/// 选人结束时一起绑定出手者与面板。后续阶段只能读取编号或核对原生命。
#[derive(Clone, Copy)]
pub(in crate::engine) struct Participants {
    pub(super) caster: UnitId,
    actor: ExecutionActor,
    panel: Panel,
    binding: Binding,
}

impl Participants {
    fn single(caster: UnitId, actor: ExecutionActor, binding: Binding) -> Self {
        Self {
            caster,
            actor,
            panel: actor.into(),
            binding,
        }
    }

    pub(super) fn executor(self) -> ExecutionActor {
        self.actor
    }

    /// 事件来源可能已倒下。沿用原生命和轴，派生数值使用本次选择的面板。
    pub(super) fn event(actor: ExecutionActor, source: Source) -> Self {
        Self::single(actor.id(), actor, Binding::Inherited(source))
    }

    pub(in crate::engine) fn actor(self) -> UnitId {
        self.actor.id()
    }

    pub(in crate::engine) fn panel(self) -> UnitId {
        self.panel.life.id()
    }

    /// 本次效果选人时就固定来源，显式指定出手者时沿用单位身份。
    pub(in crate::engine) fn event_source(self) -> Source {
        match self.binding {
            Binding::Inherited(source) | Binding::Panel(source) => source,
            Binding::Assigned | Binding::Context | Binding::Delegated => self.actor().into(),
        }
    }

    /// 出手资格按原生命和显式借用条件判定。攻击帧可以在轴的施放作用域之外结算。
    pub(in crate::engine) fn available<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.actor.life.same_life(state) && self.retains_roles(state)
    }

    /// 已发出的命中只继续依赖明确借用的角色。付款者换命、联动者被召回时，
    /// 已经发出的自身伤害和已扣韧的转化沿用原来源。
    pub(in crate::engine) fn retains_roles<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        match self.binding {
            Binding::Inherited(_) => true,
            Binding::Panel(_) => self.panel.living(state),
            Binding::Assigned => self.actor.living(state) && self.panel.living(state),
            Binding::Context | Binding::Delegated => self.actor.same_instance(state),
        }
    }

    pub(super) fn variables(self) -> UnitId {
        match self.binding {
            Binding::Context => self.actor(),
            _ => self.caster,
        }
    }

    /// 显式借用的面板按本击读取。出手者也绑定到该单位时，仍保留借用语义。
    pub(in crate::engine) fn has_explicit_panel(self) -> bool {
        matches!(self.binding, Binding::Panel(_) | Binding::Assigned)
    }
}

impl<F: DamageFormula> operations::ValueContext<'_, '_, F> {
    /// 指定出手者缺席时直接跳过，避免后续面板选择器绑定主目标或报告无关错误。
    fn borrow_panel(
        &mut self,
        caster: UnitId,
        attacker: Option<Target>,
        panel: Target,
    ) -> Result<Option<Participants>, String> {
        let (actor, binding) = if let Some(attacker) = attacker {
            let Some(actor) = self.condition_unit(caster, &attacker, "damage attacker")? else {
                return Ok(None);
            };
            let actor = self.selected_actor(attacker, actor);
            if !actor.living(self) {
                return Ok(None);
            }
            (actor, Binding::Assigned)
        } else {
            (
                self.execution_actor(caster),
                Binding::Panel(self.attack_identity(caster).source),
            )
        };
        Ok(self
            .condition_binding(caster, &panel, "damage panel")?
            .map(|id| Participants {
                caster,
                actor,
                panel: self.selected_actor(panel, id).into(),
                binding,
            }))
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 自身出手与面板共用同一生命。亡语、反伤和周期伤害可从已归零的单位发出。
    pub(in crate::engine) fn unit_participants(&self, actor: UnitId) -> Participants {
        let source = self.attack_identity(actor).source;
        let mut roles = Participants::event(self.execution_actor(actor), source);
        if let Some(life) = self.scheduled_panel(actor) {
            roles.panel = Panel {
                life,
                deployment: None,
            };
            roles.binding = Binding::Panel(source);
        }
        roles
    }

    pub(super) fn delegated_participants(&self, caster: UnitId, actor: UnitId) -> Participants {
        Participants::single(
            caster,
            ExecutionActor::unit(self.unit_life(actor)),
            Binding::Delegated,
        )
    }

    /// 显式换源隔离外层召唤轴和状态面板，即使出手者恰好等于施放者。
    pub(super) fn with_damage_source<T>(
        &mut self,
        source: Participants,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let scope = match source.binding {
            Binding::Inherited(_) | Binding::Panel(_) => {
                SourceScope::InheritPanel(self.current_summon)
            }
            Binding::Assigned | Binding::Context | Binding::Delegated => SourceScope::Unit(None),
        };
        self.with_source_scope(scope, run)
    }

    /// 伤害和治疗共用选人出口。先取得执行资格，后续才读取本次用量和随机结果。
    pub(super) fn bind_participants(
        &mut self,
        caster: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<Option<Participants>, String> {
        Ok(self
            .select_participants(caster, action, effect)?
            .filter(|source| source.available(self)))
    }

    /// 两个显式选择器依次相对同一施放者读取。可缺席的来源返回空，
    /// 要求已有绑定的表达式保留缺失错误。普通效果沿用当前执行者。
    fn select_participants(
        &mut self,
        caster: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<Option<Participants>, String> {
        use Effect::*;
        let mut values = self.effect_values(caster, action);
        let source = match *effect {
            AdditionalDamageBy {
                attacker, panel, ..
            }
            | AdditionalBreakDamageBy {
                attacker, panel, ..
            } => {
                return values.borrow_panel(caster, Some(attacker), panel);
            }
            ElementalDamageBy { panel, .. } => return values.borrow_panel(caster, None, panel),
            ElationDamageBy {
                source, additional, ..
            }
            | DynamicElationDamage {
                source: Some(source),
                additional,
                ..
            } => {
                let panel = values.expression_target(caster, source)?;
                let panel = values.selected_actor(source, panel);
                let (actor, binding) = if additional && source == Target::EventSource {
                    (panel, Binding::Assigned)
                } else {
                    (
                        values.execution_actor(caster),
                        Binding::Panel(values.attack_identity(caster).source),
                    )
                };
                Participants {
                    caster,
                    actor,
                    panel: panel.into(),
                    binding,
                }
            }
            AdditionalDamage {
                from_context: true, ..
            } => {
                let actor = values
                    .target_context()
                    .target
                    .ok_or("additional damage requires context target")?;
                Participants::single(
                    caster,
                    values.selected_actor(Target::ContextTarget, actor),
                    Binding::Context,
                )
            }
            DerivedDamage { source, .. } => {
                let Some(actor) =
                    values.condition_unit(caster, &source, "derived damage source")?
                else {
                    return Ok(None);
                };
                Participants::single(
                    caster,
                    values.selected_actor(source, actor),
                    Binding::Assigned,
                )
            }
            HealBy { healer, .. } => {
                let actor = values.expression_target(caster, healer)?;
                Participants::single(
                    caster,
                    values.selected_actor(healer, actor),
                    Binding::Delegated,
                )
            }
            _ => values.unit_participants(caster),
        };
        Ok(Some(source))
    }
}
