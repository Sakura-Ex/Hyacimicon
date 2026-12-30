//! 伤害和治疗先绑定施放者、出手者和面板，逐击和逐人结算沿用同一份绑定。
//! 施放者是当前效果的执行单位。联合攻击的原动作施放者由 `ActionCaster` 单独查询。
//! 目标在选人流程中确定，出手身份切换保留该动作的主目标。
use super::*;

/// 绑定方式决定回调后复查谁，以及附伤是否沿用外层召唤轴和状态面板。
#[derive(Clone, Copy)]
enum Binding {
    /// 沿用执行者的资格，包括亡语与反伤。
    Inherited,
    /// 只指定面板，出手资格仍由外层攻击管理。
    Panel,
    /// 显式指定的出手者和面板都须存活，即使二者恰好指向同一单位。
    Assigned,
    /// 上下文单位同时提供倍率变量、出手身份和面板。
    Context,
    /// 委托治疗和衍生伤害由施放者计算基础量，指定单位提供面板和事件来源。
    Delegated,
}

/// 本次效果绑定的实例。面板提供属性和装备，出手者决定事件、标记和随机流。
#[derive(Clone, Copy)]
pub(in crate::engine) struct Participants {
    pub(super) caster: UnitId,
    pub(in crate::engine) actor: UnitId,
    pub(in crate::engine) panel: UnitId,
    binding: Binding,
}

impl From<UnitId> for Participants {
    fn from(caster: UnitId) -> Self {
        Self {
            caster,
            actor: caster,
            panel: caster,
            binding: Binding::Inherited,
        }
    }
}

impl Participants {
    pub(super) fn delegated(caster: UnitId, actor: UnitId) -> Self {
        Self {
            caster,
            actor,
            panel: actor,
            binding: Binding::Delegated,
        }
    }

    /// 在攻击开始、命中预览等回调后复查绑定的原实例。
    pub(in crate::engine) fn available<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        match self.binding {
            Binding::Panel => state.units[self.panel].alive(),
            Binding::Assigned => state.units[self.actor].alive() && state.units[self.panel].alive(),
            Binding::Inherited | Binding::Context | Binding::Delegated => true,
        }
    }

    pub(super) fn variables(self) -> UnitId {
        match self.binding {
            Binding::Context => self.actor,
            _ => self.caster,
        }
    }

    /// 显式借用的面板按本击读取。出手者也绑定到该单位时，仍保留借用语义。
    pub(in crate::engine) fn has_explicit_panel(self) -> bool {
        matches!(self.binding, Binding::Panel | Binding::Assigned)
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
            (caster, Binding::Panel)
        };
        Ok(self
            .condition_binding(caster, &panel, "damage panel")?
            .map(|panel| Participants {
                caster,
                actor,
                panel,
                binding,
            }))
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 显式换源隔离外层召唤轴和状态面板，即使出手者恰好等于施放者。
    pub(super) fn with_damage_source<T>(
        &mut self,
        source: Participants,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let scope = match source.binding {
            Binding::Inherited | Binding::Panel => SourceScope::InheritPanel(self.current_summon),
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
                    (caster, Binding::Panel)
                };
                Participants {
                    caster,
                    actor,
                    panel,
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
                Participants {
                    caster,
                    actor,
                    panel: actor,
                    binding: Binding::Context,
                }
            }
            DerivedDamage { source, .. } => {
                let Some(actor) =
                    values.condition_unit(caster, &source, "derived damage source")?
                else {
                    return Ok(None);
                };
                Participants::delegated(caster, actor)
            }
            HealBy { healer, .. } => {
                Participants::delegated(caster, values.expression_target(caster, healer)?)
            }
            _ => caster.into(),
        };
        Ok(Some(source))
    }
}
