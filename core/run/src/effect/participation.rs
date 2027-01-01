//! 参战时确认的收益在下一次正式入场兑现。来源被覆盖仅影响后续参战。
use crate::UnitId;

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

impl super::Effects {
    /// 终身雇佣按实际参战的实例锁定。仍可在前后台之间换位。
    pub fn is_retained(&self, id: UnitId) -> bool {
        self.bindings.triggers.retain_participants && self.retained.contains(&id)
    }

    pub(crate) fn forget_participant(&mut self, id: UnitId) {
        self.retained.retain(|&locked| locked != id);
    }
}

impl Due {
    pub(super) fn add(&mut self, reward: Participation) {
        let (counter, value) = match reward {
            Participation::Gold(n) => (&mut self.gold, n),
            Participation::Xp(n) => (&mut self.xp, n),
            Participation::Refreshes(n) => (&mut self.rolls, n),
        };
        *counter = counter.saturating_add(value.into());
    }

    pub(super) fn grant(self, run: &mut crate::RunState) {
        run.economy.credit(self.gold);
        run.economy.grant_free_refreshes(self.rolls);
        if self.xp > 0 {
            run.add_shop_xp(self.xp);
        }
    }
}
