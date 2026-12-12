//! 行动条维护排期。角色和召唤物关联战斗实体，独立事件直接执行。
use super::*;

/// 第一个轴位始终为倒计时，速度为 1，距离直接使用 AV。
pub(super) const COUNTDOWN: usize = 0;

#[derive(Clone, Copy)]
pub(super) enum AxisKind {
    Normal,
    Summon(usize),
    Starskiff,
    Countdown,
}

pub(super) struct Axis<'a> {
    pub id: &'a str,
    pub owner: Option<usize>,
    pub kind: AxisKind,
    pub speed: f64,
    pub remaining: f64,
    pub next_shift: f64,
}

impl<'a> Axis<'a> {
    pub fn new(id: &'a str, owner: usize, speed: f64, kind: AxisKind) -> Self {
        Self {
            owner: Some(owner),
            ..Self::independent(id, speed, kind)
        }
    }

    pub fn independent(id: &'a str, speed: f64, kind: AxisKind) -> Self {
        Self {
            id,
            owner: None,
            kind,
            speed,
            remaining: DISTANCE,
            next_shift: 0.0,
        }
    }
    pub fn unit(&self) -> usize {
        self.owner.expect("unit-owned axis")
    }
    pub fn active(&self, units: &[state::CombatUnit<'_>]) -> bool {
        self.owner.is_none_or(|i| units[i].alive())
    }

    pub fn summon(&self) -> Option<usize> {
        match self.kind {
            AxisKind::Summon(i) => Some(i),
            _ => None,
        }
    }
}

/// 召唤物的局部状态只作用于该轴位，独立于主人的战斗状态。
pub(super) struct SummonAxis<'a> {
    pub axis: usize,
    pub action: &'a Action,
    pub modifiers: ModifierBook<'a>,
}

impl<'a> State<'a> {
    pub(super) fn primary(&self, actor: usize) -> usize {
        self.units[actor]
            .axis
            .expect("scheduled unit has a primary axis")
    }

    pub(super) fn active_axes(&self) -> impl Iterator<Item = (usize, &Axis<'a>)> {
        self.axes
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, axis)| axis.active(&self.units))
    }

    pub(super) fn cycle_av(&self) -> f64 {
        self.axes[COUNTDOWN].remaining
    }
    /// 倒计时参加同一轮选取，同刻仅调整它和其他条的先后关系。
    pub(super) fn advance_to_next_axis(&mut self) -> Result<usize, String> {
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
        self.timeline.advance(delta)?;
        let deadline_ties = unit_first && delta == self.cycle_av();
        for axis in &mut self.axes {
            if axis.active(&self.units) {
                axis.remaining = if deadline_ties && axis.remaining / axis.speed <= delta {
                    0.0
                } else {
                    (axis.remaining - delta * axis.speed).max(0.0)
                };
            }
        }
        Ok(next)
    }

    pub(super) fn summon_snapshots(&self) -> Vec<SummonAxisResult> {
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
                    modifiers: summon.modifiers.states(),
                }
            })
            .collect()
    }
}
