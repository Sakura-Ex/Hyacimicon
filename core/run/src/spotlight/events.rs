//! 获得角色、商店、战果与正式入场时触发的光环规则。
use super::{Book, catalog::Rule};
use crate::{
    CharacterId, RunState, UnitId,
    effect::{EffectHandle, MemberTarget},
};
impl RunState {
    pub(crate) fn record_spotlight_acquisition(&mut self, character: CharacterId, count: u32) {
        if self
            .active_lights()
            .any(|r| r.rule() == Rule::Overload && r.target == MemberTarget::Character(character))
        {
            self.effects
                .enqueue_shop(crate::effect::ShopReward::CopyRolls {
                    character,
                    count,
                    percent: 30,
                });
        }
    }

    pub(crate) fn spotlight_promoted(&mut self, id: UnitId) {
        if self.spotlights.history.is_empty() {
            return;
        }
        let unit = self.unit(id);
        if unit.stars != 3 || self.character_cost(unit.character) != 2 {
            return;
        }
        let Some(handle) = self
            .active_lights()
            .find(|r| r.rule() == Rule::Leap && r.target.matches(id, self))
            .map(|r| r.handle)
        else {
            return;
        };
        self.spotlights.queue_reselection(handle);
    }

    /// 合成三星或战败触发的额外重选。独立于第二位面的主动重选。
    pub fn pending_spotlight_reselection(&self) -> Option<EffectHandle> {
        self.spotlights
            .pending
            .iter()
            .copied()
            .find(|&h| self.effects.active(h))
    }

    pub(crate) fn triggered_spotlight_mode(&self, handle: EffectHandle) -> super::SpotlightMode {
        if self
            .active_lights()
            .any(|r| r.handle == handle && matches!(r.rule(), Rule::Hunter | Rule::Scapegoat))
        {
            super::SpotlightMode::Defeat(handle)
        } else {
            super::SpotlightMode::Promotion(handle)
        }
    }

    pub(crate) fn has_spotlight_target(&self) -> bool {
        self.board.fielded_units().any(|id| !self.is_summoned(id))
    }

    pub(crate) fn scapegoat(&self) -> Option<(EffectHandle, UnitId)> {
        self.active_lights()
            .filter(|r| r.rule() == Rule::Scapegoat)
            .find_map(|r| {
                let holder = self.field_holder(r.target)?;
                self.can_sell_after_battle(holder)
                    .then_some((r.handle, holder))
            })
    }

    pub(crate) fn sacrifice_scapegoat(&mut self, handle: EffectHandle, unit: UnitId) {
        self.sell_unit(unit);
        self.spotlights.queue_reselection(handle);
    }

    pub(crate) fn spotlight_encounter_multiplier(&self) -> u8 {
        self.active_lights()
            .filter(|r| r.rule() == Rule::Treasure && self.field_character(r.target).is_some())
            .fold(1u8, |factor, _| factor.saturating_mul(2))
    }

