//! 群拉的批前排期、实际命中与组内次序。跨回调只保存实例引用。
use super::axis::{AxisRef, AxisTieOrder};
use crate::engine::resolution_batch::{BatchEntries, Duplicate};
use crate::engine::*;

#[derive(Clone, Copy)]
pub(super) struct Position {
    axis: AxisRef,
    wait: f64,
    rank: AxisTieOrder,
}

/// 一次实际提前或设距的结果。正向部分提前也要记住新部署第一次命中前的排期。
pub(in crate::engine) struct Movement {
    pub(super) before: Position,
    pub(super) ready: bool,
}

#[derive(Clone, Copy)]
struct Member {
    position: Position,
    owner: Option<UnitId>,
    ordinal: usize,
}

struct Group {
    owner: Option<UnitId>,
    members: Vec<Member>,
}

impl Group {
    fn leader(&self) -> Position {
        self.members[0].position
    }
}

/// 从第一次开始通知之前到整批提交为止。各次命中即时位移，组内序号只参与本批排序。
#[derive(Clone, Default)]
pub(in crate::engine) struct AdvanceOrder {
    initial: Vec<Position>,
    members: Vec<Member>,
}

impl AdvanceOrder {
    pub(in crate::engine) fn record(&mut self, movement: Option<Movement>) {
        if let Some(hit) = movement {
            self.register(hit, None, 0);
        }
    }

    fn register(&mut self, hit: Movement, owner: Option<UnitId>, ordinal: usize) {
        let axis = hit.before.axis;
        let initial = match self
            .initial
            .iter()
            .find(|entry| entry.axis.id() == axis.id())
        {
            Some(position) => *position,
            None => {
                let position = Position {
                    rank: AxisTieOrder::Registered(axis.slot()),
                    ..hit.before
                };
                self.initial.push(position);
                position
            }
        };
        if !hit.ready {
            self.members
                .retain(|entry| entry.position.axis.slot() != axis.slot());
            return;
        }
        // 独立选中已跟随主人的忆灵时保留联动关系。联动命中可以把先前的独立命中纳入组内。
        let mode = if ordinal == 0 {
            Duplicate::KeepFirst
        } else {
            Duplicate::ReplaceAtEnd
        };
        self.members.record_by(
            Member {
                position: Position { axis, ..initial },
                owner,
                ordinal,
            },
            mode,
            |entry| entry.position.axis,
        );
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn capture_advance_order(&self) -> AdvanceOrder {
        let initial = self
            .field
            .axes()
            .iter()
            .copied()
            .filter(|&index| self.axes[index].combatant().is_some())
            .filter_map(|index| self.advance_position(index))
            .collect();
        AdvanceOrder {
            initial,
            members: Vec::new(),
        }
    }

    pub(super) fn advance_position(&self, index: usize) -> Option<Position> {
        if self.is_turn_axis(index) {
            return None;
        }
        Some(Position {
            axis: self.axis_ref(index),
            wait: self.axis_wait(index)?,
            rank: self.axis_tie_order(index),
        })
    }

    /// 第一位为主轴，随后依次为声明顺序的传统召唤物和忆灵。缺席成员不占行动权。
    pub(in crate::engine) fn advance_linked(
        &mut self,
        actor: UnitId,
        owner: UnitId,
        excluded: &[UnitId],
        order: &mut AdvanceOrder,
    ) -> Result<bool, String> {
        let primary = self.units[owner].axis;
        let summons = self
            .summons
            .iter()
            .filter_map(|summon| (self.axes[summon.axis].unit() == owner).then_some(summon.axis));
        let sprites = self
            .owned_memosprites(owner)
            .filter(|&i| !excluded.contains(&self.rule_id(i)))
            .filter_map(|i| self.units[i].axis);
        let members: Vec<_> = primary.into_iter().chain(summons).chain(sprites).collect();
        let mut direct = false;
        for (offset, index) in members.into_iter().enumerate() {
            let ordinal = offset + usize::from(primary.is_none());
            let unit = self.axes[index].unit();
            if unit != owner && !self.allows_advance(actor, Some(unit)) {
                continue;
            }
            if let Some(hit) = self.ready_linked_member(index)? {
                order.register(hit, Some(owner), ordinal);
                direct |= ordinal == 0;
            }
        }
        Ok(direct)
    }

    /// 在最后一次回调后按有效成员重建每个组。领队的排期只用于组间排序。
    pub(in crate::engine) fn commit_advances(&mut self, order: AdvanceOrder) {
        let mut groups: Vec<Group> = Vec::new();
        for member in order.members {
            let axis = member.position.axis;
            if !self.ready_for_queue(axis) {
                continue;
            }
            let linked = member
                .owner
                .and_then(|owner| groups.iter_mut().find(|group| group.owner == Some(owner)));
            if let Some(group) = linked {
                group.members.push(member);
            } else {
                groups.push(Group {
                    owner: member.owner,
                    members: vec![member],
                });
            }
        }
        if groups.is_empty() {
            return;
        }
        for group in &mut groups {
            group.members.sort_by_key(|member| member.ordinal);
        }
        groups.sort_by(|a, b| {
            let (a, b) = (a.leader(), b.leader());
            a.wait.total_cmp(&b.wait).then(a.rank.cmp(&b.rank))
        });
        self.timeline.prepend_ready(
            groups
                .iter()
                .flat_map(|group| group.members.iter().map(|member| member.position.axis)),
        );
    }
}
