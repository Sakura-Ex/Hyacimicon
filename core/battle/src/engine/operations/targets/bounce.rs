//! 弹射每段重查可选阵列。每次入选同时记录全程重复次数和当前轮次，按运行时实例区分补位者。
use super::*;

/// 同一实例的累计落点数与最近段号。段数由弹射入口限制在 1 到 255。
#[derive(Clone, Copy)]
struct Visits {
    target: UnitId,
    count: u8,
    last: u8,
}

/// 一轮弹射独占原始中心与落点历史。嵌套选人沿用自己的作用域。
pub(in crate::engine) struct BounceTargets {
    selection: BounceSelection,
    frame: state::TargetFrame,
    visits: Entries<Visits, 6>,
    cycle_start: u8,
}

impl BounceTargets {
    pub(in crate::engine) fn new(selection: BounceSelection, frame: state::TargetFrame) -> Self {
        Self {
            selection,
            frame,
            visits: Entries::Empty,
            cycle_start: 1,
        }
    }

    /// 固定起手失效就结束。其他段总是用本段开始时的存活阵列，随机落点仅抽取一次。
    pub(in crate::engine) fn next<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        actor: UnitId,
        action: EffectOrigin<'_>,
        index: u8,
        repeat_factor: f64,
    ) -> Result<Option<TargetOccurrence>, String> {
        use BounceSelection::*;
        let bound = matches!(self.selection, BoundFirst | PreferUnhit);
        let first = bound && index == 1;
        let target = match self.selection {
            _ if first => self
                .frame
                .primary
                .filter(|&i| state.can_hit_bound_enemy(actor, i)),
            Random | BoundFirst => {
                state.random_enemy(actor, action, rng::TargetDraw::UniformEnemy)?
            }
            RandomCycle | PreferUnhit => self.prefer_unhit(state, actor, action, index)?,
        };
        let Some(target) = target else {
            return Ok(None);
        };
        let anchor = state.units[target].position;
        let mut frame = self.frame;
        frame.from_primary = first;
        if !bound {
            frame.primary = Some(target);
            frame.anchor = anchor;
        }
        let previous_hits = self.record(target, index);
        frame.bounce = Some(state::BounceFrame {
            landing: target,
            anchor,
            index,
            previous_hits,
            repeat_factor: repeat_factor.powi(i32::from(previous_hits)),
        });
        Ok(Some(TargetOccurrence { target, frame }))
    }

    /// 保留入场顺序。循环抽取在本轮没有新目标时重开，优先未命中则始终查看全程。
    fn prefer_unhit<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        actor: UnitId,
        action: EffectOrigin<'_>,
        index: u8,
    ) -> Result<Option<UnitId>, String> {
        let mut candidates: Targets = state.active_targets(actor).opponents().collect();
        let pool = candidates.as_mut_slice();
        let mut fresh = 0;
        for at in 0..pool.len() {
            let target = pool[at];
            if !self
                .visits
                .iter()
                .any(|v| v.target == target && v.last >= self.cycle_start)
            {
                pool[fresh] = target;
                fresh += 1;
            }
        }
        let choices = if fresh == 0 {
            if self.selection == BounceSelection::RandomCycle {
                self.cycle_start = index;
            }
            pool
        } else {
            &pool[..fresh]
        };
        TargetPlan::draw_from(choices, rng::TargetDraw::UniformEnemy).first(state, actor, action)
    }

    fn record(&mut self, target: UnitId, index: u8) -> u8 {
        if let Some(visit) = self
            .visits
            .as_mut_slice()
            .iter_mut()
            .find(|v| v.target == target)
        {
            let previous = visit.count;
            visit.count += 1;
            visit.last = index;
            previous
        } else {
            self.visits.push(Visits {
                target,
                count: 1,
                last: index,
            });
            0
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 弹射首段和齐射落点已确定，沿用直接命中的存活、阵位和禁选检查。
    pub(in crate::engine) fn can_hit_bound_enemy(&self, actor: UnitId, target: UnitId) -> bool {
        self.units[target].ally != self.units[actor].ally
            && self.active_targets(actor).attack_target(target)
    }
}