    pub(crate) fn finish_spotlight_battle(
        &mut self,
        perfect: bool,
        lost: bool,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        for i in self.spotlights.listeners(Event::Battle, &self.effects) {
            let r = self.spotlights.history()[i];

            let Some(holder) = self.field_character(r.target) else {
                continue;
            };
            let book = &mut self.spotlights;
            match r.rule() {
                Rule::Streak => {
                    book.history[i].progress = if perfect {
                        r.progress.saturating_add(1)
                    } else {
                        r.progress / 2
                    }
                }
                Rule::Hunter if lost => {
                    book.queue_reselection(r.handle);
                }
                Rule::Hunter if perfect => {
                    let cost = self.character_cost(holder);
                    for _ in 0..2 {
                        if let Some(ch) = crate::sampling::pick(self.recruitable(cost, 1), below) {
                            self.grant_reward_character(ch);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    pub(crate) fn enter_spotlight_node(&mut self) {
        let mut issued_book = false;
        for i in self.spotlights.listeners(Event::Entry, &self.effects) {
            let r = self.spotlights.history()[i];
            if r.rule() == Rule::Retreat {
                self.advance_retreat(i);
                continue;
            }
            if r.rule() == Rule::Alchemy && r.progress < 3 {
                self.spotlights.history[i].progress += 1;
                if r.progress == 2 {
                    self.economy.credit(40);
                }
            }
            if r.rule() == Rule::FourD
                && !issued_book
                && self.spotlight_tier(Rule::FourD) >= 2
                && self
                    .field_character(r.target)
                    .is_some_and(|ch| self.character_cost(ch) == 4)
            {
                self.grant_reward_box(crate::items::EquipmentBoxKind::Hiring(4));
                issued_book = true;
            }
            if !matches!(r.rule(), Rule::Copy | Rule::Overload) {
                continue;
            }
            let MemberTarget::Character(ch) = r.target else {
                continue;
            };
            let cost = self.character_cost(ch);
            let progress = &mut self.spotlights.history[i].progress;
            *progress += 1;
            if *progress >= cost {
                *progress = 0;
                self.grant_reward_character(ch);
            }
        }
    }

    pub(crate) fn spotlight_shop_refresh(&mut self) {
        for i in self
            .spotlights
            .listeners(Event::ManualRefresh, &self.effects)
        {
            let r = &self.spotlights.history()[i];
            if self.field_character(r.target).is_none() {
                continue;
            }
            let record = &mut self.spotlights.history[i];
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
        for (index, i) in self
            .spotlights
            .listeners(Event::Dealt, &self.effects)
            .enumerate()
        {
            let r = self.spotlights.history()[i];
            if r.progress < 2 {
                continue;
            }
            self.spotlights.history[i].progress = 0;
            let Some(holder) = self.field_character(r.target) else {
                continue;
            };
            let matches = |ch| ch != holder && self.largest_shared_trait(holder, ch).is_some();
            if let Some(slot) = self
                .shop
                .offers()
                .iter()
                .position(|entry| entry.is_some_and(matches))
            {
                preserved[index] = Some(slot);
                continue;
            }
            let Some(slot) = (start..self.shop.offers().len())
                .find(|&j| !preserved.contains(&Some(j)) && self.shop.offers()[j].is_some())
            else {
                continue;
            };
            let Some(pool) = self.card_pool() else {
                continue;
            };
            let odds = self.odds_at_level(level);
            let candidates = (1..=5u8)
                .filter(|&cost| odds[usize::from(cost - 1)] > 0)
                .flat_map(|cost| self.characters_at_cost(cost))
                .filter(|&ch| pool.drawable(ch) > 0 && matches(ch));
            if let Some(ch) = crate::sampling::pick(candidates, below) {
                self.set_offer(slot, Some(ch));
                preserved[index] = Some(slot);
            }
        }
    }

    pub(super) fn has_blue_star(&self, source: EffectHandle, ch: CharacterId) -> bool {
        self.active_lights()
            .any(|r| r.target == MemberTarget::Character(ch))
            || self.spotlights.blue_stars.contains(&(source, ch))
    }

    pub(crate) fn spread_blue_stars(&mut self, below: &mut impl FnMut(usize) -> usize) {
        // 其他入场监听结算后再记录蓝星的传播来源。
        for i in self.spotlights.listeners(Event::BlueStar, &self.effects) {
            let r = self.spotlights.history()[i];
            if self.field_character(r.target).is_none() {
                continue;
            }
            // 先拍下本次入场的持有者，新增持有者从下一节点开始传播。
            let mut sources = 0;
            let mut candidates = Vec::new();
            for id in self.board.fielded_units() {
                if self.is_summoned(id) {
                    continue;
                }
                let ch = self.unit(id).character;
                if self.has_blue_star(r.handle, ch) {
                    sources += 1;
                } else {
                    candidates.push(ch);
                }
            }
            let marks = &mut self.spotlights.blue_stars;
            for _ in 0..sources.min(candidates.len()) {
                let j = if candidates.len() == 1 {
                    0
                } else {
                    below(candidates.len())
                };
                marks.push((r.handle, candidates.swap_remove(j)));
            }
        }
    }
}
#[derive(Clone, Copy)]
enum Event {
    BlueStar,
    ManualRefresh,
    Dealt,
    Battle,
    Entry,
}
impl Rule {
    fn listens(self, event: Event) -> bool {
        match event {
            Event::BlueStar => self == Self::BlueStar,
            Event::ManualRefresh => matches!(
                self,
                Self::Refresh | Self::Advanced | Self::Social | Self::SocialMaster
            ),
            Event::Dealt => matches!(self, Self::Social | Self::SocialMaster),
            Event::Battle => matches!(self, Self::Streak | Self::Hunter),
            Event::Entry => matches!(
                self,
                Self::Alchemy | Self::Copy | Self::Retreat | Self::FourD | Self::Overload
            ),
        }
    }
}

impl Book {
    // 先固定本次监听者，结算中允许更新记录或替换持有者。
    fn listeners(
        &self,
        event: Event,
        effects: &crate::effect::Effects,
    ) -> impl Iterator<Item = usize> + use<> {
        let indices = self.visible().map(|slot| {
            slot.filter(|&i| {
                let r = &self.history[i];
                r.rule().listens(event) && effects.active(r.handle)
            })
        });
        indices.into_iter().flatten()
    }
}
