//! 一次入选对应一个执行位置。同一实例可以多次入选，前一项失效后仍保留后续序号。
use super::*;

/// 已选名单在使用时的生命要求。选中权限由选区判断，普通命中还要满足延后死亡的作用域。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) enum TargetValidity {
    /// 重新选人、普通效果和行动提前要求实例存活。
    Living,
    /// 已有落点在原延后死亡范围中仍可命中。
    Impact,
    /// 显式包含待死亡者的选区允许读取在场实例的状态。
    IncludingPending,
}

impl TargetValidity {
    pub(in crate::engine) fn accepts<F: DamageFormula>(
        self,
        state: &State<'_, F>,
        id: UnitId,
    ) -> bool {
        match self {
            Self::Living => state.units[id].alive(),
            Self::Impact => state.can_hit(id),
            Self::IncludingPending => state.units[id].alive() || state.pending_target_on_field(id),
        }
    }
}

/// 一次入选的实例和局部参数。名单序号与弹射段号分别保存在目标帧和弹射帧中。
#[derive(Clone, Copy)]
pub(in crate::engine) struct TargetOccurrence {
    pub(in crate::engine) target: UnitId,
    pub(in crate::engine) frame: state::TargetFrame,
}

impl TargetOccurrence {
    /// 条件按原候选顺序编号，执行按最终选中顺序重新编号。
    pub(in crate::engine) fn at(target: UnitId, frame: state::TargetFrame, index: usize) -> Self {
        Self {
            target,
            frame: state::TargetFrame {
                target_index: index,
                ..frame
            },
        }
    }

    /// 即使子效果返回错误，也由目标作用域恢复外层中心、分母和序号。
    pub(in crate::engine) fn apply<'a, F: DamageFormula, R>(
        self,
        state: &mut State<'a, F>,
        run: impl FnOnce(&mut State<'a, F>) -> Result<R, String>,
    ) -> Result<R, String> {
        state.with_target_scope(self.target, self.frame, run)
    }
}

impl Targets {
    /// 在任何回调前固定分母。每个位置独立复查资格，跳过失效实例时保留其位置。
    pub(in crate::engine) fn occurrences(
        &self,
        mut frame: state::TargetFrame,
    ) -> impl Iterator<Item = TargetOccurrence> + '_ {
        frame.selection_count = self.selection_count();
        self.positions(frame, false)
    }

    /// 直接操作独立选人时重新编号。引用当前接收者时保留外层序号和名单长度。
    pub(in crate::engine) fn effect_occurrences(
        &self,
        selector: Target,
        mut frame: state::TargetFrame,
    ) -> impl Iterator<Item = TargetOccurrence> + '_ {
        frame.selection_count = frame.selection_count.or(self.selection_count());
        self.positions(frame, selector == Target::ContextTarget)
    }

    fn positions(
        &self,
        frame: state::TargetFrame,
        inherit: bool,
    ) -> impl Iterator<Item = TargetOccurrence> + '_ {
        self.as_slice()
            .iter()
            .copied()
            .enumerate()
            .map(move |(index, target)| {
                TargetOccurrence::at(
                    target,
                    frame,
                    if inherit {
                        frame.target_index
                    } else {
                        index + 1
                    },
                )
            })
    }
}
