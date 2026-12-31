//! 进阶和特权装备的替换与合装。融合沿用先穿戴的实例和槽位。
use super::{EQUIPMENT_SLOTS, EquipmentLocation, wear};
use crate::{RunState, UnitId};

impl RunState {
    // 记录获得次数。卸装、转移和重新穿戴沿用原件。
    pub(crate) fn on_new_equipment(&mut self, id: u32) {
        if id != crate::generated_run_catalog::GOLD_TRASH {
            return;
        }
        let count = &mut self.items.gold_trash_count;
        *count = count.saturating_add(1);
        let bonus = if *count == 3 { 333 } else { 0 };
        self.credit(crate::route::investment::GOLD_TRASH_COINS.saturating_add(bonus));
    }

    pub(crate) fn convert_equipment(&self, id: u32) -> u32 {
        self.items.catalog.converted(id, self.effects.dissolution())
    }

    pub(crate) fn apply_equipment_rules(&mut self) {
        if let Some(rule) = self.effects.dissolution() {
            let items = &mut self.items;
            for piece in &mut items.equipment {
                piece.definition_id = items.catalog.converted(piece.definition_id, Some(rule));
            }
            self.convert_npc_gear();
        }
        if self.effects.fusion() {
            let mut owners = Vec::new();
            for piece in self.equipment() {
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
        let a = self.equipment()[first];
        let b = self.equipment()[second];
        if self.items.is_borrowed(a.instance_id) || self.items.is_borrowed(b.instance_id) {
            return None;
        }
        let (held, incoming) = (a.definition_id, b.definition_id);
        if held != incoming || !self.effects.fusion() || wear::conflict(held, incoming) {
            return None;
        }
        self.privilege_upgrade(held)
    }

    // 补查投资生效时已穿戴的装备和身上刚合成的成品。三个槽位最多再融合一对。
    pub(super) fn fuse_worn(&mut self, unit: UnitId) {
        if !self.effects.fusion() {
            return;
        }
        let mut slots = [None; EQUIPMENT_SLOTS];
        for (i, piece) in self.equipment().iter().enumerate() {
            if let EquipmentLocation::Equipped { unit: owner, slot } = piece.location
                && owner == unit
            {
                slots[slot] = Some(i);
            }
        }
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
