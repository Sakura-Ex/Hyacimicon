//! 三月兔的茶歇选项 10300501。选项说明给出了后续节点和刷新次数，触发率和资金来源待实测。
#[cfg(test)]
mod tests;
use super::{CompanionEffectId, RunState};
use crate::{effect::Draw, sampling::pick};

impl RunState {
    // 在节点正式发牌之前处理，保留普通发牌的保底和锁店语义。
    pub(crate) fn shop_for_march(&mut self, draw: Draw<'_>) {
        if self.chosen_tea_event() != Some(CompanionEffectId(103005))
            || self.shop_locked()
            || self.shop_actions_blocked()
            || self.card_pool().is_none()
            || draw(100) >= 20
        {
            return;
        }
        // 暂按伙伴支付，每次自动刷新带回随机一格，走获得角色和合成流程。
        for _ in 0..=draw(3) {
            self.automatic_deal(false, &mut *draw);
            let slots = (0..self.offers().len()).filter(|&i| self.shop_unit(i).is_some());
            if let Some(i) = pick(slots, &mut *draw) {
                self.collect_shop_reward(i);
                self.resolve_shop_rewards(&mut *draw);
            }
        }
    }
}
