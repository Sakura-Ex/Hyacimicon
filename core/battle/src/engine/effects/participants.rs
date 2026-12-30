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

/// 选人结束时一起绑定出手者与面板。后续阶段只能读取编号或核对原生命。
#[derive(Clone, Copy)]
pub(in crate::engine) struct Participants {
    pub(super) caster: UnitId,
    actor: combat::DamageLife,
    panel: combat::DamageLife,
    binding: Binding,
}

impl Participants {
    fn single(caster: UnitId, actor: combat::DamageLife, binding: Binding) -> Self {
        Self {
            caster,
            actor,
            panel: actor,
            binding,
        }
    }

    pub(in crate::engine) fn actor(self) -> UnitId {
        self.actor.victim
    }

    pub(in crate::engine) fn panel(self) -> UnitId {
        self.panel.victim
    }

    /// 本次效果选人时就固定来源，显式指定出手者时沿用单位身份。
    pub(in crate::engine) fn event_source(self) -> Source {
        match self.binding {
            Binding::Inherited(source) | Binding::Panel(source) => source,
            Binding::Assigned | Binding::Context | Binding::Delegated => self.actor().into(),
        }
    }

    /// 进入出手流程时复查执行者身份。亡语与反伤可沿用同一条已归零的生命。
    pub(in crate::engine) fn available<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.actor.same_life(state) && self.retains_roles(state)
    }

    /// 已发出的命中只继续依赖明确借用的角色。付款者换命、联动者被召回时，
    /// 已经发出的自身伤害和已扣韧的转化沿用原来源。
    pub(in crate::engine) fn retains_roles<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        let live =
            |life: combat::DamageLife| life.same_life(state) && state.units[life.victim].alive();
        match self.binding {
            Binding::Inherited(_) => true,
            Binding::Panel(_) => live(self.panel),
            Binding::Assigned => live(self.actor) && live(self.panel),
            Binding::Context | Binding::Delegated => self.actor.same_life(state),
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
            (actor, Binding::Assigned)
        } else {
            (caster, Binding::Panel(self.attack_identity(caster).source))
        };
        Ok(self
            .condition_binding(caster, &panel, "damage panel")?
            .map(|panel| Participants {
                caster,
                actor: self.damage_life(actor),
                panel: self.damage_life(panel),
                binding,
            }))
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 自身出手与面板共用同一生命。亡语、反伤和周期伤害可从已归零的单位发出。
    pub(in crate::engine) fn unit_participants(&self, actor: UnitId) -> Participants {
        Participants::single(
            actor,
            self.damage_life(actor),
            Binding::Inherited(self.attack_identity(actor).source),
        )
    }

    pub(super) fn delegated_participants(&self, caster: UnitId, actor: UnitId) -> Participants {
        Participants::single(caster, self.damage_life(actor), Binding::Delegated)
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

    /// 两个显式选择器依次相对同一施放者读取。可缺席的来源返回空，
    /// 要求已有绑定的表达式保留缺失错误。普通效果沿用当前执行者。
    pub(super) fn bind_participants(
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
                let (actor, binding) = if additional && source == Target::EventSource {
                    (panel, Binding::Assigned)
                } else {
                    (
                        caster,
                        Binding::Panel(values.attack_identity(caster).source),
                    )
                };
                Participants {
                    caster,
                    actor: values.damage_life(actor),
                    panel: values.damage_life(panel),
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
                Participants::single(caster, values.damage_life(actor), Binding::Context)
            }
            DerivedDamage { source, .. } => {
                let Some(actor) =
                    values.condition_unit(caster, &source, "derived damage source")?
                else {
                    return Ok(None);
                };
                Participants::single(caster, values.damage_life(actor), Binding::Assigned)
            }
            HealBy { healer, .. } => {
                let actor = values.expression_target(caster, healer)?;
                values.delegated_participants(caster, actor)
            }
            _ => values.unit_participants(caster),
        };
        Ok(Some(source))
    }
}
