//! 狂化位置按原始路线确定。节点改作奖励或遭遇时沿用原位置。
use super::{NodeId, ROUTE, RouteProgress};
use crate::{RunState, affix::MALICIOUS_FURY, sampling::distinct_prefix};

/// 节点状态独立于节点类型。战斗端按本场状态和仍生效的词缀应用属性。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize))]
#[serde(rename_all = "camelCase")]
pub enum NodeFury {
    /// 原位置没有狂化或弱化标记。
    #[default]
    Normal,
    /// 原位置标为狂化，本场按生效词缀处理。
    Furious,
    /// 原位置标为弱化，本场按弱化规则处理。
    Weakened,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct FuryPlan {
    marked: [bool; ROUTE.len()],
    state: NodeFury,
}

// 后续位面的标记只在正式进入该位面后公布。
impl std::fmt::Debug for FuryPlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FuryPlan").finish_non_exhaustive()
    }
}

impl FuryPlan {
    pub(super) fn draw(run: &RunState, below: &mut impl FnMut(usize) -> usize) -> Self {
        let mut plan = Self::default();
        if !run.shop.difficulty().has_fury() {
            return plan;
        }
        plan.state = NodeFury::Furious;
        // 开局先结算吸星魔王和敌后破坏，此后禁用词缀保留全部位置。
        // 4.8 玩家观察到第三位面固定多一处，恶意狂化额外给每个位面各一处。
        let per_plane = 1 + usize::from(run.has_affix(MALICIOUS_FURY));
        for plane in 1..=3 {
            let candidates = ROUTE
                .iter()
                .enumerate()
                .filter(|(_, node)| node.plane() == plane && node.is_combat())
                .map(|(index, _)| index);
            let count = per_plane + usize::from(plane == 3);
            let choices = distinct_prefix::<3>(candidates.clone().count(), count, &mut *below);
            for &rank in &choices[..count] {
                let index = candidates.clone().nth(rank).expect("selected combat node");
                plan.marked[index] = true;
            }
        }
        plan
    }

    pub(super) fn at(&self, index: usize) -> NodeFury {
        if self.marked[index] {
            self.state
        } else {
            NodeFury::Normal
        }
    }
}

impl RouteProgress {
    pub(super) fn companion(&self) -> Option<crate::companion::Companion> {
        self.opponents
            .as_ref()
            .map(|plan| plan.companion.select(self.fury.state != NodeFury::Normal))
    }

    pub(crate) fn reveal_opponents(
        &mut self,
        run: &mut RunState,
        plan: std::sync::Arc<crate::opponents::Plan>,
    ) {
        self.opponents = Some(plan);
        let pal = self.companion().expect("revealed S2 companion");
        run.companion.init(pal);
        // 玩家确认在选择环境后立即触发，包括尚未公开的后续位面。
        if pal.effect == crate::companion::NODE_HACK {
            self.fury.state = NodeFury::Weakened;
        }
    }

    /// 按路线顺序列出本位面的狂化和弱化位置，包含已经经过的节点。
    ///
    /// ```
    /// use run_core::{Difficulty, simulation::{RunSession, Operation}};
    /// let mut game = RunSession::new(42);
    /// let high = Difficulty::A7.stage(1).unwrap();
    /// game.submit(game.decision().0, Operation::SetDifficulty(high)).unwrap();
    /// game.submit(game.decision().0, Operation::Choose(0)).unwrap();
    /// let route = game.game().unwrap().route();
    /// assert!((1..=2).contains(&route.plane_fury().count()));
    /// assert!(route.plane_fury().all(|(node, _)| node.0 == 1));
    /// ```
    pub fn plane_fury(&self) -> impl Iterator<Item = (NodeId, NodeFury)> + '_ {
        let plane = self.plane();
        ROUTE.iter().enumerate().filter_map(move |(i, node)| {
            let state = self.marked_state(i);
            (node.plane() == plane && state != NodeFury::Normal).then_some((node.key, state))
        })
    }
}
