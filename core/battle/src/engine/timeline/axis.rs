//! 行动条维护排期。角色和召唤物关联战斗实体，独立事件直接执行。
use crate::engine::*;

/// 第一个轴位始终为倒计时，速度为 1，距离直接使用 AV。
pub(in crate::engine) const COUNTDOWN: usize = 0;
pub(in crate::engine) enum Next {
    Boundary,
    /// 只结算到期效果，保留已经回答过的插入窗口。
    Continue,
    Act(usize),
}

/// 本场战斗的单位表下标。
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub(in crate::engine) struct UnitId(pub(in crate::engine) usize);

/// 本场战斗的传统召唤物表下标。
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub(in crate::engine) struct SummonId(pub(in crate::engine) usize);

#[derive(Clone, Copy)]
pub(in crate::engine) enum AxisKind {
    Normal(UnitId),
    Summon { owner: UnitId, summon: SummonId },
    Independent(IndependentId),
    Timer { owner: UnitId, slot: usize },
    Countdown,
}

#[derive(Clone)]
pub(in crate::engine) struct Axis<'a> {
    pub id: &'a str,
    pub kind: AxisKind,
    pub speed: f64,
    pub remaining: f64,
    pub next_shift: f64,
    pub dormant: bool,
}

impl<'a> Axis<'a> {
    pub fn new(id: &'a str, speed: f64, kind: AxisKind) -> Self {
        Self {
            id,
            kind,
            speed,
            remaining: DISTANCE,
            next_shift: 0.0,
            dormant: false,
        }
    }
    pub fn unit(&self) -> usize {
        match self.kind {
            AxisKind::Normal(unit) | AxisKind::Summon { owner: unit, .. } => unit.0,
            AxisKind::Timer { .. } | AxisKind::Independent(_) | AxisKind::Countdown => {
                unreachable!("unit-owned axis")
            }
        }
    }
    pub fn is_enemy(&self, units: &[state::CombatUnit<'_>]) -> bool {
        match self.kind {
            AxisKind::Normal(id)
            | AxisKind::Summon { owner: id, .. }
            | AxisKind::Timer { owner: id, .. } => !units[id.0].ally,
            AxisKind::Independent(_) | AxisKind::Countdown => false,
        }
    }
    pub fn active(&self, units: &[state::CombatUnit<'_>]) -> bool {
        !self.dormant && self.owner_present(units)
    }

    pub(in crate::engine) fn owner_present(&self, units: &[state::CombatUnit<'_>]) -> bool {
        match self.kind {
            AxisKind::Normal(id)
            | AxisKind::Summon { owner: id, .. }
            | AxisKind::Timer { owner: id, .. } => units[id.0].alive(),
            AxisKind::Independent(_) | AxisKind::Countdown => true,
        }
    }

    pub fn summon(&self) -> Option<SummonId> {
        match self.kind {
            AxisKind::Summon { summon, .. } => Some(summon),
            _ => None,
        }
    }
}

/// 召唤物的局部状态只作用于该轴位，独立于主人的战斗状态。
#[derive(Clone)]
pub(in crate::engine) struct SummonAxis<'a> {
    pub axis: usize,
    pub action: &'a Action,
    pub modifiers: ModifierBook<'a>,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn primary(&self, actor: usize) -> usize {
        self.units[actor]
            .axis
            .expect("scheduled unit has a primary axis")
    }

    pub(in crate::engine) fn active_axes(&self) -> impl Iterator<Item = (usize, &Axis<'a>)> {
        self.field.axes()[1..]
            .iter()
            .map(|&i| (i, &self.axes[i]))
            .filter(|(_, axis)| axis.active(&self.units))
    }

    pub(in crate::engine) fn cycle_av(&self) -> f64 {
        self.axes[COUNTDOWN].remaining
    }
    /// 倒计时参加同一轮选取，同刻仅调整它和其他条的先后关系。
    pub(in crate::engine) fn advance_to_next_axis(&mut self) -> Result<Next, String> {
        if self.enemy_timeline_suspension.active() {
            return self.advance_locked();
        }
        let form_wait = self.form_wait()?;
        let unit_first = self.input.mechanics.unit_before_cycle;
        let mut next = COUNTDOWN;
        let mut delta = self.cycle_av();
        for (i, axis) in self.active_axes() {
            let wait = axis.remaining / axis.speed;
            if wait < delta || (unit_first && next == COUNTDOWN && wait == delta) {
                delta = wait;
                next = i;
            }
        }
        if let Some(wait) = form_wait.filter(|&wait| wait <= delta) {
            delta = wait;
            next = COUNTDOWN;
        }
        self.advance_form(delta);
        self.timeline.advance(delta)?;
        let deadline_ties = unit_first && delta == self.cycle_av();
        for &i in self.field.axes() {
            let axis = &mut self.axes[i];
            if axis.active(&self.units) {
                axis.remaining = if deadline_ties && axis.remaining / axis.speed <= delta {
                    0.0
                } else {
                    (axis.remaining - delta * axis.speed).max(0.0)
                };
            }
        }
        let next = if next == COUNTDOWN {
            Next::Boundary
        } else {
            Next::Act(next)
        };
        self.finish_advance(delta, next, false)
    }

    /// 锁定结束是独立的调度边界，解除后先处理等待中的主动请求。
    fn advance_locked(&mut self) -> Result<Next, String> {
        let mut delta = self
            .enemy_timeline_suspension
            .remaining_av
            .min(self.form_wait()?.unwrap_or(f64::INFINITY));
        let mut next = Next::Boundary;
        for (i, axis) in self.active_axes() {
            if axis.is_enemy(&self.units) {
                continue;
            }
            let wait = axis.remaining / axis.speed;
            if wait < delta {
                delta = wait;
                next = Next::Act(i);
            }
        }
        self.timeline.advance(delta)?;
        self.advance_form(delta);
        self.enemy_timeline_suspension.remaining_av -= delta;
        for &i in &self.field.axes()[1..] {
            let axis = &mut self.axes[i];
            if axis.active(&self.units) && !axis.is_enemy(&self.units) {
                axis.remaining = if axis.remaining / axis.speed <= delta {
                    0.0
                } else {
                    (axis.remaining - delta * axis.speed).max(0.0)
                };
            }
        }
        if !self.enemy_timeline_suspension.active() {
            trace!(
                self,
                "enemy_timeline_suspension_end",
                TraceAxis(COUNTDOWN),
                None,
                None,
                None,
                None
            );
        }
        self.finish_advance(delta, next, true)
    }

    /// 同刻先结清到期效果，再让会话重查行动权、候选与轮次边界。
    fn finish_advance(&mut self, delta: f64, next: Next, locked: bool) -> Result<Next, String> {
        let expired = self.settle_timers(locked)?;
        let notified = self.notify_elapsed(delta)?;
        Ok(expired.unwrap_or(if notified { Next::Boundary } else { next }))
    }

    pub(in crate::engine) fn summon_snapshots(&self) -> Vec<SummonAxisResult> {
        self.summons
            .iter()
            .map(|summon| {
                let axis = &self.axes[summon.axis];
                SummonAxisResult {
                    id: axis.id.to_owned(),
                    owner: self.units[axis.unit()].spec.id.to_owned(),
                    speed: axis.speed,
                    remaining_distance: axis.remaining,
                    present: axis.active(&self.units),
                    modifiers: self.modifier_index.states(&summon.modifiers),
                }
            })
            .collect()
    }
}
