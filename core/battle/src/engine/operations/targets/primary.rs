//! 绑定动作主目标。先检查有优先权的嘲讽，再按本次绑定的失效规则决定是否重新选择。
//! 出队时先检查绑定，确认请求可执行后才抽取替代目标。
use super::*;
use crate::engine::operations::{CastMode, PrimaryChoice, SelectionInput, SelectionRole};
use state::TargetPolicy;

/// 各入口只传已有的绑定和使用时点。首读按原动作槽找敌人，分段沿用当前阵列。
#[derive(Clone, Copy)]
pub(in crate::engine) enum PrimaryBinding {
    Default,
    FirstRead,
    Segment(AutoSegmentTarget),
    Recast { locked: UnitId, mode: CastMode },
    QueuedEnemy(Option<UnitId>),
}

impl PrimaryBinding {
    pub(super) fn bind<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        actor: UnitId,
        id: ActionId,
        action: EffectOrigin<'_>,
    ) -> Result<Option<UnitId>, String> {
        let selection = state.selection(actor, id);
        let role = match self {
            Self::FirstRead => SelectionRole::FirstRead,
            Self::Segment(_) => SelectionRole::Segment,
            Self::Default if selection.opening == action::Opening::Ally => SelectionRole::Ally,
            _ => SelectionRole::Enemy,
        };
        let window = state.target_window(actor, id, role);
        if let Some(source) = window.forced() {
            return Ok(Some(source));
        }
        match self {
            Self::Segment(AutoSegmentTarget::Retain)
                if state.bound_target().is_some_and(|i| window.contains(i)) =>
            {
                return Ok(state.bound_target())
            }
            Self::Recast { locked, .. } if window.contains(locked) => return Ok(Some(locked)),
            Self::QueuedEnemy(Some(target)) if window.contains(target) => return Ok(Some(target)),
            _ => {}
        }
        if selection.required_enemy_mark.is_some() && matches!(role, SelectionRole::Enemy) {
            return Ok(window.candidates().next());
        }
        let uniform = match self {
            Self::FirstRead | Self::QueuedEnemy(_) => true,
            Self::Recast { mode, .. } => mode.is_extra_skill(),
            Self::Default | Self::Segment(_) => false,
        };
        if uniform {
            let pool: Targets = window.candidates().collect();
            super::plan::Pick::FromList(pool.as_slice(), rng::TargetDraw::UniformEnemy)
                .choose(state, actor, action)
        } else {
            state.default_primary(actor, id, role)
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
    pub(in crate::engine) fn reselect_enemy(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        input: SelectionInput,
    ) -> Result<(), String> {
        let chosen = match input {
            SelectionInput::Checked(target) => target,
            SelectionInput::Automatic(id, mode) => {
                self.select_primary(actor, id, PrimaryBinding::Segment(mode))?
            }
            SelectionInput::Script => {
                TargetPlan::enemy(target, true)?.first(self, actor, action)?
            }
        };
        self.commit_primary(PrimaryChoice(chosen));
        Ok(())
    }

    /// 已有点名在交付意图中完成复查。此处只应用当前强制指向或执行一次默认选人。
    /// 第二项保留旧记录中的显式点名和强制目标，默认选择由效果记录反映。
    pub(in crate::engine::operations) fn bind_opening(
        &mut self,
        actor: UnitId,
        id: ActionId,
        submitted: Option<UnitId>,
    ) -> Result<(Option<UnitId>, Option<UnitId>), String> {
        let opening = self.selection(actor, id).opening;
        if matches!(
            opening,
            action::Opening::AfterLaunch | action::Opening::Unbound
        ) {
            return Ok((None, None));
        }
        let explicit = self.opening_window(actor, id).forced().or(submitted);
        let selected = match explicit {
            Some(_) => explicit,
            None => self.select_primary(actor, id, PrimaryBinding::Default)?,
        };
        Ok((selected, explicit))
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
        self.bound_target().filter(|&i| {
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

    /// 攻击预告与效果取目标共用一次绑定。只有当前动作的首读能确定这次选择。
    pub(in crate::engine::operations) fn bind_controlled_primary(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if !self.controlled_opening().pending() {
            return Ok(());
        }
        let Some((caster, id)) = self.selection_slot(actor, action) else {
            return Ok(());
        };
        let primary = self.select_primary(caster, id, PrimaryBinding::FirstRead)?;
        self.commit_opening(PrimaryChoice(primary));
        Ok(())
    }
}
