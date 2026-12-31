//! 共生战衣在名单上占满三格，保留独立实例编号，避免出售、拆装或合成产生额外库存。
use super::{Equipment, EquipmentLocation};
use crate::{RunState, UnitId};

impl RunState {
    pub(crate) fn allocate_suit(&mut self) -> [u32; 3] {
        std::array::from_fn(|_| self.items.next_equipment_id())
    }

    pub(crate) fn sync_suit(&mut self, id: UnitId) {
        if self.suit_instances(id).is_some() && !self.items.return_to_bag(id).is_empty() {
            self.sync_equipped_emblems(id);
        }
    }

    /// 备战和战斗名单共用当前上场角色所在排的前三件推荐装备。
    pub fn suit_equipment(&self, id: UnitId) -> Option<[Equipment; 3]> {
        if !self.has_unit(id) {
            return None;
        }
        let ids = self.suit_instances(id)?;
        let list = self.recommendations(id, self.back().contains(&Some(id)))?;
        Some(std::array::from_fn(|slot| Equipment {
            instance_id: ids[slot],
            definition_id: self.convert_equipment(list[slot]),
            location: EquipmentLocation::Equipped { unit: id, slot },
        }))
    }
}
