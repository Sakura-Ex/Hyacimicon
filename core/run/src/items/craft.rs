//! 进阶装备合成。背包、穿戴和升星合装共用本位面的首次判定。
use crate::{
    Consumable, RunState,
    affix::CRAFT_WASTE,
    generated_run_catalog::{GOLD_TRASH, TRASH},
};

#[derive(Clone, Copy)]
pub(super) enum FirstAdvanced {
    Keep,
    Trash,
    Gold,
}

impl std::fmt::Debug for FirstAdvanced {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FirstAdvanced(..)")
    }
}

impl RunState {
    // 升星和穿戴都可能在没有独立随机源的操作中合成。位面进入时预抽，首次有效合成才消费。
    pub(crate) fn prepare_first_craft(&mut self, draw: &mut impl FnMut(usize) -> usize) {
        self.items.first_advanced = self.has_affix(CRAFT_WASTE).then(|| {
            if draw(2) != 0 {
                FirstAdvanced::Keep
            } else if draw(1000) == 0 {
                // 玩家观察到的稀有产物，暂按变废后的 0.1% 试算。
                FirstAdvanced::Gold
            } else {
                FirstAdvanced::Trash
            }
        });
    }

    /// 本位面是否还有「变宝为废」判定。选项预览和失败操作均保留机会。
    pub fn craft_waste_pending(&self) -> bool {
        self.items.first_advanced.is_some() && self.has_affix(CRAFT_WASTE)
    }

    // 调用前已验证材料和配方。令牌消耗两件材料，其余成品保留第一件的实例。
    pub(super) fn craft_product(
        &mut self,
        keep: usize,
        consume: usize,
        product: u32,
    ) -> Option<u32> {
        self.refund_material(keep, consume);
        self.items.forget_shared_aha(keep);
        self.items.forget_shared_aha(consume);
        if self.items.basic_materials(product).is_some() {
            if self.effects.lucky_craft() {
                self.grant_consumable(Consumable::LuckyToken);
                return None;
            }
            if self.has_affix(CRAFT_WASTE) {
                match self.items.first_advanced.take() {
                    Some(FirstAdvanced::Trash) => return Some(TRASH),
                    Some(FirstAdvanced::Gold) => {
                        self.on_new_equipment(GOLD_TRASH);
                        return Some(GOLD_TRASH);
                    }
                    Some(FirstAdvanced::Keep) | None => {}
                }
            }
        }
        Some(self.convert_equipment(product))
    }
}
