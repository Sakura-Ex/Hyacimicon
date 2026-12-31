//! 手动刷新计数和发牌保底。
use super::{catalog::Rule, events::Event};
use crate::{CharacterId, RunState};
impl RunState {
    pub(crate) fn spotlight_shop_refresh(&mut self) {
        for i in self.listeners(Event::ManualRefresh) {
            let r = &self.spotlight_history()[i];
            if self.field_character(r.target).is_none() {
                continue;
            }
            let record = &mut self.spotlights.as_mut().unwrap().history[i];
            if matches!(record.rule(), Rule::Social | Rule::SocialMaster) {
                record.progress += 1;
            } else {
                record.refresh_stacks = record.refresh_stacks.saturating_add(1);
            }
        }
    }

    // 两轮常规光环和唱名额外光环共用发牌判定。
    pub(crate) fn future_reinforcements(&self) -> [Option<CharacterId>; 3] {
        let mut holders = self
            .active_lights()
            .filter(|r| r.rule() == Rule::Reserve)
            .filter_map(|r| self.field_character(r.target));
        std::array::from_fn(|_| holders.next())
    }

    // 先核对自然发牌，再替换普通货位。保留阵容保底和特殊商品。
    pub(crate) fn apply_social_guarantee(
        &mut self,
        level: u8,
        start: usize,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        let mut preserved = [None; 3];
        for (index, i) in self.listeners(Event::Dealt).enumerate() {
            let r = self.spotlight_history()[i];
            if r.progress < 2 {
                continue;
            }
            self.spotlights.as_mut().unwrap().history[i].progress = 0;
            let Some(holder) = self.field_character(r.target) else {
                continue;
            };
            let matches = |ch| ch != holder && self.largest_shared_trait(holder, ch).is_some();
            if let Some(slot) = self
                .offers()
                .iter()
                .position(|entry| entry.is_some_and(matches))
            {
                preserved[index] = Some(slot);
                continue;
            }
            let Some(slot) = (start..self.offers().len())
                .find(|&j| !preserved.contains(&Some(j)) && self.offers()[j].is_some())
            else {
                continue;
            };
            let Some(pool) = self.card_pool() else {
                continue;
            };
            let odds = self.odds_at_level(level);
            // 保底沿用商店概率档，七费阿哈与五费同档，定价仍按实际费用。
            let candidates = [1, 2, 3, 4, 5, 7]
                .into_iter()
                .filter_map(crate::CharacterCost::new)
                .filter(|cost| odds[cost.shop_tier().index()] > 0)
                .flat_map(|cost| self.characters_at_cost(cost.number()))
                .filter(|&ch| pool.drawable(ch) > 0 && matches(ch));
            if let Some(ch) = crate::sampling::pick(candidates, below) {
                self.set_offer(slot, Some(ch));
                preserved[index] = Some(slot);
            }
        }
    }
}
