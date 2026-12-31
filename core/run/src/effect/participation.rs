//! 参战时确认的收益在下一次正式入场兑现。来源被覆盖仅影响后续参战。

use crate::{RunState, UnitId};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Participation {
    Gold(u8),
    Xp(u8),
    Refreshes(u8),
}

#[derive(Clone, Debug, Default)]
pub(super) struct Due {
    gold: u32,
    xp: u32,
    rolls: u32,
}

impl RunState {
    pub(crate) fn finish_member_battle(
        &mut self,
        perfect: bool,
        lost: bool,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        self.record_participation();
        self.finish_spotlight_battle(perfect, lost, below);
    }
    /// 新人报到每次战斗先等权抽一费或二费，再从该费用的角色中抽一名。
    pub(crate) fn recruit_after_battle(&mut self, draw: super::Draw<'_>) {
        for _ in 0..self.effects.bindings.triggers.new_hires {
            let cost = [2, 1][draw(2)];
            self.grant_effect_reward(super::Reward::RandomCharacters { cost, count: 1 }, draw);
        }
    }

    pub(crate) fn enter_member_node(&mut self) {
        self.claim_participation();
        self.enter_spotlight_node();
    }
    /// 终身雇佣按实际参战的实例锁定。仍可在前后台之间换位。
    pub fn is_retained(&self, id: UnitId) -> bool {
        self.effects.bindings.triggers.retain_participants && self.effects.retained.contains(&id)
    }

    // 战果试算发生在记录参战之前，首次参战也要按结算后的锁定状态检查。
    pub(crate) fn can_sell_after_battle(&self, id: UnitId) -> bool {
        !self.effects.bindings.triggers.retain_participants && self.can_sell_unit(id)
    }

    pub(crate) fn forget_participant(&mut self, id: UnitId) {
        self.effects.retained.retain(|&locked| locked != id);
    }

    fn record_participation(&mut self) {
        if self.effects.bindings.triggers.retain_participants {
            for i in 0..self.field().len() {
                if let Some(id) = self.field()[i]
                    && !self.is_summoned(id)
                    && !self.is_retained(id)
                {
                    self.effects.retained.push(id);
                }
            }
        }
        for &(target, reward) in &self.effects.bindings.triggers.participation {
            if self.field_holder(target).is_none() {
                continue;
            }
            let due = &mut self.effects.due;
            match reward {
                Participation::Gold(n) => due.gold = due.gold.saturating_add(n.into()),
                Participation::Xp(n) => due.xp = due.xp.saturating_add(n.into()),
                Participation::Refreshes(n) => due.rolls = due.rolls.saturating_add(n.into()),
            }
        }
    }

    fn claim_participation(&mut self) {
        let Due { gold, xp, rolls } = std::mem::take(&mut self.effects.due);
        if gold > 0 {
            self.credit(gold);
        }
        if rolls > 0 {
            self.grant_free_refreshes(rolls);
        }
        if xp > 0 {
            self.add_shop_xp(xp);
        }
    }
}
