//! 4.8 GridFightBonfireEventOption 的两个入口分别抽取一次。只有点选变身后才抽模仿目标。
use super::{CompanionEffectId, ContractId, NodeId, RunState, State, TeaOption};
use crate::effect::Draw;

#[derive(Clone, Copy, Debug)]
pub(super) struct Menu {
    pub effect: CompanionEffectId,
    pub options: [TeaOption; 2],
}

impl Menu {
    fn draw(effect: CompanionEffectId, draw: Draw<'_>) -> Option<Self> {
        use TeaOption::*;
        let options = match effect.0 {
            104001 | 104002 => [
                [Emblem, Recruits, Gear, Xp, Mystery][draw(5)],
                [Skates, Coins][draw(2)],
            ],
            104003 | 104004 => [FullHeal, Boots],
            108004 | 108005 => crate::sampling::distinct_indices(9, draw)
                .map(|i| Contract(ContractId(effect.0 * 100 + 1 + i as u32))),
            _ => return None,
        };
        Some(Self { effect, options })
    }
}

impl State {
    pub(super) fn prepare_tea(&mut self, node: NodeId, draw: Draw<'_>) {
        self.menu = self
            .active
            .filter(|p| p.tea(node))
            .and_then(|p| Menu::draw(p.effect, draw));
    }

    pub(crate) fn waiting_for_mimic(&self) -> bool {
        self.effect() == 107001 && self.menu.is_none()
    }

    pub(crate) fn reveal_mimic(&mut self, draw: Draw<'_>) {
        // 107001 的参数列出咖啡和委托六项。另按 BV18UsJ6BEUa 的作者说明加入扑满事件。
        const TARGETS: [u32; 7] = [104001, 104002, 104003, 104004, 108004, 108005, 111003];
        let effect = CompanionEffectId(TARGETS[draw(TARGETS.len())]);
        self.menu = if effect.0 == 111003 {
            Some(Menu {
                effect,
                options: [TeaOption::Event, TeaOption::Heal],
            })
        } else {
            Menu::draw(effect, draw)
        };
    }
}

impl RunState {
    /// 菇菇兔本次茶歇已揭晓的模仿对象，领取后清空。本局伙伴编号保持不变。
    pub fn tea_mimic(&self) -> Option<CompanionEffectId> {
        self.companion
            .menu
            .filter(|_| self.companion.effect() == 107001)
            .map(|m| m.effect)
    }
}
