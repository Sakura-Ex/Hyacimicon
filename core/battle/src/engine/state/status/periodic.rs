//! 周期与受击响应只更新本次登记的实例。效果层拿到本次结算的读数，回调后再按版本确认。
use super::*;
use crate::{
    entries::Entries,
    modifiers::{ActiveDot, ActiveModifier, HealingSnapshot, HealingTrigger, TurnHealingPhase},
};

impl DotRef {
    /// 同源重写可以保留伤害快照。即时结算还须属于施加时的那次安装。
    fn matches_application(self, m: &ModifierInstance<'_>, applied: Option<ModifierRef>) -> bool {
        applied.is_none_or(|r| r == ModifierRef::capture(self.id().holder, None, m))
    }

    pub(in crate::engine) fn active_dot<'s, F>(
        self,
        state: &'s State<'_, F>,
        applied: Option<ModifierRef>,
    ) -> Option<(&'s ActiveDot, u32, bool)> {
        let m = self
            .get(state)
            .filter(|m| self.matches_application(m, applied))?;
        Some((
            m.dot.as_deref()?,
            m.dot_stacks(),
            m.matches_dot(Element::Fire),
        ))
    }

    /// 命中预览后复查快照和安装。仅自然结算登记事件时钟扣次。
    pub(in crate::engine) fn confirm_tick<F>(
        self,
        state: &mut State<'_, F>,
        applied: Option<ModifierRef>,
        natural: bool,
    ) -> bool {
        let Some(dot) = self
            .get_mut(state)
            .filter(|m| self.matches_application(m, applied))
            .and_then(|m| m.dot.as_deref_mut())
        else {
            return false;
        };
        dot.ticked |= natural;
        true
    }
}

impl BreakRef {
    /// 引爆保留自然计时标记。命中前的响应可能已经更换击破实例。
    pub(in crate::engine) fn confirm_tick<F>(
        self,
        state: &mut State<'_, F>,
        natural: bool,
    ) -> bool {
        let Some(tick) = self
            .get_mut(state)
            .and_then(|m| m.break_tick.as_deref_mut())
        else {
            return false;
        };
        tick.ticked |= natural;
        true
    }

    /// 命中确认时给登记的纠缠加一层。击破自带状态没有共享链接，沿用本击的面板提交时点。
    pub(in crate::engine) fn stack_entanglement<F>(self, state: &mut State<'_, F>) {
        if let Some(m) = self.get_mut(state) {
            m.add_stacks(1);
        }
    }
}

impl<F> State<'_, F> {
    /// 按状态簿顺序登记本次治疗。同序号刷新会重置周期阶段，撤销旧的待结算项。
    pub(in crate::engine) fn schedule_healing(
        &mut self,
        recipient: UnitId,
        on_hit: bool,
    ) -> Entries<ModifierRef> {
        use HealingTrigger::{Hit, LimitedHit, Turn};
        let mut marks: Entries<_> = Entries::Empty;
        for m in &mut self.units[recipient].modifiers.book.instances {
            let Some(heal) = &mut m.healing else { continue };
            match &mut heal.trigger {
                Turn { phase } if !on_hit => *phase = TurnHealingPhase::Pending,
                Hit | LimitedHit { .. } if on_hit => {}
                _ => continue,
            }
            marks.push(ModifierRef::capture(recipient, None, m));
        }
        marks
    }
}

impl ModifierRef {
    /// 治疗前先确认周期或扣除次数。返回治疗来源、当前快照和是否用完最后一次。
    pub(in crate::engine) fn take_healing<F>(
        self,
        state: &mut State<'_, F>,
    ) -> Option<(ActiveModifier, HealingSnapshot, bool)> {
        use HealingTrigger::{Hit, LimitedHit, Turn};
        let m = self.get_mut(state)?;
        let heal = m.healing.as_mut()?;
        let (snapshot, last_hit) = match &mut heal.trigger {
            Turn { phase } if matches!(phase, TurnHealingPhase::Pending) => {
                *phase = TurnHealingPhase::Resolved;
                (heal.snapshot.stacked(m.state.stacks), false)
            }
            Turn { .. } => return None,
            Hit => (heal.snapshot, false),
            LimitedHit { remaining, .. } => {
                // 内层受击跳过已耗尽但仍在等待外层回调返回的实例。
                *remaining = remaining.checked_sub(1)?;
                (heal.snapshot, *remaining == 0)
            }
        };
        Some((m.state, snapshot, last_hit))
    }
}
