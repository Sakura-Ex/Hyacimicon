//! 入场、轮次和独立事件的排期。开场事件尚未加入登记表时也使用相同的校验。
use crate::engine::*;

impl Axis {
    pub(in crate::engine) fn schedule_event(&mut self, delay: Option<f64>) -> Result<(), String> {
        if !matches!(self.kind, AxisKind::Independent(_)) {
            return Err("expected independent axis".into());
        }
        let distance = delay.unwrap_or(0.) * DISTANCE;
        if distance < 0. || !distance.is_finite() || !(distance / self.speed).is_finite() {
            return Err("invalid event delay".into());
        }
        self.remaining = distance;
        self.dormant = delay.is_none();
        Ok(())
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 仅供新登记的敌人使用。显式距离和入场延后都在入场通知之前生效。
    pub(in crate::engine) fn place_enemy_axis(&mut self, unit: UnitId, distance: f64) {
        let index = self.primary(unit);
        self.axes[index].remaining = distance;
    }

    pub(in crate::engine) fn bind_countdown(&mut self, id: IndependentId) {
        self.axes[COUNTDOWN].kind = AxisKind::Independent(id);
    }

    pub(in crate::engine) fn charge_cycle(&mut self, amount: f64) {
        self.axes[COUNTDOWN].remaining = (self.cycle_av() - amount).max(0.);
    }

    pub(in crate::engine) fn begin_next_cycle(&mut self) -> Result<bool, String> {
        if !self.timeline.next_cycle()? {
            return Ok(false);
        }
        self.axes[COUNTDOWN].remaining = self.timeline.budget();
        Ok(true)
    }

    /// 变身实体从专用变身时钟取行动权。
    pub(in crate::engine) fn use_form_clock(&mut self, entity: UnitId) {
        let axis = self.primary(entity);
        self.axes[axis].dormant = true;
    }

    pub(in crate::engine) fn pause_independent(&mut self, axis: usize) {
        self.timeline.forget_ready(axis);
        self.axes[axis].dormant = true;
    }

    pub(in crate::engine) fn start_phase_axis(&mut self, axis: usize, active: bool) {
        self.reset_independent_axis(axis);
        self.axes[axis].dormant = !active;
    }

    /// 全部施放及结束通知结清后才重排行动轴，下次自然同刻按登记顺序行动。
    pub(in crate::engine) fn reset_independent_axis(&mut self, axis: usize) {
        self.timeline.forget_ready(axis);
        self.axes[axis].remaining = DISTANCE;
    }
}

/// 变身回合与普通轴独立计时。额度仍由变身规则扣除，选招和下一次排期一起切换。
#[derive(Clone, Default)]
pub(in crate::engine) struct FormSchedule {
    distance: f64,
    selecting: bool,
}

impl FormSchedule {
    pub(in crate::engine) fn distance(&self) -> f64 {
        self.distance
    }
    pub(in crate::engine) fn due(&self) -> bool {
        self.distance == 0.
    }
    pub(in crate::engine) fn selecting(&self) -> bool {
        self.selecting
    }
    pub(in crate::engine) fn begin_turn(&mut self) {
        self.distance = DISTANCE;
        self.selecting = true;
    }
    pub(in crate::engine) fn end_selection(&mut self) {
        self.selecting = false;
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn form_wait(&self) -> Result<Option<f64>, String> {
        let Some(form) = &self.form else {
            return Ok(None);
        };
        let speed = self.form_speed(form);
        if speed <= 0. || !speed.is_finite() {
            return Err("invalid transformation speed".into());
        }
        Ok(Some(finite(
            form.schedule.distance / speed,
            "transformation wait",
        )?))
    }

    pub(super) fn advance_form(&mut self, delta: f64) {
        let Some(speed) = self.form.as_ref().map(|f| self.form_speed(f)) else {
            return;
        };
        if let Some(form) = &mut self.form {
            form.schedule.distance = if form.schedule.distance / speed <= delta {
                0.
            } else {
                (form.schedule.distance - speed * delta).max(0.)
            };
        }
    }
}
