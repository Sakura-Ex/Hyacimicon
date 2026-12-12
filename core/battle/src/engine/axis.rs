//! 行动条只维护排期。普通条提供选招，固定条由所属实体执行指定动作。
use super::*;

#[derive(Clone, Copy)]
pub(super) enum AxisKind {
    Normal,
    Summon(usize),
    Starskiff,
}

pub(super) struct Axis<'a> {
    pub id: &'a str,
    pub owner: usize,
    pub kind: AxisKind,
    pub speed: f64,
    pub remaining: f64,
    pub next_shift: f64,
}

impl<'a> Axis<'a> {
    pub fn new(id: &'a str, owner: usize, speed: f64, kind: AxisKind) -> Self {
        Self {
            id,
            owner,
            speed,
            kind,
            remaining: DISTANCE,
            next_shift: 0.0,
        }
    }

    pub fn active(&self, units: &[state::CombatUnit<'_>]) -> bool {
        matches!(self.kind, AxisKind::Starskiff) || units[self.owner].alive()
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
            .filter(|(_, axis)| axis.active(&self.units))
    }

    pub(super) fn advance_axes(&mut self, delta: f64, deadline_ties: bool) {
        for axis in &mut self.axes {
            if axis.active(&self.units) {
                axis.remaining = if deadline_ties && axis.remaining / axis.speed <= delta {
                    0.0
                } else {
                    (axis.remaining - delta * axis.speed).max(0.0)
                };
            }
        }
    }

    pub(super) fn summon_snapshots(&self) -> Vec<SummonAxisResult> {
        self.summons
            .iter()
            .map(|summon| {
                let axis = &self.axes[summon.axis];
                SummonAxisResult {
                    id: axis.id.to_owned(),
                    owner: self.units[axis.owner].spec.id.to_owned(),
                    speed: axis.speed,
                    remaining_distance: axis.remaining,
                    present: axis.active(&self.units),
                    modifiers: summon.modifiers.states(),
                }
            })
            .collect()
    }
}
