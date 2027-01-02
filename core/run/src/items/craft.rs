//! 进阶装备合成。背包、穿戴和升星合装共用本位面的首次判定。
use super::{EQUIPMENT_SLOTS, EquipmentKind, EquipmentLocation, wear};
use crate::{
    RunState, UnitId,
    affix::CRAFT_WASTE,
    event::RunEvent,
    generated_run_catalog::{GOLD_TRASH, TRASH, occupies_all_slots},
    items::Consumable,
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
            if self.effects.modifiers().lucky_craft {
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

    /// 用两件部品栏装备的实例 ID 合成。成品装备沿用第一件的 ID，转为好运令牌时消耗两件材料。
    pub fn combine_in_bag(&mut self, first_id: u32, second_id: u32) -> bool {
        if first_id == second_id {
            return false;
        }
        let (Some(first), Some(second)) = (
            self.items.bag_index(first_id),
            self.items.bag_index(second_id),
        ) else {
            return false;
        };
        let Some(product) = self.items.catalog.product(
            self.items.equipment()[first].definition_id,
            self.items.equipment()[second].definition_id,
        ) else {
            return false;
        };
        self.combine_pair(first, second, product);
        true
    }

    fn refund_material(&mut self, first: usize, second: usize) {
        if self.companion.effect() != 110001 || self.companion.refunded {
            return;
        }
        if let Some(id) = [first, second]
            .map(|i| self.items.equipment[i].definition_id)
            .into_iter()
            .find(|&id| self.items.catalog.kind(id) == Some(EquipmentKind::Basic))
        {
            self.companion.refunded = true;
            self.grant_equipment(id);
        }
    }

    pub(super) fn combine_pair(&mut self, keep: usize, consume: usize, product: u32) {
        if let Some(product) = self.craft_product(keep, consume, product) {
            let diamonds_changed = self.items.apply_recipe(keep, consume, product);
            self.items.equipment.remove(consume);
            let kept = keep - usize::from(consume < keep);
            let result = self.items.equipment[kept];
            if let EquipmentLocation::Equipped { unit, .. } = result.location {
                if !self.can_wear(unit, result) {
                    self.items.equipment[kept].location = EquipmentLocation::Bag;
                } else if occupies_all_slots(product) {
                    self.items.equipment[kept].location =
                        EquipmentLocation::Equipped { unit, slot: 0 };
                }
            }
            if diamonds_changed {
                self.sync_diamonds();
            }
        } else {
            self.items.equipment.remove(keep.max(consume));
            self.items.equipment.remove(keep.min(consume));
        }
        self.dispatch(RunEvent::EquipmentCrafted(1));
    }

    /// 依角色与原装备槽排序，产物占用较早材料的位置。按顺序装回最多三件兼容的装备。
    pub(crate) fn merge_equipment(&mut self, keep: UnitId, consumed: &[UnitId]) {
        self.merge_equipment_as(keep, consumed, self.unit(keep).character);
    }

    pub(crate) fn merge_equipment_as(
        &mut self,
        keep: UnitId,
        consumed: &[UnitId],
        target: crate::CharacterId,
    ) {
        for &unit in consumed {
            self.items.return_implant(unit);
        }
        if self.suit_instances(keep).is_some() && self.unit(keep).character == target {
            for &unit in consumed {
                self.items.return_to_bag(unit);
            }
            self.sync_suit(keep);
            return;
        }
        let mut ordered = Vec::new();
        for (index, item) in self.items.equipment().iter().enumerate() {
            if let EquipmentLocation::Equipped { unit, slot } = item.location {
                let rank = if unit == keep {
                    0
                } else if let Some(i) = consumed.iter().position(|&id| id == unit) {
                    i + 1
                } else {
                    continue;
                };
                ordered.push((rank, slot, index));
            }
        }
        ordered.sort_unstable();
        let mut kept: Vec<usize> = Vec::new();
        let mut used = Vec::new();
        let mut crafts = 0;
        let mut diamonds_changed = false;
        for (_, _, index) in ordered {
            let definition = self.items.equipment[index].definition_id;
            if let Some((at, earlier, product)) =
                kept.iter().enumerate().find_map(|(at, &previous)| {
                    let held = self.items.equipment[previous].definition_id;
                    self.items
                        .catalog
                        .product(held, definition)
                        .or_else(|| self.fusion_product(previous, index))
                        .map(|product| (at, previous, product))
                })
            {
                crafts += 1;
                if let Some(product) = self.craft_product(earlier, index, product) {
                    diamonds_changed |= self.items.apply_recipe(earlier, index, product);
                } else {
                    used.push(kept.remove(at));
                }
                used.push(index);
            } else {
                kept.push(index);
            }
        }
        let mut slot = 0;
        let mut worn = [0; EQUIPMENT_SLOTS];
        for index in kept {
            let definition = self.items.equipment[index].definition_id;
            let location = if slot < EQUIPMENT_SLOTS
                && self.can_wear_as(target, definition)
                && !worn[..slot]
                    .iter()
                    .any(|&other| wear::conflict(other, definition))
            {
                worn[slot] = definition;
                slot += 1;
                EquipmentLocation::Equipped {
                    unit: keep,
                    slot: slot - 1,
                }
            } else {
                EquipmentLocation::Bag
            };
            if location == EquipmentLocation::Bag
                && self.items.return_shared_aha(self.items.equipment[index])
            {
                used.push(index);
            } else {
                self.items.equipment[index].location = location;
            }
        }
        used.sort_unstable();
        for index in used.into_iter().rev() {
            self.items.equipment.remove(index);
        }
        if diamonds_changed {
            self.sync_diamonds();
        }
        self.fuse_worn(keep);
        self.dispatch(RunEvent::EquipmentChanged(keep));
        self.dispatch(RunEvent::EquipmentCrafted(crafts));
    }
    // 记录获得次数。卸装、转移和重新穿戴沿用原件。
    pub(crate) fn on_new_equipment(&mut self, id: u32) {
        if id != crate::generated_run_catalog::GOLD_TRASH {
            return;
        }
        let count = &mut self.items.gold_trash_count;
        *count = count.saturating_add(1);
        let bonus = if *count == 3 { 333 } else { 0 };
        self.economy
            .credit(crate::route::investment::GOLD_TRASH_COINS.saturating_add(bonus));
    }

    pub(crate) fn convert_equipment(&self, id: u32) -> u32 {
        self.items
            .catalog
            .converted(id, self.effects.modifiers().dissolution)
    }

    pub(crate) fn apply_equipment_rules(&mut self) {
        if let Some(rule) = self.effects.modifiers().dissolution {
            let items = &mut self.items;
            for piece in &mut items.equipment {
                piece.definition_id = items.catalog.converted(piece.definition_id, Some(rule));
            }
            self.convert_npc_gear();
        }
        if self.effects.modifiers().fusion {
            let mut owners = Vec::new();
            for piece in self.items.equipment() {
                if let EquipmentLocation::Equipped { unit, .. } = piece.location
                    && !owners.contains(&unit)
                {
                    owners.push(unit);
                }
            }
            for unit in owners {
                self.fuse_worn(unit);
            }
        }
    }

    pub(super) fn fusion_product(&self, first: usize, second: usize) -> Option<u32> {
        let a = self.items.equipment()[first];
        let b = self.items.equipment()[second];
        if self.items.is_borrowed(a.instance_id) || self.items.is_borrowed(b.instance_id) {
            return None;
        }
        let (held, incoming) = (a.definition_id, b.definition_id);
        if held != incoming || !self.effects.modifiers().fusion || wear::conflict(held, incoming) {
            return None;
        }
        self.items.privilege_upgrade(held)
    }

    // 补查投资生效时已穿戴的装备和身上刚合成的成品。三个槽位最多再融合一对。
    pub(super) fn fuse_worn(&mut self, unit: UnitId) {
        if !self.effects.modifiers().fusion {
            return;
        }
        let slots = self.items.worn_slots(unit);
        for (slot, &first) in slots.iter().enumerate() {
            let Some(first) = first else { continue };
            for &other in slots[slot + 1..].iter().flatten() {
                if let Some(upgrade) = self.fusion_product(first, other) {
                    self.combine_pair(first, other, upgrade);
                    return;
                }
            }
        }
    }
}
