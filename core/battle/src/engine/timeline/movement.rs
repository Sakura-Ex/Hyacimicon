//! 效果描述位移方向和时机。这里只按实际发生的距离变化更新排期和延后通知。
use super::order::{AdvanceOrder, Movement};
use crate::engine::*;

#[derive(Clone, Copy)]
pub(in crate::engine) enum ShiftTiming {
    Current,
    Next,
    ByTurn,
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn accepts_advance(&self, unit: UnitId) -> bool {
        let holder = &self.units[unit];
        holder.axis.is_none_or(|i| self.axes[i].speed > 0.)
            && !holder.modifiers.restricted(Permission::ReceiveAdvance)
    }

    pub(in crate::engine) fn allows_advance(&self, actor: UnitId, target: Option<UnitId>) -> bool {
        if let Some(i) = target {
            let unit = &self.units[i];
            if !self.accepts_advance(i)
                || (actor != i && unit.modifiers.restricted(Permission::ExternalAdvance))
            {
                return false;
            }
            if actor == i || self.units[actor].ally != unit.ally {
                return true;
            }
        }
        let owner = self.memosprite_owner_or_self(actor);
        !self.units[owner]
            .modifiers
            .restricted(Permission::AdvanceOthers)
            || target.is_some_and(|i| owner == self.memosprite_owner_or_self(i))
    }

    /// 只按距离变化的方向检查权限。正值提前，负值延后。
    fn can_shift_axis(&self, actor: UnitId, axis: usize, change: f64) -> bool {
        let bar = &self.axes[axis];
        let unit = bar.unit();
        if bar.dormant && bar.speed == 0. {
            return false;
        }
        if change < 0. {
            return !self.units[unit]
                .modifiers
                .restricted(Permission::ReceiveDelay);
        }
        change == 0. || self.allows_advance(actor, Some(unit))
    }

    /// 设置下回合距离时，相对已预存的提前量判断权限。
    pub(in crate::engine) fn plan_next_distance(
        &mut self,
        actor: UnitId,
        index: usize,
        distance: f64,
    ) -> bool {
        let shift = DISTANCE - distance;
        if !self.can_shift_axis(actor, index, shift - self.axes[index].next_shift) {
            return false;
        }
        self.axes[index].next_shift = shift;
        true
    }

    /// 绝对设距即使在零处重复命中也有提前语义。
    pub(in crate::engine) fn set_action_distance(
        &mut self,
        actor: UnitId,
        index: usize,
        distance: f64,
        order: &mut AdvanceOrder,
    ) -> Result<bool, String> {
        let change = if distance == 0. {
            1.
        } else {
            self.axes[index].remaining - distance
        };
        if self.is_turn_axis(index) || !self.can_shift_axis(actor, index, change) {
            return Ok(false);
        }
        order.record(self.write_distance(actor, index, distance, true)?);
        Ok(true)
    }

    /// 真实离开零距离后，先作废旧排期，再派发延后引起的状态移除。
    fn write_distance(
        &mut self,
        actor: UnitId,
        index: usize,
        distance: f64,
        track: bool,
    ) -> Result<Option<Movement>, String> {
        let bar = &self.axes[index];
        self.check_enemy_spawn_axis(bar.unit(), distance, bar.speed)?;
        let delayed = distance > bar.remaining;
        let before = if track {
            self.advance_position(index)
        } else {
            None
        };
        if delayed {
            self.delay_ready_axis(index)?;
        }
        self.axes[index].remaining = distance;
        if delayed {
            if let AxisKind::Normal(unit) = self.axes[index].kind {
                self.notify_axis_delay(actor, unit)?;
            }
        }
        Ok(before.map(|before| Movement {
            before,
            ready: distance == 0.,
        }))
    }

    /// 直接归零仍可抵消超过标准距离的延后。休眠主轴可改距离，但当前不参与就绪排序。
    pub(in crate::engine) fn make_unit_ready(
        &mut self,
        unit: UnitId,
    ) -> Result<Option<Movement>, String> {
        let Some(index) = self.units[unit].axis else {
            return Ok(None);
        };
        if !self.accepts_advance(unit) {
            return Ok(None);
        }
        self.write_distance(unit, index, 0., true)
    }

    /// 联动仅命中现在能排期的成员。主人的提前权限已经由本次联动检查。
    pub(super) fn ready_linked_member(&mut self, index: usize) -> Result<Option<Movement>, String> {
        if self.is_turn_axis(index) || !self.axes[index].active(&self.units) {
            return Ok(None);
        }
        self.write_distance(self.axes[index].unit(), index, 0., true)
    }

    /// 忆灵联动和互妨的强制归零沿用自然同刻顺序，不新建拉条优先组。
    pub(in crate::engine) fn grant_natural_action(&mut self, unit: UnitId, timing: ShiftTiming) {
        let index = self.primary(unit);
        if self.shift_next(index, timing) {
            self.axes[index].next_shift = DISTANCE;
        } else {
            self.axes[index].remaining = 0.;
        }
    }

    fn shift_next(&self, index: usize, timing: ShiftTiming) -> bool {
        match timing {
            ShiftTiming::Current => false,
            ShiftTiming::Next => true,
            ShiftTiming::ByTurn => self.is_turn_axis(index),
        }
    }

    pub(in crate::engine) fn shift_axis(
        &mut self,
        actor: UnitId,
        _action: EffectOrigin<'_>,
        index: usize,
        fraction: f64,
        timing: ShiftTiming,
        _summon: Option<SummonId>,
    ) -> Result<Option<Movement>, String> {
        if !self.can_shift_axis(actor, index, fraction) {
            return Ok(None);
        }
        let mut result = None;
        if self.shift_next(index, timing) {
            self.axes[index].next_shift += DISTANCE * fraction;
        } else if !self.is_turn_axis(index) {
            let distance = (self.axes[index].remaining - DISTANCE * fraction).max(0.);
            result = self.write_distance(actor, index, distance, fraction > 0.)?;
        }
        #[cfg(feature = "diagnostics")]
        self.emit(
            "advance",
            self.execution_source(actor, _summon),
            Some(TraceAxis(index)),
            Some(_action.label()),
            TraceData::Value(Some(self.axes[index].remaining)),
        );
        Ok(result)
    }

    /// 时刻由独立事件轴执行。它与立即行动共用就绪提交，免去战斗单位的目标校验。
    pub(in crate::engine) fn advance_moment_axis(&mut self, index: usize, fraction: f64) {
        if fraction > 0. {
            let before = self.advance_position(index);
            let axis = &mut self.axes[index];
            axis.remaining = (axis.remaining - DISTANCE * fraction).max(0.);
            let mut order = AdvanceOrder::default();
            order.record(before.map(|before| Movement {
                before,
                ready: axis.remaining == 0.,
            }));
            self.commit_advances(order);
        }
    }
}
