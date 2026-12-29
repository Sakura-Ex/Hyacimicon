//! 绑定动作主目标。先检查有优先权的嘲讽，再按本次绑定的失效规则决定是否重新选择。
//! 出队时先检查绑定，确认请求可执行后才抽取替代目标。
use super::*;
use crate::engine::operations::CastMode;
use state::TargetPolicy;

/// 各入口只传已有的绑定和使用时点。首读按原动作槽找敌人，分段沿用当前阵列。
#[derive(Clone, Copy)]
pub(in crate::engine) enum PrimaryBinding {
    Submitted(Option<UnitId>),
    FirstRead,
    Segment(AutoSegmentTarget),
    Recast { locked: UnitId, mode: CastMode },
    QueuedEnemy(Option<UnitId>),
}

/// 绑定缺失或失效时执行的选择。只有进入随机分支才收集抽取池。
enum Fallback {
    Automatic,
    Marked,
    Uniform,
}

impl PrimaryBinding {
    pub(super) fn bind<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        actor: UnitId,
        id: ActionId,
        action: EffectOrigin<'_>,
    ) -> Result<Option<UnitId>, String> {
        let marked = state.selection(actor, id).required_enemy_mark.is_some();
        let fallback = match self {
            Self::Submitted(Some(target)) => {
                return if state.accepts_primary(actor, id, target) {
                    Ok(Some(target))
                } else if marked {
                    Err("missing selectable marked enemy".into())
                } else {
                    Err("invalid primary teammate".into())
                };
            }
            Self::Submitted(None) => Fallback::Automatic,
            Self::FirstRead => {
                // 只有当前分支用到主目标时，整招的静态嘲讽标记可能为假。
                if let Some(source) = state.active_targets(actor).eligible_taunt_source(id) {
                    return Ok(Some(source));
                }
                Fallback::Uniform
            }
            Self::Segment(mode) => {
                if let Some(source) = state.active_targets(actor).active_taunt_source() {
                    return Ok(Some(source));
                }
                if mode == AutoSegmentTarget::Retain
                    && state.bound_target.is_some_and(|i| {
                        state.is_primary_enemy(actor, i) && state.can_choose_primary(actor, id, i)
                    })
                {
                    return Ok(state.bound_target);
                }
                Fallback::Automatic
            }
            Self::Recast { locked, mode } => {
                if let Some(forced) = state.action_targets(actor, id).forced_primary() {
                    return Ok(Some(forced));
                }
                if state.is_primary_enemy(actor, locked) && state.accepts_primary(actor, id, locked)
                {
                    return Ok(Some(locked));
                }
                if mode.is_extra_skill() {
                    Fallback::Uniform
                } else {
                    Fallback::Automatic
                }
            }
            Self::QueuedEnemy(target) => {
                if target.is_some_and(|i| {
                    state.units[actor].ally != state.units[i].ally
                        && state.queued_target_valid(actor, id, i)
                }) {
                    return Ok(target);
                }
                if !marked {
                    if let Some(source) = state.action_targets(actor, id).forced_primary() {
                        return Ok(Some(source));
                    }
                }
                Fallback::Uniform
            }
        };
        // 施放和出队要求来源标记时，选取当前阵列的第一名合法敌人。
        let fallback = match self {
            Self::Submitted(_) | Self::QueuedEnemy(_) | Self::Recast { .. } if marked => {
                Fallback::Marked
            }
            _ => fallback,
        };
        match fallback {
            Fallback::Automatic => state.default_primary(actor, id),
            Fallback::Marked => match state.marked_enemy(actor, id) {
                None if !matches!(self, Self::QueuedEnemy(_)) => {
                    Err("missing selectable marked enemy".into())
                }
                target => Ok(target),
            },
            Fallback::Uniform => {
                let pool: Targets = state
                    .action_candidates(actor, id, !state.units[actor].ally)
                    .collect();
                super::plan::Pick::FromList(pool.as_slice(), rng::TargetDraw::UniformEnemy)
                    .choose(state, actor, action)
            }
        }
    }
}

/// 普通请求失效时取消，复放终结技交回默认选择，追击按声明重选。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) enum QueuedTarget {
    CancelOnInvalid,
    Replay,
    ReselectEnemy,
}

impl From<TargetPolicy> for QueuedTarget {
    fn from(policy: TargetPolicy) -> Self {
        match policy {
            TargetPolicy::EnemyOrRandom
            | TargetPolicy::ExtraSkillFromCopy
            | TargetPolicy::AllyCounter {
                on_invalid: CounterFallback::RandomEnemy,
                ..
            } => Self::ReselectEnemy,
            TargetPolicy::ReplayUltimate => Self::Replay,
            _ => Self::CancelOnInvalid,
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 交权、准备输入和正式施放都在提交处检查指定对象。未指定时才走自动选人。
    pub(in crate::engine) fn bind_primary(
        &mut self,
        actor: UnitId,
        id: ActionId,
        primary: Option<UnitId>,
    ) -> Result<Option<UnitId>, String> {
        self.select_primary(actor, id, PrimaryBinding::Submitted(primary))
    }

    /// 以真实动作槽确定抽取记录的来源，联动出手者与借用面板不会改变该槽。
    pub(in crate::engine) fn select_primary(
        &mut self,
        actor: UnitId,
        id: ActionId,
        binding: PrimaryBinding,
    ) -> Result<Option<UnitId>, String> {
        let action = self.action_table(actor).get(id).id.as_str();
        TargetPlan::Primary(id, binding).first(self, actor, action.into())
    }

    /// 直接引用和按主目标展开的选区共用绑定资格。只有已有落点可以继续命中待死亡者。
    pub(in crate::engine::operations) fn effect_primary(
        &self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        validity: TargetValidity,
    ) -> Option<UnitId> {
        self.bound_target.filter(|&i| {
            (validity != TargetValidity::Living || self.units[i].alive())
                && self.can_use_bound_target(actor, action, i)
        })
    }

    /// 切换借用的面板或出手者之前，先在原施放者的动作槽中完成首读。
    pub(in crate::engine) fn bind_effect_primary(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
    ) -> Result<(), String> {
        if matches!(
            target,
            Target::AbilityTarget | Target::AbilityTargetMemosprite
        ) {
            self.bind_controlled_primary(actor, action)?;
        }
        Ok(())
    }

    /// 攻击预告与效果取目标共用一次绑定。监听器已经选敌时沿用它的选择。
    pub(in crate::engine::operations) fn bind_controlled_primary(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if !self.controlled_opening_pending || self.event_depth != 0 {
            return Ok(());
        }
        // 联动分支首次读取主目标时，选敌仍使用原施放者的动作槽与嘲讽。
        let Some((caster, id)) = self
            .current_action
            .filter(|a| {
                (a.actor == actor || self.is_linked_actor(actor))
                    && action.action() == Some(a.definition.id.as_str())
            })
            .and_then(|a| a.source.slot().map(|id| (a.actor, id)))
        else {
            return Ok(());
        };
        self.controlled_opening_pending = false;
        if self.bound_target.is_none() {
            self.bound_target = self.select_primary(caster, id, PrimaryBinding::FirstRead)?;
            // 同一条件或表达式的后续项可以立即读取主目标。显式扩散中心沿用原格。
            if let (Some(primary), Some(frame)) =
                (self.bound_target, &mut self.target_context.frame)
            {
                if frame.primary.is_none() {
                    frame.primary = Some(primary);
                    frame.anchor = self.units[primary].position;
                }
            }
        }
        Ok(())
    }
}
