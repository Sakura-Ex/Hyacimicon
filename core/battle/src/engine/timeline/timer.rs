//! 关联计时条随主人暂离而暂停，归零时结算，不占用自然回合或动作额度。
use super::axis::Next;
use crate::engine::*;
use crate::variables::ValueKey;

#[derive(Clone)]
pub(in crate::engine) struct Timer {
    axis: usize,
    pub(in crate::engine) axis_id: String,
    /// 固定截止时刻用于反算剩余 AV，避免逐步扣减的舍入误差拆散同刻事件。
    /// 主人暂离或所属时间轴暂停时保持原剩余量，按新时钟平移截止时刻。
    deadline: f64,
    pub(in crate::engine) speed: f64,
    /// 同一持有者按装配时确定的键复用轴位。到期事件按此键筛选。
    pub(in crate::engine) key: ValueKey,
    /// 附带动作时执行一次并开放插入。纯计时条由到期监听负责收尾。
    action: Option<Box<Effect>>,
    /// 纯计时条独占剩余行动值槽，附带动作的计时条不占用字段。
    remaining_slot: Option<state::ValueSlot>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 取消该主人绑定的到期动作，保留轴位供下次重设。
    pub(in crate::engine) fn cancel_timer_action(&mut self, owner: usize, key: &ValueKey) {
        for timer in &self.timers {
            let axis = &mut self.axes[timer.axis];
            if &timer.key == key
                && timer.action.is_some()
                && matches!(axis.kind, AxisKind::Timer { owner: id, .. } if id.0 == owner)
            {
                axis.dormant = true;
            }
        }
    }

    /// 仅生效中的纯计时条占用持有者的变量，行动计时器的同名键仍可写入。
    pub(in crate::engine) fn timer_owns_slot(&self, owner: usize, slot: state::ValueSlot) -> bool {
        self.timers.iter().any(|timer| {
            let axis = &self.axes[timer.axis];
            !axis.dormant
                && timer.remaining_slot == Some(slot)
                && matches!(axis.kind,AxisKind::Timer{owner:id,..} if id.0==owner)
        })
    }

    /// 变速只改变余下路程的耗时。同刻已经归零的条仍由本轮到期循环结算。
    pub(in crate::engine) fn set_timer_speed(
        &mut self,
        owner: usize,
        key: &ValueKey,
        speed: f64,
    ) -> Result<(), String> {
        if !speed.is_finite() || speed <= 0. {
            return Err("timer speed must be finite and positive".into());
        }
        let Some(timer) = self.timers.iter_mut().find(|timer| {
            &timer.key == key
                && timer.action.is_none()
                && matches!(self.axes[timer.axis].kind, AxisKind::Timer { owner: id, .. } if id.0 == owner)
        }) else {
            return Ok(());
        };
        let axis = &mut self.axes[timer.axis];
        if axis.dormant || axis.remaining == 0. || timer.speed == speed {
            return Ok(());
        }
        let remaining = axis.remaining * timer.speed / speed;
        let deadline = self.timeline.now + remaining;
        if !deadline.is_finite() || remaining == 0. {
            return Err("timer speed produces invalid remaining AV".into());
        }
        let slot = timer
            .remaining_slot
            .ok_or_else(|| format!("missing timer value {key:?}"))?;
        self.units[owner].dynamic_values.write(slot, remaining);
        timer.speed = speed;
        timer.deadline = deadline;
        axis.remaining = remaining;
        Ok(())
    }

