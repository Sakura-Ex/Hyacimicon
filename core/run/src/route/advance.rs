//! 4.8 GridFightBonfireEventOption 10600301、10600401、10600801、10600901。
//! 选定事件后，后续位面的首格与原位置交换内容，投资、光环和基础数值仍跟随格号。
use super::{NodeId, NodeKind, ROUTE, RouteNode, RouteProgress};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Advance {
    Reward(u8),
    Supply(u8),
}

impl Advance {
    pub(super) fn for_event(effect: u32) -> Option<Self> {
        match effect {
            106003 => Some(Self::Reward(2)),
            106004 => Some(Self::Reward(3)),
            106008 => Some(Self::Supply(2)),
            106009 => Some(Self::Supply(3)),
            _ => None,
        }
    }

    fn swap(self, NodeId(plane, _): NodeId) -> Option<u8> {
        match self {
            Self::Reward(first) if plane >= first => Some(6),
            Self::Supply(first) if plane >= first => Some(3),
            _ => None,
        }
    }
}

impl RouteProgress {
    // 原战斗的名单和额外扑满判定跟随模板，调换后仍使用开局那次预抽。
    pub(super) fn template_index(&self, index: usize) -> usize {
        let node = ROUTE[index].key;
        match self.early_visit.and_then(|v| v.swap(node)) {
            Some(step) if node.1 == 1 => index + usize::from(step - 1),
            Some(step) if node.1 == step => index - usize::from(step - 1),
            _ => index,
        }
    }

    // 当前格使用的原始模板。敌人配置按模板查询，关卡基础值仍按当前格查询。
    pub(crate) fn current_template(&self) -> NodeId {
        ROUTE[self.template_index(self.index)].key
    }

    // 改为奖励战时标记留在原格。补给没有战斗，把该标记移到换出的战斗，维持本位面总数。
    pub(super) fn marked_state(&self, index: usize) -> super::NodeFury {
        if matches!(self.early_visit, Some(Advance::Supply(_))) {
            self.fury.at(self.template_index(index))
        } else {
            self.fury.at(index)
        }
    }

    pub(super) fn first_shop(&self) -> bool {
        let NodeId(plane, step) = self.current().key;
        let supply_first = matches!(self.early_visit, Some(Advance::Supply(p)) if plane >= p);
        step == 1 + u8::from(supply_first)
    }

    pub(crate) fn future_nodes(&self) -> impl Iterator<Item = RouteNode> + Clone + '_ {
        (self.index + 1..ROUTE.len()).map(|i| self.resolve_node(i, ROUTE[i]))
    }

    pub(super) fn at_early_supply(&self) -> bool {
        let node = self.current();
        node.kind == NodeKind::Supply && node.key.1 == 1
    }
}

#[cfg(test)]
mod tests;