    /// 同一实例的同名计时条复用轴位。零值直接取消，取消不派发到期事件。
    pub(in crate::engine) fn set_timer(
        &mut self,
        owner: usize,
        key: &ValueKey,
        speed: f64,
        remaining_av: f64,
        action: Option<Effect>,
    ) -> Result<(), String> {
        let distance = speed * remaining_av;
        let deadline = self.timeline.now + remaining_av;
        if key.is_empty()
            || !speed.is_finite()
            || speed <= 0.
            || remaining_av < 0.
            || !distance.is_finite()
            || !deadline.is_finite()
            || (remaining_av > 0. && distance == 0.)
        {
            return Err("timer requires a name, positive speed and finite non-negative AV".into());
        }
        let remaining_slot = if action.is_none() {
            let unit = &mut self.units[owner];
            if unit.dynamic_values.resolve(key).is_some() {
                return Err(format!("timer conflicts with resource {key:?}"));
            }
            let slot = unit.dynamic_values.reserve(key);
            if unit
                .ultimate_resource
                .is_some_and(|b| b.dynamic_slot() == Some(slot))
            {
                return Err(format!("timer conflicts with resource {key:?}"));
            }
            Some(slot)
        } else {
            None
        };
        let current = self.timers.iter().position(|t| {
            &t.key == key && matches!(self.axes[t.axis].kind, AxisKind::Timer { owner: id, .. } if id.0 == owner)
        });
        let slot = if let Some(slot) = current {
            if self.timers[slot].action.is_some() != action.is_some() {
                return Err(format!("conflicting timer {key:?}"));
            }
            slot
        } else {
            if remaining_av == 0. {
                if let Some(slot) = remaining_slot {
                    self.store_slot(owner, owner, slot, remaining_av);
                }
                return Ok(());
            }
            let slot = self.timers.len();
            let axis = self.append_axis(Axis::new(
                self.units[owner].spec.id,
                1.,
                AxisKind::Timer {
                    owner: UnitId(owner),
                    slot,
                },
            ));
            self.timers.push(Timer {
                axis_id: key.timer_axis_id(self.units[owner].spec.id),
                axis,
                deadline,
                speed,
                key: key.clone(),
                remaining_slot,
                action: None,
            });
            slot
        };
        let timer = &mut self.timers[slot];
        timer.action = action.map(Box::new);
        let axis = &mut self.axes[timer.axis];
        timer.deadline = deadline;
        timer.speed = speed;
        axis.remaining = remaining_av;
        axis.dormant = remaining_av == 0.;
        if let Some(slot) = remaining_slot {
            self.store_slot(owner, owner, slot, remaining_av);
        }
        Ok(())
    }

    /// 先更新全部剩余量，再按登记顺序检查。前一个回调可能重设或取消后一个计时条。
    ///
    /// 到期前先休眠轴位，允许监听安全地复用它。附带动作先执行，再广播到期事件。
    /// 同刻只要有一项附带动作就开放常规插入窗口，全部静默时保留已有回答。
    /// `locked` 记录刚经过的区间是否暂停敌方行动，解锁点仍按推进前的状态结算。
    pub(super) fn settle_timers(&mut self, locked: bool) -> Result<Option<Next>, String> {
        let mut due = false;
        for timer in &mut self.timers {
            let axis = &mut self.axes[timer.axis];
            if axis.dormant {
                continue;
            }
            if !axis.active(&self.units) || (axis.is_enemy(&self.units) && locked) {
                timer.deadline = self.timeline.now + axis.remaining;
                continue;
            }
            // 以固定到期时刻反算，避免反复扣减距离把同刻事件错开。
            if axis.remaining > 0. {
                axis.remaining = (timer.deadline - self.timeline.now).max(0.);
            }
            let AxisKind::Timer { owner, .. } = axis.kind else {
                unreachable!()
            };
            if let Some(slot) = timer.remaining_slot {
                self.units[owner.0]
                    .dynamic_values
                    .write(slot, axis.remaining);
            }
            due |= axis.remaining == 0.;
        }
        if !due {
            return Ok(None);
        }
        let mut next = Next::Continue;
        for slot in 0..self.timers.len() {
            let timer = &self.timers[slot];
            let axis = &mut self.axes[timer.axis];
            if axis.remaining != 0.
                || !axis.active(&self.units)
                || (axis.is_enemy(&self.units) && locked)
            {
                continue;
            }
            let AxisKind::Timer { owner, .. } = axis.kind else {
                unreachable!()
            };
            axis.dormant = true;
            // 先固定本次到期的来源。附带动作可能重设计时条或向表尾追加新条。
            let key = timer.key.clone();
            let action = EffectOrigin::Variable(&key);
            if let Some(effect) = timer.action.clone() {
                self.apply_effect(owner.0, action, &effect)?;
                next = Next::Boundary;
            }
            self.dispatch(BattleEvent::TimerExpired, Some(owner.0), Some(action))?;
        }
        Ok(Some(next))
    }
}
